import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools import viewer_smoke


class ViewerSmokeTest(unittest.TestCase):
    def test_capture_retries_until_a_nonblack_frame_is_presented(self):
        captures = []
        readiness = iter([False, False, True])
        sleeps = []

        attempts = viewer_smoke.wait_for_rendered_frame(
            lambda: captures.append("capture"),
            lambda: next(readiness),
            timeout=2.0,
            interval=0.1,
            clock=lambda: 0.0,
            sleep=sleeps.append,
        )

        self.assertEqual(len(captures), 3)
        self.assertEqual(attempts, 3)
        self.assertEqual(sleeps, [0.1, 0.1])

    def test_transition_requires_a_changed_and_stable_frame(self):
        # Three polls: still the previous page, changed but not yet stable,
        # then the identical changed frame again (the stable list capture).
        signatures = iter([bytes(1024), bytes([100]) * 1024, bytes([100]) * 1024])
        hashes = iter(["list-hash", "list-hash"])
        captures = []
        sleeps = []

        attempts, signature, pixel_hash, stable = viewer_smoke.wait_for_page_transition(
            lambda: captures.append("capture"),
            lambda: True,
            lambda: next(signatures),
            lambda: next(hashes),
            bytes(1024),
            timeout=5.0,
            interval=0.1,
            clock=lambda: 0.0,
            sleep=sleeps.append,
        )

        self.assertEqual(attempts, 3)
        self.assertEqual(len(captures), 3)
        self.assertEqual(signature, bytes([100]) * 1024)
        self.assertEqual(pixel_hash, "list-hash")
        self.assertTrue(stable)
        self.assertEqual(sleeps, [0.1, 0.1])

    def test_transition_fails_when_changed_frame_never_stabilizes(self):
        class FakeClock:
            def __init__(self):
                self.now = 0.0

            def __call__(self):
                return self.now

            def sleep(self, interval):
                self.now += interval

        clock = FakeClock()
        counter = iter(range(100))
        with self.assertRaisesRegex(TimeoutError, "did not change and stabilize"):
            viewer_smoke.wait_for_page_transition(
                lambda: None,
                lambda: True,
                lambda: bytes([100]) * 1024,
                lambda: f"hash-{next(counter)}",
                bytes(1024),
                timeout=0.35,
                interval=0.1,
                clock=clock,
                sleep=clock.sleep,
            )

    def test_transition_can_accept_first_changed_frame_when_not_stable_required(self):
        attempts, _, pixel_hash, stable = viewer_smoke.wait_for_page_transition(
            lambda: None,
            lambda: True,
            lambda: bytes([100]) * 1024,
            lambda: self.fail("pixel hash must not be read when require_stable=False"),
            bytes(1024),
            timeout=5.0,
            interval=0.1,
            require_stable=False,
            clock=lambda: 0.0,
            sleep=lambda _: None,
        )

        self.assertEqual(attempts, 1)
        self.assertIsNone(pixel_hash)
        self.assertFalse(stable)

    def test_capture_fails_if_window_never_presents_pixels(self):
        clock_values = iter([0.0, 0.0, 0.0, 1.0])
        with self.assertRaisesRegex(TimeoutError, "did not present"):
            viewer_smoke.wait_for_rendered_frame(
                lambda: None,
                lambda: False,
                timeout=0.5,
                interval=0.1,
                clock=lambda: next(clock_values),
                sleep=lambda _: None,
            )


class ImportWindowRetryTest(unittest.TestCase):
    def test_import_window_retries_and_removes_stale_frames(self):
        observed = []
        sleeps = []

        def fake_run(argv, check, capture_output, timeout):
            path = Path(argv[-1])
            observed.append(path.read_bytes() if path.exists() else None)
            if len(observed) < 3:
                path.write_bytes(b"partial")
                raise subprocess.CalledProcessError(1, argv, stderr=b"BadMatch")
            path.write_bytes(b"frame")
            return subprocess.CompletedProcess(argv, 0)

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "frame.png"
            path.write_bytes(b"stale")
            with mock.patch.object(viewer_smoke.subprocess, "run", side_effect=fake_run):
                attempts = viewer_smoke.import_window(
                    1, path, delay=0.5, sleep=sleeps.append)
            self.assertEqual(path.read_bytes(), b"frame")
        self.assertEqual(attempts, 3)
        self.assertEqual(sleeps, [0.5, 1.0])
        # The stale file was gone before every attempt, including the first.
        self.assertEqual(observed, [None, None, None])

    def test_import_window_gives_up_after_bounded_attempts(self):
        calls = []

        def always_fails(argv, check, capture_output, timeout):
            calls.append(argv)
            raise subprocess.CalledProcessError(1, argv, stderr=b"BadMatch")

        with tempfile.TemporaryDirectory() as directory, \
                mock.patch.object(viewer_smoke.subprocess, "run", side_effect=always_fails):
            with self.assertRaises(subprocess.CalledProcessError):
                viewer_smoke.import_window(
                    1, Path(directory) / "frame.png", attempts=2, delay=0,
                    sleep=lambda _: None)
        self.assertEqual(len(calls), 2)


class IngameProfileTest(unittest.TestCase):
    def test_parse_window_size(self):
        self.assertEqual(viewer_smoke.parse_window_size("1280x720"), (1280, 720))
        self.assertIsNone(viewer_smoke.parse_window_size(None))
        with self.assertRaises(ValueError):
            viewer_smoke.parse_window_size("1280")
        with self.assertRaises(ValueError):
            viewer_smoke.parse_window_size("0x720")

    def test_ingame_profile_uses_hud_auto_scale(self):
        gui3 = viewer_smoke.ingame_profile(1280, 720)
        self.assertEqual(gui3["gui_scale"], 3)
        self.assertEqual((gui3["scaled_width"], gui3["scaled_height"]), (427, 240))
        # GUI1 is the blocked case: auto scale is 2, not the native profile's 1.
        gui1 = viewer_smoke.ingame_profile(854, 480)
        self.assertEqual(gui1["gui_scale"], 2)
        self.assertNotEqual(gui1["gui_scale"], 1)
        self.assertEqual((gui1["scaled_width"], gui1["scaled_height"]), (427, 240))

    def test_ingame_profile_uses_pinned_gui_setting(self):
        # The setting is an upper bound (native qq), not a forced scale.
        gui1 = viewer_smoke.ingame_profile(854, 480, 1)
        self.assertEqual(gui1["gui_scale"], 1)
        self.assertEqual(gui1["gui_scale_setting"], 1)
        self.assertEqual((gui1["scaled_width"], gui1["scaled_height"]), (854, 480))
        gui3 = viewer_smoke.ingame_profile(1280, 720, 3)
        self.assertEqual(gui3["gui_scale"], 3)
        self.assertEqual((gui3["scaled_width"], gui3["scaled_height"]), (427, 240))
        capped = viewer_smoke.ingame_profile(854, 480, 3)
        self.assertEqual(capped["gui_scale"], 2)
        # Setting 0 keeps the auto path used before A01.
        self.assertEqual(viewer_smoke.ingame_profile(854, 480, 0)["gui_scale"], 2)

    def test_hotbar_rect_matches_hud_layout(self):
        profile = viewer_smoke.ingame_profile(1280, 720)
        self.assertEqual(viewer_smoke.hotbar_rect(profile), (366, 654, 546, 66))


if __name__ == "__main__":
    unittest.main()
