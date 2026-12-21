"""Time four public headless workflows; see benchmarks/README.md for boundaries."""
from __future__ import annotations

import argparse
import hashlib
import json
import platform
import statistics
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "tests/fixtures/interactive_operations.json"
sys.path.insert(0, str(ROOT / "python"))
from ezee import Client  # noqa: E402


def file_hash(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def require(condition, detail):
    if not condition:
        raise RuntimeError(detail)


def sample(binary, fixture, target):
    times = {}

    def timed(name, operation):
        start = time.perf_counter_ns()
        result = operation()
        times[name] = (time.perf_counter_ns() - start) / 1e6
        return result

    with Client(binary) as app:
        obj = app.create_cube("Bench cube", fixture["cube_size_m"])
        mesh = app.object(obj)["mesh"]
        face = mesh["faces"][fixture["source_face_index"]]["id"]
        require(app.inspect()["selection"]["faces"] == [], "expected empty face selection")
        timed("select_one_face", lambda: app.select_faces(obj, [face]))
        selected = app.inspect()
        require(selected["selection"]["faces"] == [face], "selection did not commit")
        cap = timed("extrude_one_face", lambda: app.extrude(obj, [face], fixture["extrude_distance_m"]))
        edited = app.object(obj)["mesh"]
        require(len(cap) == 1 and cap[0] in {f["id"] for f in edited["faces"]}
                and (len(edited["vertices"]), len(edited["faces"])) == (12, 10), "unexpected extrusion")
        app.undo()
        require(app.inspect()["digest"] == selected["digest"], "undo failed to restore selected cube")
        restored = app.object(obj)["mesh"]  # Undo keeps the allocator high-water mark.
        app.add_bevel(obj, fixture["bevel_width_m"], segments=fixture["bevel_segments"])
        evaluated = timed("evaluate_bevel_viewport", lambda: app.evaluate(obj, target="viewport"))
        require(len(evaluated["mesh"]["faces"]) > len(mesh["faces"])
                and app.object(obj)["mesh"] == restored, "bevel did not produce a separate evaluated mesh")
        settings = {**app.inspect()["render_settings"], **fixture["render"]}
        job = timed("render_job_ack", lambda: app.render_start(target, settings=settings))
        done = app.wait_render(job["job_id"], timeout=30)
        require(done["state"] == "completed" and done["result"]["width"] == settings["width"]
                and done["result"]["height"] == settings["height"], "render failed or returned wrong dimensions")
        return times, file_hash(target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--samples", type=int, choices=range(1, 31), default=5, metavar="1..30")
    parser.add_argument("--output", type=Path, help="Optional fresh JSON report path")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    if args.output and args.output.exists():
        parser.error("choose a new --output path")
    before = file_hash(binary)
    fixture_bytes = FIXTURE.read_bytes()
    fixture = json.loads(fixture_bytes)
    with tempfile.TemporaryDirectory(prefix="ezee-benchmark-") as temp:
        results = [sample(binary, fixture, Path(temp) / f"{i}.png") for i in range(args.samples)]
    require(len({digest for _, digest in results}) == 1, "render differed between repetitions")
    require(before == file_hash(binary), "binary changed during benchmark")
    samples = {name: [times[name] for times, _ in results] for name in results[0][0]}
    report = json.dumps({"protocol": 1, "platform": platform.platform(), "binary_sha256": before,
                         "fixture_sha256": hashlib.sha256(fixture_bytes).hexdigest(),
                         "harness_sha256": file_hash(Path(__file__)), "png_sha256": results[0][1],
                         "samples_ms": samples, "median_ms": {k: statistics.median(v) for k, v in samples.items()}},
                        indent=2, allow_nan=False)
    if args.output:
        with args.output.open("x", encoding="utf-8") as stream:
            print(report, file=stream)
    print(report)


if __name__ == "__main__":
    main()
