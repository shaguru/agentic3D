"""Regression tests for the separate native Windows input evidence tool."""
from __future__ import annotations

import ctypes
from ctypes import wintypes
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "verify_native_os_input.py"
SPEC = importlib.util.spec_from_file_location("ezee_native_input_test_tool", TOOL)
assert SPEC is not None and SPEC.loader is not None
NATIVE_INPUT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(NATIVE_INPUT)


class NativeOsInputToolTests(unittest.TestCase):
    @staticmethod
    def foreground_api() -> mock.Mock:
        user32 = mock.Mock()
        user32.FindWindowW.return_value = 3
        user32.IsWindowVisible.return_value = True
        user32.GetForegroundWindow.return_value = 3
        user32.SetForegroundWindow.return_value = True
        user32.GetWindowRect.return_value = False

        def owner(_hwnd, pointer):
            ctypes.cast(pointer, ctypes.POINTER(wintypes.DWORD)).contents.value = 42
            return 1

        user32.GetWindowThreadProcessId.side_effect = owner
        return user32

    def test_preflight_emits_open_gate_without_dispatching_input(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "preflight.json"
            result = subprocess.run(
                [sys.executable, str(TOOL), "--output", str(output)],
                cwd=ROOT, check=True, capture_output=True, text=True,
            )
            self.assertEqual(result.returncode, 0)
            report = json.loads(output.read_text(encoding="utf-8"))
        self.assertEqual(report["schema_version"], 1)
        self.assertEqual(report["launch"]["requested"], False)
        self.assertEqual(report["events"], [])
        self.assertFalse(report["native_os_input_verified"])
        self.assertEqual(report["gate"], "open")
        self.assertIn("Dispatch success does not prove", report["semantic_observation"]["note"])

    def test_read_only_window_diagnostic_is_portable_and_sends_no_input(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "diagnostic.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output), "--diagnose-window",
            ])
            with mock.patch.object(NATIVE_INPUT.os, "name", "posix"), mock.patch.object(
                NATIVE_INPUT, "_windows_api") as windows_api:
                self.assertEqual(NATIVE_INPUT.run(args), 0)
                windows_api.assert_not_called()
            report = json.loads(output.read_text(encoding="utf-8"))
        diagnostic = report["window_diagnostics"]
        self.assertEqual(diagnostic["mode"], "read-only-window-diagnostics")
        self.assertEqual(diagnostic["status"], "windows-unavailable")
        self.assertEqual(diagnostic["observation_channel"]["window_capture"]["status"], "not-attempted")
        self.assertEqual(diagnostic["observation_channel"]["screen_reader"]["status"], "not-attempted")
        self.assertEqual(diagnostic["observation_channel"]["focus_semantics"]["status"], "not-attempted")
        self.assertFalse(report["native_os_input_verified"])
        self.assertEqual(report["events"], [])

    def test_external_observation_channel_retains_capture_limitations_with_hash(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "channel.json"
            value = {
                "schema_version": 1,
                "observed_by": "capture-reviewer",
                "observed_utc": "2026-11-10T01:02:03Z",
                "target": {"hwnd": 3, "process_id": 42},
                "window_capture": {
                    "status": "timed-out", "provider": "desktop-capture-v1",
                    "detail": "capture timed out after 10 seconds",
                },
                "accessibility_tree": {
                    "status": "chrome-only", "provider": "uia-inspector-v2",
                    "detail": "only window chrome was exposed",
                },
                "screen_reader": {
                    "status": "speech-observed", "provider": "nvda-review-v1",
                    "detail": "focused control name and state were spoken",
                    "utterances": ["Workspace layout, combo box, Modeling", "Save workspace, button"],
                },
                "focus_semantics": {
                    "status": "controls-observed", "provider": "uia-focus-v1",
                    "detail": "focus was recorded before and after one Tab step",
                    "transitions": [
                        {"phase": "before", "name": "Workspace layout", "role": "combo box",
                         "value": "Modeling", "state": "focused", "event_sequence": 0},
                        {"phase": "after", "name": "Save workspace", "role": "button",
                         "state": "focused", "event_sequence": 1},
                    ],
                },
            }
            path.write_text(json.dumps(value), encoding="utf-8")
            expected_hash = hashlib.sha256(path.read_bytes()).hexdigest()
            channel = NATIVE_INPUT._observation_channel(path)
        self.assertEqual(channel["status"], "external-unqualified-observation")
        self.assertEqual(channel["window_capture"]["status"], "timed-out")
        self.assertEqual(channel["accessibility_tree"]["status"], "chrome-only")
        self.assertEqual(channel["screen_reader"]["status"], "speech-observed")
        self.assertEqual(channel["screen_reader"]["utterances"], [
            "Workspace layout, combo box, Modeling", "Save workspace, button"
        ])
        self.assertEqual(channel["focus_semantics"]["status"], "controls-observed")
        self.assertEqual(channel["focus_semantics"]["transitions"][1]["name"], "Save workspace")
        self.assertEqual(channel["source_sha256"], expected_hash)

    def test_focus_semantics_requires_bounded_transition_evidence(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "channel.json"
            base = {
                "schema_version": 1,
                "observed_by": "focus-reviewer",
                "observed_utc": "2026-11-10T01:02:03Z",
                "target": {"hwnd": 3, "process_id": 42},
                "window_capture": {"status": "not-attempted"},
                "accessibility_tree": {"status": "not-attempted"},
                "screen_reader": {"status": "not-attempted"},
                "focus_semantics": {
                    "status": "controls-observed", "provider": "uia-focus-v1",
                    "detail": "focus was observed",
                },
            }
            path.write_text(json.dumps(base), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "1-64 bounded transitions"):
                NATIVE_INPUT._observation_channel(path)
            base["focus_semantics"]["transitions"] = [
                {"phase": "before", "name": "", "role": "button"},
            ]
            path.write_text(json.dumps(base), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "bounded name"):
                NATIVE_INPUT._observation_channel(path)
            base["focus_semantics"]["transitions"] = [
                {"phase": "before", "name": "Save", "role": "button", "event_sequence": -1},
            ]
            path.write_text(json.dumps(base), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "nonnegative"):
                NATIVE_INPUT._observation_channel(path)

    def test_screen_reader_observation_requires_bounded_speech_evidence(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "channel.json"
            base = {
                "schema_version": 1,
                "observed_by": "reader-reviewer",
                "observed_utc": "2026-11-10T01:02:03Z",
                "target": {"hwnd": 3, "process_id": 42},
                "window_capture": {"status": "not-attempted"},
                "accessibility_tree": {"status": "not-attempted"},
                "screen_reader": {
                    "status": "speech-observed", "provider": "nvda-review-v1",
                    "detail": "speech was captured",
                },
            }
            path.write_text(json.dumps(base), encoding="utf-8")
            with self.assertRaises(ValueError):
                NATIVE_INPUT._observation_channel(path)
            base["screen_reader"]["utterances"] = ["Workspace layout, combo box, Modeling"]
            path.write_text(json.dumps(base), encoding="utf-8")
            retained = NATIVE_INPUT._observation_channel(path)
        self.assertEqual(retained["screen_reader"]["utterances"], [
            "Workspace layout, combo box, Modeling"
        ])
        self.assertIn("screen-reader gate is promoted", retained["boundary"])

    def test_windows_diagnostic_binds_target_process_geometry_and_binary_without_input(self) -> None:
        user32 = mock.Mock()
        user32.FindWindowW.return_value = 3
        user32.GetForegroundWindow.return_value = 3
        user32.IsWindowVisible.return_value = True
        user32.GetDpiForWindow.return_value = 144
        user32.MonitorFromWindow.return_value = 9
        user32.GetSystemMetrics.side_effect = {
            0: 2560, 1: 1440, 76: -1920, 77: 0, 78: 4480, 79: 1440, 80: 2,
        }.get

        def owner(_hwnd, pointer):
            ctypes.cast(pointer, ctypes.POINTER(wintypes.DWORD)).contents.value = 42
            return 1

        def window_rect(_hwnd, pointer):
            rect = ctypes.cast(pointer, ctypes.POINTER(wintypes.RECT)).contents
            rect.left, rect.top, rect.right, rect.bottom = 100, 120, 1380, 1020
            return True

        def client_rect(_hwnd, pointer):
            rect = ctypes.cast(pointer, ctypes.POINTER(wintypes.RECT)).contents
            rect.left, rect.top, rect.right, rect.bottom = 0, 0, 1264, 864
            return True

        def client_to_screen(_hwnd, pointer):
            point = ctypes.cast(pointer, ctypes.POINTER(NATIVE_INPUT._POINT)).contents
            point.x += 100
            point.y += 120
            return True

        def monitor_info(_monitor, pointer):
            info = ctypes.cast(pointer, ctypes.POINTER(NATIVE_INPUT._MONITORINFO)).contents
            info.rcMonitor.left, info.rcMonitor.top = -1920, 0
            info.rcMonitor.right, info.rcMonitor.bottom = 0, 1080
            info.rcWork.left, info.rcWork.top = -1920, 0
            info.rcWork.right, info.rcWork.bottom = 0, 1040
            info.dwFlags = 1
            return True

        user32.GetWindowThreadProcessId.side_effect = owner
        user32.GetWindowRect.side_effect = window_rect
        user32.GetClientRect.side_effect = client_rect
        user32.ClientToScreen.side_effect = client_to_screen
        user32.GetMonitorInfoW.side_effect = monitor_info
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            binary = root / "ezee-app.exe"
            binary.write_bytes(b"diagnostic binary")
            output = root / "diagnostic.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output), "--diagnose-window", "--binary", str(binary),
            ])
            identity = {"creation_time": 123, "image_path": str(binary.resolve())}
            with mock.patch.object(NATIVE_INPUT.os, "name", "nt"), mock.patch.object(
                NATIVE_INPUT, "_windows_api", return_value={"user32": user32, "kernel32": mock.Mock()},
            ), mock.patch.object(NATIVE_INPUT, "_process_record", return_value=identity):
                self.assertEqual(NATIVE_INPUT.run(args), 0)
            report = json.loads(output.read_text(encoding="utf-8"))
        diagnostic = report["window_diagnostics"]
        self.assertEqual(diagnostic["status"], "window-found")
        self.assertEqual(diagnostic["target_window"]["hwnd"], 3)
        self.assertEqual(diagnostic["target_window"]["client_screen_rect"], [100, 120, 1364, 984])
        self.assertEqual(diagnostic["target_window"]["dpi"], 144)
        self.assertEqual(diagnostic["display"]["monitor_count"], 2)
        self.assertTrue(diagnostic["target_matches_expected_binary"])
        user32.SendInput.assert_not_called()

    def test_send_input_with_no_foreground_window_does_not_claim_acceptance(self) -> None:
        user32 = mock.Mock()
        user32.FindWindowW.return_value = 3
        user32.IsWindowVisible.return_value = True
        user32.GetForegroundWindow.return_value = 7
        user32.SetForegroundWindow.return_value = False
        user32.GetWindowRect.return_value = False
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "input.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output), "--send-input", "--key", "esc",
            ])
            with mock.patch.object(NATIVE_INPUT.os, "name", "nt"), mock.patch.object(
                NATIVE_INPUT, "_windows_api", return_value={"user32": user32},
            ):
                self.assertEqual(NATIVE_INPUT.run(args), 0)
            report = json.loads(output.read_text(encoding="utf-8"))
        user32.SendInput.assert_not_called()
        self.assertEqual(report["events"], [])
        self.assertFalse(report["native_os_input_verified"])
        self.assertEqual(report["gate"], "open")
        self.assertIn("input was withheld", report["gate_reason"])

    def test_win32_keyboard_packets_use_full_input_union(self) -> None:
        expected_size = 40 if ctypes.sizeof(ctypes.c_void_p) == 8 else 28
        self.assertEqual(ctypes.sizeof(NATIVE_INPUT._INPUT), expected_size)
        packets = []

        def send_input(count, pointer, size):
            packet = ctypes.cast(pointer, ctypes.POINTER(NATIVE_INPUT._INPUT)).contents
            packets.append((count, size, packet.type, packet.ki.wVk, packet.ki.dwFlags))
            return 1

        user32 = mock.Mock()
        user32.SendInput.side_effect = send_input
        result = NATIVE_INPUT._send_key(user32, "esc")
        self.assertTrue(result["dispatch_ok"])
        self.assertEqual(packets, [(1, expected_size, 1, 0x1B, 0),
                                   (1, expected_size, 1, 0x1B, 2)])
        user32.SendInput.return_value = 0
        user32.SendInput.side_effect = None
        self.assertFalse(NATIVE_INPUT._send_key(user32, "esc")["dispatch_ok"])

    def test_modifier_keyboard_packets_are_balanced_and_parser_keeps_the_chord(self) -> None:
        expected_size = 40 if ctypes.sizeof(ctypes.c_void_p) == 8 else 28
        packets = []

        def send_input(count, pointer, size):
            packet = ctypes.cast(pointer, ctypes.POINTER(NATIVE_INPUT._INPUT)).contents
            packets.append((count, size, packet.type, packet.ki.wVk, packet.ki.dwFlags))
            return 1

        user32 = mock.Mock()
        user32.SendInput.side_effect = send_input
        result = NATIVE_INPUT._send_key(user32, "shift+tab")
        self.assertTrue(result["dispatch_ok"])
        self.assertEqual(result["modifiers"], ["shift"])
        self.assertEqual(
            packets,
            [
                (1, expected_size, 1, NATIVE_INPUT.MODIFIER_VK["shift"], 0),
                (1, expected_size, 1, NATIVE_INPUT.VK["tab"], 0),
                (1, expected_size, 1, NATIVE_INPUT.VK["tab"], 2),
                (1, expected_size, 1, NATIVE_INPUT.MODIFIER_VK["shift"], 2),
            ],
        )
        parser = NATIVE_INPUT.build_parser()
        args = parser.parse_args(["--output", "chord.json", "--key", "shift+tab"])
        self.assertEqual(args.input_events, [{"kind": "key", "key": "shift+tab"}])
        for invalid in ["shift+shift+tab", "ctrl", "ctrl+", "tab+shift", "ctrl+unknown"]:
            with self.subTest(invalid=invalid), mock.patch("sys.stderr"), self.assertRaises(SystemExit):
                parser.parse_args(["--output", "chord.json", "--key", invalid])

    def test_partial_chord_failure_releases_accepted_modifier_and_stays_failed(self) -> None:
        packets = []

        def send_input(_count, pointer, _size):
            packet = ctypes.cast(pointer, ctypes.POINTER(NATIVE_INPUT._INPUT)).contents
            packets.append((packet.ki.wVk, packet.ki.dwFlags))
            # Shift down succeeds, Tab down fails. The helper must still send
            # Shift-up cleanup and must never report a successful chord.
            return 1 if len(packets) == 1 or (len(packets) == 3 and packet.ki.dwFlags == 2) else 0

        user32 = mock.Mock()
        user32.SendInput.side_effect = send_input
        result = NATIVE_INPUT._send_key(user32, "shift+tab")
        self.assertFalse(result["dispatch_ok"])
        self.assertEqual(packets, [
            (NATIVE_INPUT.MODIFIER_VK["shift"], 0),
            (NATIVE_INPUT.VK["tab"], 0),
            (NATIVE_INPUT.MODIFIER_VK["shift"], 2),
        ])
        self.assertEqual(result["cleanup"], [{
            "key": "shift",
            "virtual_key": NATIVE_INPUT.MODIFIER_VK["shift"],
            "sent": 1,
        }])

    def test_second_modifier_failure_releases_only_accepted_keys_without_main_action(self) -> None:
        user32 = mock.Mock()
        with mock.patch.object(NATIVE_INPUT, "_key_input", side_effect=[1, 0, 1]) as send:
            result = NATIVE_INPUT._send_key(user32, "ctrl+shift+tab")
        self.assertFalse(result["dispatch_ok"])
        self.assertEqual(send.call_args_list, [
            mock.call(user32, NATIVE_INPUT.MODIFIER_VK["ctrl"], False),
            mock.call(user32, NATIVE_INPUT.MODIFIER_VK["shift"], False),
            mock.call(user32, NATIVE_INPUT.MODIFIER_VK["ctrl"], True),
        ])
        self.assertEqual(result["keydown_sent"], 0)
        self.assertEqual(result["keyup_sent"], 0)

    def test_failed_main_keyup_is_retried_before_modifier_cleanup_and_stays_failed(self) -> None:
        user32 = mock.Mock()
        with mock.patch.object(NATIVE_INPUT, "_key_input", side_effect=[1, 1, 0, 1, 1]) as send:
            result = NATIVE_INPUT._send_key(user32, "shift+tab")
        self.assertFalse(result["dispatch_ok"])
        self.assertEqual(send.call_args_list, [
            mock.call(user32, NATIVE_INPUT.MODIFIER_VK["shift"], False),
            mock.call(user32, NATIVE_INPUT.VK["tab"], False),
            mock.call(user32, NATIVE_INPUT.VK["tab"], True),
            mock.call(user32, NATIVE_INPUT.VK["tab"], True),
            mock.call(user32, NATIVE_INPUT.MODIFIER_VK["shift"], True),
        ])
        self.assertEqual([entry["key"] for entry in result["cleanup"]], ["tab", "shift"])

    def test_click_packets_convert_client_coordinates_to_virtual_desktop(self) -> None:
        expected_size = 40 if ctypes.sizeof(ctypes.c_void_p) == 8 else 28
        user32 = mock.Mock()

        def client_rect(_hwnd, pointer):
            rect = ctypes.cast(pointer, ctypes.POINTER(wintypes.RECT)).contents
            rect.left, rect.top, rect.right, rect.bottom = 0, 0, 640, 480
            return True

        def client_to_screen(_hwnd, pointer):
            point = ctypes.cast(pointer, ctypes.POINTER(NATIVE_INPUT._POINT)).contents
            point.x += 1000
            point.y += 200
            return True

        user32.GetClientRect.side_effect = client_rect
        user32.ClientToScreen.side_effect = client_to_screen
        user32.GetSystemMetrics.side_effect = {
            76: -192, 77: 0, 78: 3840, 79: 1080,
        }.get
        packets = []

        def send_input(count, pointer, size):
            packet = ctypes.cast(pointer, ctypes.POINTER(NATIVE_INPUT._INPUT)).contents
            packets.append((count, size, packet.type, packet.mi.dx, packet.mi.dy, packet.mi.dwFlags))
            return 1

        user32.SendInput.side_effect = send_input
        screen = NATIVE_INPUT._client_to_screen(user32, 7, 100, 200)
        result = NATIVE_INPUT._send_click(user32, *screen)

        self.assertEqual(screen, (1100, 400))
        self.assertTrue(result["dispatch_ok"])
        self.assertEqual(len(packets), 2)
        self.assertEqual(packets[0][:3], (1, expected_size, NATIVE_INPUT.INPUT_MOUSE))
        self.assertEqual(packets[1][:3], (1, expected_size, NATIVE_INPUT.INPUT_MOUSE))
        self.assertEqual((packets[0][3], packets[0][4]), (22056, 24295))
        self.assertEqual((packets[1][3], packets[1][4]), (22056, 24295))
        self.assertTrue(packets[0][5] & NATIVE_INPUT.MOUSEEVENTF_LEFTDOWN)
        self.assertTrue(packets[1][5] & NATIVE_INPUT.MOUSEEVENTF_LEFTUP)
        self.assertTrue(packets[0][5] & NATIVE_INPUT.MOUSEEVENTF_VIRTUALDESK)

    def test_click_outside_client_bounds_is_rejected_before_dispatch(self) -> None:
        user32 = mock.Mock()

        def client_rect(_hwnd, pointer):
            rect = ctypes.cast(pointer, ctypes.POINTER(wintypes.RECT)).contents
            rect.left, rect.top, rect.right, rect.bottom = 0, 0, 640, 480
            return True

        user32.GetClientRect.side_effect = client_rect
        with self.assertRaisesRegex(ValueError, "outside the EZEE client bounds"):
            NATIVE_INPUT._client_to_screen(user32, 7, 640, 480)
        user32.ClientToScreen.assert_not_called()
        user32.SendInput.assert_not_called()

    def test_click_input_with_no_foreground_window_is_withheld(self) -> None:
        user32 = mock.Mock()
        user32.FindWindowW.return_value = 3
        user32.IsWindowVisible.return_value = True
        user32.GetForegroundWindow.return_value = 7
        user32.SetForegroundWindow.return_value = False
        user32.GetWindowRect.return_value = False
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "click.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output), "--send-input", "--click", "40,50",
            ])
            with mock.patch.object(NATIVE_INPUT.os, "name", "nt"), mock.patch.object(
                NATIVE_INPUT, "_windows_api", return_value={"user32": user32},
            ):
                self.assertEqual(NATIVE_INPUT.run(args), 0)
            report = json.loads(output.read_text(encoding="utf-8"))
        user32.SendInput.assert_not_called()
        self.assertEqual(report["events"], [])
        self.assertFalse(report["native_os_input_verified"])
        self.assertEqual(report["gate"], "open")
        self.assertIn("input was withheld", report["gate_reason"])

    def test_process_window_discovery_ignores_helper_and_unrelated_windows(self) -> None:
        user32 = mock.Mock()
        windows = {
            1: (42, "helper", (0, 0, 16, 16)),
            2: (99, NATIVE_INPUT.WINDOW_TITLE, (0, 0, 1280, 900)),
            3: (42, NATIVE_INPUT.WINDOW_TITLE, (100, 100, 1380, 1000)),
        }
        user32.IsWindowVisible.return_value = True

        def owner(hwnd, pointer):
            ctypes.cast(pointer, ctypes.POINTER(wintypes.DWORD)).contents.value = windows[hwnd][0]
            return 1

        def title(hwnd, buffer, length):
            buffer.value = windows[hwnd][1]
            return len(buffer.value)

        def rect(hwnd, pointer):
            value = ctypes.cast(pointer, ctypes.POINTER(wintypes.RECT)).contents
            value.left, value.top, value.right, value.bottom = windows[hwnd][2]
            return True

        def enumerate_windows(callback, context):
            for hwnd in windows:
                if not callback(hwnd, context):
                    break
            return True

        user32.GetWindowThreadProcessId.side_effect = owner
        user32.GetWindowTextW.side_effect = title
        user32.GetWindowRect.side_effect = rect
        user32.EnumWindows.side_effect = enumerate_windows
        callback_type = getattr(ctypes, "WINFUNCTYPE", ctypes.CFUNCTYPE)
        with mock.patch.object(ctypes, "WINFUNCTYPE", callback_type, create=True):
            self.assertEqual(NATIVE_INPUT._find_process_window(user32, 42), 3)

    def test_parser_preserves_interleaved_input_order_and_rejects_invalid_values(self) -> None:
        parser = NATIVE_INPUT.build_parser()
        args = parser.parse_args([
            "--output", "evidence.json", "--click", "40,50", "--key", "TAB",
            "--click", "60,70", "--key", "enter",
        ])
        self.assertEqual(args.input_events, [
            {"kind": "click", "client": [40, 50]}, {"kind": "key", "key": "tab"},
            {"kind": "click", "client": [60, 70]}, {"kind": "key", "key": "enter"},
        ])
        self.assertIsNone(parser.parse_args(["--output", "new.json"]).input_events)
        for flag, value in (("--key", "unsupported"), ("--click", "one,two"),
                            ("--key-delay", "nan"), ("--key-delay", "-1"),
                            ("--wait-seconds", "inf")):
            with self.subTest(flag=flag, value=value), mock.patch("sys.stderr"), self.assertRaises(SystemExit):
                parser.parse_args(["--output", "new.json", flag, value])

    def test_interleaved_dispatch_records_sequence_and_preserves_open_semantic_gate(self) -> None:
        user32 = self.foreground_api()
        calls = []
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "ordered.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output), "--send-input", "--key-delay", "0",
                "--click", "40,50", "--key", "tab", "--click", "60,70",
            ])

            def click(_user32, x, y):
                calls.append(("click", x, y))
                return {"dispatch_ok": True}

            def key(_user32, value):
                calls.append(("key", value))
                return {"key": value, "dispatch_ok": True}

            with mock.patch.object(NATIVE_INPUT.os, "name", "nt"), mock.patch.object(
                NATIVE_INPUT, "_windows_api", return_value={"user32": user32},
            ), mock.patch.object(NATIVE_INPUT, "_client_to_screen", side_effect=lambda _u, _h, x, y: (x, y)), mock.patch.object(
                NATIVE_INPUT, "_send_click", side_effect=click,
            ), mock.patch.object(NATIVE_INPUT, "_send_key", side_effect=key):
                self.assertEqual(NATIVE_INPUT.run(args), 0)
            report = json.loads(output.read_text(encoding="utf-8"))
        self.assertEqual(calls, [("click", 40, 50), ("key", "tab"), ("click", 60, 70)])
        self.assertEqual([event["sequence"] for event in report["events"]], [0, 1, 2])
        self.assertEqual([event["kind"] for event in report["events"]], ["click", "key", "click"])
        self.assertEqual(report["target_process_id"], 42)
        self.assertTrue(all(event["window_before"]["process_id"] == 42 for event in report["events"]))
        self.assertFalse(report["native_os_input_verified"])
        self.assertEqual(report["gate"], "open")

    def test_dispatch_failure_withholds_remaining_sequence_and_retains_checkpoint(self) -> None:
        user32 = self.foreground_api()
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "failed.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output), "--send-input", "--key-delay", "0",
                "--key", "tab", "--key", "enter",
            ])
            with mock.patch.object(NATIVE_INPUT.os, "name", "nt"), mock.patch.object(
                NATIVE_INPUT, "_windows_api", return_value={"user32": user32},
            ), mock.patch.object(NATIVE_INPUT, "_send_key", return_value={"dispatch_ok": False}) as send:
                self.assertEqual(NATIVE_INPUT.run(args), 0)
            report = json.loads(output.read_text(encoding="utf-8"))
        send.assert_called_once_with(user32, "tab")
        self.assertEqual(len(report["events"]), 1)
        self.assertEqual(report["withheld_from_event"], 1)
        self.assertFalse(report["native_os_input_verified"])
        self.assertIn("remaining input was withheld", report["gate_reason"])

    def test_target_process_ownership_change_withholds_dispatch(self) -> None:
        user32 = self.foreground_api()
        # Initial discovery, expected owner and activation agree; the handle is
        # then reused by another process before the first requested event.
        owners = iter([42, 42, 42, 99])

        def owner(_hwnd, pointer):
            ctypes.cast(pointer, ctypes.POINTER(wintypes.DWORD)).contents.value = next(owners)
            return 1

        user32.GetWindowThreadProcessId.side_effect = owner
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "ownership.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output), "--send-input", "--key", "tab",
            ])
            with mock.patch.object(NATIVE_INPUT.os, "name", "nt"), mock.patch.object(
                NATIVE_INPUT, "_windows_api", return_value={"user32": user32},
            ):
                self.assertEqual(NATIVE_INPUT.run(args), 0)
            report = json.loads(output.read_text(encoding="utf-8"))
        user32.SendInput.assert_not_called()
        self.assertEqual(report["withheld_from_event"], 0)
        self.assertEqual(report["window_at_stop"]["process_id"], 99)
        self.assertEqual(report["events"], [])
        self.assertFalse(report["native_os_input_verified"])

    def test_click_error_preserves_prior_event_and_failure_details(self) -> None:
        user32 = self.foreground_api()
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "partial.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output), "--send-input", "--key-delay", "0",
                "--key", "tab", "--click", "400,500", "--key", "enter",
            ])
            with mock.patch.object(NATIVE_INPUT.os, "name", "nt"), mock.patch.object(
                NATIVE_INPUT, "_windows_api", return_value={"user32": user32},
            ), mock.patch.object(NATIVE_INPUT, "_send_key", return_value={"key": "tab", "dispatch_ok": True}) as key, mock.patch.object(
                NATIVE_INPUT, "_client_to_screen", side_effect=ValueError("outside the EZEE client bounds"),
            ), mock.patch.object(NATIVE_INPUT, "_send_click") as click:
                self.assertEqual(NATIVE_INPUT.run(args), 1)
            report = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(list(Path(folder).glob("*.tmp")), [])
        key.assert_called_once_with(user32, "tab")
        click.assert_not_called()
        self.assertEqual(report["withheld_from_event"], 1)
        self.assertEqual(report["error"]["type"], "ValueError")
        self.assertEqual(len(report["events"]), 1)
        self.assertFalse(report["native_os_input_verified"])

    def test_exited_launch_never_falls_back_to_existing_editor(self) -> None:
        user32 = self.foreground_api()
        process = mock.Mock(pid=77, returncode=1)
        process.poll.return_value = 1
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "launch.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output), "--binary", str(Path(folder) / "ezee-app.exe"),
                "--launch", "--send-input", "--key", "tab",
            ])
            with mock.patch.object(NATIVE_INPUT.os, "name", "nt"), mock.patch.object(
                NATIVE_INPUT, "_windows_api", return_value={"user32": user32},
            ), mock.patch.object(NATIVE_INPUT.subprocess, "Popen", return_value=process):
                self.assertEqual(NATIVE_INPUT.run(args), 0)
            report = json.loads(output.read_text(encoding="utf-8"))
        user32.SendInput.assert_not_called()
        user32.SetForegroundWindow.assert_not_called()
        self.assertFalse(report["launch"]["started"])
        self.assertEqual(report["launch"]["exit_code"], 1)
        self.assertEqual(report["events"], [])
        self.assertFalse(report["native_os_input_verified"])

    @staticmethod
    def semantic_observations(status: str = "passed") -> dict[str, list[dict[str, object]]]:
        return {
            "schema_version": 2,
            "workflow": [
                {
                    "id": step_id,
                    "status": status,
                    "evidence": {
                        "observed_by": "test-observer",
                        "result": f"{step_id} visible result",
                        "assertions": ["visible result matched the expected workflow state"],
                        "event_sequences": [index],
                    },
                }
                for index, step_id in enumerate(NATIVE_INPUT.WORKFLOW_IDS)
            ]
        }

    @staticmethod
    def dispatch_report(output: Path, count: int = 7) -> dict[str, object]:
        report = NATIVE_INPUT._base_report(None, output)
        report["environment"]["windows"] = True
        report["environment"]["interactive_desktop"] = True
        report["target_process_id"] = 42
        report["requested_events"] = [{"kind": "key", "key": "esc"} for _ in range(count)]
        report["events"] = [
            {"dispatch_ok": True, "sequence": index, "kind": "key", "key": "esc",
             "window_before": {"hwnd": 3, "process_id": 42, "visible": True, "is_foreground": True},
             "window": {"hwnd": 3, "process_id": 42}}
            for index in range(count)
        ]
        return report

    def test_semantic_observations_require_structured_evidence_and_known_steps(self) -> None:
        valid = self.semantic_observations()
        observations = NATIVE_INPUT._validate_observations(valid)
        self.assertEqual([entry["id"] for entry in observations], list(NATIVE_INPUT.WORKFLOW_IDS))
        for invalid in [
            {"workflow": [{"id": "startup", "status": "passed", "evidence": {}}]},
            {"workflow": [{"id": "unknown", "status": "observed", "evidence": {}}]},
            {"workflow": [valid["workflow"][0], valid["workflow"][0]]},
            {"workflow": [{"id": "startup", "status": "passed", "evidence": {
                "observed_by": "test-observer", "result": "visible"
            }}]},
        ]:
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                NATIVE_INPUT._validate_observations(invalid)

    def test_optional_interaction_evidence_validates_keyboard_and_pointer_traces(self) -> None:
        observations = self.semantic_observations()
        observations["workflow"][0]["evidence"]["interaction"] = {
            "mode": "keyboard-only",
            "actions": [
                {"kind": "key", "key": "tab", "description": "advance to the next control", "event_sequence": 0},
                {"kind": "focus", "control_name": "Save workspace", "control_role": "button",
                 "description": "focus moved to Save workspace", "event_sequence": 1},
            ],
        }
        observations["workflow"][1]["evidence"]["interaction"] = {
            "mode": "pointer",
            "actions": [{"kind": "click", "client": [120, 240],
                         "description": "click the profile selector", "event_sequence": 2}],
        }
        validated = NATIVE_INPUT._validate_observations(observations)
        self.assertEqual(validated[0]["evidence"]["interaction"]["actions"][1]["control_name"], "Save workspace")
        self.assertEqual(validated[1]["evidence"]["interaction"]["actions"][0]["client"], [120, 240])

    def test_optional_interaction_evidence_rejects_unbounded_or_mismatched_actions(self) -> None:
        observations = self.semantic_observations()
        interaction = {
            "mode": "keyboard-only",
            "actions": [{"kind": "click", "client": [1, 2],
                         "description": "unexpected pointer action", "event_sequence": 0}],
        }
        observations["workflow"][0]["evidence"]["interaction"] = interaction
        with self.assertRaisesRegex(ValueError, "cannot contain click"):
            NATIVE_INPUT._validate_observations(observations)
        interaction["mode"] = "pointer"
        interaction["actions"] = [{"kind": "click", "client": [1],
                                    "description": "bad coordinates", "event_sequence": 0}]
        with self.assertRaisesRegex(ValueError, "client coordinates"):
            NATIVE_INPUT._validate_observations(observations)
        interaction["actions"] = [{"kind": "key", "key": "tab", "description": "key", "event_sequence": 0},
                                    {"kind": "key", "key": "enter", "description": "duplicate", "event_sequence": 0}]
        with self.assertRaisesRegex(ValueError, "unique nonnegative"):
            NATIVE_INPUT._validate_observations(observations)

    def test_checked_in_semantic_acceptance_manifest_stays_open_and_covers_all_steps(self) -> None:
        manifest = json.loads(
            (ROOT / "docs" / "acceptance" / "NATIVE_OS_INPUT_SEMANTIC_MANIFEST.json")
            .read_text(encoding="utf-8")
        )
        self.assertEqual(manifest["schema_version"], 2)
        self.assertEqual(manifest["gate"], "open")
        self.assertFalse(manifest["native_os_input_verified"])
        self.assertEqual(
            [entry["id"] for entry in manifest["workflow"]],
            list(NATIVE_INPUT.WORKFLOW_IDS),
        )
        self.assertTrue(all(entry["status"] == "not-run" for entry in manifest["workflow"]))
        self.assertEqual(len(NATIVE_INPUT._validate_observations(manifest)), 7)

    def test_annotation_keeps_gate_open_until_dispatch_and_all_semantic_steps_pass(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            report_path = root / "dispatch.json"
            observation_path = root / "semantic.json"
            output_path = root / "annotated.json"
            report = self.dispatch_report(report_path)
            report_path.write_text(json.dumps(report), encoding="utf-8")
            observation_path.write_text(
                json.dumps(self.semantic_observations()), encoding="utf-8"
            )
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output_path), "--annotate-report", str(report_path),
                "--observation-file", str(observation_path),
            ])
            self.assertEqual(NATIVE_INPUT.run(args), 0)
            annotated = json.loads(output_path.read_text(encoding="utf-8"))
            self.assertEqual(
                annotated["semantic_observation"]["source_sha256"],
                hashlib.sha256(observation_path.read_bytes()).hexdigest(),
            )
            self.assertEqual(
                annotated["semantic_observation"]["dispatch_source_sha256"],
                hashlib.sha256(report_path.read_bytes()).hexdigest(),
            )
        self.assertEqual(annotated["semantic_observation"]["status"], "passed")
        self.assertTrue(annotated["native_os_input_verified"])
        self.assertEqual(annotated["gate"], "passed")
        self.assertEqual(annotated["semantic_observation"]["source"], str(observation_path.resolve()))
        self.assertTrue(annotated["semantic_observation"]["promotion_checks"]["ordered_disjoint_event_trace"])

    def test_semantic_passes_without_dispatch_cannot_promote_native_gate(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            report_path = root / "preflight.json"
            observation_path = root / "semantic.json"
            output_path = root / "annotated.json"
            report = NATIVE_INPUT._base_report(None, report_path)
            report_path.write_text(json.dumps(report), encoding="utf-8")
            observation_path.write_text(
                json.dumps(self.semantic_observations()), encoding="utf-8"
            )
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output_path), "--annotate-report", str(report_path),
                "--observation-file", str(observation_path),
            ])
            self.assertEqual(NATIVE_INPUT.run(args), 0)
            annotated = json.loads(output_path.read_text(encoding="utf-8"))
        self.assertEqual(annotated["semantic_observation"]["status"], "passed")
        self.assertFalse(annotated["native_os_input_verified"])
        self.assertEqual(annotated["gate"], "open")
        self.assertIn("no OS input dispatch evidence exists", annotated["gate_reason"])

    def test_failed_semantic_observation_cannot_be_relabelled_as_pass(self) -> None:
        observations = self.semantic_observations("failed")
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            report_path = root / "dispatch.json"
            observation_path = root / "semantic.json"
            output_path = root / "annotated.json"
            report = self.dispatch_report(report_path)
            report_path.write_text(json.dumps(report), encoding="utf-8")
            observation_path.write_text(json.dumps(observations), encoding="utf-8")
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output_path), "--annotate-report", str(report_path),
                "--observation-file", str(observation_path),
            ])
            self.assertEqual(NATIVE_INPUT.run(args), 0)
            annotated = json.loads(output_path.read_text(encoding="utf-8"))
        self.assertEqual(annotated["semantic_observation"]["status"], "failed")
        self.assertFalse(annotated["native_os_input_verified"])
        self.assertEqual(annotated["gate"], "open")

    def test_passed_semantics_must_reference_a_successful_dispatch_sequence(self) -> None:
        observations = self.semantic_observations()
        for entry in observations["workflow"]:
            entry["evidence"]["event_sequences"] = [99]
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            report_path = root / "dispatch.json"
            observation_path = root / "semantic.json"
            output_path = root / "annotated.json"
            report = self.dispatch_report(report_path)
            report_path.write_text(json.dumps(report), encoding="utf-8")
            observation_path.write_text(json.dumps(observations), encoding="utf-8")
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output_path), "--annotate-report", str(report_path),
                "--observation-file", str(observation_path),
            ])
            self.assertEqual(NATIVE_INPUT.run(args), 0)
            annotated = json.loads(output_path.read_text(encoding="utf-8"))
        self.assertEqual(annotated["semantic_observation"]["status"], "passed")
        self.assertFalse(annotated["native_os_input_verified"])
        self.assertEqual(annotated["gate"], "open")

    def test_one_dispatch_event_cannot_be_reused_for_every_workflow_step(self) -> None:
        observations = self.semantic_observations()
        for entry in observations["workflow"]:
            entry["evidence"]["event_sequences"] = [0]
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            report_path = root / "dispatch.json"
            observation_path = root / "semantic.json"
            output_path = root / "annotated.json"
            report = self.dispatch_report(report_path, count=1)
            report_path.write_text(json.dumps(report), encoding="utf-8")
            observation_path.write_text(json.dumps(observations), encoding="utf-8")
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output_path), "--annotate-report", str(report_path),
                "--observation-file", str(observation_path),
            ])
            self.assertEqual(NATIVE_INPUT.run(args), 0)
            annotated = json.loads(output_path.read_text(encoding="utf-8"))
        self.assertFalse(annotated["native_os_input_verified"])
        self.assertEqual(annotated["gate"], "open")
        self.assertIn("reuses an event sequence", annotated["gate_reason"])

    def test_boolean_event_sequence_is_rejected(self) -> None:
        observations = self.semantic_observations()
        observations["workflow"][0]["evidence"]["event_sequences"] = [True]
        with self.assertRaises(ValueError):
            NATIVE_INPUT._validate_observations(observations)

    def test_missing_and_duplicate_event_sequence_types_are_rejected(self) -> None:
        for sequences in [[], [0, 0], [-1], [1.0], [None], [[0]], ["0"]]:
            with self.subTest(sequences=sequences):
                observations = self.semantic_observations()
                observations["workflow"][0]["evidence"]["event_sequences"] = sequences
                with self.assertRaises(ValueError):
                    NATIVE_INPUT._validate_observations(observations)

    def test_incomplete_and_corrupt_dispatch_traces_cannot_promote(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            for mutation in ["truncated", "duplicate", "boolean", "reordered", "failed",
                             "withheld", "error", "wrong-kind", "wrong-payload", "missing-payload",
                             "window-owner", "no-foreground", "no-desktop", "no-owner"]:
                with self.subTest(mutation=mutation):
                    report = self.dispatch_report(Path(folder) / "report.json")
                    NATIVE_INPUT._apply_observations(
                        report, NATIVE_INPUT._validate_observations(self.semantic_observations())
                    )
                    if mutation == "truncated":
                        report["events"].pop()
                    elif mutation == "duplicate":
                        report["events"][1]["sequence"] = 0
                    elif mutation == "boolean":
                        report["events"][1]["sequence"] = True
                    elif mutation == "reordered":
                        report["events"][0], report["events"][1] = report["events"][1], report["events"][0]
                    elif mutation == "failed":
                        report["events"][0]["dispatch_ok"] = False
                    elif mutation == "withheld":
                        report["withheld_from_event"] = 7
                    elif mutation == "error":
                        report["error"] = {"type": "ValueError", "message": "bad click"}
                    elif mutation == "wrong-kind":
                        report["events"][0]["kind"] = []
                    elif mutation == "wrong-payload":
                        report["events"][0]["key"] = "tab"
                    elif mutation == "missing-payload":
                        report["events"][0].pop("key")
                        report["requested_events"][0].pop("key")
                    elif mutation == "window-owner":
                        report["events"][0]["window"]["process_id"] = 99
                    elif mutation == "no-foreground":
                        report["events"][0]["window_before"]["is_foreground"] = False
                    elif mutation == "no-desktop":
                        report["environment"]["interactive_desktop"] = False
                    elif mutation == "no-owner":
                        report.pop("target_process_id")
                    NATIVE_INPUT._refresh_gate(report)
                    self.assertFalse(report["native_os_input_verified"])
                    self.assertEqual(report["gate"], "open")

    def test_semantic_steps_must_follow_the_recorded_event_order(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            report = self.dispatch_report(Path(folder) / "report.json")
            observations = self.semantic_observations()
            observations["workflow"][0]["evidence"]["event_sequences"] = [1]
            observations["workflow"][1]["evidence"]["event_sequences"] = [0]
            NATIVE_INPUT._apply_observations(report, NATIVE_INPUT._validate_observations(observations))
            NATIVE_INPUT._refresh_gate(report)
        self.assertFalse(report["native_os_input_verified"])
        self.assertIn("out of event order", report["gate_reason"])

    def test_annotation_revalidates_retained_evidence_before_merging(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            report_path = root / "dispatch.json"
            observation_path = root / "semantic.json"
            output_path = root / "annotated.json"
            report = self.dispatch_report(report_path)
            report["workflow"] = self.semantic_observations()["workflow"]
            report["workflow"][0]["evidence"].pop("assertions")
            report_path.write_text(json.dumps(report), encoding="utf-8")
            partial = {"schema_version": 2, "workflow": [self.semantic_observations()["workflow"][-1]]}
            observation_path.write_text(json.dumps(partial), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "assertions"):
                NATIVE_INPUT._annotate_report(report_path, observation_path, output_path)
            self.assertFalse(output_path.exists())

    def test_cached_semantic_pass_is_recomputed_from_workflow(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            report = self.dispatch_report(Path(folder) / "report.json")
            report["semantic_observation"]["status"] = "passed"
            report["native_os_input_verified"] = True
            report["gate"] = "passed"
            NATIVE_INPUT._refresh_gate(report)
        self.assertEqual(report["semantic_observation"]["status"], "manual-required")
        self.assertFalse(report["native_os_input_verified"])
        self.assertEqual(report["gate"], "open")

    def test_partial_annotation_clears_prior_pass_reason(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            report = self.dispatch_report(Path(folder) / "report.json")
            observations = self.semantic_observations()
            NATIVE_INPUT._apply_observations(report, NATIVE_INPUT._validate_observations(observations))
            NATIVE_INPUT._refresh_gate(report)
            self.assertTrue(report["native_os_input_verified"])
            observations = {"schema_version": 2, "workflow": [
                {"id": "startup", "status": "observed", "evidence": {
                    "observed_by": "test-observer",
                }}
            ]}
            NATIVE_INPUT._apply_observations(report, NATIVE_INPUT._validate_observations(observations))
            NATIVE_INPUT._refresh_gate(report)
        self.assertFalse(report["native_os_input_verified"])
        self.assertEqual(report["semantic_observation"]["status"], "partial")
        self.assertIn("incomplete", report["gate_reason"])

    def test_observations_cannot_be_supplied_before_new_input_dispatch(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            output_path = root / "report.json"
            args = NATIVE_INPUT.build_parser().parse_args([
                "--output", str(output_path), "--observation-file", str(root / "semantic.json"),
                "--send-input", "--key", "esc",
            ])
            with mock.patch.object(NATIVE_INPUT, "_windows_api") as windows:
                with self.assertRaisesRegex(ValueError, "after input dispatch is complete"):
                    NATIVE_INPUT.run(args)
                windows.assert_not_called()
            self.assertFalse(output_path.exists())

    def session_run(self, path: Path, binary: Path, user32: mock.Mock, *flags: str,
                    process_identity: dict[str, object] | None = None) -> int:
        args = NATIVE_INPUT.build_parser().parse_args(["--output", str(path), "--key-delay", "0", *flags])
        identity = process_identity or {"creation_time": 123, "image_path": str(binary.resolve())}
        with mock.patch.object(NATIVE_INPUT.os, "name", "nt"), mock.patch.object(
            NATIVE_INPUT, "_windows_api", return_value={"user32": user32, "kernel32": mock.Mock()},
        ), mock.patch.object(NATIVE_INPUT, "_process_record", return_value=identity):
            return NATIVE_INPUT.run(args)

    def create_session(self, root: Path) -> tuple[Path, Path, mock.Mock]:
        binary = root / "ezee-app.exe"
        binary.write_bytes(b"mock-frozen-native-binary")
        path = root / "session.json"
        user32 = self.foreground_api()
        user32.SendInput.return_value = 1
        self.assertEqual(self.session_run(path, binary, user32, "--session", "create", "--binary", str(binary)), 0)
        user32.SendInput.assert_not_called()
        return path, binary, user32

    @staticmethod
    def read_session(path: Path) -> dict[str, object]:
        return json.loads(path.read_text(encoding="utf-8"))

    def append_session(self, path: Path, binary: Path, user32: mock.Mock, chunk_id: str,
                       *event_flags: str, expect_head: str | None = None) -> int:
        head = expect_head or self.read_session(path)["session"]["head_hash"]
        return self.session_run(path, binary, user32, "--session", "append", "--chunk-id", chunk_id,
                                "--expect-head", head, "--send-input", *event_flags)

    def test_session_create_append_finalize_and_external_semantic_annotation(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path, binary, user32 = self.create_session(root)
            initial = self.read_session(path)
            self.assertEqual(initial["session"]["state"], "active")
            self.assertFalse(initial["native_os_input_verified"])
            self.assertEqual(self.append_session(path, binary, user32, "startup-profile", "--key", "tab", "--key", "enter"), 0)
            first = self.read_session(path)
            first_chunk = first["session"]["chunks"][0]
            self.assertEqual(self.append_session(path, binary, user32, "modeling", "--key", "w", "--key", "e", "--key", "r"), 0)
            self.assertEqual(self.append_session(path, binary, user32, "save-conflict", "--key", "tab", "--key", "esc"), 0)
            complete = self.read_session(path)
            self.assertEqual(complete["session"]["chunks"][0], first_chunk)
            self.assertEqual([event["sequence"] for event in complete["events"]], list(range(7)))
            self.assertEqual(complete["session"]["chunk_count"], 3)
            self.assertEqual(complete["session"]["event_count"], 7)
            self.assertFalse(complete["native_os_input_verified"])
            observation = root / "semantic.json"
            observer = self.semantic_observations()
            observer["dispatch_binding"] = NATIVE_INPUT._observation_binding(
                complete, hashlib.sha256(path.read_bytes()).hexdigest()
            )
            observation.write_text(json.dumps(observer), encoding="utf-8")
            output = root / "annotated.json"
            with self.assertRaisesRegex(ValueError, "finalized"):
                NATIVE_INPUT._annotate_report(path, observation, output)
            before_calls = user32.SendInput.call_count
            self.assertEqual(self.session_run(path, binary, user32, "--session", "finalize", "--expect-head", complete["session"]["head_hash"]), 0)
            self.assertEqual(user32.SendInput.call_count, before_calls)
            final = self.read_session(path)
            self.assertEqual(final["session"]["state"], "finalized")
            self.assertFalse(final["native_os_input_verified"])
            observer["dispatch_binding"] = NATIVE_INPUT._observation_binding(
                final, hashlib.sha256(path.read_bytes()).hexdigest()
            )
            observation.write_text(json.dumps(observer), encoding="utf-8")
            NATIVE_INPUT._annotate_report(path, observation, output)
            annotated = self.read_session(output)
            self.assertTrue(annotated["native_os_input_verified"])
            self.assertEqual(annotated["gate"], "passed")
            self.assertEqual(self.read_session(path), final)

    def test_session_stale_head_and_duplicate_chunk_id_cannot_replay_input(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path, binary, user32 = self.create_session(Path(folder))
            head = self.read_session(path)["session"]["head_hash"]
            self.append_session(path, binary, user32, "first", "--key", "tab")
            before = path.read_bytes()
            calls = user32.SendInput.call_count
            with self.assertRaisesRegex(ValueError, "stale"):
                self.append_session(path, binary, user32, "second", "--key", "tab", expect_head=head)
            with self.assertRaisesRegex(ValueError, "already committed"):
                self.append_session(path, binary, user32, "first", "--key", "tab")
            self.assertEqual(path.read_bytes(), before)
            self.assertEqual(user32.SendInput.call_count, calls)

    def test_session_rejects_changed_window_and_reused_process_identity(self) -> None:
        for mutation in ["window", "process-start", "image"]:
            with self.subTest(mutation=mutation), tempfile.TemporaryDirectory() as folder:
                path, binary, user32 = self.create_session(Path(folder))
                identity = {"creation_time": 123, "image_path": str(binary.resolve())}
                if mutation == "window":
                    user32.FindWindowW.return_value = 4
                    user32.GetForegroundWindow.return_value = 4
                elif mutation == "process-start":
                    identity["creation_time"] = 456
                else:
                    identity["image_path"] = str(binary.with_name("other.exe"))
                head = self.read_session(path)["session"]["head_hash"]
                before = path.read_bytes()
                with self.assertRaisesRegex(ValueError, "identity changed"):
                    self.session_run(path, binary, user32, "--session", "append", "--expect-head", head,
                                     "--chunk-id", "first", "--send-input", "--key", "tab", process_identity=identity)
                user32.SendInput.assert_not_called()
                self.assertEqual(path.read_bytes(), before)

    def test_session_rejects_changed_binary_or_helper_source_before_dispatch(self) -> None:
        for mutation in ["binary", "source"]:
            with self.subTest(mutation=mutation), tempfile.TemporaryDirectory() as folder:
                path, binary, user32 = self.create_session(Path(folder))
                if mutation == "binary":
                    binary.write_bytes(b"replacement-native-binary")
                identity = NATIVE_INPUT._helper_identity()
                if mutation == "source":
                    identity["sha256"] = "a" * 64
                with mock.patch.object(NATIVE_INPUT, "_helper_identity", return_value=identity):
                    with self.assertRaisesRegex(ValueError, "changed since session creation"):
                        self.append_session(path, binary, user32, "first", "--key", "tab")
                user32.SendInput.assert_not_called()

    def test_session_failed_packet_aborts_and_cannot_resume_or_finalize(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path, binary, user32 = self.create_session(Path(folder))
            user32.SendInput.return_value = 0
            self.assertEqual(self.append_session(path, binary, user32, "first", "--key", "tab", "--key", "enter"), 1)
            failed = self.read_session(path)
            self.assertEqual(failed["session"]["state"], "aborted")
            self.assertFalse(failed["native_os_input_verified"])
            self.assertEqual(len(failed["events"]), 1)
            calls = user32.SendInput.call_count
            with self.assertRaisesRegex(ValueError, "not resumable"):
                self.append_session(path, binary, user32, "retry", "--key", "tab")
            with self.assertRaisesRegex(ValueError, "not resumable"):
                self.session_run(path, binary, user32, "--session", "finalize", "--expect-head", failed["session"]["head_hash"])
            self.assertEqual(user32.SendInput.call_count, calls)

    def test_session_interrupted_pending_chunk_is_not_replayed(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path, binary, user32 = self.create_session(Path(folder))
            with mock.patch.object(NATIVE_INPUT, "_send_key", side_effect=KeyboardInterrupt):
                with self.assertRaises(KeyboardInterrupt):
                    self.append_session(path, binary, user32, "first", "--key", "tab")
            pending = self.read_session(path)
            self.assertEqual(pending["session"]["state"], "pending")
            self.assertEqual(pending["events"], [])
            self.assertEqual(len(pending["requested_events"]), 1)
            with self.assertRaisesRegex(ValueError, "not resumable"):
                self.append_session(path, binary, user32, "retry", "--key", "tab")
            user32.SendInput.assert_not_called()

    def test_session_rejects_truncated_reordered_or_edited_trace(self) -> None:
        for mutation in ["truncated", "reordered", "edited-chunk", "missing-record", "edited-record", "ahead-record"]:
            with self.subTest(mutation=mutation), tempfile.TemporaryDirectory() as folder:
                path, binary, user32 = self.create_session(Path(folder))
                self.append_session(path, binary, user32, "first", "--key", "tab", "--key", "enter")
                report = self.read_session(path)
                directory = NATIVE_INPUT._session_records(path, report["session"]["session_id"])
                if mutation == "truncated":
                    report["events"].pop()
                elif mutation == "reordered":
                    report["events"].reverse()
                elif mutation == "edited-chunk":
                    report["session"]["chunks"][0]["events"][0]["key"] = "esc"
                elif mutation == "missing-record":
                    (directory / "000000.json").unlink()
                elif mutation == "edited-record":
                    (directory / "000000.json").write_text("{}", encoding="utf-8")
                else:
                    (directory / "999999.json").write_text("{}", encoding="utf-8")
                path.write_text(json.dumps(report), encoding="utf-8")
                calls = user32.SendInput.call_count
                with self.assertRaises(ValueError):
                    self.append_session(path, binary, user32, "second", "--key", "esc")
                self.assertEqual(user32.SendInput.call_count, calls)

    def test_session_exclusive_lock_prevents_concurrent_dispatch(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path, binary, user32 = self.create_session(Path(folder))
            lock = path.with_name(f".{path.name}.lock")
            lock.write_text("another recorder", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "already being modified"):
                self.append_session(path, binary, user32, "first", "--key", "tab")
            user32.SendInput.assert_not_called()
            self.assertEqual(lock.read_text(encoding="utf-8"), "another recorder")

    def test_session_cannot_be_copied_to_a_new_path_or_import_foreign_chunks(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path, binary, user32 = self.create_session(root)
            self.append_session(path, binary, user32, "first", "--key", "tab")
            report = self.read_session(path)
            copied = root / "copied.json"
            copied.write_bytes(path.read_bytes())
            with self.assertRaisesRegex(ValueError, "original output path"):
                self.append_session(copied, binary, user32, "second", "--key", "enter")
            report["session"]["chunks"][0]["source_sha256"] = "b" * 64
            path.write_text(json.dumps(report), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "source hash"):
                self.append_session(path, binary, user32, "second", "--key", "enter")

    def test_session_finalize_is_immutable_and_requires_prior_dispatch(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path, binary, user32 = self.create_session(Path(folder))
            head = self.read_session(path)["session"]["head_hash"]
            with self.assertRaisesRegex(ValueError, "no dispatched events"):
                self.session_run(path, binary, user32, "--session", "finalize", "--expect-head", head)
            self.append_session(path, binary, user32, "first", "--key", "tab")
            head = self.read_session(path)["session"]["head_hash"]
            self.session_run(path, binary, user32, "--session", "finalize", "--expect-head", head)
            before = path.read_bytes()
            calls = user32.SendInput.call_count
            with self.assertRaisesRegex(ValueError, "finalized session"):
                self.append_session(path, binary, user32, "second", "--key", "enter")
            with self.assertRaisesRegex(ValueError, "finalized session"):
                self.session_run(path, binary, user32, "--session", "finalize", "--expect-head", head)
            self.assertEqual(path.read_bytes(), before)
            self.assertEqual(user32.SendInput.call_count, calls)

    def test_session_option_validation_never_loads_win32_or_sends_input(self) -> None:
        invalid_flags = [
            ["--session", "create"],
            ["--session", "create", "--binary", "fake.exe", "--send-input", "--key", "tab"],
            ["--session", "append", "--chunk-id", "x", "--send-input", "--key", "tab"],
            ["--session", "finalize", "--expect-head", "fake", "--send-input", "--key", "tab"],
            ["--session", "append", "--expect-head", "fake", "--chunk-id", "../bad", "--send-input", "--key", "tab"],
            ["--chunk-id", "orphan"],
        ]
        with tempfile.TemporaryDirectory() as folder:
            for flags in invalid_flags:
                with self.subTest(flags=flags):
                    args = NATIVE_INPUT.build_parser().parse_args(["--output", str(Path(folder) / "report.json"), *flags])
                    with mock.patch.object(NATIVE_INPUT, "_windows_api") as api:
                        with self.assertRaises(ValueError):
                            NATIVE_INPUT.run(args)
                        api.assert_not_called()

    def test_session_process_identity_reads_creation_time_image_and_closes_handle(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            image_path = str(Path(folder) / "ezee-app.exe")
            kernel = mock.Mock()
            kernel.OpenProcess.return_value = 77

            def times(_handle, created, _exited, _kernel, _user):
                value = ctypes.cast(created, ctypes.POINTER(wintypes.FILETIME)).contents
                value.dwHighDateTime = 2
                value.dwLowDateTime = 123
                return 1

            def image(_handle, _flags, buffer, _size):
                buffer.value = image_path
                return 1

            kernel.GetProcessTimes.side_effect = times
            kernel.QueryFullProcessImageNameW.side_effect = image
            identity = NATIVE_INPUT._process_record(kernel, 42)
            self.assertEqual(identity["creation_time"], (2 << 32) | 123)
            self.assertEqual(identity["image_path"], str(Path(image_path).resolve()))
            kernel.CloseHandle.assert_called_once_with(77)
            kernel.CloseHandle.reset_mock()
            kernel.QueryFullProcessImageNameW.side_effect = None
            kernel.QueryFullProcessImageNameW.return_value = 0
            with self.assertRaises(OSError):
                NATIVE_INPUT._process_record(kernel, 42)
            kernel.CloseHandle.assert_called_once_with(77)

    def test_session_focus_loss_after_a_packet_aborts_before_next_packet(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path, binary, user32 = self.create_session(Path(folder))
            user32.GetForegroundWindow.side_effect = [3, 3, 7]
            self.assertEqual(self.append_session(path, binary, user32, "first", "--key", "tab", "--key", "enter"), 1)
            report = self.read_session(path)
            self.assertEqual(report["session"]["state"], "aborted")
            self.assertEqual(len(report["events"]), 1)
            self.assertEqual(user32.SendInput.call_count, 2)
            self.assertFalse(report["native_os_input_verified"])

    def test_session_failed_snapshot_checkpoint_preserves_pending_trace_without_replay(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path, binary, user32 = self.create_session(Path(folder))
            write = NATIVE_INPUT._write
            calls = []

            def fail_after_intent(report, output):
                calls.append(None)
                if len(calls) > 1:
                    raise OSError("mock checkpoint disk failure")
                return write(report, output)

            with mock.patch.object(NATIVE_INPUT, "_write", side_effect=fail_after_intent):
                with self.assertRaisesRegex(OSError, "disk failure"):
                    self.append_session(path, binary, user32, "first", "--key", "tab")
            report = self.read_session(path)
            self.assertEqual(report["session"]["state"], "pending")
            self.assertEqual(report["events"], [])
            send_calls = user32.SendInput.call_count
            with self.assertRaisesRegex(ValueError, "not resumable"):
                self.append_session(path, binary, user32, "retry", "--key", "tab")
            self.assertEqual(user32.SendInput.call_count, send_calls)

    def test_session_resource_bounds_reject_before_input(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path, binary, user32 = self.create_session(Path(folder))
            with mock.patch.object(NATIVE_INPUT, "MAX_SESSION_EVENTS", 1):
                with self.assertRaisesRegex(ValueError, "bound would be exceeded"):
                    self.append_session(path, binary, user32, "first", "--key", "tab", "--key", "enter")
            user32.SendInput.assert_not_called()
            self.append_session(path, binary, user32, "first", "--key", "tab")
            calls = user32.SendInput.call_count
            with mock.patch.object(NATIVE_INPUT, "MAX_SESSION_CHUNKS", 1):
                with self.assertRaisesRegex(ValueError, "bound would be exceeded"):
                    self.append_session(path, binary, user32, "second", "--key", "enter")
            self.assertEqual(user32.SendInput.call_count, calls)

    def test_session_raw_finalized_output_cannot_be_overwritten_by_annotation(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path, binary, user32 = self.create_session(root)
            self.append_session(path, binary, user32, "first", "--key", "tab")
            head = self.read_session(path)["session"]["head_hash"]
            self.session_run(path, binary, user32, "--session", "finalize", "--expect-head", head)
            observation = root / "semantic.json"
            observation.write_text(json.dumps(self.semantic_observations()), encoding="utf-8")
            before = path.read_bytes()
            with self.assertRaisesRegex(ValueError, "separate output"):
                NATIVE_INPUT._annotate_report(path, observation, path)
            self.assertEqual(path.read_bytes(), before)

    def test_session_cached_semantic_pass_cannot_bypass_corrupt_journal(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path, binary, user32 = self.create_session(Path(folder))
            self.append_session(path, binary, user32, "first", *[flag for _ in range(7) for flag in ["--key", "tab"]])
            head = self.read_session(path)["session"]["head_hash"]
            self.session_run(path, binary, user32, "--session", "finalize", "--expect-head", head)
            report = self.read_session(path)
            NATIVE_INPUT._apply_observations(report, NATIVE_INPUT._validate_observations(self.semantic_observations()))
            report["semantic_observation"]["dispatch_binding"] = NATIVE_INPUT._observation_binding(
                report, hashlib.sha256(path.read_bytes()).hexdigest()
            )
            NATIVE_INPUT._refresh_gate(report)
            self.assertTrue(report["native_os_input_verified"])
            directory = NATIVE_INPUT._session_records(path, report["session"]["session_id"])
            (directory / "000000.json").write_text("corrupt", encoding="utf-8")
            NATIVE_INPUT._refresh_gate(report)
            self.assertFalse(report["native_os_input_verified"])
            self.assertFalse(report["semantic_observation"]["promotion_checks"]["finalized_session_integrity"])

    def test_session_rejects_invalid_hash_paths_and_boolean_integer_metadata(self) -> None:
        mutations = [
            (("session", "schema_version"), True),
            (("session", "source_identity", "sha256"), "g" * 64),
            (("session", "source_identity", "path"), "relative-helper.py"),
            (("session", "target", "binary_sha256"), "A" * 64),
            (("session", "target", "hwnd"), True),
            (("session", "target", "process_id"), True),
            (("session", "target", "process_identity", "creation_time"), True),
            (("session", "target", "process_identity", "image_path"), "relative.exe"),
            (("session", "chunk_count"), True),
            (("session", "event_count"), True),
            (("session", "next_sequence"), False),
            (("session", "record_count"), True),
            (("session", "head_hash"), "broken"),
            (("session", "output_path"), "relative.json"),
        ]
        for keys, value in mutations:
            with self.subTest(keys=keys), tempfile.TemporaryDirectory() as folder:
                path, binary, user32 = self.create_session(Path(folder))
                report = self.read_session(path)
                target = report
                for key in keys[:-1]:
                    target = target[key]
                target[keys[-1]] = value
                path.write_text(json.dumps(report), encoding="utf-8")
                with self.assertRaises(ValueError):
                    self.append_session(path, binary, user32, "first", "--key", "tab")
                user32.SendInput.assert_not_called()

    def test_session_json_rejects_duplicate_fields_and_nonfinite_values(self) -> None:
        for mutation in ["duplicate", "nan", "infinity", "overflow"]:
            with self.subTest(mutation=mutation), tempfile.TemporaryDirectory() as folder:
                path, binary, user32 = self.create_session(Path(folder))
                raw = path.read_bytes()
                head = self.read_session(path)["session"]["head_hash"]
                if mutation == "duplicate":
                    raw = raw.replace(b'"schema_version": 1', b'"schema_version": 1, "schema_version": 1', 1)
                else:
                    literal = {"nan": b"NaN", "infinity": b"Infinity", "overflow": b"1e999"}[mutation]
                    raw = raw.rstrip()[:-1] + b', "injected": ' + literal + b"}"
                path.write_bytes(raw)
                with self.assertRaises(ValueError):
                    self.append_session(path, binary, user32, "first", "--key", "tab", expect_head=head)
                user32.SendInput.assert_not_called()

    def test_annotation_json_rejects_duplicate_fields_before_writing_output(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "report.json"
            observer = root / "semantic.json"
            output = root / "annotated.json"
            source.write_text(json.dumps(self.dispatch_report(source)), encoding="utf-8")
            raw = json.dumps(self.semantic_observations()).replace(
                '"schema_version": 2', '"schema_version": 2, "schema_version": 2', 1
            )
            observer.write_text(raw, encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "duplicate JSON field"):
                NATIVE_INPUT._annotate_report(source, observer, output)
            self.assertFalse(output.exists())

    def finalized_session(self, root: Path) -> tuple[Path, Path, mock.Mock]:
        path, binary, user32 = self.create_session(root)
        self.append_session(path, binary, user32, "observed-run", *[flag for _ in range(7) for flag in ["--key", "tab"]])
        head = self.read_session(path)["session"]["head_hash"]
        self.session_run(path, binary, user32, "--session", "finalize", "--expect-head", head)
        return path, binary, user32

    def test_read_only_observer_template_binds_finalized_session_and_leaves_rows_unobserved(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path, _binary, user32 = self.finalized_session(root)
            output = root / "observer-template.json"
            before = path.read_bytes()
            report = self.read_session(path)
            records = NATIVE_INPUT._session_records(path, report["session"]["session_id"])
            archived = {item.name: item.read_bytes() for item in records.iterdir()}
            calls = user32.SendInput.call_count
            args = NATIVE_INPUT.build_parser().parse_args([
                "--prepare-observation", str(path), "--output", str(output),
            ])
            with mock.patch.object(NATIVE_INPUT, "_windows_api") as api:
                self.assertEqual(NATIVE_INPUT.run(args), 0)
                api.assert_not_called()
            template = self.read_session(output)
            self.assertFalse(template["native_os_input_verified"])
            self.assertEqual(template["gate"], "open")
            self.assertTrue(all(step["status"] == "not-run" and step["evidence"] is None for step in template["workflow"]))
            self.assertTrue(template["diagnostics"]["eligible_for_complete_semantic_review"])
            self.assertEqual(template["dispatch_binding"]["dispatch_report_sha256"], hashlib.sha256(before).hexdigest())
            self.assertEqual(template["dispatch_binding"]["session_id"], report["session"]["session_id"])
            self.assertEqual([event["sequence"] for event in template["diagnostics"]["events"]], list(range(7)))
            self.assertEqual(template["diagnostics"]["chunks"][0]["sequence_end"], 6)
            self.assertEqual(list(template["required_observations"]), list(NATIVE_INPUT.WORKFLOW_IDS))
            self.assertEqual(path.read_bytes(), before)
            self.assertEqual({item.name: item.read_bytes() for item in records.iterdir()}, archived)
            self.assertEqual(user32.SendInput.call_count, calls)
            self.assertEqual(len(NATIVE_INPUT._validate_observations(template)), 7)

    def test_generated_bound_template_can_be_completed_by_an_external_observer(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path, _binary, _user32 = self.finalized_session(root)
            observer_path = root / "observer.json"
            NATIVE_INPUT._prepare_observation(path, observer_path)
            observer = self.read_session(observer_path)
            observer["workflow"] = self.semantic_observations()["workflow"]
            observer_path.write_text(json.dumps(observer), encoding="utf-8")
            output = root / "annotated.json"
            NATIVE_INPUT._annotate_report(path, observer_path, output)
            annotated = self.read_session(output)
            self.assertTrue(annotated["native_os_input_verified"])
            self.assertTrue(annotated["semantic_observation"]["promotion_checks"]["semantic_dispatch_binding"])
            self.assertEqual(annotated["semantic_observation"]["dispatch_binding"], observer["dispatch_binding"])

    def test_session_observation_rejects_missing_or_mismatched_dispatch_binding(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path, _binary, _user32 = self.finalized_session(root)
            report = self.read_session(path)
            valid = NATIVE_INPUT._observation_binding(report, hashlib.sha256(path.read_bytes()).hexdigest())
            for key in [None, "session_id", "session_head_hash", "record_head_hash", "binary_sha256",
                        "recorder_sha256", "dispatch_report_sha256", "schema_version"]:
                with self.subTest(key=key):
                    observer = self.semantic_observations()
                    if key is not None:
                        binding = dict(valid)
                        binding[key] = True if key == "schema_version" else "wrong-run"
                        observer["dispatch_binding"] = binding
                    observer_path = root / "observer.json"
                    observer_path.write_text(json.dumps(observer), encoding="utf-8")
                    output = root / "annotated.json"
                    with self.assertRaisesRegex(ValueError, "dispatch_binding"):
                        NATIVE_INPUT._annotate_report(path, observer_path, output)
                    self.assertFalse(output.exists())

    def test_observer_binding_rejects_changed_raw_bytes_even_when_trace_projection_matches(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path, _binary, _user32 = self.finalized_session(root)
            observer_path = root / "observer.json"
            NATIVE_INPUT._prepare_observation(path, observer_path)
            observer = self.read_session(observer_path)
            observer["workflow"] = self.semantic_observations()["workflow"]
            observer_path.write_text(json.dumps(observer), encoding="utf-8")
            path.write_bytes(path.read_bytes() + b"\n")
            NATIVE_INPUT._validate_session_report(self.read_session(path), path)
            with self.assertRaisesRegex(ValueError, "dispatch_binding"):
                NATIVE_INPUT._annotate_report(path, observer_path, root / "annotated.json")

    def test_observer_template_explains_active_and_corrupt_session_blockers(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path, _binary, _user32 = self.create_session(root)
            active_output = root / "active-observer.json"
            NATIVE_INPUT._prepare_observation(path, active_output)
            active = self.read_session(active_output)
            self.assertFalse(active["diagnostics"]["eligible_for_complete_semantic_review"])
            self.assertIsNone(active["dispatch_binding"])
            self.assertTrue(any("finalized" in item for item in active["diagnostics"]["blockers"]))
            directory = NATIVE_INPUT._session_records(path, self.read_session(path)["session"]["session_id"])
            (directory / "000000.json").write_text("corrupt", encoding="utf-8")
            corrupt_output = root / "corrupt-observer.json"
            NATIVE_INPUT._prepare_observation(path, corrupt_output)
            corrupt = self.read_session(corrupt_output)
            self.assertFalse(corrupt["diagnostics"]["finalized_session_integrity"])
            self.assertFalse(corrupt["native_os_input_verified"])
            self.assertTrue(any("session integrity" in item for item in corrupt["diagnostics"]["blockers"]))

    def test_observer_template_diagnoses_legacy_single_packet_without_inventing_semantics(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path = root / "legacy.json"
            path.write_text(json.dumps(self.dispatch_report(path, count=1)), encoding="utf-8")
            output = root / "observer.json"
            with mock.patch.object(NATIVE_INPUT, "_windows_api") as api:
                NATIVE_INPUT._prepare_observation(path, output)
                api.assert_not_called()
            value = self.read_session(output)
            self.assertTrue(value["diagnostics"]["dispatch_trace_valid"])
            self.assertFalse(value["diagnostics"]["eligible_for_complete_semantic_review"])
            self.assertEqual(value["dispatch_binding"]["session_id"], None)
            self.assertTrue(any("seven" in item for item in value["diagnostics"]["blockers"]))
            self.assertTrue(all(step["status"] == "not-run" for step in value["workflow"]))

    def test_observer_template_never_overwrites_its_source_or_an_existing_observation(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path = root / "source.json"
            path.write_text(json.dumps(self.dispatch_report(path)), encoding="utf-8")
            before = path.read_bytes()
            with self.assertRaisesRegex(ValueError, "new output path"):
                NATIVE_INPUT._prepare_observation(path, path)
            output = root / "existing-observer.json"
            output.write_text("retained observer result", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "new output path"):
                NATIVE_INPUT._prepare_observation(path, output)
            self.assertEqual(path.read_bytes(), before)
            self.assertEqual(output.read_text(encoding="utf-8"), "retained observer result")

    def test_read_only_observer_mode_rejects_dispatch_and_mutation_options(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for flags in [["--send-input", "--key", "tab"], ["--session", "create"], ["--launch"],
                          ["--annotate-report", "source.json"], ["--observation-file", "observer.json"]]:
                with self.subTest(flags=flags):
                    args = NATIVE_INPUT.build_parser().parse_args([
                        "--prepare-observation", str(root / "source.json"), "--output", str(root / "observer.json"), *flags,
                    ])
                    with mock.patch.object(NATIVE_INPUT, "_windows_api") as api:
                        with self.assertRaisesRegex(ValueError, "read-only"):
                            NATIVE_INPUT.run(args)
                        api.assert_not_called()

    def test_observer_preparation_and_annotation_use_bounded_evidence_reads(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "oversized.json"
            source.write_bytes(b" " * 65)
            output = root / "observer.json"
            with mock.patch.object(NATIVE_INPUT, "MAX_SESSION_RECORD_BYTES", 64):
                with self.assertRaisesRegex(ValueError, "bounded read limit"):
                    NATIVE_INPUT._prepare_observation(source, output)
                with self.assertRaisesRegex(ValueError, "bounded read limit"):
                    NATIVE_INPUT._annotate_report(source, source, output)
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
