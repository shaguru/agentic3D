"""Regenerate the two redistributable, self-contained artist starter scenes."""
from __future__ import annotations

import argparse
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))
from ezee import Client  # noqa: E402


def pose(obj, *, z, scale=(1, 1, 1), turn=0):
    obj.transform({"translation": [0, 0, z], "rotation_degrees": [0, 0, turn], "scale": list(scale)})


def paint(app, obj, name, rgb, metallic, roughness):
    app.create_material({"name": name, "base_color": [*rgb, 1], "metallic": metallic,
                         "roughness": roughness})
    obj.assign_material(name)


def enclosure(app):
    body = app.create_cube("Enclosure - editable outer bevel")
    body.add_bevel(0.12, segments=3)
    pose(body, z=0.45, scale=(1.65, 1.05, 0.45))
    paint(app, body, "Petrol enamel", [0.026, 0.23, 0.22], 0.25, 0.31)
    lid = app.create_cube("Lid - inset rim and recessed face")
    cap = app.inset(lid, [10], 0.12)
    app.extrude(lid, cap, -0.16)
    pose(lid, z=0.95, scale=(1.53, 0.96, 0.08))
    paint(app, lid, "Satin nickel", [0.44, 0.48, 0.46], 0.72, 0.36)
    body.select()
    return body, [0, 0, 0.5], [4.8, -6.3, 4.1]


def twist(app):
    bar = app.create_cylinder("Column - animated twist", radius=0.86, depth=3.2,
                              segments=4, height_segments=16)
    pose(bar, z=1.84, turn=25)
    paint(app, bar, "Brushed copper", [0.64, 0.23, 0.095], 0.56, 0.32)
    deform = bar.add_simple_deform(mode="twist", axis="z", angle_degrees=0, length=3.2,
                                   name="Twist - keyed angle")
    app.set_animation_settings({"frame_start": 0, "frame_end": 24, "frame_rate": 24})
    app.set_modifier_keyframe(bar, deform, "simple_deform_angle", 0, 0)
    app.set_modifier_keyframe(bar, deform, "simple_deform_angle", 24, 135)
    foot = app.create_cylinder("Foot", radius=1.04, depth=0.24, segments=48)
    pose(foot, z=0.12)
    paint(app, foot, "Graphite", [0.06, 0.07, 0.08], 0.3, 0.38)
    app.set_frame(18)
    bar.select()
    return bar, [0, 0, 1.7], [4.1, -5.8, 4.05]


def generate(binary, root, name, build):
    path = root / (name + ".ezee")
    image = root / (name + ".png")
    with Client(binary) as app:
        subject, target, camera = build(app)
        ground = app.create_plane("Studio floor", width=100, length=100)
        paint(app, ground, "Slate", [0.075, 0.091, 0.11], 0.0, 0.78)
        subject.select()
        settings = app.inspect()["render_settings"]
        settings.update(width=384, height=256, samples=12, seed=42)
        settings["camera"].update(position=camera, target=target, fov_degrees=31)
        settings['lights'] = [dict(name='Soft key', position=[-3,-4,6], intensity=230, color=[1,0.92,0.82]),
                              dict(name='Fill', position=[4,-2,4], intensity=125, color=[0.81,0.9,1]),
                              dict(name='Rim', position=[1,4,5], intensity=175, color=[1,0.94,0.84])]
        app.set_render_settings(settings)
        digest = app.inspect()["digest"]
        app.save(path)
    with Client(binary, project=path) as reopened:
        if reopened.inspect()["digest"] != digest:
            raise RuntimeError("saved sample changed on reopen")
        if name == 'twist-column' and reopened.evaluate(int(subject), frame=0)['mesh'] == reopened.evaluate(int(subject), frame=24)['mesh']:
            raise RuntimeError("animation has no effect on the evaluated mesh")
        reopened.render(image)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True, help='fresh directory for generated scenes and previews')
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    for name in ('studio-enclosure', 'twist-column'):
        for ext in ('.ezee', '.png'):
            if (args.output / (name + ext)).exists():
                parser.error('choose a directory without existing sample files')
    for name, build in [('studio-enclosure', enclosure), ('twist-column', twist)]:
        generate(args.binary.resolve(strict=True), args.output, name, build)
