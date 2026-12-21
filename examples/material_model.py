"""Build a beveled asset and exercise shared PBR material editing and reopen."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from ezee import Client  # noqa: E402

parser = argparse.ArgumentParser()
parser.add_argument("--binary", default="target/debug/ezee.exe" if sys.platform == "win32" else "target/debug/ezee")
parser.add_argument("--output", default="artifacts/material-model.ezee")
args = parser.parse_args()
path = Path(args.output).resolve()
path.parent.mkdir(parents=True, exist_ok=True)

with Client(args.binary) as app:
    cube = app.create_cube("PBR example")
    app.add_bevel(cube, 0.12)
    app.create_material({
        "name": "Paint", "base_color": [0.03, 0.28, 0.38, 1.0],
        "metallic": 0.65, "roughness": 0.22,
        "emission_color": [0.0, 0.15, 0.3], "emission_strength": 0.25,
        "ambient_occlusion": 0.8,
    })
    app.assign_material(cube, "Paint")
    app.create_material({
        "name": "Trim", "base_color": [0.8, 0.12, 0.03, 1.0],
        "metallic": 0.2, "roughness": 0.35,
    })
    app.add_material_slot(cube, "Trim")
    app.assign_face_material(cube, [9, 10], 0)
    assert app.object(cube)["mesh"]["faces"][0]["material_slot"] == 0
    values = app.material("Paint")["material"]
    values["name"] = "Ocean"
    app.set_material("Paint", values)
    assert app.object(cube)["material"] == "Ocean"
    assert app.evaluate(cube)["stats"]["vertices"] == 24
    before = app.inspect()["digest"]
    app.undo()
    app.redo()
    assert app.inspect()["digest"] == before
    app.save(path)

with Client(args.binary, project=path) as app:
    assert app.inspect()["digest"] == before
    assert app.material("Ocean")["object_ids"] == [cube]
    print(json.dumps({"path": str(path), "material": app.material("Ocean"),
                      "mesh": app.evaluate(cube)["stats"]}, indent=2))
