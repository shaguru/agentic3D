"""Create, inspect, evaluate, and save the first EZEE Bevel modifier."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from ezee import Client  # noqa: E402

parser = argparse.ArgumentParser()
parser.add_argument("--binary", default="target/debug/ezee.exe" if sys.platform == "win32" else "target/debug/ezee")
parser.add_argument("--output", default="artifacts/modifier-model.ezee")
args = parser.parse_args()
Path(args.output).parent.mkdir(parents=True, exist_ok=True)

with Client(args.binary) as app:
    object_id = app.create_cube("Modifier model", 2.0)
    modifier_id = app.add_bevel(object_id, 0.12, name="Edge chamfer")
    source = app.object(object_id)
    evaluated = app.evaluate(object_id)
    assert len(source["mesh"]["vertices"]) == 8
    assert evaluated["stats"]["vertices"] == 24

    settings = source["modifiers"][0]
    settings["data"]["show_viewport"] = False
    app.modifier_set(object_id, settings)
    assert app.evaluate(object_id)["stats"]["vertices"] == 8
    assert app.evaluate(object_id, "render")["stats"]["vertices"] == 24

    settings["data"]["show_viewport"] = True
    app.modifier_set(object_id, settings)
    app.save(args.output)
    print(json.dumps({
        "object_id": object_id,
        "modifier_id": modifier_id,
        "source_vertices": len(app.object(object_id)["mesh"]["vertices"]),
        "evaluated": app.evaluate(object_id)["stats"],
        "project": args.output,
    }, indent=2))

