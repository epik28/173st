import sys
import unittest
from pathlib import Path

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


if __name__ == "__main__":
    unittest.main()
