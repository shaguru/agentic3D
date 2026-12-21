"""Check geometric invariants and authored normals without duplicating the mapper.

Imports a tiny planar OBJ patch with authored normals, measures conserved
quantities, and estimates surface tangents from symmetric evaluated samples.
Also compares keyed CPU output to independently authored static amounts.
"""
from __future__ import annotations

import argparse
import copy
import json
import math
from pathlib import Path

from PIL import Image, ImageChops

from ezee import Client


def add(a, b):
    return [x + y for x, y in zip(a, b)]


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def mul(a, s):
    return [x * s for x in a]


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    return [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]


def unit(a):
    return mul(a, 1 / math.sqrt(dot(a, a)))


def mesh_max_error(left, right):
    """Compare numeric evaluated meshes with the renderer's float tolerance."""
    error = 0.0
    def walk(a, b):
        nonlocal error
        if isinstance(a, dict):
            assert a.keys() == b.keys()
            for key in a:
                walk(a[key], b[key])
        elif isinstance(a, list):
            assert len(a) == len(b)
            for x, y in zip(a, b):
                walk(x, y)
        elif isinstance(a, (float, int)) and isinstance(b, (float, int)):
            error = max(error, abs(float(a) - float(b)))
        else:
            assert a == b
    walk(left, right)
    return error


ORDER = {"x": (1, 2, 0), "y": (2, 0, 1), "z": (0, 1, 2)}


def frame(point, axis):
    return [point[i] for i in ORDER[axis]]


def world(point, axis):
    result = [0., 0., 0.]
    for i, value in zip(ORDER[axis], point):
        result[i] = value
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/ezee.exe")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    records = []
    invariant_error = normal_error = 0.
    geometry_checks = normal_checks = render_checks = 0
    origin = [.23, -.17, .31]
    h = .003
    t1 = unit([1., .3, .4])
    t2 = unit(cross([-.2, .7, 1.], t1))
    normal = unit(cross(t1, t2))
    center = [.31, -.24, .73]
    local_points = [center, add(center, mul(t1, h)), add(center, mul(t2, h)),
                    sub(center, mul(t1, h)), sub(center, mul(t2, h))]

    for mode in ("bend", "twist", "taper"):
        for axis in "xyz":
            points = [add(world(p, axis), origin) for p in local_points]
            n = world(normal, axis)
            patch = output / f"patch-{axis}.obj"
            lines = ["o Authored normal patch"]
            lines += ["v " + " ".join(map(str, p)) for p in points]
            lines += ["vn " + " ".join(map(str, n))]
            lines += ["vt 0.5 0.5", "vt 1 0.5", "vt 0.5 1", "vt 0 0.5", "vt 0.5 0"]
            lines += ["f " + " ".join(f"{i}/{i}/1" for i in face)
                      for face in ((1,2,3), (1,3,4), (1,4,5), (1,5,2))]
            patch.write_text("\n".join(lines) + "\n", encoding="utf-8")
            for sign in (-1, 1):
                with Client(args.binary) as app:
                    object_id = app.import_obj(patch)["report"]["object_ids"][0]
                    obj = app.object_handle(object_id)
                    source = copy.deepcopy(obj.inspect()["mesh"])
                    # Import can reorder IDs, so resolve sample indices by position.
                    ids = [min(source["vertices"], key=lambda v: sum((a-b)**2 for a,b in zip(v["position"], p)))["id"]
                           for p in points]
                    modifier = obj.add_simple_deform(mode=mode, axis=axis,
                        angle_degrees=sign*75, factor=sign*.4, length=2.3, origin=origin)
                    mesh = obj.evaluate()["mesh"]
                    actual = {v["id"]: v["position"] for v in mesh["vertices"]}
                    for vid, p in zip(ids, local_points):
                        u, v, w = p
                        a, b, c = frame(sub(actual[vid], origin), axis)
                        errors = []
                        if mode == "twist":
                            theta = math.radians(sign*75)*w/2.3
                            errors = [c-w, a*a+b*b-u*u-v*v,
                                      (a*u+b*v)/(u*u+v*v)-math.cos(theta),
                                      (b*u-a*v)/(u*u+v*v)-math.sin(theta)]
                        elif mode == "taper":
                            scale = 1+sign*.4*w/2.3
                            errors = [c-w, a/u-scale, b/v-scale]
                        else:
                            radius = 2.3/math.radians(sign*75)
                            theta = math.radians(sign*75)*w/2.3
                            errors = [b-v, math.hypot(a-radius,c)-abs(u-radius),
                                      (a-radius)/(u-radius)-math.cos(theta),
                                      c/(radius-u)-math.sin(theta)]
                        error = max(abs(x) for x in errors)
                        invariant_error = max(invariant_error, error)
                        assert error < 2e-6, (mode, axis, sign, errors)
                        geometry_checks += 1
                    tangent1 = sub(actual[ids[1]], actual[ids[3]])
                    tangent2 = sub(actual[ids[2]], actual[ids[4]])
                    expected_normal = unit(cross(tangent1, tangent2))
                    for face in mesh["faces"]:
                        at_center = face["vertices"].index(ids[0])
                        actual_normal = mesh["corner_normals"][str(face["id"])][at_center]
                        error = math.sqrt(dot(sub(actual_normal, expected_normal), sub(actual_normal, expected_normal)))
                        normal_error = max(normal_error, error)
                        assert error < .0002, (mode, axis, sign, actual_normal, expected_normal)
                        normal_checks += 1
                    for field in ("faces", "uv0", "next_component_id"):
                        assert mesh[field] == source[field]
                    assert obj.inspect()["mesh"] == source
                    entry = modifier.data()
                    entry["data"]["enabled"] = False
                    modifier.set(entry)
                    assert obj.evaluate()["mesh"] == source
                    entry["data"].update(enabled=True, show_viewport=False, show_render=False)
                    modifier.set(entry)
                    for target in ("viewport", "render"):
                        assert obj.evaluate(target)["mesh"] == source
                    entry["data"].update(show_viewport=True, show_render=True, angle_degrees=0, factor=0)
                    modifier.set(entry)
                    assert obj.evaluate()["mesh"] == source
                    records.append({"mode": mode, "axis": axis, "sign": sign})

    for mode in ("bend", "twist", "taper"):
        for interpolation in ("linear", "step"):
            with Client(args.binary) as animated, Client(args.binary) as static:
                objects = []
                for app in (animated, static):
                    obj = app.create_cylinder(mode, radius=.4, depth=3, segments=8, height_segments=8)
                    mod = obj.add_simple_deform(mode=mode, angle_degrees=0, factor=0, length=3)
                    obj.add_weighted_normal()
                    settings = app.inspect()["render_settings"]
                    settings.update(width=48, height=36, samples=2, max_bounces=1, seed=57)
                    app.set_render_settings(settings)
                    objects.append((obj, mod))
                prop = "simple_deform_factor" if mode == "taper" else "simple_deform_angle"
                endpoint = .65 if mode == "taper" else 80
                obj, mod = objects[0]
                ref, ref_mod = objects[1]
                mod.set_keyframe(prop, 2, 0, interpolation)
                mod.set_keyframe(prop, 10, endpoint, interpolation)
                for f in (0, 2, 3, 6, 9, 10, 12):
                    amount = endpoint if f >= 10 else 0 if f <= 2 or interpolation == "step" else endpoint*(f-2)/8
                    entry = ref_mod.data()
                    entry["data"]["factor" if mode == "taper" else "angle_degrees"] = amount
                    ref_mod.set(entry)
                    for target in ("viewport", "render"):
                        error = mesh_max_error(obj.evaluate(target, f)["mesh"],
                                               ref.evaluate(target, f)["mesh"])
                        assert error < 2e-5, (mode, interpolation, f, error)
                    paths = [output / f"{mode}-{interpolation}-{f}-{name}.png" for name in ("keyed", "static")]
                    for app, path in zip((animated, static), paths):
                        app.render(path, frame=f)
                    with Image.open(paths[0]) as a, Image.open(paths[1]) as b:
                        assert ImageChops.difference(a.convert("RGB"), b.convert("RGB")).getbbox() is None
                    render_checks += 1
    report = {"invariant_cases": records, "vertex_invariant_checks": geometry_checks,
              "finite_difference_corner_normal_checks": normal_checks,
              "maximum_invariant_error": invariant_error, "maximum_normal_vector_error": normal_error,
              "keyed_static_mesh_comparisons": render_checks*2,
              "keyed_static_render_comparisons": render_checks, "different_pixels": 0}
    (output / "verification.json").write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
