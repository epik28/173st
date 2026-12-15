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


POLICY_V2_PATH = ROOT / "tests/fixtures/ui_parity/pixel_policy_v2.json"
# SHA-256 of the pinned v2 policy file bytes. Any change to the policy must
# update this pin deliberately, together with v2's extends_v1 chain.
PINNED_POLICY_V2_SHA256 = "3f3ccbe2e6587911abb8bfa95de6beb13380e4687749ab83c5066f5b909730d1"

INVENTORY_REGION_NAMES = [
    "inventory.chrome.top", "inventory.chrome.bottom",
    "inventory.chrome.left", "inventory.chrome.right",
    "inventory.armor", "inventory.crafting_grid",
    "inventory.crafting_result", "inventory.main_slots",
]
GUI3 = {"name": "1280x720-gui3", "width": 1280, "height": 720, "gui_scale": 3,
        "scale_factor": 3, "scaled_width": 427, "scaled_height": 240}
GUI1 = {"name": "854x480-gui1", "width": 854, "height": 480, "gui_scale": 1,
        "scale_factor": 1, "scaled_width": 854, "scaled_height": 480}


class PixelPolicyV2Test(unittest.TestCase):
    def test_v2_file_is_pinned_and_extends_the_unchanged_v1(self):
        raw = POLICY_V2_PATH.read_bytes()
        self.assertEqual(hashlib.sha256(raw).hexdigest(), PINNED_POLICY_V2_SHA256)
        policy, digest = parity.load_policy(POLICY_V2_PATH)
        self.assertEqual(digest, PINNED_POLICY_V2_SHA256)
        self.assertEqual(policy, parity.EXPECTED_POLICY_V2)
        self.assertEqual(policy["schema_version"], 2)
        self.assertEqual(policy["extends_v1"]["sha256"], PINNED_POLICY_SHA256)
        v1 = json.loads(POLICY_PATH.read_text(encoding="utf-8"))
        self.assertEqual(v1, parity.EXPECTED_POLICY)
        self.assertEqual(hashlib.sha256(POLICY_PATH.read_bytes()).hexdigest(),
                         PINNED_POLICY_SHA256)

    def test_any_v2_mutation_is_rejected(self):
        policy = json.loads(POLICY_V2_PATH.read_text(encoding="utf-8"))
        mutations = [
            lambda data: data.__setitem__("schema_version", 1),
            lambda data: data["extends_v1"].__setitem__("sha256", "0" * 64),
            lambda data: data["global"].__setitem__("exact_fraction_min", 0.5),
            lambda data: data["global"].__setitem__("pixels_over_delta_8_max", 100),
            lambda data: data["regions"].__setitem__("centroid_shift_px_max", 2.0),
            lambda data: data["capture_constraints"].__setitem__(
                "profiles", [[800, 600, 1]]),
            lambda data: data["capture_constraints"].__setitem__(
                "save_fixture_sha256", "0" * 64),
            lambda data: data["masks"]["detected"].append("all"),
            lambda data: data["screens"]["inventory"]["masks"].append("explicit_logical_rect"),
            lambda data: data["screens"]["inventory"]["regions"].pop(),
            lambda data: data["screens"]["inventory"].__setitem__("rust_capture", "hud"),
            lambda data: data["evaluation_area"].__setitem__("mode", "global"),
            lambda data: data.pop("immutability"),
        ]
        for index, mutate in enumerate(mutations):
            with self.subTest(mutation=index):
                candidate = copy.deepcopy(policy)
                mutate(candidate)
                with self.assertRaisesRegex(ValueError, "differs from pinned v2"):
                    parity.validate_policy_v2(candidate)

    def test_mutated_v2_file_is_rejected_on_load(self):
        policy = json.loads(POLICY_V2_PATH.read_text(encoding="utf-8"))
        policy["global"]["mean_absolute_error_max"] = 5.0
        with tempfile.TemporaryDirectory() as directory:
            candidate = Path(directory) / "pixel_policy_v2.json"
            candidate.write_text(json.dumps(policy), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "differs from pinned v2"):
                parity.load_policy(candidate)

    def test_v2_requires_the_intact_v1_policy(self):
        policy = json.loads(POLICY_V2_PATH.read_text(encoding="utf-8"))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "tests/fixtures/menu_parity").mkdir(parents=True)
            (root / "tests/fixtures/menu_parity/pixel_policy.json").write_text(
                json.dumps({**parity.EXPECTED_POLICY, "scope": "mutated"}),
                encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "extended v1 policy"):
                parity.verify_extends_v1(policy, root=root)


class InventoryRegionGeometryTest(unittest.TestCase):
    def test_regions_are_exactly_the_card_order_and_names(self):
        self.assertEqual(list(parity.INVENTORY_REGION_RECTS), INVENTORY_REGION_NAMES)
        self.assertEqual(parity.INVENTORY_PANEL_SIZE, (176, 166))

    def test_origin_is_native_int_division(self):
        self.assertEqual(parity.inventory_panel_origin(GUI3), (125, 37))
        self.assertEqual(parity.inventory_panel_origin(GUI1), (339, 157))
        self.assertEqual(parity.inventory_region_logical_rects(GUI3)["inventory.chrome.top"],
                         [127, 37, 171, 8])

    def test_union_is_19468_declared_but_19316_exact(self):
        # The card's 19 468 is the sum of the eight rect areas. The exact set
        # union is 152 px smaller: inventory.chrome.right [168,8,8,152]
        # overlaps inventory.main_slots [8,84,162,76] on x 168..170, y 84..160.
        for profile in (GUI3, GUI1):
            union, declared, overlap = parity.region_union_pixels(profile)
            self.assertEqual((union, declared, overlap), (19316, 19468, 152))

    def test_physical_union_scales_with_gui_scale(self):
        spans3 = parity._union_spans(parity.region_union_rects(GUI3), 1280, 720)
        spans1 = parity._union_spans(parity.region_union_rects(GUI1), 854, 480)
        self.assertEqual(parity._spans_pixel_count(spans3), 19316 * 9)
        self.assertEqual(parity._spans_pixel_count(spans1), 19316)
        self.assertEqual(parity.region_union_rects(GUI3)[0], [381, 111, 513, 24])


class RegionUnionCompareTest(unittest.TestCase):
    def setUp(self):
        self.policy, _ = parity.load_policy(POLICY_V2_PATH)
        self.profile = {"name": "test-320x240-gui1", "width": 320, "height": 240,
                        "gui_scale": 1, "scale_factor": 1,
                        "scaled_width": 320, "scaled_height": 240}

    def pattern(self, width=320, height=240, shift_x=0):
        data = bytearray()
        for y in range(height):
            for x in range(width):
                source_x = (x - shift_x) % width
                data.extend(((source_x * 37) % 256, (y * 53) % 256, 200))
        return bytes(data)

    def compare(self, native, rust):
        return parity.compare_region_union(
            native, rust, 320, 240, self.profile, "inventory", self.policy)

    def test_identical_frames_pass_and_count_excluded_pixels(self):
        native = self.pattern()
        result = self.compare(native, native)
        self.assertEqual(result["verdict"], "PASS")
        self.assertEqual(result["failure_reasons"], [])
        self.assertEqual(result["residual_count"], 0)
        metrics = result["global_metrics"]
        self.assertEqual(metrics["exact_fraction"], 1.0)
        self.assertEqual(metrics["compared_pixels"], 19316)
        self.assertEqual(metrics["excluded_pixels"], 320 * 240 - 19316)
        self.assertEqual(metrics["union_pixels_logical"], 19316)
        self.assertEqual(metrics["declared_region_area_sum_logical"], 19468)
        self.assertEqual(result["mask_bboxes"]["applied_masks"], [])
        self.assertEqual(len(result["region_metrics"]), 8)
        for name, region in result["region_metrics"].items():
            self.assertEqual(region["status"], "evaluated", name)
            self.assertEqual(region["exact_fraction"], 1.0, name)

    def test_one_logical_pixel_shift_inside_a_region_fails(self):
        native = self.pattern()
        shifted = self.pattern(shift_x=1)
        result = self.compare(native, shifted)
        self.assertEqual(result["verdict"], "FAIL")
        self.assertGreater(result["global_metrics"]["pixels_over_delta_8"], 8)
        self.assertTrue(any("exact_fraction" in reason
                            for reason in result["failure_reasons"]))
        self.assertGreater(result["residual_count"], 0)

    def test_world_change_outside_the_region_union_passes(self):
        native = self.pattern()
        rust = bytearray(native)
        for y in range(220, 240):
            for x in range(0, 20):
                offset = (y * 320 + x) * 3
                rust[offset:offset + 3] = bytes((255, 255, 255))
        result = self.compare(native, bytes(rust))
        self.assertEqual(result["verdict"], "PASS")
        self.assertEqual(result["failure_reasons"], [])
        self.assertEqual(result["residual_count"], 0)
        self.assertEqual(result["global_metrics"]["exact_fraction"], 1.0)
        self.assertEqual(result["global_metrics"]["excluded_pixels"], 320 * 240 - 19316)

    def test_panel_mutation_inside_a_chrome_region_fails(self):
        native = self.pattern()
        rust = bytearray(native)
        # inventory.chrome.top starts at panel origin (72, 37) + (2, 0).
        offset = ((37 + 2) * 320 + (72 + 4)) * 3
        rust[offset:offset + 3] = bytes((0, 0, 0))
        result = self.compare(native, bytes(rust))
        self.assertEqual(result["verdict"], "FAIL")
        self.assertEqual(result["residual_count"], 1)


class InGameManifestTest(unittest.TestCase):
    """The in-game native manifest is one flat capture, not a captures list."""

    @unittest.skipUnless(shutil.which("convert"),
                         "ImageMagick convert is required for PNG integration frames")
    def test_flat_inventory_manifest_pairs_with_rust_report(self):
        def write_png(path):
            subprocess.run(
                ["convert", "-size", "1280x720", "gradient:#204060-#c08040", str(path)],
                check=True, capture_output=True, timeout=30)

        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            native_dir = directory / "native"
            rust_dir = directory / "rust"
            native_dir.mkdir()
            rust_dir.mkdir()
            native_png = native_dir / "inventory_frame.png"
            write_png(native_png)
            rust_png = rust_dir / "inventory-1.png"
            rust_png_2 = rust_dir / "inventory-2.png"
            shutil.copyfile(native_png, rust_png)
            shutil.copyfile(native_png, rust_png_2)
            frame = {"path": str(native_png), "sha256": parity.sha256_file(native_png),
                     "dimensions": [1280, 720]}
            manifest = {
                "schema_version": 2,
                "client": {"sha256": parity.EXPECTED_POLICY["capture_constraints"]
                           ["same_pinned_jar_sha256"]},
                "profile": GUI3,
                "actual_viewport_window": {"width": 1280, "height": 720, "x": 0, "y": 0},
                "environment": {"TZ": "UTC", "jvm_locale": "en_US"},
                "pointer_before_inventory": [0, 0],
                "bad_file_descriptor_in_log": False,
                "save_fixture_sha256":
                    "d23bb1a5a829618a422ef692cae701eb46e4d0584f0b848c9379c591acd7069d",
                "staged_level_dat_sha256": "0" * 64,
                "inventory_frames": [frame, frame],
                "inventory_frame": frame,
            }
            rust_report = {
                "screen": "inventory",
                "game_window_size": {"width": 1280, "height": 720},
                "ingame_gui_scale": 3,
                "logical_size": [427, 240],
                "environment": {"TZ": "UTC"},
                "pointer_before_inventory": [0, 0],
                "inventory_frames": [{"path": str(rust_png)},
                                     {"path": str(rust_png_2)}],
                "captures": [str(rust_png), str(rust_png_2)],
            }
            manifest_path = native_dir / "manifest.json"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
            rust_path = rust_dir / "report.json"
            rust_path.write_text(json.dumps(rust_report), encoding="utf-8")
            report_path = directory / "pixel-report.json"
            argv = ["--native", str(manifest_path), "--rust", str(rust_path),
                    "--policy", str(POLICY_V2_PATH), "--screen", "inventory",
                    "--allow-partial-profiles", "--report", str(report_path)]

            self.assertEqual(parity.main(argv), 0)
            report = json.loads(report_path.read_text(encoding="utf-8"))
            self.assertEqual(report["verdict"], "PASS")
            self.assertEqual(len(report["pairs"]), 1)
            self.assertEqual(report["pairs"][0]["profile"], "1280x720-gui3")
            self.assertEqual(len(report["pairs"][0]["region_metrics"]), 8)
            for field in parity.EXPECTED_POLICY_V2["report_required"]:
                self.assertIn(field, report)

            # Negative control: one logical pixel (three physical) shift fails.
            subprocess.run(["convert", str(native_png), "-roll", "+0+3", str(rust_png)],
                           check=True, capture_output=True, timeout=30)
            shutil.copyfile(rust_png, rust_png_2)
            self.assertEqual(parity.main(argv), 1)
            report = json.loads(report_path.read_text(encoding="utf-8"))
            self.assertEqual(report["verdict"], "FAIL")
            self.assertTrue(any("exact_fraction" in reason
                                for reason in report["pairs"][0]["failure_reasons"]))


if __name__ == "__main__":
    unittest.main()
