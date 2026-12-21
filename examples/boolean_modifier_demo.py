"""Create an editable Boolean cut from independent overlapping tetrahedra."""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
from pathlib import Path
import struct

from ezee import Client


def write_boolean_fixture(path: Path, *, offsets=(0.0, 0.25)):
    """Write standard glTF/GLB tetrahedra, independent of EZEE's exporter.

    Each scalar offset translates all three local coordinates. Two default
    tetrahedra occupy x,y,z>=offset and x+y+z<=2+3*offset. Their transverse
    overlap has volume (2-3*.25)^3/6; each source has volume 2^3/6.
    Nodes have identity transforms; the standard Y-up importer applies the
    same basis conversion to all nodes, leaving their relative geometry intact.
    """
    path = Path(path)
    payload = bytearray()
    views, accessors, meshes, nodes = [], [], [], []

    def accessor(values, components, kind="f"):
        while len(payload) % 4:
            payload.append(0)
        offset = len(payload)
        payload.extend(struct.pack("<" + kind * len(values), *values))
        views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(payload)-offset})
        accessors.append({"bufferView": len(views)-1, "componentType": 5126 if kind == "f" else 5125,
            "count": len(values)//components, "type": {1:"SCALAR", 2:"VEC2", 3:"VEC3"}[components]})
        return len(accessors)-1

    indices = accessor([0,2,1, 0,1,3, 0,3,2, 1,2,3], 1, "I")
    uv = accessor([0,0, 1,0, 0,1, 1,1], 2)
    for index, offset in enumerate(offsets):
        points = [(offset,offset,offset), (offset+2,offset,offset),
                  (offset,offset+2,offset), (offset,offset,offset+2)]
        positions = accessor([value for point in points for value in point], 3)
        name = "Boolean target" if index == 0 else f"Boolean operand {index}"
        meshes.append({"name": name, "primitives":[{"attributes":{"POSITION":positions,"TEXCOORD_0":uv},
            "indices":indices,"material":index % 2}]})
        nodes.append({"name":name,"mesh":index})
    root = {"asset":{"version":"2.0","generator":"Independent live Boolean fixture"},
        "scene":0,"scenes":[{"nodes":list(range(len(nodes)))}],"nodes":nodes,"meshes":meshes,
        "materials":[{"name":name,"pbrMetallicRoughness":{"baseColorFactor":color,
            "roughnessFactor":.42,"metallicFactor":.12}} for name,color in [
                ("Boolean blue",[.055,.28,.7,1]),("Boolean cut orange",[.9,.22,.04,1])]],
        "buffers":[{"byteLength":len(payload)}],"bufferViews":views,"accessors":accessors}
    if path.suffix.lower() == ".glb":
        encoded = json.dumps(root,separators=(",",":")).encode()
        encoded += b" " * (-len(encoded)%4)
        binary = bytes(payload) + bytes(-len(payload)%4)
        path.write_bytes(struct.pack("<4sII",b"glTF",2,28+len(encoded)+len(binary))
            +struct.pack("<I4s",len(encoded),b"JSON")+encoded
            +struct.pack("<I4s",len(binary),b"BIN\0")+binary)
    elif path.suffix.lower() == ".gltf":
        root["buffers"][0]["uri"]="data:application/octet-stream;base64,"+base64.b64encode(payload).decode()
        path.write_text(json.dumps(root,indent=2),encoding="utf-8")
    else:
        raise ValueError("Boolean fixture must end in .gltf or .glb")
    return root


def mesh_volume(mesh):
    """Independent signed-volume oracle for closed, outward polygon loops."""
    points={vertex["id"]:vertex["position"] for vertex in mesh["vertices"]}
    total=0.0
    for face in mesh["faces"]:
        a=points[face["vertices"][0]]
        for index in range(1,len(face["vertices"])-1):
            b,c=(points[face["vertices"][j]] for j in (index,index+1))
            cross=[b[1]*c[2]-b[2]*c[1],b[2]*c[0]-b[0]*c[2],b[0]*c[1]-b[1]*c[0]]
            total+=sum(x*y for x,y in zip(a,cross))/6
    return total


def run_example(binary, output: Path, *, overwrite=False, width=320, height=240, samples=8):
    output=Path(output)
    if output.suffix.lower() != ".ezee":
        raise ValueError("--output must end in .ezee")
    source=output.with_name(output.stem+"-source.glb")
    base=output.with_name(output.stem+"-base.ezee")
    journal=output.with_suffix(".command-log.json")
    preview=output.with_suffix(".png")
    report_path=output.with_suffix(".boolean.json")
    if not overwrite and any(path.exists() for path in [output,source,base,journal,preview,report_path]):
        raise FileExistsError("an output exists; choose another path or use --overwrite")
    output.parent.mkdir(parents=True,exist_ok=True)
    write_boolean_fixture(source)
    with Client(binary) as app:
        app.save(base)
        ids=app.import_gltf(source)["report"]["object_ids"]
        target,operand=map(app.object_handle,ids)
        # Preserve each source material in the target's existing slot0 and a
        # newly authored cut slot. Hiding the tool affects display only.
        cut_material=operand.inspect()["material_slots"][0]
        app.add_material_slot(target,cut_material)
        modifier=target.add_boolean(operand,name="Editable tetra cut",operation="difference",operand_material_slot=1)
        operand.hide()
        target.select()
        mesh=target.evaluate()["mesh"]
        volume=mesh_volume(mesh)
        assert abs(volume-(2**3-1.25**3)/6)<1e-5
        app.save(output)
        app.save_command_log(journal,overwrite=overwrite)
        before,log=app.inspect(),app.command_log()
        settings={**before["render_settings"],"camera":dict(before["render_settings"]["camera"])}
        settings.update(width=width,height=height,samples=samples)
        settings["camera"].update(position=[4,-5,3.5],target=[.6,-.5,.6])
        app.render(preview,settings=settings,overwrite=overwrite)
        assert app.inspect()==before and app.command_log()==log
        report={"project":str(output),"source":str(source),"base":str(base),"command_log":str(journal),
            "preview":str(preview),"digest":before["digest"],"object_ids":ids,"modifier_id":int(modifier),
            "modifier":modifier.data(),"volume":volume,"source_volume":8/6,"expected_difference_volume":(8-1.25**3)/6,
            "dependency_key":target.evaluate()["dependency_key"],"scene_and_history_unchanged":True,
            "source_sha256":hashlib.sha256(source.read_bytes()).hexdigest(),
            "instructions":"Select Boolean target; choose the Boolean modifier. Unhide Boolean operand 1 and move it to edit the live cut. Cut faces use target slot 1. Both sources remain editable."}
    with Client(binary,project=base) as replay:
        replay.replay_command_log(json.loads(journal.read_text(encoding="utf-8")))
        assert replay.inspect()["digest"]==report["digest"]
        assert replay.evaluate(ids[0])["mesh"]==mesh
    report["journal_replay"]=True
    report_path.write_text(json.dumps(report,indent=2),encoding="utf-8")
    return report


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",default="target/debug/ezee.exe")
    parser.add_argument("--output",type=Path,default=Path("artifacts/boolean-modifier-model.ezee"))
    parser.add_argument("--overwrite",action="store_true")
    args=parser.parse_args()
    print(json.dumps(run_example(args.binary,args.output,overwrite=args.overwrite)))


if __name__=="__main__":
    main()
