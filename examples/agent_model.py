"""Run from the checkout without installing the SDK."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from ezee import Client  # noqa: E402

parser = argparse.ArgumentParser()
parser.add_argument("--binary", default="target/debug/ezee.exe" if sys.platform == "win32" else "target/debug/ezee")
parser.add_argument("--output", default="artifacts/agent-model.ezee")
args = parser.parse_args()
Path(args.output).parent.mkdir(parents=True, exist_ok=True)

with Client(args.binary) as app:
    obj = app.create_cube("Agent model", 2.0)
    cap = app.inset(obj, [10], 0.2)
    app.extrude(obj, cap, 0.65)
    app.command("material.create", material={
        "name": "Ocean", "base_color": [0.03, 0.28, 0.38, 1.0],
        "metallic": 0.35, "roughness": 0.3,
    })
    app.command("material.assign", object_id=obj, material="Ocean")
    before = app.inspect()["digest"]
    app.undo()
    app.redo()
    assert app.inspect()["digest"] == before
    app.save(args.output)
    print(json.dumps(app.inspect(), indent=2))
