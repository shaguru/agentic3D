"""Read-only sampler for a native modeling test. Never injects input or edits a scene.

Launch the editor with isolated --settings and --agent-bridge paths. Capture a
fresh JSON sample before/during/after each edit and Undo. --expect-pid and
--binary bind each sample to a specific editor; --journal also retains the
commands needed to audit inverse transactions. Preview text must come from a
separate visual observation; the bridge only reports committed source data.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python"))
from ezee import Client
from verify_native_os_input import (
    _find_process_window,
    _process_record,
    _window_record,
    _windows_api,
)


def sample(binary: Path, pid: int, bridge: Path, journal: bool) -> dict:
    if os.name != "nt":
        raise ValueError("requires a Windows desktop")
    api = _windows_api()
    user32 = api["user32"]
    process = _process_record(api["kernel32"], pid)
    if Path(process["image_path"]).resolve() != binary.resolve(strict=True):
        raise ValueError("test PID does not match the requested editor binary")
    hwnd = _find_process_window(user32, pid)

    def guard():
        w = _window_record(user32, hwnd)
        if not hwnd or w["process_id"] != pid or not w["visible"]:
            raise ValueError("test PID does not own a visible editor window")

    guard()
    # Check the descriptor listener belongs to this editor, not another instance
    # of the same executable. Never output descriptor contents or access tokens.
    import subprocess

    port = json.loads(bridge.read_text(encoding="utf-8"))["port"]
    if type(port) is not int or not 1 <= port <= 65535:
        raise ValueError("invalid bridge port")
    rows = subprocess.check_output(
        ["netstat.exe", "-ano", "-p", "tcp"], text=True
    ).splitlines()
    if not any(
        len(c) == 5
        and c[1] == f"127.0.0.1:{port}"
        and c[2] == "0.0.0.0:0"
        and c[4] == str(pid)
        for c in (r.split() for r in rows)
    ):
        raise ValueError("descriptor port is not listening under the expected PID")
    with Client(bridge=bridge) as app:
        scene = app.inspect()
        mesh = next(o["mesh"] for o in scene["objects"] if o["id"] == 1)
        report = {
            "project_id": scene["project_id"],
            "pid": pid,
            "hwnd": hwnd,
            "foreground_at_read": _window_record(user32, hwnd)["is_foreground"],
            "snapshot": {
                "revision": scene["revision"],
                "digest": scene["digest"],
                "vertices": mesh["vertices"],
                "faces": mesh["faces"],
                "selection": scene["selection"],
            },
        }
        if journal:
            log = app.command_log()
            if (log["final_revision"], log["final_digest"]) != (
                scene["revision"],
                scene["digest"],
            ):
                raise ValueError("document changed while sampling the journal")
            report["native_entries"] = log["entries"]
    guard()
    if _process_record(api["kernel32"], pid) != process:
        raise ValueError("test process identity changed")
    with binary.open("rb") as stream:
        h = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1048576), b""):
            h.update(chunk)
        report["editor_sha256"] = h.hexdigest()
    return report


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary", required=True, type=Path)
    p.add_argument("--expect-pid", required=True, type=int)
    p.add_argument("--bridge", required=True, type=Path)
    p.add_argument("--journal", action="store_true")
    p.add_argument("--output", required=True, type=Path)
    a = p.parse_args()
    result = sample(a.binary, a.expect_pid, a.bridge, a.journal)
    with a.output.open("x", encoding="utf-8") as f:
        json.dump(result, f, indent=2)
        f.write("\n")
    print(json.dumps(result["snapshot"]))


if __name__ == "__main__":
    main()
