"""Measure read-only diagnostics, including authoritative validation, in one service."""
import argparse
import json
import os
from pathlib import Path
import platform
import statistics
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from ezee import Client


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--copies", type=int, default=128)
    parser.add_argument("--repeats", type=int, default=5)
    parser.add_argument("--output", type=Path, default=Path("artifacts/diagnostics-benchmark.json"))
    args = parser.parse_args()
    if not 1 <= args.copies <= 4096 or not 1 <= args.repeats <= 20:
        parser.error("copies must be 1..4096 and repeats 1..20")
    with Client(args.binary, timeout=300) as app:
        obj = app.create_cube("Benchmark seed")
        seed = app.object(obj)["mesh"]
        stride = seed["next_component_id"]
        mesh = {"name": "Disconnected closed cubes", "vertices": [], "faces": [],
                "next_component_id": args.copies * stride + 1}
        for copy in range(args.copies):
            offset = copy * stride
            for vertex in seed["vertices"]:
                mesh["vertices"].append({"id": offset + vertex["id"], "position": [
                    vertex["position"][0] + copy * 3, *vertex["position"][1:]]})
            for face in seed["faces"]:
                mesh["faces"].append({"id": offset + face["id"],
                                      "vertices": [offset + vertex for vertex in face["vertices"]]})
        measurements = []
        for _ in range(args.repeats):
            start = time.perf_counter()
            report = app.mesh_diagnostics(mesh=mesh)["diagnostics"]
            measurements.append((time.perf_counter() - start) * 1000)
            assert report["valid_editable"] and report["valid_renderable"]
            assert not report["issues"]
        result = {"benchmark": "raw_mesh_diagnostics_roundtrip", "platform": platform.platform(),
                  "processor": platform.processor() or os.environ.get("PROCESSOR_IDENTIFIER", ""),
                  "copies": args.copies, "vertices": len(mesh["vertices"]),
                  "faces": len(mesh["faces"]), "milliseconds": measurements,
                  "median_ms": statistics.median(measurements),
                  "note": "Includes JSON serialization, transport, complete diagnostics, and both existing validators; excludes service startup. Not a 100k-vertex performance claim."}
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
