"""Verify modeling checkpoints, independent clients, journal/reopen, and CPU pixels.

Uses only the Python standard library and the local ezee SDK. Optional native
smoke reports add per-fixture/profile digest checks. Injected egui events and
native OS input are recorded as separate coverage claims.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import queue
import shutil
import struct
import subprocess
import sys
import threading
import time
from typing import Any
import zlib

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
sys.path.insert(0, str(ROOT / "examples"))
from ezee import Client  # noqa: E402
from modeling_workflows import (  # noqa: E402
    FIXTURES, assert_subset, check_checkpoint, checkpoint_plan, load_fixtures,
    load_regression, match_failure,
    run_fixture, snapshot, write_json,
)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def chunks(fixture: dict[str, Any]):
    start = 0
    for point in checkpoint_plan(fixture):
        end = point["after_command"]
        yield point, fixture["command_array"][start:end]
        start = end


def timed_cli(binary: str, *args: str, stdin: Any = None) -> tuple[dict[str, Any], float]:
    started = time.perf_counter()
    process = subprocess.run([binary, *args],
                             input=None if stdin is None else json.dumps(stdin),
                             text=True, encoding="utf-8", capture_output=True, timeout=300)
    if process.returncode:
        raise RuntimeError(f"CLI {args[0]} failed ({process.returncode}): {process.stderr.strip()}")
    return json.loads(process.stdout), time.perf_counter() - started


class McpClient:
    """Exercise the actual stdio adapter, with bounded response waits."""
    def __init__(self, binary: str, base: Path):
        env = dict(os.environ)
        env["PYTHONPATH"] = str(ROOT / "python") + os.pathsep + env.get("PYTHONPATH", "")
        self.process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", binary, "--project", str(base)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, encoding="utf-8", bufsize=1, env=env)
        self.responses: queue.Queue = queue.Queue()
        self.counter = 0

        def read():
            try:
                for line in self.process.stdout:
                    self.responses.put(line)
            finally:
                self.responses.put(None)
        self.reader = threading.Thread(target=read, daemon=True)
        self.reader.start()

    def request(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        self.counter += 1
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.counter,
                                            "method": method, "params": params or {}}) + "\n")
        self.process.stdin.flush()
        try:
            line = self.responses.get(timeout=300)
        except queue.Empty:
            self.process.kill()
            raise TimeoutError(f"MCP timed out: {method}") from None
        if line is None:
            raise RuntimeError("MCP closed before replying")
        response = json.loads(line)
        require(response.get("id") == self.counter, "MCP response ID mismatch")
        if "error" in response:
            raise RuntimeError(f"MCP {method}: {response['error']}")
        return response["result"]

    def call(self, name: str, arguments: dict[str, Any] | None = None) -> dict[str, Any]:
        result = self.request("tools/call", {"name": name, "arguments": arguments or {}})
        require(not result.get("isError"), f"MCP {name}: {result}")
        return result["structuredContent"]

    def __enter__(self):
        try:
            self.request("initialize")
        except BaseException:
            self.__exit__(*sys.exc_info())
            raise
        return self

    def __exit__(self, exc_type, exc, traceback):
        self.process.stdin.close()
        try:
            self.process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait(timeout=10)
        self.reader.join(timeout=2)
        errors = self.process.stderr.read()
        self.process.stdout.close()
        self.process.stderr.close()
        if exc_type is None:
            require(self.process.returncode == 0, f"MCP exited {self.process.returncode}: {errors}")


def run_cli(binary: str, base: Path, project: Path, image: Path,
            fixture: dict[str, Any]) -> dict[str, Any]:
    shutil.copyfile(base, project)
    checkpoints, durations = [], []
    started = time.perf_counter()
    for point, commands in chunks(fixture):
        _, seconds = timed_cli(binary, "run", str(project), "-", stdin=commands)
        durations.append(seconds)
        summary, _ = timed_cli(binary, "inspect", str(project))
        record = {"after_command": point["after_command"], "label": point.get("label", str(point["after_command"])),
                  **snapshot(summary)}
        check_checkpoint(record, point, fixture["id"])
        checkpoints.append(record)
    validated, _ = timed_cli(binary, "validate", str(project))
    assert_subset(snapshot(validated), snapshot(summary), fixture["id"] + "/CLI validation")
    render, render_seconds = timed_cli(binary, "render", str(project), str(image))
    return {"seconds": time.perf_counter() - started, "execute_seconds": sum(durations),
            "chunk_seconds": durations, "checkpoints": checkpoints, "final": snapshot(summary),
            "paths": {"project": str(project), "image": str(image)},
            "validation_verified": True, "render": {**render, "seconds": render_seconds}}


def run_mcp(binary: str, base: Path, project: Path, image: Path,
            fixture: dict[str, Any]) -> dict[str, Any]:
    checkpoints, durations = [], []
    started = time.perf_counter()
    with McpClient(binary, base) as app:
        state = app.call("ezee_inspect")
        for point, commands in chunks(fixture):
            before = time.perf_counter()
            app.call("ezee_execute", {"project_id": state["project_id"],
                     "expected_revision": state["revision"], "commands": commands})
            durations.append(time.perf_counter() - before)
            state = app.call("ezee_inspect")
            record = {"after_command": point["after_command"], "label": point.get("label", str(point["after_command"])),
                      **snapshot(state)}
            check_checkpoint(record, point, fixture["id"])
            checkpoints.append(record)
        evaluated = []
        for obj in state["objects"]:
            evaluation = app.call("ezee_evaluate", {"object_id": obj["id"], "target": "render"})
            evaluated.append({"object_id": obj["id"], "stats": evaluation["stats"]})
        app.call("ezee_save", {"project_id": state["project_id"],
                 "expected_revision": state["revision"], "path": str(project)})
        journal = app.call("ezee_command_log")
        require(all(entry["origin"] == {"client": "mcp", "action": "ezee_execute"}
                    for entry in journal["entries"]), "MCP journal origin mismatch")
        before = time.perf_counter()
        rendered = app.call("ezee_render", {"path": str(image)})
        render_seconds = time.perf_counter() - before
    return {"seconds": time.perf_counter() - started, "execute_seconds": sum(durations),
            "chunk_seconds": durations, "checkpoints": checkpoints, "final": snapshot(state),
            "paths": {"project": str(project), "image": str(image)},
            "evaluated": evaluated, "journal_entries": len(journal["entries"]),
            "render": {**rendered, "seconds": render_seconds}}


def run_reverse_order(binary: str, output: Path, *, overwrite: bool = False) -> dict[str, Any]:
    """Run the five-command reverse-order fixture as a failure or pass gate."""
    fixture = load_regression()
    fixture_id = fixture["id"]
    stem = "bevel-after-recess-model"
    projects = {variant: output / f"{stem}-{variant}.ezee" for variant in ("cli", "mcp", "replay")}
    images = {variant: output / f"{stem}-{variant}.png" for variant in ("cli", "mcp", "replay", "reopen")}
    for path in (*projects.values(), *images.values()):
        if path.exists():
            if not overwrite:
                raise FileExistsError(f"{path} exists; use --overwrite")
            path.unlink()
    python = run_fixture(binary, output / "bevel-after-recess-model.ezee", fixture,
                         overwrite=overwrite, suffix_fixture_id=False,
                         source_after_command=4)
    base = Path(python["paths"]["base"])
    # The expected-failure branch has already tested the atomic rollback and
    # saved the prefix-four project. Run the same prefix through CLI/MCP and
    # compare the failure boundary. Once core flips metadata to `passed`, the
    # ordinary independent-client paths exercise all five commands instead.
    if fixture["expected_status"] == "expected-failure":
        cli_project, cli_image = projects["cli"], images["cli"]
        shutil.copyfile(base, cli_project)
        cli_checkpoints, cli_durations = [], []
        for point, commands in chunks(fixture):
            _, seconds = timed_cli(binary, "run", str(cli_project), "-", stdin=commands)
            cli_durations.append(seconds)
            summary, _ = timed_cli(binary, "inspect", str(cli_project))
            record = {"after_command": point["after_command"], "label": point.get("label", str(point["after_command"])), **snapshot(summary)}
            check_checkpoint(record, point, fixture_id)
            cli_checkpoints.append(record)
        failure_command = fixture["command_array"][-1]
        before_cli = cli_project.read_bytes()
        failed = subprocess.run([binary, "run", str(cli_project), "-"],
                                input=json.dumps([failure_command]), text=True,
                                encoding="utf-8", capture_output=True, timeout=300)
        require(failed.returncode != 0, "reverse-order CLI bevel unexpectedly succeeded")
        require(cli_project.read_bytes() == before_cli, "failed CLI bevel changed the saved source")
        try:
            error = json.loads(failed.stderr)
        except json.JSONDecodeError as exc:
            raise AssertionError(f"CLI failure was not JSON: {failed.stderr!r}") from exc
        failure = match_failure(fixture["failure"], error.get("code"), error.get("message", ""))
        summary, _ = timed_cli(binary, "inspect", str(cli_project))
        assert_subset(snapshot(summary), python["final"], fixture_id + "/CLI rollback")
        cli = {"status": "expected-failure", "seconds": sum(cli_durations),
               "chunk_seconds": cli_durations, "checkpoints": cli_checkpoints,
               "final": snapshot(summary), "failure": failure,
               "paths": {"project": str(cli_project), "image": str(cli_image)}}
        mcp_project, mcp_image = projects["mcp"], images["mcp"]
        mcp_checkpoints, mcp_durations = [], []
        with McpClient(binary, base) as app:
            state = app.call("ezee_inspect")
            for point, commands in chunks(fixture):
                before = time.perf_counter()
                app.call("ezee_execute", {"project_id": state["project_id"],
                         "expected_revision": state["revision"], "commands": commands})
                mcp_durations.append(time.perf_counter() - before)
                state = app.call("ezee_inspect")
                record = {"after_command": point["after_command"], "label": point.get("label", str(point["after_command"])), **snapshot(state)}
                check_checkpoint(record, point, fixture_id)
                mcp_checkpoints.append(record)
            guard = {"project_id": state["project_id"], "expected_revision": state["revision"],
                     "commands": [failure_command]}
            before_log = app.call("ezee_command_log")
            result = app.request("tools/call", {"name": "ezee_execute", "arguments": guard})
            require(result.get("isError") is True, "reverse-order MCP bevel unexpectedly succeeded")
            failure_content = result.get("structuredContent", {}).get("error", {})
            mcp_failure = match_failure(fixture["failure"], failure_content.get("code"),
                                        failure_content.get("message", ""))
            after = app.call("ezee_inspect")
            assert_subset(after, state, fixture_id + "/MCP state and revision rollback")
            after_log = app.call("ezee_command_log")
            assert_subset(after_log, before_log, fixture_id + "/MCP journal rollback")
            assert_subset(snapshot(after), python["final"], fixture_id + "/MCP rollback")
            app.call("ezee_save", {"project_id": after["project_id"],
                     "expected_revision": after["revision"], "path": str(mcp_project)})
            before = time.perf_counter()
            rendered = app.call("ezee_render", {"path": str(mcp_image)})
            mcp_render_seconds = time.perf_counter() - before
        mcp = {"status": "expected-failure", "seconds": sum(mcp_durations),
               "chunk_seconds": mcp_durations, "checkpoints": mcp_checkpoints,
               "final": snapshot(after), "failure": mcp_failure,
               "paths": {"project": str(mcp_project), "image": str(mcp_image)},
               "journal_entries": len(after_log["entries"]),
               "render": {**rendered, "seconds": mcp_render_seconds}}
        # The Python path's output is the prefix-four render. Render the CLI
        # prefix too and compare all three clients byte-for-byte.
        _, cli_render_seconds = timed_cli(binary, "render", str(cli_project), str(cli_image))
        cli["render"] = {"seconds": cli_render_seconds}
        replay_path = projects["replay"]
        _, replay_seconds = timed_cli(binary, "replay", python["paths"]["command_log"], str(replay_path))
        with Client(binary, project=replay_path) as replay:
            replay_final = snapshot(replay.inspect())
            replay.render(images["replay"])
        with Client(binary, project=Path(python["paths"]["project"])) as reopened:
            reopen_final = snapshot(reopened.inspect())
            reopened.render(images["reopen"])
        assert_subset(replay_final, python["final"], fixture_id + "/prefix journal replay")
        assert_subset(reopen_final, python["final"], fixture_id + "/prefix save reopen")
        comparisons = [compare_png(Path(python["paths"]["image"]), image)
                       for image in (cli_image, mcp_image, images["replay"], images["reopen"])]
        require(all(item["differing_pixels"] == 0 for item in comparisons),
                fixture_id + ": prefix render pixel mismatch")
        return {"id": fixture_id, "status": "expected-failure", "python": python,
                "cli": cli, "mcp": mcp,
                "replay": {"seconds": replay_seconds, "final": replay_final,
                            "matches": replay_final == python["final"]},
                "reopen": {"final": reopen_final, "matches": reopen_final == python["final"]},
                "failure": failure, "pixel_comparisons": comparisons,
                "expected_failure_gate": True}
    # After the core fix, the metadata carries a fifth checkpoint and a final
    # expected digest. Reuse the normal client/replay/render parity machinery.
    cli = run_cli(binary, base, projects["cli"], images["cli"], fixture)
    mcp = run_mcp(binary, base, projects["mcp"], images["mcp"], fixture)
    assert_subset(cli["final"], python["final"], fixture_id + "/CLI")
    assert_subset(mcp["final"], python["final"], fixture_id + "/MCP")
    assert_subset(cli["checkpoints"], python["checkpoints"], fixture_id + "/CLI checkpoints")
    assert_subset(mcp["checkpoints"], python["checkpoints"], fixture_id + "/MCP checkpoints")
    _, replay_seconds = timed_cli(binary, "replay", python["paths"]["command_log"], str(projects["replay"]))
    with Client(binary, project=projects["replay"]) as replay:
        replay_final = snapshot(replay.inspect())
        replay.render(images["replay"])
    with Client(binary, project=Path(python["paths"]["project"])) as reopened:
        reopen_final = snapshot(reopened.inspect())
        reopened.render(images["reopen"])
    assert_subset(replay_final, python["final"], fixture_id + "/journal replay")
    assert_subset(reopen_final, python["final"], fixture_id + "/save reopen")
    comparisons = [compare_png(Path(python["paths"]["image"]), image)
                   for image in (Path(cli["paths"]["image"]), Path(mcp["paths"]["image"]), images["replay"], images["reopen"])]
    require(all(item["differing_pixels"] == 0 for item in comparisons), fixture_id + ": render pixel mismatch")
    return {"id": fixture_id, "status": "passed", "python": python, "cli": cli, "mcp": mcp,
            "replay": {"seconds": replay_seconds, "final": replay_final, "matches": replay_final == python["final"]},
            "reopen": {"final": reopen_final, "matches": reopen_final == python["final"]},
            "pixel_comparisons": comparisons, "expected_failure_gate": False}


def read_png(path: Path) -> tuple[int, int, bytes]:
    """Decode EZEE's 8-bit noninterlaced CPU PNGs to RGBA without Pillow."""
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"not a PNG: {path}")
    offset, compressed, header, ended = 8, bytearray(), None, False
    while offset + 12 <= len(data):
        size = struct.unpack_from(">I", data, offset)[0]
        kind = data[offset + 4:offset + 8]
        payload = data[offset + 8:offset + 8 + size]
        if len(payload) != size or offset + 12 + size > len(data):
            raise ValueError("truncated PNG chunk")
        crc = struct.unpack_from(">I", data, offset + 8 + size)[0]
        if zlib.crc32(kind + payload) & 0xffffffff != crc:
            raise ValueError("PNG chunk CRC mismatch")
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", payload)
        elif kind == b"IDAT":
            compressed.extend(payload)
        elif kind == b"IEND":
            ended = True
            break
        offset += size + 12
    if not header or not ended:
        raise ValueError("PNG lacks header or end marker")
    width, height, depth, color, compression, filtering, interlace = header
    channels = {0: 1, 2: 3, 4: 2, 6: 4}.get(color)
    if (depth != 8 or not channels or compression or filtering or interlace
            or width <= 0 or height <= 0):
        raise ValueError("expected an 8-bit grayscale/RGB/RGBA noninterlaced PNG")
    rows = zlib.decompress(compressed)
    stride = width * channels
    if len(rows) != height * (stride + 1):
        raise ValueError("PNG scanline length mismatch")
    previous = bytearray(stride)
    rgba = bytearray()
    for y in range(height):
        start = y * (stride + 1)
        filter_type = rows[start]
        current = bytearray(rows[start + 1:start + 1 + stride])
        if filter_type > 4:
            raise ValueError("unknown PNG filter")
        for x in range(stride):
            left = current[x - channels] if x >= channels else 0
            up = previous[x]
            corner = previous[x - channels] if x >= channels else 0
            if filter_type == 1:
                prediction = left
            elif filter_type == 2:
                prediction = up
            elif filter_type == 3:
                prediction = (left + up) // 2
            elif filter_type == 4:
                p = left + up - corner
                distances = (abs(p - left), abs(p - up), abs(p - corner))
                prediction = (left, up, corner)[distances.index(min(distances))]
            else:
                prediction = 0
            current[x] = (current[x] + prediction) & 255
        for x in range(0, stride, channels):
            if color == 6:
                rgba.extend(current[x:x + 4])
            elif color == 2:
                rgba.extend((*current[x:x + 3], 255))
            elif color == 4:
                rgba.extend((current[x], current[x], current[x], current[x + 1]))
            else:
                rgba.extend((current[x], current[x], current[x], 255))
        previous = current
    return width, height, bytes(rgba)


def compare_png(reference: Path, candidate: Path) -> dict[str, Any]:
    width, height, first = read_png(reference)
    other_width, other_height, second = read_png(candidate)
    require((width, height) == (other_width, other_height), "render dimensions differ")
    deltas = [abs(left - right) for left, right in zip(first, second)]
    return {"reference": str(reference), "candidate": str(candidate),
            "width": width, "height": height, "compared_pixels": width * height,
            "differing_pixels": sum(any(deltas[i:i + 4]) for i in range(0, len(deltas), 4)),
            "max_channel_delta": max(deltas, default=0),
            "rgba_rmse": math.sqrt(sum(delta * delta for delta in deltas) / len(deltas)),
            "pixel_sha256": hashlib.sha256(second).hexdigest()}


def verify_native_report(path: Path, expected: dict[str, str],
                         checkpoints: dict[str, dict[int, str]] | None = None) -> dict[str, Any]:
    report = json.loads(path.read_text(encoding="utf-8"))
    require(report.get("schema_version") == 1, "native report schema_version must be 1")
    cases = report.get("cases", [])
    require(bool(cases), "native report has no cases")
    seen, records, errors = set(), [], []
    flags = ("cancel_verified", "apply_verified", "undo_redo_verified", "save_reopen_verified")
    for case in cases:
        key = case.get("fixture_id"), case.get("profile")
        require(key not in seen, f"duplicate native fixture/profile: {key}")
        seen.add(key)
        fixture_id, profile = key
        matching = fixture_id in expected and case.get("digest") == expected[fixture_id]
        if not matching:
            errors.append(f"native {fixture_id}/{profile}: digest mismatch")
        if case.get("expected_digest", expected.get(fixture_id)) != expected.get(fixture_id):
            errors.append(f"native {fixture_id}/{profile}: native reference digest mismatch")
        for flag in flags:
            if case.get(flag) is not True:
                errors.append(f"native {fixture_id}/{profile}: {flag} failed")
        if checkpoints is not None and fixture_id in checkpoints:
            actual_points = {point.get("prefix_commands"): point.get("digest")
                             for point in case.get("checkpoints", [])}
            for index, digest in checkpoints[fixture_id].items():
                if actual_points.get(index) != digest:
                    errors.append(f"native {fixture_id}/{profile}: checkpoint {index} digest mismatch")
        records.append({**case, "matches_independent_clients": matching})
    required = {(fixture_id, profile) for fixture_id in expected
                for profile in ("3ds Max", "Blender", "Maya")}
    missing = sorted(required - seen)
    if missing:
        errors.append(f"native report missing fixture/profile pairs: {missing}")
    coverage = report.get("input_coverage", {})
    return {"path": str(path.resolve()), "status": "passed" if not errors else "failed",
            "input_coverage": coverage, "cases": records, "errors": errors,
            "case_count": len(cases), "required_profiles_complete": not missing,
            "native_os_input_verified": coverage.get("native_os_input") is True}


def verify_reverse_native_report(path: Path, regression: dict[str, Any]) -> dict[str, Any]:
    report = json.loads(path.read_text(encoding="utf-8"))
    require(report.get("schema_version") == 1 and report.get("fixture_id") == "bevel-after-recess",
            "unsupported native bevel-after-recess report")
    require(regression.get("status") == "passed", "native regression report needs the passing core gate")
    expected = regression["python"]["final"]["digest"]
    source = next(point["digest"] for point in regression["python"]["checkpoints"]
                  if point["after_command"] == 4)
    errors, seen = [], set()
    if report.get("canonical_digest") != expected:
        errors.append("native regression canonical digest differs from independent clients")
    flags = ("cancel_verified", "failed_save_preserves_preview", "invalid_drafts_verified",
             "apply_verified", "undo_redo_verified", "save_reopen_verified")
    for case in report.get("cases", []):
        profile = case.get("profile")
        require(profile not in seen, f"duplicate native regression profile: {profile}")
        seen.add(profile)
        for key in ("direct_digest", "preview_digest", "digest"):
            if case.get(key) != expected:
                errors.append(f"native regression {profile}: {key} differs")
        if case.get("source_digest") != source or case.get("selected_outer_edges") != 12:
            errors.append(f"native regression {profile}: source or edge count differs")
        for flag in flags:
            if case.get(flag) is not True:
                errors.append(f"native regression {profile}: {flag} failed")
        drafts = case.get("invalid_drafts", [])
        if {draft.get("case") for draft in drafts} != {"zero_width", "zero_segments", "out_of_range_profile"}:
            errors.append(f"native regression {profile}: incomplete invalid draft cases")
        for draft in drafts:
            if (draft.get("content_and_history_preserved") is not True
                    or draft.get("file_written") is not False):
                errors.append(f"native regression {profile}: invalid draft preservation failed")
    if not {"EZEE", "3ds Max", "Blender", "Maya"} <= seen:
        errors.append("native regression missing compatibility profile cases")
    coverage = report.get("input_coverage", {})
    return {**report, "path": str(path.resolve()), "status": "passed" if not errors else "failed",
            "errors": errors, "case_count": len(report.get("cases", [])),
            "native_os_input_verified": coverage.get("native_os_input") is True}


def verify(binary: str, output: Path, *, fixtures: Path = FIXTURES,
           native_report: Path | None = None, overwrite: bool = False,
           include_regression: bool | None = None,
           reverse_native_report: Path | None = None) -> dict[str, Any]:
    binary = str(Path(binary).resolve())
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    fixture_list = load_fixtures(fixtures)
    if include_regression is None:
        include_regression = fixtures.resolve() == FIXTURES.resolve()
    report_path = output / "verification.json"
    if report_path.exists() and not overwrite:
        raise FileExistsError("verification.json exists; use --overwrite")
    started = time.perf_counter()
    records, errors, expected, checkpoint_digests = [], [], {}, {}
    for fixture in fixture_list:
        fixture_id = fixture["id"]
        stem = f"modeling-workflows-model-{fixture_id}"
        projects = {variant: output / f"{stem}-{variant}.ezee" for variant in ("cli", "mcp", "replay")}
        images = {variant: output / f"{stem}-{variant}.png" for variant in ("cli", "mcp", "replay", "reopen")}
        try:
            # Only exact verifier-owned output filenames are replaced.
            for path in (*projects.values(), *images.values()):
                if path.exists():
                    if not overwrite:
                        raise FileExistsError(f"{path} exists; use --overwrite")
                    path.unlink()
            python = run_fixture(binary, output / "modeling-workflows-model.ezee", fixture,
                                 overwrite=overwrite)
            base = Path(python["paths"]["base"])
            expected[fixture_id] = python["final"]["digest"]
            checkpoint_digests[fixture_id] = {point["after_command"]: point["digest"]
                                             for point in python["checkpoints"]}
            cli = run_cli(binary, base, projects["cli"], images["cli"], fixture)
            mcp = run_mcp(binary, base, projects["mcp"], images["mcp"], fixture)
            for label, result in (("CLI", cli), ("MCP", mcp)):
                assert_subset(result["checkpoints"], python["checkpoints"], fixture_id + "/" + label)
                assert_subset(result["final"], python["final"], fixture_id + "/" + label)
            _, replay_seconds = timed_cli(binary, "replay", python["paths"]["command_log"],
                                         str(projects["replay"]))
            reopen_records = []
            for variant, project in (("replay", projects["replay"]),
                                     ("reopen", Path(python["paths"]["project"]))):
                with Client(binary, project=project, timeout=300) as app:
                    final = snapshot(app.inspect())
                    assert_subset(final, python["final"], fixture_id + "/" + variant)
                    before = time.perf_counter()
                    rendered = app.render(images[variant])
                    reopen_records.append({"path": variant, "digest": final["digest"],
                                           "render": rendered, "render_seconds": time.perf_counter() - before})
            comparisons = [compare_png(Path(python["paths"]["image"]), image)
                           for image in images.values()]
            require(all(item["differing_pixels"] == 0 for item in comparisons),
                    fixture_id + ": CPU render pixel mismatch")
            records.append({"id": fixture_id, "status": "passed", "python": python,
                            "cli": cli, "mcp": mcp, "cli_replay_seconds": replay_seconds,
                            "reopen_and_replay": reopen_records, "pixel_comparisons": comparisons,
                            "digest": expected[fixture_id]})
        except Exception as exc:
            message = f"{fixture_id}: {type(exc).__name__}: {exc}"
            errors.append(message)
            records.append({"id": fixture_id, "status": "failed", "error": message})
    regressions = []
    if include_regression:
        try:
            regressions.append(run_reverse_order(binary, output, overwrite=overwrite))
        except Exception as exc:
            message = f"bevel-after-recess: {type(exc).__name__}: {exc}"
            errors.append(message)
            regressions.append({"id": "bevel-after-recess", "status": "failed", "error": message})
    reverse_native = {"status": "not-provided", "native_os_input_verified": False}
    if reverse_native_report is not None:
        try:
            require(bool(regressions), "native regression report requires the regression gate")
            reverse_native = verify_reverse_native_report(reverse_native_report, regressions[0])
            errors.extend(reverse_native["errors"])
        except Exception as exc:
            errors.append(f"native bevel-after-recess: {type(exc).__name__}: {exc}")
            reverse_native = {"status": "failed", "error": errors[-1], "native_os_input_verified": False}
    native = {"status": "not-provided", "native_os_input_verified": False}
    if native_report is not None:
        try:
            native = verify_native_report(native_report, expected, checkpoint_digests)
            errors.extend(native["errors"])
        except Exception as exc:
            errors.append(f"native report: {type(exc).__name__}: {exc}")
            native = {"status": "failed", "error": errors[-1], "native_os_input_verified": False}
    comparisons = [item for fixture in (*records, *regressions)
                   for item in fixture.get("pixel_comparisons", [])]
    report = {"schema_version": 1, "status": "failed" if errors else "passed", "binary": binary,
              "seconds": time.perf_counter() - started, "fixtures": records, "native": native,
              "regressions": regressions,
              "reverse_order_native": reverse_native,
              "reverse_order_gate": ("passed" if all(item["status"] == "passed" for item in regressions)
                                      else "open") if regressions else "not-run",
              "fixture_count": len(records), "checkpoint_comparisons": sum(
                  2 * len(fixture.get("python", {}).get("checkpoints", [])) for fixture in records),
              "regression_checkpoint_comparisons": sum(
                  2 * len(fixture.get("python", {}).get("checkpoints", [])) for fixture in regressions),
              "pixel_comparisons": len(comparisons),
              "compared_pixels": sum(item["compared_pixels"] for item in comparisons),
              "differing_pixels": sum(item["differing_pixels"] for item in comparisons),
              "native_os_input_gate": "passed" if (not errors and native.get("native_os_input_verified")) else "open",
              "errors": errors}
    write_json(report_path, report)
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=str(ROOT / "target/debug/ezee.exe"))
    parser.add_argument("--fixtures", type=Path, default=FIXTURES)
    parser.add_argument("--output", type=Path, default=ROOT / "artifacts/modeling-workflows-verification")
    parser.add_argument("--native-report", type=Path)
    parser.add_argument("--bevel-after-recess-native-report", type=Path)
    parser.add_argument("--skip-regression", action="store_true",
                        help="run only the canonical three modeling fixtures")
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    report = verify(args.binary, args.output, fixtures=args.fixtures,
                    native_report=args.native_report, overwrite=args.overwrite,
                    include_regression=not args.skip_regression,
                    reverse_native_report=args.bevel_after_recess_native_report)
    print(json.dumps(report, indent=2))
    raise SystemExit(0 if report["status"] == "passed" else 1)


if __name__ == "__main__":
    main()
