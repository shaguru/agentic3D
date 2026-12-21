"""Build the three editable modeling acceptance props from shared JSON fixtures.

Run with PYTHONPATH=python. Every scene command is executed through the public
Python client. The JSON arrays are also consumed unchanged by CLI/MCP/native
acceptance checks; this example is not a second implementation of the models.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import time
from typing import Any

from ezee import Client, EzeeError

FIXTURES = Path(__file__).resolve().parent / "modeling-fixtures"
REGRESSION = Path(__file__).resolve().parent / "bevel-after-recess.metadata.json"


def write_json(path: Path, value: Any) -> None:
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + "\n", encoding="utf-8")


def load_fixtures(directory: Path = FIXTURES) -> list[dict[str, Any]]:
    """Load metadata and bounded command arrays, failing on ambiguous IDs."""
    directory = directory.resolve()
    metadata = json.loads((directory / "metadata.json").read_text(encoding="utf-8"))
    fixtures = metadata["fixtures"]
    if not isinstance(fixtures, list) or not fixtures:
        raise ValueError("modeling fixture metadata requires a nonempty fixtures array")
    result = []
    seen = set()
    for item in fixtures:
        fixture = dict(item)
        fixture_id = fixture["id"]
        if fixture_id in seen or not isinstance(fixture_id, str) or not fixture_id:
            raise ValueError(f"invalid or duplicate fixture ID: {fixture_id!r}")
        if any(char not in "abcdefghijklmnopqrstuvwxyz0123456789-" for char in fixture_id):
            raise ValueError(f"fixture ID is not a safe output name: {fixture_id!r}")
        seen.add(fixture_id)
        commands_path = (directory / fixture.get("commands", fixture_id + ".json")).resolve()
        if commands_path.parent != directory:
            raise ValueError("fixture command path must be in the fixture directory")
        commands = json.loads(commands_path.read_text(encoding="utf-8"))
        if not isinstance(commands, list) or not commands:
            raise ValueError(f"{fixture_id}: expected a nonempty command array")
        if any(not isinstance(command, dict) or not isinstance(command.get("command"), str)
               for command in commands):
            raise ValueError(f"{fixture_id}: malformed command")
        checkpoints = fixture.get("checkpoints", [])
        indices = [point["after_command"] for point in checkpoints]
        if (any(type(index) is not int or not 1 <= index <= len(commands) for index in indices)
                or indices != sorted(set(indices))):
            raise ValueError(f"{fixture_id}: checkpoints must have unique ascending 1-based command counts")
        fixture["command_array"] = commands
        fixture["commands_path"] = str(commands_path)
        result.append(fixture)
    return result


def load_regression(path: Path = REGRESSION) -> dict[str, Any]:
    """Load the separately versioned five-command regression without altering the suite."""
    fixture = json.loads(path.read_text(encoding="utf-8"))
    if fixture.get("version") != 1 or fixture.get("expected_status") not in {"passed", "expected-failure"}:
        raise ValueError("unsupported bevel-after-recess regression metadata")
    commands_path = (path.parent / fixture["commands"]).resolve()
    if commands_path.parent != path.parent.resolve():
        raise ValueError("regression commands must be beside their metadata")
    fixture["command_array"] = json.loads(commands_path.read_text(encoding="utf-8"))
    fixture["commands_path"] = str(commands_path)
    if len(fixture["command_array"]) != 5:
        raise ValueError("bevel-after-recess regression must remain exactly five commands")
    if fixture["expected_status"] == "passed":
        final = fixture.get("expected_final")
        if not final:
            raise ValueError("passing regression requires frozen expected_final statistics/digest")
        fixture["expected_digest"] = final["digest"]
        if fixture["checkpoints"][-1]["after_command"] != 5:
            raise ValueError("passing regression requires its fifth frozen checkpoint")
        assert_subset(fixture["checkpoints"][-1]["expected"], final, "regression final checkpoint")
    else:
        fixture["expected_failure"] = fixture["failure"]
        fixture["expected_digest"] = fixture["checkpoints"][-1]["expected"]["digest"]
    return fixture


def match_failure(failure: dict[str, Any], code: str, message: str) -> dict[str, Any]:
    if code != failure["code"] or message != failure["message"]:
        raise AssertionError(f"regression failure changed: expected {failure}, got {code}: {message}")
    return {"after_command": failure["after_command"], "code": code, "message": message,
            "atomic_rollback_verified": True}


def snapshot(summary: dict[str, Any]) -> dict[str, Any]:
    """Content-only checkpoint suitable for comparing independent sessions."""
    return {
        "digest": summary["digest"],
        "object_count": summary["object_count"],
        "objects": [{"id": obj["id"], "name": obj["name"],
                     "source_mesh": obj["mesh"],
                     "evaluated_mesh": obj["evaluation"]["evaluated_mesh"],
                     "modifier_count": len(obj["modifiers"])}
                    for obj in summary["objects"]],
        "selection": summary["selection"],
    }


def checkpoint_plan(fixture: dict[str, Any]) -> list[dict[str, Any]]:
    points = list(fixture.get("checkpoints", []))
    count = len(fixture["command_array"])
    if not fixture.get("expected_failure") and (not points or points[-1]["after_command"] != count):
        points.append({"after_command": count, "label": "Final"})
    return points


def assert_subset(actual: Any, expected: Any, context: str) -> None:
    """Assert frozen expectations without ignoring newly reported statistics."""
    if isinstance(expected, dict):
        if not isinstance(actual, dict):
            raise AssertionError(f"{context}: expected mapping, got {actual!r}")
        for key, value in expected.items():
            if key not in actual:
                raise AssertionError(f"{context}: missing {key!r}")
            assert_subset(actual[key], value, f"{context}.{key}")
    elif isinstance(expected, list):
        if not isinstance(actual, list) or len(actual) != len(expected):
            raise AssertionError(f"{context}: expected {expected!r}, got {actual!r}")
        for index, (left, right) in enumerate(zip(actual, expected)):
            assert_subset(left, right, f"{context}[{index}]")
    elif actual != expected:
        raise AssertionError(f"{context}: expected {expected!r}, got {actual!r}")


def check_checkpoint(record: dict[str, Any], point: dict[str, Any], fixture_id: str) -> None:
    if "expected" in point:
        obj = next(obj for obj in record["objects"] if obj["id"] == point.get("object_id", 1))
        actual = {"digest": record["digest"], "source_stats": obj["source_mesh"],
                  "evaluated_stats": obj["evaluated_mesh"]}
        assert_subset(actual, point["expected"], f"{fixture_id}/{point.get('label', point['after_command'])}")


def run_fixture(binary: str, output: Path, fixture: dict[str, Any], *,
                overwrite: bool = False, render: bool = True,
                render_settings: dict[str, Any] | None = None,
                suffix_fixture_id: bool = True,
                source_after_command: int | None = None) -> dict[str, Any]:
    """Build one fixture, prove journal/reopen parity, and save review artifacts."""
    started = time.perf_counter()
    fixture_id = fixture["id"]
    stem = output.stem + ("-" + fixture_id if suffix_fixture_id else "")
    paths = {"project": output.with_name(stem + ".ezee"),
             "source": output.with_name(stem + "-source.ezee"),
             "base": output.with_name(stem + "-base.ezee"),
             "command_log": output.with_name(stem + ".command-log.json"),
             "image": output.with_name(stem + ".png")}
    if not overwrite and any(path.exists() for key, path in paths.items() if render or key != "image"):
        raise FileExistsError(f"{fixture_id}: output exists; use --overwrite")
    output.parent.mkdir(parents=True, exist_ok=True)
    points = {point["after_command"]: point for point in checkpoint_plan(fixture)}
    records = []
    command_seconds = []
    failure_record = None
    with Client(binary, timeout=300) as app:
        # A bare serve session is empty. `ezee new` intentionally creates a Cube.
        app.save(paths["base"])
        for index, command in enumerate(fixture["command_array"], 1):
            before = time.perf_counter()
            failure = fixture.get("expected_failure")
            if failure and index == failure["after_command"]:
                state = app.inspect()
                objects = [app.object(obj["id"]) for obj in state["objects"]]
                log = app.command_log()
                try:
                    app.command(command["command"], **command.get("args", {}))
                except EzeeError as exc:
                    failure_record = match_failure(failure, exc.code, str(exc))
                    assert_subset(app.inspect(), state, fixture_id + "/failed command state")
                    assert_subset([app.object(obj["id"]) for obj in state["objects"]],
                                  objects, fixture_id + "/failed command allocators")
                    assert_subset(app.command_log(), log, fixture_id + "/failed command journal")
                    command_seconds.append(time.perf_counter() - before)
                    break
                raise AssertionError("regression now succeeds; freeze expected_final and set expected_status=passed")
            app.command(command["command"], **command.get("args", {}))
            command_seconds.append(time.perf_counter() - before)
            if index in points:
                point = points[index]
                record = {"after_command": index, "label": point.get("label", str(index)),
                          **snapshot(app.inspect())}
                check_checkpoint(record, point, fixture_id)
                records.append(record)
                if ((source_after_command is None and len(records) == 1)
                        or index == source_after_command):
                    app.save(paths["source"])
        app.save(paths["project"])
        final = app.inspect()
        expected_digest = fixture.get("expected_digest")
        if expected_digest is not None and final["digest"] != expected_digest:
            raise AssertionError(f"{fixture_id}: final digest differs from frozen metadata")
        app.save_command_log(paths["command_log"], overwrite=overwrite)
        journal = app.command_log()
        diagnostics = [{"object_id": obj["id"],
                        "source": app.mesh_diagnostics(obj["id"])["diagnostics"],
                        "render": app.mesh_diagnostics(obj["id"], target="render")["diagnostics"]}
                       for obj in final["objects"]]
        rendering = None
        if render:
            settings = {**final["render_settings"], **(render_settings or {})}
            render_started = time.perf_counter()
            rendering = app.render(paths["image"], settings=settings, overwrite=overwrite)
            rendering = {**rendering, "seconds": time.perf_counter() - render_started,
                         "sha256": hashlib.sha256(paths["image"].read_bytes()).hexdigest()}
    with Client(binary, project=paths["project"]) as reopened:
        assert_subset(snapshot(reopened.inspect()), snapshot(final), fixture_id + "/reopen")
    with Client(binary, project=paths["base"]) as replayed:
        replayed.replay_command_log(journal)
        assert_subset(snapshot(replayed.inspect()), snapshot(final), fixture_id + "/journal replay")
    return {"id": fixture_id, "title": fixture.get("title", fixture_id),
            "command_count": len(command_seconds), "command_seconds": command_seconds,
            "execute_seconds": sum(command_seconds), "seconds": time.perf_counter() - started,
            "checkpoints": records, "final": snapshot(final), "diagnostics": diagnostics,
            "paths": {key: str(path) for key, path in paths.items()},
            "journal_entries": len(journal["entries"]), "journal_replay_verified": True,
            "save_reopen_verified": True, "render": rendering,
            "expected_failure": failure_record}


def run_example(binary: str, output: Path, *, overwrite: bool = False,
                fixtures: Path = FIXTURES, render: bool = True,
                render_settings: dict[str, Any] | None = None) -> dict[str, Any]:
    output = output.resolve()
    report_path = output.with_suffix(".json")
    if report_path.exists() and not overwrite:
        raise FileExistsError("report exists; use --overwrite")
    records = [run_fixture(binary, output, fixture, overwrite=overwrite, render=render,
                           render_settings=render_settings) for fixture in load_fixtures(fixtures)]
    report = {"schema_version": 1, "path": "python individual commands", "fixtures": records}
    write_json(report_path, report)
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("artifacts/modeling-workflows-model.ezee"),
                        help="output naming prefix; creates one project/render per fixture")
    parser.add_argument("--fixtures", type=Path, default=FIXTURES)
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    print(json.dumps(run_example(args.binary, args.output, overwrite=args.overwrite,
                                fixtures=args.fixtures), indent=2))


if __name__ == "__main__":
    main()
