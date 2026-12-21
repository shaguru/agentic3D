"""Run bounded seeded Rust properties and retain replayable campaign evidence.

This runner does not measure code coverage or use sanitizers. It never promotes
the sustained-fuzzing, generalized-Boolean, or public-alpha acceptance gates.
"""

import argparse
import ctypes
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
from pathlib import PurePosixPath, PureWindowsPath
import platform
import re
import subprocess
import sys
import time


ROOT = Path(__file__).resolve().parents[1]
FAMILIES = ("raw_mesh", "command_wire", "boolean_pair", "command_atomicity")
MASK = (1 << 64) - 1


def sha256(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def source_identity():
    paths = [ROOT / "Cargo.toml", ROOT / "Cargo.lock", ROOT / "rust-toolchain.toml",
             ROOT / "crates/ezee-core/Cargo.toml", Path(__file__).resolve()]
    paths.extend(sorted((ROOT / "crates/ezee-core/src").rglob("*.rs")))
    paths.append(ROOT / "crates/ezee-core/tests/robustness_campaign.rs")
    files = {path.relative_to(ROOT).as_posix(): sha256(path) for path in paths}
    encoded = json.dumps(files, sort_keys=True, separators=(",", ":")).encode()
    return {"sha256": hashlib.sha256(encoded).hexdigest(), "files": files}


def batch_seed(base, family_index, batch_index):
    # Disjoint seed ranges per family within the supported 10,000-batch limit.
    return (base + family_index * 1_000_000 + batch_index) & MASK


def validate_batch(value, family, seed, cases):
    expected = {"schema_version": 1, "family": family, "seed": seed,
                "requested_cases": cases, "completed_cases": cases,
                "case_byte_limit": 65536, "coverage_guided": False,
                "sanitizers": False, "sustained_fuzzing_verified": False,
                "public_alpha_gates_complete": False, "failures": []}
    for key, wanted in expected.items():
        if value.get(key) != wanted or type(value.get(key)) is not type(wanted):
            raise ValueError(f"invalid batch {key}: {value.get(key)!r}, expected {wanted!r}")
    rejected = value.get("rejected_cases")
    if type(rejected) is not int or not 0 <= rejected <= cases:
        raise ValueError("invalid rejection count")
    for key in ("input_blake3", "outcome_blake3"):
        witness = value.get(key)
        if not isinstance(witness, str) or len(witness) != 64 or any(c not in "0123456789abcdef" for c in witness):
            raise ValueError(f"invalid {key}")


def replay_equal(first, second):
    keys = ("family", "seed", "requested_cases", "completed_cases", "rejected_cases",
            "input_blake3", "outcome_blake3", "failures")
    return all(first.get(key) == second.get(key) for key in keys)


class EvidenceError(ValueError):
    """Missing, inconsistent, stale, or altered campaign evidence."""


def require(condition, message):
    if not condition:
        raise EvidenceError(message)


def read_evidence(path, limit):
    """Read once, with a byte ceiling; the returned hash covers parsed bytes."""
    try:
        with Path(path).open("rb") as stream:
            data = stream.read(limit + 1)
    except OSError as error:
        raise EvidenceError(f"cannot read evidence file: {path}: {error}") from error
    require(len(data) <= limit, f"evidence file exceeds byte limit: {path}")
    return data, hashlib.sha256(data).hexdigest()


def parse_evidence(data):
    def fields(pairs):
        value = {}
        for key, item in pairs:
            require(key not in value, f"duplicate JSON field: {key}")
            value[key] = item
        return value

    def constant(value):
        raise EvidenceError(f"non-finite JSON constant: {value}")

    def finite_float(value):
        parsed = float(value)
        if not math.isfinite(parsed):
            raise EvidenceError(f"non-finite JSON number: {value}")
        return parsed

    try:
        return json.loads(data, object_pairs_hook=fields, parse_constant=constant,
                          parse_float=finite_float)
    except (TypeError, ValueError, json.JSONDecodeError) as error:
        raise EvidenceError(f"invalid evidence JSON: {error}") from error


def valid_hash(value):
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def bounded_integer(value, low, high):
    return type(value) is int and low <= value <= high


def finite_number(value, low=0.0, high=float("inf")):
    return type(value) in (int, float) and math.isfinite(value) and low <= value <= high


def validate_source_manifest(identity):
    require(isinstance(identity, dict), "missing source identity")
    files = identity.get("files")
    require(isinstance(files, dict) and files, "missing source file manifest")
    required = {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
                "crates/ezee-core/Cargo.toml", "tools/run_robustness_campaign.py",
                "crates/ezee-core/tests/robustness_campaign.rs", "crates/ezee-core/src/lib.rs"}
    require(required <= files.keys(), "source manifest omits required inputs")
    require(any(key.startswith("crates/ezee-core/src/") for key in files), "source manifest omits core sources")
    for name, digest in files.items():
        require(isinstance(name, str) and "\\" not in name and not name.startswith("/")
                and all(part not in ("", ".", "..") for part in name.split("/")), "unsafe source manifest path")
        require(name in required or (name.startswith("crates/ezee-core/src/") and name.endswith(".rs")),
                f"unexpected source input: {name}")
        require(valid_hash(digest), f"invalid source hash: {name}")
    encoded = json.dumps(files, sort_keys=True, separators=(",", ":")).encode()
    require(hashlib.sha256(encoded).hexdigest() == identity.get("sha256"), "source manifest fingerprint mismatch")


def verify_campaign(report_path, *, historical=False, minimum_seconds=None, required_families=None,
                    expected_sha256=None):
    """Read-only audit. Historical mode never claims current-candidate identity."""
    require(type(historical) is bool, "historical audit mode must be an explicit boolean")
    report_path = Path(report_path).resolve()
    data, report_hash = read_evidence(report_path, 128 * 1024 * 1024)
    if expected_sha256 is not None:
        require(valid_hash(expected_sha256) and expected_sha256 == report_hash,
                "campaign report differs from expected SHA-256")
    report = parse_evidence(data)
    require(isinstance(report, dict), "campaign report must be an object")
    require(type(report.get("schema_version")) is int and report["schema_version"] == 1,
            "unsupported campaign schema")
    require(report.get("kind") == "bounded_seeded_property_campaign", "wrong campaign kind")
    require(report.get("status") == "passed", "campaign is not terminal and passed")
    require(report.get("findings") == [], "campaign findings are missing or non-empty")
    for flag in ("coverage_guided", "sanitizers", "boolean_coverage", "sustained_fuzzing_verified",
                 "public_alpha_gates_complete"):
        require(report.get(flag) is False, f"unsupported qualification claim: {flag}")
    for field in ("code_coverage", "corpus_growth", "package_sha256"):
        require(field in report and report[field] is None, f"unsupported qualification evidence: {field}")
    require(report.get("profile") == "debug test" and report.get("features") == [], "unsupported build profile/features")
    for field in ("rustc", "cargo"):
        require(isinstance(report.get(field), str) and report[field].strip(), f"missing {field} identity")
    host = report.get("host")
    require(isinstance(host, dict) and all(isinstance(host.get(k), str) and host[k]
                                          for k in ("platform", "machine", "python")), "missing host identity")
    started = datetime.fromisoformat(report.get("started_utc", ""))
    finished = datetime.fromisoformat(report.get("finished_utc", ""))
    require(started.tzinfo is not None and finished.tzinfo is not None and finished >= started,
            "missing or reversed campaign timestamps")

    validate_source_manifest(report.get("source_before"))
    validate_source_manifest(report.get("source_after"))
    require(report.get("candidate_stable") is True and report["source_before"] == report["source_after"],
            "source identity changed during campaign")
    executable_hash = report.get("test_executable_sha256")
    require(valid_hash(executable_hash) and executable_hash == report.get("test_executable_sha256_after"),
            "executable identity missing or changed during campaign")
    executable = report.get("test_executable")
    require(isinstance(executable, str) and executable, "missing executable path")
    current_source = source_identity()
    source_matches = current_source == report["source_before"]
    try:
        executable_matches = sha256(executable) == executable_hash
    except OSError:
        executable_matches = False
    if not historical:
        require(source_matches, "recorded source is stale for the current checkout; historical audit must be explicit")
        require(executable_matches, "recorded test executable is stale or unavailable")

    config = report.get("configuration")
    require(isinstance(config, dict), "missing campaign configuration")
    families = config.get("families")
    require(isinstance(families, list) and families and all(f in FAMILIES for f in families)
            and len(set(families)) == len(families), "invalid requested families")
    require(bounded_integer(config.get("seed"), 0, MASK), "invalid campaign seed")
    require(bounded_integer(config.get("cases"), 1, 4096), "invalid case bound")
    require(bounded_integer(config.get("max_batches"), 1, 10000), "invalid batch bound")
    require(bounded_integer(config.get("memory_mib"), 16, 65536), "invalid memory bound")
    require(finite_number(config.get("batch_timeout"), 0.05, 600), "invalid timeout bound")
    requested_seconds = config.get("seconds_per_family")
    require("seconds_per_family" in config and (requested_seconds is None or finite_number(requested_seconds, 1, 14400)),
            "invalid family duration requirement")
    require(minimum_seconds is None or finite_number(minimum_seconds, 0, 14400), "invalid audit minimum duration")
    if required_families is not None:
        require(isinstance(required_families, (list, tuple)) and required_families
                and all(f in FAMILIES for f in required_families), "invalid required audit families")
        require(set(required_families) <= set(families), "campaign omits required audit families")
    require(isinstance(config.get("output"), str) and config["output"], "missing evidence directory identity")

    # Recorded paths are never followed outside the artifact directory. The
    # evidence directory can be copied for a historical audit without rewriting it.
    pure_path = PureWindowsPath if "\\" in config["output"] else PurePosixPath
    recorded_directory = pure_path(config["output"])
    directory = report_path.parent
    used_files = set()

    def artifact(run, field, expected_name):
        name = run.get(field)
        require(isinstance(name, str), f"missing {field} path")
        recorded = pure_path(name)
        require(recorded.name == expected_name and recorded.parent == recorded_directory,
                f"unexpected {field} path")
        path = directory / expected_name
        require(path.resolve().parent == directory, "artifact symlink escapes evidence directory")
        require(path not in used_files, "artifact reused across process runs")
        used_files.add(path)
        value, digest = read_evidence(path, 256 * 1024)
        require(valid_hash(run.get(field + "_sha256")) and digest == run[field + "_sha256"], f"{field} hash mismatch: {path.name}")
        return value

    batches = report.get("batches")
    summaries = report.get("family_summaries")
    require(isinstance(batches, list) and batches, "missing campaign batches")
    require(isinstance(summaries, list) and len(summaries) == len(families), "missing family summaries")
    require(len(batches) <= len(families) * config["max_batches"], "too many campaign batches")
    cases = config["cases"]
    batch_cursor = rejected = 0
    family_durations, peaks, process_durations = {}, [], []
    memory_complete = True
    for family, summary in zip(families, summaries):
        require(isinstance(summary, dict) and summary.get("family") == family, "family order/summary mismatch")
        count = summary.get("completed_batches")
        require(bounded_integer(count, 1, config["max_batches"]), "invalid family batch count")
        require(summary.get("requested_seconds") == requested_seconds, "family duration requirement mismatch")
        require("requested_seconds" in summary, "missing requested family duration")
        elapsed = summary.get("duration_seconds")
        require(finite_number(elapsed), "invalid measured family duration")
        require(elapsed >= max(requested_seconds or 0, minimum_seconds or 0), "family duration requirement not met")
        if requested_seconds is None:
            require(count == 1, "smoke family must have exactly one batch")
        family_durations[family] = elapsed
        process_time = 0.0
        for index in range(count):
            require(batch_cursor < len(batches), "missing batch evidence")
            batch = batches[batch_cursor]
            batch_cursor += 1
            seed = batch_seed(config["seed"], FAMILIES.index(family), index)
            require(isinstance(batch, dict) and batch.get("family") == family
                    and type(batch.get("index")) is int and batch["index"] == index
                    and type(batch.get("seed")) is int and batch["seed"] == seed, "batch order/seed mismatch")
            require(batch.get("replay_verified") is True, "batch replay not verified")
            runs = batch.get("runs")
            require(isinstance(runs, list) and len(runs) == 2, "missing process replay")
            values = []
            for repetition, run in enumerate(runs):
                require(isinstance(run, dict) and type(run.get("exit_code")) is int and run["exit_code"] == 0,
                        "process failed or exit evidence missing")
                require("resource_finding" in run and run["resource_finding"] is None, "process resource finding")
                duration = run.get("duration_seconds")
                require(finite_number(duration, 0, config["batch_timeout"]), "process duration exceeds timeout or is missing")
                process_time += duration
                process_durations.append(duration)
                memory = run.get("peak_process_memory_bytes")
                require(type(run.get("memory_monitor_available")) is bool, "missing memory-observation status")
                if run["memory_monitor_available"]:
                    require(bounded_integer(memory, 1, config["memory_mib"] * 1024 * 1024), "memory ceiling exceeded or observation missing")
                    peaks.append(memory)
                else:
                    require("peak_process_memory_bytes" in run and memory is None, "inconsistent unknown memory observation")
                    memory_complete = False
                require(run.get("command") == [executable, "--ignored", "--exact", "run_seeded_campaign_batch",
                                                "--nocapture", "--test-threads=1"], "unexpected process command")
                stem = f"{family}-{index:05d}-{seed:016x}-replay{repetition}"
                value = parse_evidence(artifact(run, "report", stem + ".json"))
                require(isinstance(value, dict), "batch report must be an object")
                validate_batch(value, family, seed, cases)
                log = artifact(run, "log", stem + ".log").decode("utf-8")
                require(re.search(r"(?m)^test run_seeded_campaign_batch \.\.\. ok\s*$", log)
                        and "test result: ok. 1 passed; 0 failed; 0 ignored;" in log,
                        "log does not prove the required test ran")
                values.append(value)
            require(replay_equal(*values), "process replay witness mismatch")
            rejected += values[0]["rejected_cases"]
        require(process_time <= elapsed + 1.0e-6, "process times exceed family duration")
    require(batch_cursor == len(batches), "unexpected or uncounted campaign batches")
    for key, expected in (("cases_completed", len(batches) * cases),
                          ("case_evaluations_completed", len(batches) * cases * 4)):
        require(type(report.get(key)) is int and report[key] == expected, f"campaign count mismatch: {key}")
    total = report.get("duration_seconds_including_build")
    require(finite_number(total) and sum(family_durations.values()) <= total + 1.0e-6,
            "campaign total duration is missing or too short")
    require(abs((finished - started).total_seconds() - total) <= max(1.0, total * 0.001),
            "campaign timestamps contradict its measured duration")
    require(sha256(report_path) == report_hash, "campaign report changed during verification")
    if not historical:
        require(source_identity() == current_source and sha256(executable) == executable_hash,
                "current candidate changed during verification")
    return {
        "verification_status": "verified", "scope": "historical_artifact" if historical else "current_candidate",
        "report": str(report_path), "report_sha256": report_hash,
        "expected_report_checksum_verified": expected_sha256 is not None,
        "source_sha256": report["source_before"]["sha256"], "test_executable_sha256": executable_hash,
        "current_source_matches_recorded": source_matches, "current_executable_matches_recorded": executable_matches,
        "batches_verified": len(batches), "batch_reports_verified": len(batches) * 2,
        "logs_verified": len(batches) * 2, "cases_completed": report["cases_completed"],
        "case_evaluations_completed": report["case_evaluations_completed"], "rejected_cases": rejected,
        "family_durations_seconds": family_durations, "duration_seconds_including_build": total,
        "max_process_peak_bytes": max(peaks) if peaks else None, "memory_observations_complete": memory_complete,
        "max_process_duration_seconds": max(process_durations), "findings": [],
        "sustained_fuzzing_verified": False, "boolean_coverage": False,
        "public_alpha_gates_complete": False,
    }


def process_memory(process):
    """Peak working set on Windows; current resident set on Linux, or unknown."""
    if sys.platform == "win32":
        from ctypes import wintypes

        class Counters(ctypes.Structure):
            _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
                        ("PeakWorkingSetSize", ctypes.c_size_t),
                        ("WorkingSetSize", ctypes.c_size_t),
                        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
                        ("QuotaPagedPoolUsage", ctypes.c_size_t),
                        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                        ("PagefileUsage", ctypes.c_size_t),
                        ("PeakPagefileUsage", ctypes.c_size_t)]

        counters = Counters()
        counters.cb = ctypes.sizeof(counters)
        read = ctypes.WinDLL("psapi", use_last_error=True).GetProcessMemoryInfo
        read.argtypes = [wintypes.HANDLE, ctypes.POINTER(Counters), wintypes.DWORD]
        read.restype = wintypes.BOOL
        if read(wintypes.HANDLE(int(process._handle)), ctypes.byref(counters), counters.cb):
            return counters.PeakWorkingSetSize
    elif sys.platform.startswith("linux"):
        try:
            for line in Path(f"/proc/{process.pid}/status").read_text().splitlines():
                if line.startswith("VmHWM:"):
                    return int(line.split()[1]) * 1024
        except (OSError, ValueError):
            pass
    return None


def run_bounded(command, env, log, timeout, memory_limit):
    started = time.monotonic()
    peak = None
    finding = None
    with log.open("wb") as output:
        process = subprocess.Popen(command, cwd=ROOT, env=env, stdout=output,
                                   stderr=subprocess.STDOUT)
        try:
            while True:
                observed = process_memory(process)
                if observed is not None:
                    peak = max(peak or 0, observed)
                if time.monotonic() - started > timeout:
                    finding = "timeout"
                elif observed is not None and observed > memory_limit:
                    finding = "memory_limit"
                if process.poll() is not None:
                    break
                if finding:
                    process.kill()
                    process.wait()
                    break
                time.sleep(0.02)
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
    return {"exit_code": process.returncode, "duration_seconds": time.monotonic() - started,
            "peak_process_memory_bytes": peak, "memory_monitor_available": peak is not None,
            "resource_finding": finding, "log": str(log), "log_sha256": sha256(log)}


def checkpoint(path, report):
    temporary = path.with_suffix(".pending")
    temporary.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    # Windows readers/scanners can briefly open the destination without delete
    # sharing. Retry only Windows sharing/access errors, keeping the previous
    # checkpoint intact and preserving the pending payload on permanent failure.
    delays = (0.01, 0.02, 0.04, 0.08, 0.16, 0.32, 0.5, 0.5)
    for attempt in range(len(delays) + 1):
        try:
            temporary.replace(path)
            return
        except OSError as error:
            if getattr(error, "winerror", None) not in {5, 32, 33} or attempt == len(delays):
                raise
            time.sleep(delays[attempt])


def build_test(output):
    log = output / "build.jsonl"
    command = ["cargo", "test", "-p", "ezee-core", "--test", "robustness_campaign",
               "--no-run", "--message-format=json"]
    with log.open("wb") as stdout, (output / "build.stderr.log").open("wb") as stderr:
        completed = subprocess.run(command, cwd=ROOT, stdout=stdout, stderr=stderr,
                                   timeout=600, check=False)
    if completed.returncode:
        raise RuntimeError(f"test build failed; see {output / 'build.stderr.log'}")
    executables = []
    for line in log.read_text(encoding="utf-8").splitlines():
        value = json.loads(line)
        if (value.get("reason") == "compiler-artifact" and value.get("profile", {}).get("test")
                and value.get("target", {}).get("name") == "robustness_campaign"
                and value.get("executable")):
            executables.append(Path(value["executable"]))
    if len(executables) != 1:
        raise RuntimeError(f"expected exactly one test executable, found {executables}")
    return executables[0], command


def run(args):
    campaign_start = time.monotonic()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    report_path = output / "campaign.json"
    identity = source_identity()
    report = {
        "schema_version": 1, "kind": "bounded_seeded_property_campaign",
        "started_utc": datetime.now(timezone.utc).isoformat(), "status": "building",
        "host": {"platform": platform.platform(), "machine": platform.machine(),
                 "python": sys.version, "processor": platform.processor()},
        "configuration": {**vars(args), "output": str(output)}, "source_before": identity,
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "cargo": subprocess.check_output(["cargo", "--version"], text=True).strip(),
        "batches": [], "family_summaries": [], "findings": [], "cases_completed": 0,
        "case_evaluations_completed": 0, "coverage_guided": False, "sanitizers": False,
        "code_coverage": None, "corpus_growth": None,
        "case_count_note": "Cases counted once per family/batch-seed/index; equal generated inputs may recur. Evaluations include both in-process and process replays.",
        "package_sha256": None, "features": [], "profile": "debug test",
        "build_environment": {key: os.environ.get(key) for key in
                              ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET", "RUSTUP_TOOLCHAIN")},
        "memory_limit_note": "Sampled process peak working set; no allocator/address-space hard cap.",
        "boolean_coverage": False, "sustained_fuzzing_verified": False,
        "public_alpha_gates_complete": False,
    }
    checkpoint(report_path, report)
    try:
        executable, build_command = build_test(output)
        report.update(test_executable=str(executable), test_executable_sha256=sha256(executable),
                      build_command=build_command, status="running")
        if source_identity() != identity:
            raise RuntimeError("source changed during build; rebuild a stable candidate")
        checkpoint(report_path, report)
        for family in args.families:
            family_start = time.monotonic()
            summary = {"family": family, "completed_batches": 0, "duration_seconds": 0.0,
                       "requested_seconds": args.seconds_per_family}
            report["family_summaries"].append(summary)
            for index in range(args.max_batches):
                seed = batch_seed(args.seed, FAMILIES.index(family), index)
                stem = f"{family}-{index:05d}-{seed:016x}"
                batch = {"family": family, "index": index, "seed": seed, "runs": []}
                report["batches"].append(batch)
                first = None
                for repetition in range(2):
                    path = output / f"{stem}-replay{repetition}.json"
                    env = dict(os.environ, EZEE_CAMPAIGN_FAMILY=family,
                               EZEE_CAMPAIGN_SEED=str(seed), EZEE_CAMPAIGN_CASES=str(args.cases),
                               EZEE_CAMPAIGN_REPORT=str(path))
                    command = [str(executable), "--ignored", "--exact", "run_seeded_campaign_batch",
                               "--nocapture", "--test-threads=1"]
                    result = run_bounded(command, env, path.with_suffix(".log"),
                                         args.batch_timeout, args.memory_mib * 1024 * 1024)
                    result.update(report=str(path), command=command)
                    batch["runs"].append(result)
                    if path.exists():
                        result["report_sha256"] = sha256(path)
                    if result["exit_code"] or result["resource_finding"]:
                        raise RuntimeError(f"campaign finding in {stem}: {result['resource_finding'] or 'test failure'}")
                    value = json.loads(path.read_text(encoding="utf-8"))
                    validate_batch(value, family, seed, args.cases)
                    if first is None:
                        first = value
                        report["cases_completed"] += args.cases
                    elif not replay_equal(first, value):
                        raise RuntimeError(f"non-deterministic replay: {stem}")
                    # Each Rust invocation evaluates every case twice.
                    report["case_evaluations_completed"] += args.cases * 2
                    checkpoint(report_path, report)
                batch["replay_verified"] = True
                summary["completed_batches"] += 1
                summary["duration_seconds"] = time.monotonic() - family_start
                checkpoint(report_path, report)
                print(f"{family}: batch {index + 1}, seed {seed}, {args.cases} cases, replay verified", flush=True)
                if args.seconds_per_family is None or time.monotonic() - family_start >= args.seconds_per_family:
                    break
            else:
                if args.seconds_per_family is not None:
                    raise RuntimeError(f"{family}: max-batches exhausted before time budget")
        report["status"] = "passed"
    except (Exception, KeyboardInterrupt) as error:
        report["status"] = "failed" if not isinstance(error, KeyboardInterrupt) else "interrupted"
        report["findings"].append({"type": type(error).__name__, "message": str(error)})
    finally:
        report["duration_seconds_including_build"] = time.monotonic() - campaign_start
        report["finished_utc"] = datetime.now(timezone.utc).isoformat()
        report["source_after"] = source_identity()
        report["candidate_stable"] = report["source_after"] == identity
        if not report["candidate_stable"]:
            report["status"] = "failed"
            report["findings"].append({"type": "candidate_changed", "message": "source fingerprint changed during campaign"})
        if "test_executable" in report:
            report["test_executable_sha256_after"] = sha256(report["test_executable"])
            if report["test_executable_sha256_after"] != report["test_executable_sha256"]:
                report["status"] = "failed"
                report["findings"].append({"type": "executable_changed", "message": "test executable changed during campaign"})
        checkpoint(report_path, report)
    print(json.dumps({"report": str(report_path), "status": report["status"],
                      "cases_completed": report["cases_completed"],
                      "sustained_fuzzing_verified": False}, indent=2))
    return 0 if report["status"] == "passed" else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path, help="new evidence directory; never overwrites")
    mode.add_argument("--verify", type=Path, metavar="CAMPAIGN_JSON", help="read-only audit of terminal campaign evidence")
    parser.add_argument("--historical", action="store_true", help="audit preserved evidence without claiming current source/executable identity")
    parser.add_argument("--require-seconds", type=float, help="minimum verified duration for every recorded family")
    parser.add_argument("--require-families", nargs="+", choices=FAMILIES, help="families the verified campaign must include")
    parser.add_argument("--expected-report-sha256", help="known campaign checksum to anchor an evidence audit")
    parser.add_argument("--families", nargs="+", choices=FAMILIES)
    parser.add_argument("--seed", type=lambda value: int(value, 0))
    parser.add_argument("--cases", type=int)
    parser.add_argument("--seconds-per-family", type=float, help="optional 1..14400-second soak per family")
    parser.add_argument("--max-batches", type=int)
    parser.add_argument("--batch-timeout", type=float)
    parser.add_argument("--memory-mib", type=int)
    args = parser.parse_args()
    if args.verify is not None:
        run_only = {
            "families": args.families,
            "seed": args.seed,
            "cases": args.cases,
            "seconds_per_family": args.seconds_per_family,
            "max_batches": args.max_batches,
            "batch_timeout": args.batch_timeout,
            "memory_mib": args.memory_mib,
        }
        supplied = [name for name, value in run_only.items() if value is not None]
        if supplied:
            parser.error("run-only options cannot be combined with --verify: " + ", ".join(supplied))
        try:
            result = verify_campaign(args.verify, historical=args.historical,
                                     minimum_seconds=args.require_seconds,
                                     required_families=args.require_families,
                                     expected_sha256=args.expected_report_sha256)
        except (OSError, ValueError, TypeError, KeyError) as error:
            print(json.dumps({"verification_status": "failed", "error": str(error),
                              "sustained_fuzzing_verified": False,
                              "public_alpha_gates_complete": False}, indent=2))
            return 1
        print(json.dumps(result, indent=2))
        return 0
    if (args.historical or args.require_seconds is not None or args.require_families is not None
            or args.expected_report_sha256 is not None):
        parser.error("historical/require-seconds/require-families are verification-only options")
    args.families = list(FAMILIES) if args.families is None else args.families
    args.seed = 0x5EED20261104 if args.seed is None else args.seed
    args.cases = 128 if args.cases is None else args.cases
    args.max_batches = 10000 if args.max_batches is None else args.max_batches
    args.batch_timeout = 60.0 if args.batch_timeout is None else args.batch_timeout
    args.memory_mib = 512 if args.memory_mib is None else args.memory_mib
    if not 0 <= args.seed <= MASK or not 1 <= args.cases <= 4096:
        parser.error("seed must be u64 and cases must be 1..4096")
    if not 1 <= args.max_batches <= 10000 or not 16 <= args.memory_mib <= 65536:
        parser.error("max-batches must be 1..10000 and memory-mib must be 16..65536")
    if not math.isfinite(args.batch_timeout) or not 0.05 <= args.batch_timeout <= 600:
        parser.error("batch-timeout must be finite and 0.05..600 seconds")
    if args.seconds_per_family is not None and (not math.isfinite(args.seconds_per_family) or not 1 <= args.seconds_per_family <= 14400):
        parser.error("seconds-per-family must be finite and 1..14400")
    if len(set(args.families)) != len(args.families):
        parser.error("families must be unique")
    return run(args)


if __name__ == "__main__":
    sys.exit(main())
