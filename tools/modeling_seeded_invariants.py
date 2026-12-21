"""Deterministic, executable modeling invariants for the public Python SDK.

The campaign deliberately stays outside the native UI and command-registry
lanes.  It is a small acceptance verifier for the shipped modeling kernel:
each seed creates independent cubes, performs bevel, inset, extrude, and loop
cut edits, validates the resulting topology, and checks save/reopen and
journal replay parity.

Run from the repository root with ``PYTHONPATH=python``::

    python tools/modeling_seeded_invariants.py --binary target/debug/ezee.exe

The report is evidence for the seeded invariant slice only; it does not claim
native OS-input or expert profile acceptance.
"""
from __future__ import annotations

import argparse
import json
import math
import os
from pathlib import Path
import random
import sys
import tempfile
from typing import Any, Iterable

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT / "python") not in sys.path:
    sys.path.insert(0, str(ROOT / "python"))

from ezee import Client, EzeeError  # noqa: E402


DEFAULT_SEEDS = (20261107, 20261108, 20261109)
OPERATIONS = ("bevel", "inset", "extrude", "loop_cut")


def _mesh_stats(mesh: dict[str, Any]) -> dict[str, int]:
    """Compute topology statistics directly from the editable mesh payload."""
    vertices = mesh.get("vertices", [])
    faces = mesh.get("faces", [])
    vertex_ids = {vertex.get("id") for vertex in vertices}
    incidence: dict[tuple[int, int], int] = {}
    triangles = 0
    for face in faces:
        loop = face.get("vertices", [])
        if len(loop) < 3 or len(set(loop)) != len(loop):
            raise AssertionError(f"face {face.get('id')} has an invalid vertex loop")
        if not set(loop) <= vertex_ids:
            raise AssertionError(f"face {face.get('id')} references an unknown vertex")
        triangles += len(loop) - 2
        for left, right in zip(loop, (*loop[1:], loop[0])):
            edge = (min(left, right), max(left, right))
            incidence[edge] = incidence.get(edge, 0) + 1
    boundary_edges = sum(count != 2 for count in incidence.values())
    return {
        "vertices": len(vertices),
        "edges": len(incidence),
        "faces": len(faces),
        "triangles": triangles,
        "boundary_edges": boundary_edges,
    }


def _assert_mesh_invariants(obj: Any, operation: str, before: dict[str, int]) -> dict[str, Any]:
    """Validate topology, component references, and selection after one edit."""
    state = obj.inspect()
    mesh = state["mesh"]
    computed = _mesh_stats(mesh)
    reported = obj.diagnostics()["diagnostics"]["stats"]
    if computed != reported:
        raise AssertionError(f"{operation}: mesh statistics disagree: {computed} != {reported}")
    if computed["boundary_edges"] != 0:
        raise AssertionError(f"{operation}: edit opened a closed cube: {computed}")
    if computed["faces"] <= before["faces"]:
        raise AssertionError(f"{operation}: edit did not add topology: {before} -> {computed}")

    vertex_ids = {vertex["id"] for vertex in mesh["vertices"]}
    face_ids = {face["id"] for face in mesh["faces"]}
    edge_ids = {
        (min(item["edge"]["from"], item["edge"]["to"]),
         max(item["edge"]["from"], item["edge"]["to"]))
        for item in obj.edges()
    }
    if len(edge_ids) != computed["edges"]:
        raise AssertionError(f"{operation}: edge query disagrees with mesh incidence")
    positions = [vertex["position"] for vertex in mesh["vertices"]]
    if any(len(position) != 3 or not all(math.isfinite(value) for value in position)
           for position in positions):
        raise AssertionError(f"{operation}: non-finite vertex position")

    selection = state.get("selection", {})
    if not set(selection.get("vertices", [])) <= vertex_ids:
        raise AssertionError(f"{operation}: selection contains a retired vertex")
    if not set(selection.get("faces", [])) <= face_ids:
        raise AssertionError(f"{operation}: selection contains a retired face")
    if any((min(edge["from"], edge["to"]), max(edge["from"], edge["to"])) not in edge_ids
           for edge in selection.get("edges", [])):
        raise AssertionError(f"{operation}: selection contains a retired edge")

    diagnostics = obj.diagnostics()["diagnostics"]
    if diagnostics["valid_editable"] is not True or diagnostics["issues"]:
        raise AssertionError(f"{operation}: diagnostics rejected the result: {diagnostics}")
    evaluated = obj.evaluate()["stats"]
    if evaluated != computed:
        raise AssertionError(f"{operation}: evaluation differs from source: {evaluated} != {computed}")
    return computed


def _top_face(obj: Any) -> int:
    """Return the face with the greatest Z centroid without relying on IDs."""
    mesh = obj.inspect()["mesh"]
    positions = {vertex["id"]: vertex["position"] for vertex in mesh["vertices"]}
    face = max(mesh["faces"], key=lambda item: sum(positions[v][2] for v in item["vertices"]) / len(item["vertices"]))
    return int(face["id"])


def _first_edge(obj: Any) -> dict[str, int]:
    edges = obj.edges()
    if not edges:
        raise AssertionError("loop_cut: cube has no discoverable edge")
    edge = edges[0]["edge"]
    return {"from": int(edge["from"]), "to": int(edge["to"])}


def _assert_invalid_edit_is_atomic(app: Any, obj: Any, operation: str) -> None:
    """A rejected draft must preserve content, revision, and command history."""
    before = app.inspect()
    journal = app.command_log()
    try:
        if operation == "bevel":
            obj.bevel(0.0)
        elif operation == "inset":
            obj.inset([999_999_999], 0.1)
        elif operation == "extrude":
            obj.extrude([999_999_999], 0.1)
        else:
            obj.loop_cut({"from": 999_999_999, "to": 1_000_000_000}, position=0.5)
    except EzeeError:
        pass
    else:
        raise AssertionError(f"{operation}: invalid draft unexpectedly succeeded")
    if app.inspect() != before or app.command_log() != journal:
        raise AssertionError(f"{operation}: rejected draft changed scene or journal")


def _run_seed(binary: str, seed: int, root: Path) -> dict[str, Any]:
    rng = random.Random(seed)
    operations: list[dict[str, Any]] = []
    with Client(binary) as app:
        for operation in OPERATIONS:
            size = round(rng.uniform(1.7, 3.4), 4)
            obj = app.create_cube(f"seed-{seed}-{operation}", size=size)
            before = obj.evaluate()["stats"]
            if operation == "bevel":
                segments = rng.randint(1, 3)
                width = round(size * rng.uniform(0.015, 0.03), 5)
                result = obj.bevel(width, segments=segments, profile=0.5)
                selected = len(result["change"]["selected_faces"])
                params = {"width": width, "segments": segments, "selected_faces": selected}
            elif operation == "inset":
                amount = round(size * rng.uniform(0.04, 0.1), 5)
                face_id = _top_face(obj)
                selected = obj.inset([face_id], amount)
                params = {"face_id": face_id, "amount": amount, "selected_faces": len(selected)}
            elif operation == "extrude":
                distance = round(size * rng.uniform(0.04, 0.12), 5)
                face_id = _top_face(obj)
                selected = obj.extrude([face_id], distance, direction=[0.0, 0.0, 1.0])
                params = {"face_id": face_id, "distance": distance, "selected_faces": len(selected)}
            else:
                position = round(rng.uniform(0.2, 0.8), 5)
                edge = _first_edge(obj)
                change = obj.loop_cut(edge, position=position)
                params = {"edge": edge, "position": position,
                          "created_vertices": len(change["created_vertices"]),
                          "created_faces": len(change["created_faces"])}
            after = _assert_mesh_invariants(obj, operation, before)
            _assert_invalid_edit_is_atomic(app, obj, operation)
            operations.append({"operation": operation, "object_id": int(obj), "params": params,
                               "before": before, "after": after, "digest": app.inspect()["digest"],
                               "invalid_draft_atomic": True})

        final = app.inspect()
        journal = app.command_log()
        project = root / f"seed-{seed}.ezee"
        base = root / f"seed-{seed}-base.ezee"
        app.save(project)
        base.write_text(json.dumps(journal["base"], allow_nan=False), encoding="utf-8")
        final_digest = final["digest"]

    with Client(binary, project=project) as reopened:
        if reopened.inspect()["digest"] != final_digest:
            raise AssertionError(f"seed {seed}: save/reopen digest mismatch")
    with Client(binary, project=base) as replayed:
        replayed.replay_command_log(journal)
        replay_digest = replayed.inspect()["digest"]
        if replay_digest != final_digest:
            raise AssertionError(f"seed {seed}: journal replay digest mismatch")

    return {"seed": seed, "operations": operations, "digest": final_digest,
            "journal_entries": len(journal["entries"]), "save_reopen_verified": True,
            "journal_replay_verified": True}


def run_campaign(binary: str, seeds: Iterable[int] = DEFAULT_SEEDS) -> dict[str, Any]:
    """Run the seeded campaign and return JSON-serializable acceptance evidence."""
    selected = [int(seed) for seed in seeds]
    if not selected:
        raise ValueError("at least one seed is required")
    with tempfile.TemporaryDirectory(prefix="ezee-modeling-seeded-") as directory:
        root = Path(directory)
        records = [_run_seed(str(Path(binary).resolve()), seed, root) for seed in selected]
        # Keep the report independent of the temporary project paths.
    return {"schema_version": 1, "status": "passed", "seed_count": len(records),
            "seeds": selected, "operations": list(OPERATIONS), "records": records,
            "native_os_input_verified": False}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=os.environ.get(
        "EZEE_BINARY", str(ROOT / "target" / "debug" / ("ezee.exe" if os.name == "nt" else "ezee"))))
    parser.add_argument("--seed", dest="seeds", action="append", type=int,
                        help="seed to run (repeatable; defaults to three dated seeds)")
    parser.add_argument("--report", type=Path, help="optional JSON report destination")
    args = parser.parse_args()
    report = run_campaign(args.binary, args.seeds or DEFAULT_SEEDS)
    encoded = json.dumps(report, indent=2, sort_keys=True)
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(encoded + "\n", encoding="utf-8")
    print(encoded)


if __name__ == "__main__":
    main()
