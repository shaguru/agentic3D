"""Edit the document already open in EZEE's opt-in native agent bridge."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from ezee import Client  # noqa: E402


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bridge", type=Path, required=True,
                        help="descriptor passed to ezee-app --agent-bridge")
    parser.add_argument("--output", type=Path,
                        help="optional .ezee path to save the shared document")
    parser.add_argument("--name", default="Live agent cube")
    args = parser.parse_args()

    with Client(bridge=args.bridge) as app:
        state = app.inspect()
        if not state.get("editor", {}).get("shared_document"):
            parser.error("the descriptor did not connect to a shared native editor")
        cube = app.create_cube(args.name)
        app.add_bevel(cube, 0.08, segments=4)
        result = {"project_id": app.project_id, "revision": app.revision,
                  "object_id": cube, "digest": app.inspect()["digest"]}
        if args.output:
            output = args.output.resolve()
            output.parent.mkdir(parents=True, exist_ok=True)
            app.save(output)
            result["saved_project"] = str(output)
        print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
