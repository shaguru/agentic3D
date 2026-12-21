"""Run the four-tool native fixture in a new Windows editor, then undo it.

Requires an interactive, unlocked desktop. Closes only the new test process.
Refuses to send input if the editor loses the foreground or a requested click
is covered by a different window. The bridge observes and never writes.
"""

from __future__ import annotations
import argparse
import ctypes
from ctypes import wintypes
import json
from pathlib import Path
import subprocess
import tempfile
import time

import profile_modeling_oracle as oracle
from verify_profile_modeling_snapshot import sample
from verify_native_os_input import (
    _find_process_window,
    _INPUT,
    INPUT_KEYBOARD,
    KEYEVENTF_KEYUP,
    _process_record,
    _send_click,
    _send_key,
    _window_record,
    _windows_api,
)


def write(path, data):
    with path.open("x", encoding="utf-8") as f:
        json.dump(data, f, indent=2)
        f.write("\n")


def run(binary, profile, out):
    out.mkdir(parents=True, exist_ok=False)
    report = {
        "profile": profile,
        "steps": [],
        "undos": [],
        "input": [],
        "status": "incomplete",
    }
    api = _windows_api()
    u = api["user32"]
    u.WindowFromPoint.argtypes = [wintypes.POINT]
    u.WindowFromPoint.restype = wintypes.HWND
    u.GetAncestor.argtypes = [wintypes.HWND, wintypes.UINT]
    u.GetAncestor.restype = wintypes.HWND
    with tempfile.TemporaryDirectory(prefix="ezee-profile-native-") as d:
        temp = Path(d)
        bridge = temp / "bridge.json"
        settings = temp / "settings.json"
        write(
            settings,
            {
                "schema_version": 1,
                "keymap_preset": profile,
                "autosave_enabled": False,
                "autosave_interval_seconds": 30,
            },
        )
        proc = subprocess.Popen(
            [str(binary), "--settings", str(settings), "--agent-bridge", str(bridge)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        try:
            deadline = time.monotonic() + 25
            hwnd = 0
            while time.monotonic() < deadline and proc.poll() is None:
                hwnd = _find_process_window(u, proc.pid)
                if hwnd and bridge.is_file():
                    break
                time.sleep(0.1)
            if not hwnd:
                raise RuntimeError("no visible fixture window")
            ident = _process_record(api["kernel32"], proc.pid)
            if Path(ident["image_path"]) != binary:
                raise RuntimeError("incorrect process image")
            u.SetForegroundWindow(hwnd)

            def guard():
                # Withhold input during transient foreign overlays. Never raise
                # or interact with another window; wait for this editor to
                # regain the foreground naturally, or terminate this fixture.
                until = time.monotonic() + 20
                while (
                    proc.poll() is None
                    and not _window_record(u, hwnd)["is_foreground"]
                    and time.monotonic() < until
                ):
                    time.sleep(0.2)
                if (
                    proc.poll() is not None
                    or not _window_record(u, hwnd)["is_foreground"]
                    or _process_record(api["kernel32"], proc.pid) != ident
                ):
                    raise RuntimeError(
                        "test window lost foreground or process identity; input withheld"
                    )

            def tree():
                data = subprocess.check_output(
                    [
                        "powershell.exe",
                        "-NoProfile",
                        "-NonInteractive",
                        "-File",
                        str(Path(__file__).with_name("profile_modeling_uia.ps1")),
                        "-Hwnd",
                        str(hwnd),
                    ],
                    creationflags=subprocess.CREATE_NO_WINDOW,
                    timeout=10,
                )
                return json.loads(data.decode("utf-8-sig"))

            def find(name, role=None):
                deadline = time.monotonic() + 6
                while True:
                    guard()
                    rows = [
                        r
                        for r in tree()
                        if r["name"] == name
                        and (role is None or r["role"] == role)
                        and not r["off"]
                    ]
                    if len(rows) == 1:
                        return rows[0]
                    if len(rows) > 1 or time.monotonic() >= deadline:
                        raise RuntimeError(
                            f"expected exactly one {role} {name!r}, found {len(rows)}"
                        )
                    time.sleep(0.15)

            def send(kind, label, callback):
                guard()
                result = callback()
                if not result["dispatch_ok"]:
                    raise RuntimeError(f"{label}: incomplete OS input")
                report["input"].append({"kind": kind, "label": label, **result})
                time.sleep(0.23)

            def click(row, fx=0.5, fy=0.5):
                if not row["enabled"]:
                    raise RuntimeError(f"disabled control: {row['name']}")
                x, y, w, h = row["rect"]
                x = round(x + w * fx)
                y = round(y + h * fy)
                guard()
                hit = u.WindowFromPoint(wintypes.POINT(x, y))
                if not hit or u.GetAncestor(hit, 2) != hwnd:
                    raise RuntimeError(
                        "point is covered by another window; click withheld"
                    )
                send(
                    "click",
                    row["name"] or "cube viewport",
                    lambda: _send_click(u, x, y),
                )

            def key(k):
                send("key", k, lambda: _send_key(u, k))

            def viewport(fx, fy):
                c = [
                    r
                    for r in tree()
                    if r["role"] == "Custom"
                    and not r["name"]
                    and r["rect"][2] > 500
                    and r["rect"][3] > 260
                    and not r["off"]
                ]
                if len(c) != 1:
                    raise RuntimeError("expected one visible modeling viewport")
                click(c[0], fx, fy)

            def snap(log=False):
                return sample(binary, proc.pid, bridge, log)

            def selected(s, field, items):
                if s["selection"][field] != items:
                    raise RuntimeError(f'wrong {field}: {s["selection"][field]}')

            def observe_apply(cmd, control, preview_text):
                label = oracle.OPERATIONS[cmd]
                before = snap()["snapshot"]
                control()
                find(label, "Text")
                find(preview_text, "Text")
                preview = snap()["snapshot"]
                if preview != before:
                    raise RuntimeError("preview modified committed document")
                click(find("Apply modeling operation", "Button"))
                after = snap()["snapshot"]
                report["steps"].append(
                    {
                        "command": cmd,
                        "before": before,
                        "preview": {
                            "source": "windows-uia",
                            "label": label,
                            "text": preview_text,
                            "revision": preview["revision"],
                            "digest": preview["digest"],
                        },
                        "after": after,
                    }
                )
                if after["revision"] != before["revision"] + 1:
                    raise RuntimeError("Apply did not make exactly one transaction")

            guard()
            start = snap()
            report.update(
                {k: start[k] for k in ["project_id", "pid", "hwnd", "editor_sha256"]}
            )
            report["start"] = start["snapshot"]
            report["profile_observed"] = find(
                "Keymap: " + oracle.PROFILES[profile], "Text"
            )["name"][8:]
            click(find("Edge", "Button"))
            viewport(0.503, 0.59)
            selected(snap()["snapshot"], "edges", [{"from": 2, "to": 6}])
            observe_apply(
                "mesh.bevel_edges",
                lambda: key("ctrl+b"),
                "Preview: 16 vertices / 10 faces",
            )
            viewport(0.495, 0.35)
            selected(snap()["snapshot"], "faces", [47])
            observe_apply(
                "mesh.extrude",
                lambda: key("e" if profile == "blender" else "ctrl+e")
                if profile != "max"
                else click(find("Extrude selected faces", "Button")),
                "Preview: 24 vertices / 18 faces",
            )
            selected(snap()["snapshot"], "faces", [67])

            def inset():
                if profile == "blender":
                    key("i")
                else:
                    click(find("Inset selected faces", "Button"))
                click(find("Inset amount in meters"))
                guard()
                # Insert the complete text in a single SendInput call and accept
                # it in the field before moving the mouse. This avoids observing
                # transient, partially entered values across multiple UI frames.
                text = "0.0152"
                events = (_INPUT * (2 * len(text)))()
                for i, ch in enumerate(text):
                    for j, flag in enumerate([0, KEYEVENTF_KEYUP]):
                        packet = events[2 * i + j]
                        packet.type = INPUT_KEYBOARD
                        packet.ki.wScan = ord(ch)
                        packet.ki.dwFlags = 0x0004 | flag  # KEYEVENTF_UNICODE
                guard()
                if u.SendInput(len(events), events, ctypes.sizeof(_INPUT)) != len(
                    events
                ):
                    raise RuntimeError("incomplete numeric text input")
                time.sleep(0.2)
                key("enter")
                report["input"].append(
                    {
                        "kind": "number",
                        "label": "Inset amount in meters",
                        "value": "0.0152",
                    }
                )
                time.sleep(0.2)

            observe_apply("mesh.inset", inset, "Preview: 32 vertices / 26 faces")
            click(find("Edge", "Button"))
            viewport(0.353, 0.50)
            selected(snap()["snapshot"], "edges", [{"from": 1, "to": 5}])
            observe_apply(
                "mesh.loop_cut",
                lambda: key("ctrl+r"),
                "Preview: 40 vertices / 34 faces",
            )
            journal = snap(True)["native_entries"]
            names = [e["operation"]["commands"][0]["command"] for e in journal[1:]]
            for name in reversed(names):
                click(find("Undo " + name, "Button"))
                report["undos"].append({"command": name, "after": snap()["snapshot"]})
            final = snap(True)
            report["final"] = final["snapshot"]
            report["native_entries"] = final["native_entries"]
            oracle.verify_run(report)
            expected = (
                "7ae15481dec9453764d7c5561071525646963cf6b127b6d75fccfd896f3cfda0"
            )
            if report["steps"][-1]["after"]["digest"] != expected:
                raise RuntimeError(
                    "final geometry differs from the documented four-tool recipe"
                )
            report["status"] = "passed"
        except Exception as e:
            report["failure"] = str(e)
            raise
        finally:
            write(out / "report.json", report)
            # This is an owned throwaway process with a generated document. Do
            # not send Close to a title match or touch another editor instance.
            if proc.poll() is None:
                proc.terminate()
            proc.wait(timeout=10)
    print(json.dumps(oracle.verify_run(report)))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--profile", required=True, choices=oracle.PROFILES)
    p.add_argument("--output", required=True, type=Path)
    a = p.parse_args()
    run(a.binary.resolve(strict=True), a.profile, a.output)
