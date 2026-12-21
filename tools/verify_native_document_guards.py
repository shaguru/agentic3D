"""Exercise native dirty Open/Close, cancel, failed save, Save and Discard on Windows.

Only newly generated projects inside a temporary directory are opened. The
editor bridge is read-only. UI Automation observes names and bounds; each
click, key chord and text edit is actual Windows input to the owned editor.
"""

from __future__ import annotations
import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from verify_profile_modeling_snapshot import Client, sample
from verify_native_os_input import (
    _windows_api,
    _find_process_window,
    _window_record,
    _process_record,
    _send_click,
    _INPUT,
    INPUT_KEYBOARD,
    KEYEVENTF_KEYUP,
)


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class Window:
    def __init__(self, proc, binary, hwnd, trace):
        self.proc, self.hwnd, self.trace = proc, hwnd, trace
        api = _windows_api()
        self.u, self.k = api["user32"], api["kernel32"]
        self.identity = _process_record(self.k, proc.pid)
        check(Path(self.identity["image_path"]) == binary, "unexpected editor image")
        self.u.WindowFromPoint.argtypes = [wintypes.POINT]
        self.u.WindowFromPoint.restype = wintypes.HWND
        self.u.GetAncestor.argtypes = [wintypes.HWND, wintypes.UINT]
        self.u.GetAncestor.restype = wintypes.HWND
        # The new editor normally owns focus. Never raise another process, type
        # into a background window, or displace one that took over mid-test.

    def guard(self):
        check(
            self.proc.poll() is None
            and _process_record(self.k, self.proc.pid) == self.identity
            and _window_record(self.u, self.hwnd)["is_foreground"],
            "foreground/identity guard stopped input",
        )

    def tree(self):
        rows = subprocess.check_output(
            [
                "powershell.exe",
                "-NoProfile",
                "-NonInteractive",
                "-File",
                str(Path(__file__).with_name("profile_modeling_uia.ps1")),
                "-Hwnd",
                str(self.hwnd),
            ],
            creationflags=subprocess.CREATE_NO_WINDOW,
            timeout=10,
        )
        return json.loads(rows.decode("utf-8-sig"))

    def node(self, name, role, *, prefix=False):
        deadline = time.monotonic() + 5
        while True:
            self.guard()
            nodes = [
                n
                for n in self.tree()
                if n["role"] == role
                and not n["off"]
                and (n["name"].startswith(name) if prefix else n["name"] == name)
            ]
            if len(nodes) == 1:
                return nodes[0]
            if len(nodes) > 1 or time.monotonic() >= deadline:
                raise RuntimeError(
                    f"{name!r} ({role}): expected one, found {len(nodes)}"
                )
            time.sleep(0.12)

    def click(self, row):
        self.guard()
        x, y, w, h = row["rect"]
        x, y = round(x + w / 2), round(y + h / 2)
        hit = self.u.WindowFromPoint(wintypes.POINT(x, y))
        check(
            row["enabled"] and hit and self.u.GetAncestor(hit, 2) == self.hwnd,
            "control is disabled or covered; input withheld",
        )
        self.guard()
        check(_send_click(self.u, x, y)["dispatch_ok"], "pointer packet failed")
        self.trace.append(["click", row["role"], row["name"]])
        time.sleep(0.18)

    def button(self, name):
        self.click(self.node(name, "Button"))

    def keys(self, vks, label, *, unicode=False):
        seq = (
            [(v, False) for v in vks] + [(v, True) for v in reversed(vks)]
            if not unicode
            else [(ord(c), up) for c in vks for up in (False, True)]
        )
        packets = (_INPUT * len(seq))()
        for p, (v, up) in zip(packets, seq):
            p.type = INPUT_KEYBOARD
            p.ki.dwFlags = (KEYEVENTF_KEYUP if up else 0) | (4 if unicode else 0)
            if unicode:
                p.ki.wScan = v
            else:
                p.ki.wVk = v
        self.guard()
        sent = self.u.SendInput(len(packets), packets, ctypes.sizeof(_INPUT))
        check(sent == len(packets), f"incomplete keyboard input: {label}")
        self.trace.append(["keyboard", label])
        time.sleep(0.2)

    def field(self, name, value):
        if name:
            row = self.node(name, "Edit")
        else:
            self.guard()
            named = [r for r in self.tree() if r["role"] == "Edit" and not r["off"]
                     and r["name"] == "Save current document to"]
            check(len(named) <= 1, "multiple named modal save fields")
            if named:
                row = named[0]
            else:  # Compatibility with release builds predating the named field.
                # AccessKit also exposes background edits while the egui modal is
                # open. Pick only the wide edit directly beneath its actual label,
                # between the dialog heading and its Save and continue button.
                caption = self.node("Save current document to:", "Text")
                save = self.node("Save and continue", "Button")
                cx, cy, _, ch = caption["rect"]
                candidates = [
                    r
                    for r in self.tree()
                    if r["role"] == "Edit"
                    and r["enabled"]
                    and not r["off"]
                    and abs(r["rect"][0] - cx) < 15
                    and cy + ch - 4 <= r["rect"][1] < save["rect"][1]
                    and r["rect"][2] >= 250
                ]
                check(len(candidates) == 1, "modal save field is missing or ambiguous")
                row = candidates[0]
        self.click(row)
        self.keys([0xA2, 0x41], "Ctrl+A")
        self.keys(str(value), f"type fixture path {value.name}", unicode=True)

    def modal(self, text):
        heading = self.node("Save changes?", "Text")["name"]
        message = self.node(text, "Text", prefix=True)["name"]
        buttons = [
            self.node(x, "Button")["name"]
            for x in ["Save and continue", "Discard and continue", "Cancel"]
        ]
        return {"heading": heading, "message": message, "buttons": buttons}


def run(binary, cli, out, preflight=False):
    check(os.name == "nt", "this runner requires Windows")
    out.mkdir(parents=True, exist_ok=False)
    report = {"platform": "windows", "status": "incomplete", "steps": {}, "input": []}
    steps = report["steps"]

    def headless(command, path):
        return json.loads(
            subprocess.check_output(
                [str(cli), command, str(path)],
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
        )

    with tempfile.TemporaryDirectory(prefix="ezee-document-guard-") as folder:
        root = Path(folder)
        source = root / "source.ezee"
        target = root / "target.ezee"
        settings = root / "settings.json"
        bridge = root / "bridge.json"
        obstruction = root / "not-a-directory"
        obstruction.write_bytes(b"fixture sentinel")
        settings.write_text(
            json.dumps(
                {
                    "schema_version": 1,
                    "keymap_preset": "max",
                    "autosave_enabled": False,
                    "autosave_interval_seconds": 30,
                }
            )
        )
        a = headless("new", source)
        b = headless("new", target)
        source_sha = sha(source)
        target_sha = sha(target)
        check(a["project_id"] != b["project_id"], "fixtures must be independent")
        if preflight:
            # Does not launch an editor or send input; prove the independently
            # identifiable documents and deterministic I/O fault before live UI.
            check(
                headless("inspect", source)["project_id"] == a["project_id"]
                and headless("inspect", target)["project_id"] == b["project_id"],
                "reopen fixture identity mismatch",
            )
            fault = subprocess.run(
                [str(cli), "new", str(obstruction / "fail.ezee")],
                capture_output=True,
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
            check(
                fault.returncode != 0
                and b"io_error" in fault.stderr
                and sha(source) == source_sha
                and sha(target) == target_sha
                and obstruction.read_bytes() == b"fixture sentinel",
                "disk fault did not fail safely with io_error",
            )
            report.update(
                {
                    "status": "fixture-preflight-only",
                    "editor_sha256": sha(binary),
                    "source_id": a["project_id"],
                    "target_id": b["project_id"],
                    "source_sha256": source_sha,
                    "target_sha256": target_sha,
                    "invalid_path_exit": fault.returncode,
                    "invalid_path_error": "io_error",
                    "native_ui_observed": False,
                }
            )
            (out / "report.json").write_text(
                json.dumps(report, indent=2) + "\n", encoding="utf-8"
            )
            print("Fixture preflight passed; no editor launched or input sent.")
            return
        api = _windows_api()
        # Windows may leave a programmatically opened editor behind its launcher.
        # One activation is allowed at startup only if the foreground did not
        # switch to a third window in the meantime. During the actual test we
        # never raise the window: each actual input still requires this HWND.
        launch_foreground = api["user32"].GetForegroundWindow()
        proc = subprocess.Popen(
            [
                str(binary),
                "--project",
                str(source),
                "--settings",
                str(settings),
                "--agent-bridge",
                str(bridge),
            ],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        try:
            deadline = time.monotonic() + 25
            hwnd = 0
            while time.monotonic() < deadline and proc.poll() is None:
                hwnd = _find_process_window(api["user32"], proc.pid)
                if hwnd and bridge.is_file():
                    break
                time.sleep(0.1)
            check(hwnd and bridge.is_file(), "no editor window or bridge")
            w = Window(proc, binary, hwnd, report["input"])
            now_front = api["user32"].GetForegroundWindow()
            if now_front != hwnd and now_front == launch_foreground:
                api["user32"].SetForegroundWindow(hwnd)
            start = sample(binary, proc.pid, bridge, False)
            report.update({k: start[k] for k in ("pid", "hwnd", "editor_sha256")})
            report["source_id"] = a["project_id"]
            report["target_id"] = b["project_id"]
            report["source_sha256_before"] = source_sha
            report["target_sha256_before"] = target_sha
            with Client(bridge=bridge) as live:

                def read():
                    s = live.inspect()
                    j = live.command_log()
                    check(
                        s["revision"] == j["final_revision"]
                        and s["digest"] == j["final_digest"],
                        "scene changed across reads",
                    )
                    e = s["editor"]
                    return {
                        "project_id": s["project_id"],
                        "revision": s["revision"],
                        "digest": s["digest"],
                        "object_count": s["object_count"],
                        "dirty": e["dirty"],
                        "pending": e["pending_document_action"],
                        "journal_sha256": hashlib.sha256(
                            json.dumps(j["entries"], sort_keys=True).encode()
                        ).hexdigest(),
                    }

                def expect(label, identity, dirty, pending, original=None):
                    s = read()
                    check(
                        (s["project_id"], s["dirty"], s["pending"])
                        == (identity, dirty, pending),
                        f"unexpected state at {label}: {s}",
                    )
                    if original is not None:
                        check(
                            all(
                                s[k] == original[k]
                                for k in [
                                    "revision",
                                    "digest",
                                    "object_count",
                                    "journal_sha256",
                                ]
                            ),
                            f"document/history changed at {label}",
                        )
                    steps[label] = s
                    return s

                def open_target(p):
                    w.field("Project file path", p)
                    w.button("Open project")

                expect("start", a["project_id"], False, False)
                w.button("Duplicate selected object")
                dirty = expect("original_dirty", a["project_id"], True, False)
                check(
                    dirty["object_count"] == 2,
                    "duplicate did not create the second object",
                )
                open_target(target)
                steps["open_modal"] = w.modal("Opening " + str(target))
                expect("open_blocked", a["project_id"], True, True, dirty)
                w.button("Cancel")
                expect("cancel_open", a["project_id"], True, False, dirty)
                w.button("Open project")
                w.modal("Opening " + str(target))
                w.field("", target)
                w.button("Save and continue")
                steps["same_target_refusal"] = w.node(
                    "Choose a save path different from the file being opened", "Text"
                )["name"]
                expect("target_not_replaced", a["project_id"], True, True, dirty)
                w.field("", obstruction / "fail.ezee")
                w.button("Save and continue")
                steps["failed_save_message"] = w.node(
                    "Save failed; changes remain open:", "Text", prefix=True
                )["name"]
                expect("write_failed", a["project_id"], True, True, dirty)
                check(
                    sha(source) == source_sha
                    and sha(target) == target_sha
                    and obstruction.read_bytes() == b"fixture sentinel",
                    "a failed guard modified disk",
                )
                w.field("", source)
                w.button("Save and continue")
                target_open = expect("saved_then_opened", b["project_id"], False, False)
                saved = headless("inspect", source)
                check(
                    saved["project_id"] == a["project_id"]
                    and saved["digest"] == dirty["digest"]
                    and target_open["digest"] == b["digest"]
                    and sha(target) == target_sha,
                    "Save and continue failed to persist original or preserve queued target",
                )
                report["source_sha256_after_save"] = sha(source)
                w.button("Duplicate selected object")
                expect("target_dirty", b["project_id"], True, False)
                open_target(source)
                w.modal("Opening " + str(source))
                w.button("Discard and continue")
                reopened = expect("discard_then_open", a["project_id"], False, False)
                check(
                    reopened["digest"] == dirty["digest"] and sha(target) == target_sha,
                    "discard saved or reopened wrong content",
                )
                w.button("Duplicate selected object")
                last = expect("dirty_before_close", a["project_id"], True, False)
                w.keys([0xA4, 0x73], "Alt+F4")
                steps["close_modal"] = w.modal(
                    "The current document has unsaved changes."
                )
                expect("close_blocked", a["project_id"], True, True, last)
                w.keys([0x1B], "Escape")
                expect("cancel_close_keyboard", a["project_id"], True, False, last)
                w.keys([0xA4, 0x73], "Alt+F4")
                w.modal("The current document has unsaved changes.")
                w.button("Discard and continue")
            check(proc.wait(timeout=12) == 0, "close did not exit normally")
            check(
                not bridge.exists()
                and sha(source) == report["source_sha256_after_save"]
                and sha(target) == target_sha,
                "close did not preserve files or remove bridge",
            )
            report["target_sha256_after"] = sha(target)
            report["status"] = "passed"
        except Exception as exc:
            report["failure"] = str(exc)
            raise
        finally:
            # Preserve evidence but do not publish temporary directory paths.
            clean = json.dumps(report, indent=2).replace(
                str(root).replace("\\", "\\\\"), "<fixture>"
            )
            (out / "report.json").write_text(clean + "\n", encoding="utf-8")
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)
    print(
        "PASS: dirty Open/Close, Cancel, refused overwrite, failed write, Save and Discard; "
        + str(out / "report.json")
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--cli", required=True, type=Path)
    p.add_argument("--output", required=True, type=Path)
    p.add_argument(
        "--preflight",
        action="store_true",
        help="validate the disposable documents and I/O failure without opening the editor",
    )
    args = p.parse_args()
    run(
        args.binary.resolve(strict=True),
        args.cli.resolve(strict=True),
        args.output,
        args.preflight,
    )
