"""Build a connected panel and individual cube panels through the shared API.

PYTHONPATH=python python python/examples/extrude_inset_options.py --binary target/debug/ezee.exe
"""
from __future__ import annotations

import argparse
from pathlib import Path

from ezee import Client


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="ezee.exe")
    parser.add_argument("--output", type=Path, default=Path("extrude-inset-options.ezee"))
    options = parser.parse_args()
    with Client(binary=options.binary) as app:
        grid = app.create_plane("Connected panel", width=4, length=2,
                                segments_x=2, segments_y=2)
        targets = [face["id"] for face in grid.inspect()["mesh"]["faces"]]
        caps = grid.inset(targets, 0.2, percentage=True, individual=False)
        grid.extrude(caps, 0.5, direction=[0, 0, 1])

        cube = app.create_cube("Individual panels", size=2)
        cube.transform({"translation": [5, 0, 1], "rotation_degrees": [0, 0, 0],
                        "scale": [1, 1, 1]})
        caps = cube.inset([10, 14], 0.15, percentage=True)
        cube.extrude(caps, 0.4, individual=True)
        app.save(options.output)
        print(f"Saved {options.output.resolve()}")


if __name__ == "__main__":
    main()
