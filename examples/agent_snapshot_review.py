"""Create a small deterministic scene and export compact agent snapshots.

The JSON and PNG beside the project are intended for visual review by a human
or an agent.  Snapshot reads are made before and after a save/reopen boundary;
the returned project digest must remain stable and the wireframe is bounded so
the result is safe to put in a prompt or log.
"""
from __future__ import annotations

import argparse
import hashlib
from html import escape
import json
import math
from pathlib import Path

from ezee import Client


def write_wireframe(path: Path, snapshot: dict) -> None:
    """Project only returned world-space vertices; this is a transparent view.

    ID lookup stays object-local.  The picture deliberately includes the title
    "all edges" because a wireframe snapshot does not perform hidden-line
    removal and should not be confused with a visible-surface render.
    """
    projected = {}
    for item in snapshot["wireframes"]:
        for vertex_id, (x, y, z) in item["vertices"]:
            projected[(item["object_id"], vertex_id)] = (
                (x - y) / math.sqrt(2), (x + y) / math.sqrt(6) - z * math.sqrt(2 / 3))
    points = list(projected.values())
    min_x, max_x = min(p[0] for p in points), max(p[0] for p in points)
    min_y, max_y = min(p[1] for p in points), max(p[1] for p in points)
    scale = min(680 / max(max_x - min_x, .001), 380 / max(max_y - min_y, .001))
    def position(key):
        x, y = projected[key]
        return 60 + (x - min_x) * scale, 110 + (y - min_y) * scale

    lines = ['<svg xmlns="http://www.w3.org/2000/svg" width="800" height="560" viewBox="0 0 800 560">',
             '<rect width="800" height="560" fill="#101820"/>',
             '<g font-family="Segoe UI, sans-serif" fill="#dce9ef">',
             '<text x="36" y="42" font-size="24">Agent wireframe review</text>',
             '<text x="36" y="70" font-size="14" fill="#93a7b5">World space · isometric · all edges (transparent view)</text>']
    colors = ["#69dbc0", "#ffbb78", "#9dadff", "#fa95c7"]
    for index, item in enumerate(snapshot["wireframes"]):
        color = colors[index % len(colors)]
        for start, end in item["edges"]:
            a = (item["object_id"], start)
            b = (item["object_id"], end)
            if a not in projected or b not in projected:
                raise ValueError("wireframe edge references an omitted endpoint")
            x1, y1 = position(a)
            x2, y2 = position(b)
            lines.append(f'<path d="M{x1:.3f},{y1:.3f} L{x2:.3f},{y2:.3f}" stroke="{color}" stroke-width="1.2" fill="none" opacity=".82"/>')
        lines.append(f'<text x="{36 + index * 230}" y="530" fill="{color}" font-size="13">Object {escape(str(item["object_id"]))} · {len(item["vertices"])} vertices · {len(item["edges"])} edges</text>')
    lines.append('</g></svg>')
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="target/debug/ezee.exe")
    parser.add_argument("--output", type=Path,
                        default=Path("artifacts/agent-snapshot-review.ezee"))
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args()
    output = args.output.resolve()
    report_path = output.with_suffix(".snapshot.json")
    image = output.with_suffix(".png")
    wireframe = output.with_suffix(".svg")
    if not args.overwrite and any(path.exists() for path in (output, report_path, image, wireframe)):
        parser.error("output exists; use --overwrite to replace this example")
    output.parent.mkdir(parents=True, exist_ok=True)

    with Client(args.binary) as app:
        box = app.create_cube("Snapshot box", 2.0)
        box.transform({"translation": [-1.25, 0, 0], "rotation_degrees": [0, 0, 0],
                       "scale": [1, 1, 1]})
        sphere = app.create_uv_sphere("Snapshot sphere", radius=.85, segments=16, rings=8)
        sphere.transform({"translation": [1.25, 0, .1], "rotation_degrees": [0, 0, 0],
                          "scale": [1, 1, 1]})
        before = app.inspect()
        summary = app.summary(target="viewport", max_objects=8)
        snapshot = app.snapshot(target="viewport", max_objects=8,
                                max_vertices=512, max_edges=1024)
        assert summary["object_count"] == 2
        assert snapshot["summary"]["object_count"] == 2
        assert snapshot["truncated"] is False
        assert len(snapshot["wireframes"]) == 2
        assert all(item["vertices"] and item["edges"] for item in snapshot["wireframes"])
        assert app.inspect() == before
        write_wireframe(wireframe, snapshot)
        app.save(output)
        app.render(image, overwrite=args.overwrite)
        digest = app.inspect()["digest"]

    with Client(args.binary, project=output) as reopened:
        after = reopened.inspect()
        reopened_snapshot = reopened.snapshot(target="viewport", max_objects=8,
                                               max_vertices=512, max_edges=1024)
        assert after["digest"] == digest
        assert reopened_snapshot == snapshot

    report = {
        "schema_version": 1,
        "fixture": "agent-snapshot-review",
        "project": str(output),
        "render": str(image),
        "wireframe": str(wireframe),
        "digest": digest,
        "image_sha256": hashlib.sha256(image.read_bytes()).hexdigest(),
        "summary": summary,
        "snapshot": snapshot,
        "reopened_snapshot_equal": True,
        "committed_digest_equal": before["digest"] == digest,
        "wireframe_limits": {"max_objects": 8, "max_vertices": 512, "max_edges": 1024},
    }
    report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"project": str(output), "snapshot": str(report_path),
                      "render": str(image), "wireframe": str(wireframe), "digest": digest}, indent=2))


if __name__ == "__main__":
    main()
