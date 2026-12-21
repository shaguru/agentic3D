"""Evidence guards for the bounded robustness runner (stdlib unittest)."""

import copy
from contextlib import contextmanager, redirect_stderr, redirect_stdout
import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location("campaign", Path(__file__).with_name("run_robustness_campaign.py"))
campaign = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(campaign)


def valid_report():
    return {"schema_version": 1, "family": "raw_mesh", "seed": 0,
            "requested_cases": 24, "completed_cases": 24, "rejected_cases": 22,
            "case_byte_limit": 65536, "coverage_guided": False, "sanitizers": False,
            "sustained_fuzzing_verified": False, "public_alpha_gates_complete": False,
            "failures": [], "input_blake3": "a" * 64, "outcome_blake3": "b" * 64}


def save_json(path, value):
    Path(path).write_text(json.dumps(value) + "\n", encoding="utf-8")


@contextmanager
def evidence_fixture():
    """A self-contained temporary campaign; never modifies real run artifacts."""
    with tempfile.TemporaryDirectory() as directory:
        directory = Path(directory).resolve()
        executable = directory / "fixture-test.exe"
        executable.write_bytes(b"test executable fixture")
        source = campaign.source_identity()
        runs = []
        for repetition in range(2):
            stem = f"raw_mesh-00000-0000000000000000-replay{repetition}"
            path = directory / (stem + ".json")
            save_json(path, valid_report())
            log = directory / (stem + ".log")
            log.write_text("running 1 test\ntest run_seeded_campaign_batch ... ok\n"
                           "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.25s\n")
            runs.append({"exit_code": 0, "duration_seconds": 0.25,
                         "peak_process_memory_bytes": 8 * 1024 * 1024,
                         "memory_monitor_available": True, "resource_finding": None,
                         "report": str(path), "report_sha256": campaign.sha256(path),
                         "log": str(log), "log_sha256": campaign.sha256(log),
                         "command": [str(executable), "--ignored", "--exact", "run_seeded_campaign_batch",
                                     "--nocapture", "--test-threads=1"]})
        report = {
            "schema_version": 1, "kind": "bounded_seeded_property_campaign", "status": "passed",
            "started_utc": "2026-11-03T19:00:00+00:00", "finished_utc": "2026-11-03T19:10:02+00:00",
            "duration_seconds_including_build": 602.0,
            "host": {"platform": "fixture", "machine": "fixture", "python": "fixture"},
            "rustc": "rustc fixture", "cargo": "cargo fixture", "profile": "debug test", "features": [],
            "configuration": {"output": str(directory), "families": ["raw_mesh"], "seed": 0,
                              "cases": 24, "seconds_per_family": 600.0, "max_batches": 10000,
                              "batch_timeout": 60.0, "memory_mib": 512},
            "source_before": source, "source_after": copy.deepcopy(source), "candidate_stable": True,
            "test_executable": str(executable), "test_executable_sha256": campaign.sha256(executable),
            "test_executable_sha256_after": campaign.sha256(executable),
            "batches": [{"family": "raw_mesh", "index": 0, "seed": 0, "runs": runs, "replay_verified": True}],
            "family_summaries": [{"family": "raw_mesh", "completed_batches": 1,
                                  "duration_seconds": 600.5, "requested_seconds": 600.0}],
            "findings": [], "cases_completed": 24, "case_evaluations_completed": 96,
            "coverage_guided": False, "sanitizers": False, "boolean_coverage": False,
            "sustained_fuzzing_verified": False, "public_alpha_gates_complete": False,
            "code_coverage": None, "corpus_growth": None, "package_sha256": None,
        }
        path = directory / "campaign.json"
        save_json(path, report)
        with patch.object(campaign, "source_identity", return_value=source):
            yield path, report


class CampaignEvidenceTests(unittest.TestCase):
    def test_terminal_campaign_verifies_all_artifacts_and_counts(self):
        with evidence_fixture() as (path, report):
            result = campaign.verify_campaign(path, minimum_seconds=600,
                                              required_families=["raw_mesh"], expected_sha256=campaign.sha256(path))
            self.assertEqual(result["verification_status"], "verified")
            self.assertEqual(result["scope"], "current_candidate")
            self.assertEqual(result["batch_reports_verified"], 2)
            self.assertEqual(result["logs_verified"], 2)
            self.assertEqual(result["cases_completed"], 24)
            self.assertEqual(result["case_evaluations_completed"], 96)
            self.assertTrue(result["expected_report_checksum_verified"])
            self.assertTrue(result["memory_observations_complete"])
            self.assertFalse(result["public_alpha_gates_complete"])

    def test_verify_cli_is_read_only_and_does_not_build_or_run_tests(self):
        with evidence_fixture() as (path, report):
            directory = path.parent
            before = {p.name: p.read_bytes() for p in directory.iterdir()}
            output = io.StringIO()
            with patch.object(sys, "argv", ["campaign", "--verify", str(path)]), redirect_stdout(output), \
                    patch.object(campaign, "checkpoint", side_effect=AssertionError("must not write")), \
                    patch.object(campaign, "build_test", side_effect=AssertionError("must not build")), \
                    patch.object(campaign, "run_bounded", side_effect=AssertionError("must not execute")):
                self.assertEqual(campaign.main(), 0)
            self.assertEqual(json.loads(output.getvalue())["verification_status"], "verified")
            self.assertEqual({p.name: p.read_bytes() for p in directory.iterdir()}, before)

    def test_incomplete_failed_or_interrupted_campaign_is_rejected(self):
        for status in ("running", "building", "interrupted", "failed", None):
            with self.subTest(status=status), evidence_fixture() as (path, report):
                report["status"] = status
                save_json(path, report)
                with self.assertRaisesRegex(ValueError, "terminal"):
                    campaign.verify_campaign(path)

    def test_missing_batch_log_or_report_file_is_rejected(self):
        for missing in ("batch", "log", "report", "replay"):
            with self.subTest(missing=missing), evidence_fixture() as (path, report):
                if missing == "batch":
                    report["batches"] = []
                elif missing == "replay":
                    report["batches"][0]["runs"].pop()
                else:
                    Path(report["batches"][0]["runs"][0][missing]).unlink()
                save_json(path, report)
                with self.assertRaises(ValueError):
                    campaign.verify_campaign(path)

    def test_changed_batch_or_log_bytes_fail_hash_check(self):
        for field in ("report", "log"):
            with self.subTest(field=field), evidence_fixture() as (path, report):
                artifact = Path(report["batches"][0]["runs"][0][field])
                with artifact.open("ab") as stream:
                    stream.write(b"tampered")
                with self.assertRaisesRegex(ValueError, "hash mismatch"):
                    campaign.verify_campaign(path)

    def test_replay_mismatch_rejects_even_when_file_hash_is_updated(self):
        with evidence_fixture() as (path, report):
            run = report["batches"][0]["runs"][1]
            value = json.loads(Path(run["report"]).read_text())
            value["outcome_blake3"] = "c" * 64
            save_json(run["report"], value)
            run["report_sha256"] = campaign.sha256(run["report"])
            save_json(path, report)
            with self.assertRaisesRegex(ValueError, "witness mismatch"):
                campaign.verify_campaign(path)

    def test_batch_seed_and_summary_counts_cannot_be_tampered(self):
        for mutation in ("seed", "batch_index", "cases", "evaluations", "batch_count"):
            with self.subTest(mutation=mutation), evidence_fixture() as (path, report):
                if mutation == "seed":
                    report["batches"][0]["seed"] = 1
                elif mutation == "batch_index":
                    report["batches"][0]["index"] = True
                elif mutation == "batch_count":
                    report["family_summaries"][0]["completed_batches"] = 2
                else:
                    report["cases_completed" if mutation == "cases" else "case_evaluations_completed"] += 1
                save_json(path, report)
                with self.assertRaises(ValueError):
                    campaign.verify_campaign(path)

    def test_batch_schema_is_checked_after_valid_hash(self):
        with evidence_fixture() as (path, report):
            run = report["batches"][0]["runs"][0]
            value = json.loads(Path(run["report"]).read_text())
            value["completed_cases"] = 23
            save_json(run["report"], value)
            run["report_sha256"] = campaign.sha256(run["report"])
            save_json(path, report)
            with self.assertRaisesRegex(ValueError, "completed_cases"):
                campaign.verify_campaign(path)

    def test_short_family_and_inconsistent_total_durations_are_rejected(self):
        for mutation in ("short_family", "short_total", "process_too_long", "process_sum", "short_timestamps"):
            with self.subTest(mutation=mutation), evidence_fixture() as (path, report):
                if mutation == "short_family":
                    report["family_summaries"][0]["duration_seconds"] = 599.9
                elif mutation == "short_total":
                    report["duration_seconds_including_build"] = 500
                elif mutation == "process_too_long":
                    report["batches"][0]["runs"][0]["duration_seconds"] = 61
                elif mutation == "short_timestamps":
                    report["finished_utc"] = "2026-11-03T19:00:01+00:00"
                else:
                    report["configuration"]["seconds_per_family"] = None
                    report["family_summaries"][0].update(requested_seconds=None, duration_seconds=0.1)
                save_json(path, report)
                with self.assertRaises(ValueError):
                    campaign.verify_campaign(path)

    def test_required_duration_and_families_cannot_be_downgraded_to_smoke(self):
        with evidence_fixture() as (path, report):
            with self.assertRaisesRegex(ValueError, "omits required"):
                campaign.verify_campaign(path, required_families=["boolean_pair"])
            report["configuration"]["seconds_per_family"] = None
            report["family_summaries"][0].update(requested_seconds=None, duration_seconds=0.5)
            save_json(path, report)
            with self.assertRaisesRegex(ValueError, "duration requirement"):
                campaign.verify_campaign(path, minimum_seconds=600)

    def test_stale_current_source_requires_explicit_historical_scope(self):
        with evidence_fixture() as (path, report):
            changed = copy.deepcopy(report["source_before"])
            changed["sha256"] = "f" * 64
            with patch.object(campaign, "source_identity", return_value=changed):
                with self.assertRaisesRegex(ValueError, "source is stale"):
                    campaign.verify_campaign(path)
                result = campaign.verify_campaign(path, historical=True)
            self.assertEqual(result["scope"], "historical_artifact")
            self.assertFalse(result["current_source_matches_recorded"])
            self.assertFalse(result["sustained_fuzzing_verified"])

    def test_stale_executable_is_not_current_candidate_evidence(self):
        with evidence_fixture() as (path, report):
            Path(report["test_executable"]).write_bytes(b"changed executable")
            with self.assertRaisesRegex(ValueError, "executable is stale"):
                campaign.verify_campaign(path)
            result = campaign.verify_campaign(path, historical=True)
            self.assertFalse(result["current_executable_matches_recorded"])
            self.assertEqual(result["scope"], "historical_artifact")

    def test_changed_recorded_identity_is_rejected_even_historically(self):
        for field in ("source_after", "test_executable_sha256_after", "candidate_stable"):
            with self.subTest(field=field), evidence_fixture() as (path, report):
                if field == "source_after":
                    report[field] = copy.deepcopy(report[field])
                    report[field]["files"]["Cargo.lock"] = "f" * 64
                elif field == "candidate_stable":
                    report[field] = False
                else:
                    report[field] = "f" * 64
                save_json(path, report)
                with self.assertRaises(ValueError):
                    campaign.verify_campaign(path, historical=True)

    def test_release_gate_or_coverage_promotion_is_rejected(self):
        for flag in ("coverage_guided", "sanitizers", "boolean_coverage", "sustained_fuzzing_verified",
                     "public_alpha_gates_complete", "code_coverage", "corpus_growth", "package_sha256"):
            with self.subTest(flag=flag), evidence_fixture() as (path, report):
                report[flag] = True
                save_json(path, report)
                with self.assertRaisesRegex(ValueError, "unsupported qualification"):
                    campaign.verify_campaign(path)

    def test_findings_or_missing_gate_fields_are_rejected(self):
        for mutation in ("finding", "missing_gate"):
            with self.subTest(mutation=mutation), evidence_fixture() as (path, report):
                if mutation == "finding":
                    report["findings"] = [{"type": "panic", "message": "finding"}]
                else:
                    del report["sustained_fuzzing_verified"]
                save_json(path, report)
                with self.assertRaises(ValueError):
                    campaign.verify_campaign(path)

    def test_updated_log_hash_cannot_hide_missing_test_execution(self):
        with evidence_fixture() as (path, report):
            run = report["batches"][0]["runs"][0]
            Path(run["log"]).write_text("running 0 tests\ntest result: ok. 0 passed; 0 failed;\n")
            run["log_sha256"] = campaign.sha256(run["log"])
            save_json(path, report)
            with self.assertRaisesRegex(ValueError, "required test ran"):
                campaign.verify_campaign(path)

    def test_evidence_path_escape_and_artifact_reuse_are_rejected(self):
        for mutation in ("escape", "reuse"):
            with self.subTest(mutation=mutation), evidence_fixture() as (path, report):
                runs = report["batches"][0]["runs"]
                if mutation == "escape":
                    runs[0]["report"] = str(path.parent.parent / Path(runs[0]["report"]).name)
                else:
                    runs[1]["report"] = runs[0]["report"]
                save_json(path, report)
                with self.assertRaisesRegex(ValueError, "path"):
                    campaign.verify_campaign(path)

    def test_expected_report_checksum_detects_changed_top_level_payload(self):
        with evidence_fixture() as (path, report):
            expected = campaign.sha256(path)
            report["host"]["python"] = "altered metadata"
            save_json(path, report)
            with self.assertRaisesRegex(ValueError, "expected SHA-256"):
                campaign.verify_campaign(path, historical=True, expected_sha256=expected)

    def test_duplicate_json_keys_and_nonfinite_values_are_rejected(self):
        for raw in (b'{"status":"passed","status":"passed"}', b'{"duration":NaN}',
                    b'{"unused_metadata":1e999}', b'{"unused_metadata":-1e999}'):
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                campaign.parse_evidence(raw)

    def test_unknown_memory_observation_stays_explicit(self):
        with evidence_fixture() as (path, report):
            run = report["batches"][0]["runs"][0]
            run.update(memory_monitor_available=False, peak_process_memory_bytes=None)
            save_json(path, report)
            result = campaign.verify_campaign(path)
            self.assertFalse(result["memory_observations_complete"])
            self.assertFalse(result["public_alpha_gates_complete"])

    def test_verify_cli_failure_returns_nonzero_without_rewriting_evidence(self):
        with evidence_fixture() as (path, report):
            report["status"] = "running"
            save_json(path, report)
            before = path.read_bytes()
            output = io.StringIO()
            with patch.object(sys, "argv", ["campaign", "--verify", str(path)]), redirect_stdout(output):
                self.assertEqual(campaign.main(), 1)
            self.assertEqual(json.loads(output.getvalue())["verification_status"], "failed")
            self.assertEqual(path.read_bytes(), before)

    def test_verify_cli_rejects_all_run_only_options_including_explicit_defaults(self):
        options = (("--families", "raw_mesh"), ("--seed", "0x5eed20261104"),
                   ("--cases", "128"), ("--seconds-per-family", "600"),
                   ("--max-batches", "10000"), ("--batch-timeout", "60.0"),
                   ("--memory-mib", "512"))
        for option, value in options:
            with self.subTest(option=option), evidence_fixture() as (path, report):
                before = path.read_bytes()
                error = io.StringIO()
                with patch.object(sys, "argv", ["campaign", "--verify", str(path), option, value]), \
                        patch.object(campaign, "verify_campaign", side_effect=AssertionError("must reject before audit")), \
                        redirect_stdout(io.StringIO()), redirect_stderr(error):
                    with self.assertRaises(SystemExit) as failure:
                        campaign.main()
                self.assertEqual(failure.exception.code, 2)
                self.assertIn("run-only options", error.getvalue())
                self.assertEqual(path.read_bytes(), before)

    def test_normal_run_defaults_are_preserved_after_mode_dispatch(self):
        with tempfile.TemporaryDirectory() as directory:
            with patch.object(sys, "argv", ["campaign", "--output", str(Path(directory) / "fresh")]), \
                    patch.object(campaign, "run", return_value=0) as run:
                self.assertEqual(campaign.main(), 0)
            args = run.call_args.args[0]
            self.assertEqual(args.families, list(campaign.FAMILIES))
            self.assertEqual(args.seed, 0x5EED20261104)
            self.assertEqual(args.cases, 128)
            self.assertEqual(args.max_batches, 10000)
            self.assertEqual(args.batch_timeout, 60.0)
            self.assertEqual(args.memory_mib, 512)
            self.assertIsNone(args.seconds_per_family)

    def test_exponent_overflow_in_unused_campaign_metadata_is_rejected(self):
        with evidence_fixture() as (path, report):
            raw = path.read_text().rstrip()
            path.write_text(raw[:-1] + ',"unused_metadata":1e999}')
            with self.assertRaisesRegex(ValueError, "non-finite JSON number"):
                campaign.verify_campaign(path)

    def test_exact_batch_metadata_is_required(self):
        campaign.validate_batch(valid_report(), "raw_mesh", 0, 24)
        for key, replacement in (("family", "boolean_pair"), ("seed", 1),
                                 ("completed_cases", 23), ("requested_cases", 25),
                                 ("case_byte_limit", 65537), ("schema_version", True),
                                 ("coverage_guided", True), ("sanitizers", True),
                                 ("sustained_fuzzing_verified", True),
                                 ("public_alpha_gates_complete", True),
                                 ("failures", [{"panic": "finding"}]),
                                 ("rejected_cases", -1), ("rejected_cases", 25),
                                 ("rejected_cases", False),
                                 ("input_blake3", "g" * 64),
                                 ("outcome_blake3", "b" * 63)):
            with self.subTest(key=key, replacement=replacement):
                report = valid_report()
                report[key] = replacement
                with self.assertRaises(ValueError):
                    campaign.validate_batch(report, "raw_mesh", 0, 24)

    def test_missing_fields_cannot_promote_batch(self):
        for key in valid_report():
            with self.subTest(key=key):
                report = valid_report()
                del report[key]
                with self.assertRaises(ValueError):
                    campaign.validate_batch(report, "raw_mesh", 0, 24)

    def test_replay_checks_inputs_outputs_and_counts(self):
        first = valid_report()
        self.assertTrue(campaign.replay_equal(first, copy.deepcopy(first)))
        for key, value in (("input_blake3", "c" * 64), ("outcome_blake3", "c" * 64),
                           ("completed_cases", 23), ("rejected_cases", 20), ("seed", 1)):
            second = {**first, key: value}
            self.assertFalse(campaign.replay_equal(first, second))

    def test_seed_ranges_do_not_overlap_even_across_wrap(self):
        for base in (0, campaign.MASK - 20):
            seeds = {campaign.batch_seed(base, family, batch)
                     for family in range(4) for batch in range(10000)}
            self.assertEqual(len(seeds), 40000)

    def test_checkpoint_replaces_whole_document(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "report.json"
            campaign.checkpoint(path, {"status": "running", "batches": []})
            campaign.checkpoint(path, {"status": "passed", "batches": [1]})
            self.assertEqual(json.loads(path.read_text()), {"status": "passed", "batches": [1]})
            self.assertFalse(path.with_suffix(".pending").exists())

    def test_timeout_is_recorded_and_child_is_killed(self):
        with tempfile.TemporaryDirectory() as directory:
            result = campaign.run_bounded([sys.executable, "-c", "import time; time.sleep(5)"],
                                          None, Path(directory) / "timeout.log", 0.1, 512 * 1024 * 1024)
            self.assertEqual(result["resource_finding"], "timeout")
            self.assertNotEqual(result["exit_code"], 0)
            self.assertLess(result["duration_seconds"], 3)
            self.assertEqual(len(result["log_sha256"]), 64)

    def test_checkpoint_retries_transient_windows_reader_lock(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "report.json"
            campaign.checkpoint(path, {"status": "old"})
            original_replace = Path.replace
            calls = []

            def replace(source, destination):
                calls.append(source)
                if len(calls) <= 2:
                    error = PermissionError("reader holds destination")
                    error.winerror = 5
                    raise error
                return original_replace(source, destination)

            with patch.object(Path, "replace", autospec=True, side_effect=replace), patch.object(campaign.time, "sleep") as sleep:
                campaign.checkpoint(path, {"status": "new", "batches": [1]})
            self.assertEqual(len(calls), 3)
            self.assertEqual(sleep.call_count, 2)
            self.assertEqual(json.loads(path.read_text()), {"status": "new", "batches": [1]})
            self.assertFalse(path.with_suffix(".pending").exists())

    def test_checkpoint_persistent_windows_lock_is_bounded_and_keeps_both_payloads(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "report.json"
            campaign.checkpoint(path, {"status": "old"})
            error = PermissionError("persistent access denial")
            error.winerror = 32
            with patch.object(Path, "replace", side_effect=error) as replace, patch.object(campaign.time, "sleep") as sleep:
                with self.assertRaises(PermissionError) as failure:
                    campaign.checkpoint(path, {"status": "new"})
            self.assertIs(failure.exception, error)
            self.assertEqual(replace.call_count, 9)
            self.assertEqual(sleep.call_count, 8)
            self.assertEqual(json.loads(path.read_text()), {"status": "old"})
            self.assertEqual(json.loads(path.with_suffix(".pending").read_text()), {"status": "new"})

    def test_checkpoint_does_not_retry_unrelated_filesystem_error(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "report.json"
            campaign.checkpoint(path, {"status": "old"})
            error = OSError("disk failure")
            with patch.object(Path, "replace", side_effect=error) as replace, patch.object(campaign.time, "sleep") as sleep:
                with self.assertRaises(OSError) as failure:
                    campaign.checkpoint(path, {"status": "new"})
            self.assertIs(failure.exception, error)
            replace.assert_called_once()
            sleep.assert_not_called()
            self.assertEqual(json.loads(path.read_text()), {"status": "old"})

    def test_child_failure_remains_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            result = campaign.run_bounded([sys.executable, "-c", "raise SystemExit(7)"],
                                          None, Path(directory) / "failure.log", 5, 512 * 1024 * 1024)
            self.assertEqual(result["exit_code"], 7)
            self.assertIsNone(result["resource_finding"])

    def test_observed_memory_ceiling_is_a_finding(self):
        with tempfile.TemporaryDirectory() as directory, patch.object(campaign, "process_memory", return_value=2048):
            result = campaign.run_bounded([sys.executable, "-c", "import time; time.sleep(5)"],
                                          None, Path(directory) / "memory.log", 5, 1024)
            self.assertEqual(result["resource_finding"], "memory_limit")
            self.assertNotEqual(result["exit_code"], 0)
            self.assertEqual(result["peak_process_memory_bytes"], 2048)

    def test_unavailable_memory_monitor_is_reported_explicitly(self):
        with tempfile.TemporaryDirectory() as directory, patch.object(campaign, "process_memory", return_value=None):
            result = campaign.run_bounded([sys.executable, "-c", "pass"], None,
                                          Path(directory) / "unknown-memory.log", 5, 1024)
            self.assertEqual(result["exit_code"], 0)
            self.assertIsNone(result["peak_process_memory_bytes"])
            self.assertFalse(result["memory_monitor_available"])


if __name__ == "__main__":
    unittest.main()
