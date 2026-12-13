import copy
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.oracle import menu_pixel_parity as parity


POLICY_PATH = ROOT / "tests/fixtures/menu_parity/pixel_policy.json"
# SHA-256 of the pinned v1 policy file bytes. Any change to the policy must
# update this pin deliberately, together with a new policy version.
PINNED_POLICY_SHA256 = "4a3f42602966f5171b2017ce2fb12acef4f5a0ef0ed8224907c26d89f6b020de"


def small_profile():
    return {"name": "test-64x48-gui1", "width": 64, "height": 48, "gui_scale": 1,
            "scale_factor": 1, "scaled_width": 64, "scaled_height": 48}


def pattern_buffer(width, height, shift_x=0):
    data = bytearray()
    for y in range(height):
        for x in range(width):
            source_x = (x - shift_x) % width
            data.extend(((source_x * 37) % 256, (y * 53) % 256, 200))
    return bytes(data)


def solid_buffer(width, height, rgb=(64, 64, 64)):
    return bytes(rgb) * (width * height)


class PixelPolicyTest(unittest.TestCase):
    def test_policy_file_is_the_pinned_v1_exactly(self):
        raw = POLICY_PATH.read_bytes()
        self.assertEqual(hashlib.sha256(raw).hexdigest(), PINNED_POLICY_SHA256)
        policy = parity.load_policy(POLICY_PATH)[0]
        self.assertEqual(policy, parity.EXPECTED_POLICY)
        self.assertEqual(policy["schema_version"], 1)

    def test_policy_load_records_sha256(self):
        _, digest = parity.load_policy(POLICY_PATH)
        self.assertEqual(digest, PINNED_POLICY_SHA256)

    def test_any_threshold_change_without_new_version_is_rejected(self):
        policy = json.loads(POLICY_PATH.read_text(encoding="utf-8"))
        mutations = [
            lambda data: data["global"].__setitem__("exact_fraction_min", 0.5),
            lambda data: data["global"].__setitem__("pixels_over_delta_8_max", 100),
            lambda data: data["regions"].__setitem__("centroid_shift_px_max", 2.0),
            lambda data: data["capture_constraints"].__setitem__(
                "profiles", [[800, 600, 1]]),
            lambda data: data["masks"]["splash"]["detect_rgb"].__setitem__("r_min", 10),
            lambda data: data["masks"].__setitem__("hover", "mask everything yellow"),
            lambda data: data.pop("immutability"),
            lambda data: data.__setitem__("schema_version", 2),
        ]
        for index, mutate in enumerate(mutations):
            with self.subTest(mutation=index):
                candidate = copy.deepcopy(policy)
                mutate(candidate)
                with self.assertRaisesRegex(ValueError, "differs from pinned v1"):
                    parity.validate_policy(candidate)

    def test_mutated_policy_file_is_rejected_on_load(self):
        policy = json.loads(POLICY_PATH.read_text(encoding="utf-8"))
        policy["global"]["mean_absolute_error_max"] = 5.0
        with tempfile.TemporaryDirectory() as directory:
            candidate = Path(directory) / "pixel_policy.json"
            candidate.write_text(json.dumps(policy), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "differs from pinned v1"):
                parity.load_policy(candidate)


class RegionGeometryTest(unittest.TestCase):
    def test_gui3_rects_use_java_int_division(self):
        profile = {"name": "1280x720-gui3", "width": 1280, "height": 720, "gui_scale": 3,
                   "scale_factor": 3, "scaled_width": 427, "scaled_height": 240}
        regions = parity.region_rects(profile, "main")
        # 427 // 2 = 213 in Java int arithmetic; logo starts at 213 - 137.
        self.assertEqual(regions["logo"], [76, 30, 310, 44])
        self.assertEqual(regions["button.menu.singleplayer"], [113, 108, 200, 20])
        physical = parity._physical_rect(regions["button.menu.singleplayer"], profile, 1280, 720)
        self.assertEqual(physical, [339, 324, 600, 60])

    def test_world_list_rows_use_native_short_list_centering(self):
        profile = {"name": "1280x720-gui3", "width": 1280, "height": 720, "gui_scale": 3,
                   "scale_factor": 3, "scaled_width": 427, "scaled_height": 240}
        regions = parity.region_rects(profile, "world-list", row_count=3)
        self.assertEqual(regions["row.0"], [103, 52, 220, 36])
        self.assertEqual(regions["row.1"], [103, 88, 220, 36])
        self.assertEqual(regions["row.2"], [103, 124, 220, 36])
        self.assertEqual(regions["button.list.create"], [217, 188, 150, 20])


class CompareBuffersTest(unittest.TestCase):
    def setUp(self):
        self.policy, _ = parity.load_policy(POLICY_PATH)
        self.profile = small_profile()

    def compare(self, native, rust, frame_kind="main", row_count=0):
        return parity.compare_pixel_buffers(
            native, rust, 64, 48, self.profile, frame_kind, self.policy,
            row_count=row_count)

    def test_identical_frames_pass_with_no_residuals(self):
        native = pattern_buffer(64, 48)
        result = self.compare(native, native)
        self.assertEqual(result["verdict"], "PASS")
        self.assertEqual(result["failure_reasons"], [])
        self.assertEqual(result["residual_count"], 0)
        self.assertEqual(result["global_metrics"]["exact_fraction"], 1.0)
        self.assertEqual(result["mask_bboxes"]["mask_rects"], [])

    def test_shifted_frame_fails_negative_control(self):
        native = pattern_buffer(64, 48)
        shifted = pattern_buffer(64, 48, shift_x=1)
        result = self.compare(native, shifted)
        self.assertEqual(result["verdict"], "FAIL")
        self.assertGreater(result["global_metrics"]["pixels_over_delta_8"], 8)
        self.assertTrue(any("exact_fraction" in reason
                            for reason in result["failure_reasons"]))
        self.assertGreater(result["residual_count"], 0)

    def test_recolored_block_fails_negative_control(self):
        native = bytearray(solid_buffer(64, 48))
        rust = bytearray(native)
        for y in range(10, 20):
            for x in range(10, 20):
                offset = (y * 64 + x) * 3
                rust[offset:offset + 3] = bytes((255, 255, 255))
        result = self.compare(bytes(native), bytes(rust))
        self.assertEqual(result["verdict"], "FAIL")
        self.assertEqual(result["global_metrics"]["pixels_over_delta_8"], 100)
        self.assertEqual(result["residual_count"], 100)
        self.assertEqual(result["global_metrics"]["largest_component_over_delta_8_px"], 100)

    def test_sub_threshold_difference_is_counted_not_listed(self):
        native = bytearray(solid_buffer(64, 48))
        rust = bytearray(native)
        rust[0:3] = bytes((67, 64, 64))
        result = self.compare(bytes(native), bytes(rust))
        self.assertEqual(result["verdict"], "PASS")
        # Delta 3 is within the policy tolerance: it is counted and
        # histogrammed in the metrics, not listed as a residual pixel.
        self.assertEqual(result["residual_count"], 0)
        self.assertEqual(result["residual_pixels"], [])
        self.assertEqual(result["global_metrics"]["non_exact_pixels_le_delta_8"], 1)
        self.assertEqual(result["global_metrics"]["pixel_max_delta_histogram"], {"3": 1})

    def test_over_threshold_residual_is_listed_compactly(self):
        native = bytearray(solid_buffer(64, 48))
        rust = bytearray(native)
        rust[0:3] = bytes((64 + 40, 64, 64))
        result = self.compare(bytes(native), bytes(rust))
        self.assertEqual(result["residual_count"], 1)
        # Compact encoding: [x, y, native_rgb, rust_rgb, max_channel_delta].
        self.assertEqual(result["residual_pixels"][0], [0, 0, [64, 64, 64], [104, 64, 64], 40])

    def test_splash_only_difference_is_masked_and_recorded(self):
        native = bytearray(solid_buffer(64, 48))
        rust = bytearray(native)
        for y in range(5, 10):
            for x in range(5, 15):
                offset = (y * 64 + x) * 3
                native[offset:offset + 3] = bytes((255, 255, 0))
        for y in range(20, 25):
            for x in range(30, 40):
                offset = (y * 64 + x) * 3
                rust[offset:offset + 3] = bytes((255, 255, 0))
        result = self.compare(bytes(native), bytes(rust))
        self.assertEqual(result["verdict"], "PASS")
        self.assertEqual(result["residual_count"], 0)
        self.assertIsNotNone(result["mask_bboxes"]["native_yellow_bbox"])
        self.assertIsNotNone(result["mask_bboxes"]["rust_yellow_bbox"])
        self.assertEqual(len(result["mask_bboxes"]["mask_rects"]), 2)
        self.assertGreater(result["masked_fraction"], 0.0)


@unittest.skipUnless(shutil.which("convert"),
                     "ImageMagick convert is required for PNG integration frames")
class CliIntegrationTest(unittest.TestCase):
    """End-to-end manifest/report plumbing at the pinned 854x480/GUI 1 profile."""

    def write_png(self, path, rgb, width=854, height=480):
        result = subprocess.run(
            ["convert", "-size", f"{width}x{height}", "-depth", "8", "rgb:-", str(path)],
            input=rgb, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr.decode(errors="replace"))

    def pattern(self, shift_x=0):
        # Vertical 20 px red stripes on a blue field: shifting by one pixel
        # changes only the stripe-boundary columns, which keeps the negative
        # control report small while still failing every threshold. Blue is
        # 200 everywhere, so no pixel meets the yellow splash detection.
        width, height = 854, 480
        tile = bytes((180,)) * 20 + bytes((40,)) * 20
        red_row = (tile * (width // len(tile) + 1))[:width]
        if shift_x:
            red_row = red_row[-shift_x:] + red_row[:-shift_x]
        data = bytearray()
        for y in range(height):
            green_row = bytes(((y * 7) % 256,)) * width
            blue_row = bytes((200,)) * width
            row = bytearray(width * 3)
            row[0::3] = red_row
            row[1::3] = green_row
            row[2::3] = blue_row
            data.extend(row)
        return bytes(data)

    def build_case(self, directory, shifted):
        native_dir = directory / "native-frames"
        rust_dir = directory / ("rust-shifted" if shifted else "rust-identical")
        native_dir.mkdir(parents=True)
        rust_dir.mkdir(parents=True)
        native_rgb = self.pattern()
        rust_rgb = self.pattern(shift_x=1) if shifted else native_rgb
        frames = []
        for frame_name in ("main", "list"):
            native_path = native_dir / f"854x480-gui1-{frame_name}.png"
            rust_name = "main-menu.png" if frame_name == "main" else "world-list.png"
            rust_path = rust_dir / rust_name
            self.write_png(native_path, native_rgb)
            self.write_png(rust_path, rust_rgb)
            frames.append((frame_name, native_path, rust_path))
        manifest = {
            "schema_version": 1,
            "client": {"sha256": parity.EXPECTED_POLICY["capture_constraints"]["same_pinned_jar_sha256"]},
            "save_set": "parity",
            "captures": [{
                "profile": {"name": "854x480-gui1", "width": 854, "height": 480,
                            "gui_scale": 1, "scale_factor": 1,
                            "scaled_width": 854, "scaled_height": 480},
                "actual_viewport_window": {"width": 854, "height": 480},
                "environment": {"TZ": "UTC", "jvm_locale": "en_US"},
                "pointer_before_main": [0, 0],
                "bad_file_descriptor_in_log": False,
                "verified_world_rows": [10, 10, 10],
                "main_frame": {"path": str(frames[0][1]),
                               "sha256": parity.sha256_file(frames[0][1]),
                               "dimensions": [854, 480]},
                "world_list_initial_frame": {"path": str(frames[1][1]),
                                              "sha256": parity.sha256_file(frames[1][1]),
                                              "dimensions": [854, 480]},
            }],
        }
        manifest_path = native_dir / "manifest.json"
        manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
        rust_report = {
            "scope": "test",
            "captures": [str(frames[0][2]), str(frames[1][2])],
            "gui_scale_setting": 1,
            "window_size": {"width": 854, "height": 480},
            "logical_size": [854, 480],
            "environment": {"TZ": "UTC"},
            "pointer_before_main": [0, 0],
            "result": "test",
        }
        rust_report_path = rust_dir / "report.json"
        rust_report_path.write_text(json.dumps(rust_report), encoding="utf-8")
        return manifest_path, rust_report_path

    def run_parity(self, directory, manifest_path, rust_report_path):
        report_path = directory / "pixel-report.json"
        exit_code = parity.main([
            "--native", str(manifest_path),
            "--rust", str(rust_report_path),
            "--policy", str(POLICY_PATH),
            "--report", str(report_path),
            "--allow-partial-profiles",
        ])
        return exit_code, json.loads(report_path.read_text(encoding="utf-8"))

    def test_cli_identical_frames_pass_and_report_required_fields(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            manifest, rust_report = self.build_case(directory, shifted=False)
            exit_code, report = self.run_parity(directory, manifest, rust_report)
            self.assertEqual(exit_code, 0)
            self.assertEqual(report["verdict"], "PASS")
            self.assertEqual(report["policy_sha256"], PINNED_POLICY_SHA256)
            for field in parity.EXPECTED_POLICY["report_required"]:
                self.assertIn(field, report)
            self.assertEqual(report["residual_pixels"]["854x480-gui1/main"], [])

    def test_cli_shifted_frame_fails_negative_control(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            manifest, rust_report = self.build_case(directory, shifted=True)
            exit_code, report = self.run_parity(directory, manifest, rust_report)
            self.assertEqual(exit_code, 1)
            self.assertEqual(report["verdict"], "FAIL")
            for pair in report["pairs"]:
                self.assertEqual(pair["verdict"], "FAIL")
                self.assertGreater(pair["residual_count"], 0)
            self.assertEqual(report["policy_sha256"], PINNED_POLICY_SHA256)


if __name__ == "__main__":
    unittest.main()
