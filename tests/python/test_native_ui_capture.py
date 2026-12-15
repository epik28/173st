import gzip
import hashlib
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "tools/oracle"))

import native_menu_capture as menu
import native_world_frame_capture as native_capture
from native_world_frame_capture import (
    EXPECTED_UI_SAVE_FIXTURE,
    UI_SAVE_FIXTURE,
    UI_SAVE_FIXTURE_SHA256,
    emit_prism,
    hotbar_readiness,
    load_ui_save_fixture,
    ui_chunk_nbt,
    ui_level_dat,
    ui_world_files,
)
from menu_pixel_parity import load_policy

POLICY_V2 = ROOT / "tests/fixtures/ui_parity/pixel_policy_v2.json"

# SHA-256 of the generated fixture world (level.dat and the four region files),
# pinned before any capture run. Any change to the fixture or generator must
# update these deliberately.
PINNED_WORLD_SHA256 = {
    "level.dat": "3f0c3e5bbd8b48c38f3ee6172b5440b3393dab1d0986424092ad268a740108d4",
    "region/r.-1.-1.mcr": "8a1829558443c9f8f9081f37e7e1b4fcc44891351b9be2c06390cb2b4ec98fa3",
    "region/r.0.-1.mcr": "3162f6eaba477552bd52a9ad464e04d4314d3b196bac2105852afa32cdb14222",
    "region/r.-1.0.mcr": "b9c31c5d996786066f638dbf2c231e7d9128190d6b5ef53cc8791163166309d7",
    "region/r.0.0.mcr": "fa2830e2deba96d5bad42c67875c8e31fa732dde8519be2d15cb14ae6d6f48ce",
}


class NbtReader:
    """Minimal big-endian NBT reader for the fixture assertions."""

    def __init__(self, data):
        self.data = data
        self.offset = 0

    def take(self, count):
        value = self.data[self.offset:self.offset + count]
        self.offset += count
        return value

    def number(self, fmt):
        return struct.unpack(fmt, self.take(struct.calcsize(fmt)))[0]

    def string(self):
        length = self.number(">H")
        return self.take(length).decode("utf-8")

    def named(self):
        tag_type = self.number(">B")
        if tag_type == 0:
            return None, None
        name = self.string()
        return name, self.payload(tag_type)

    def payload(self, tag_type):
        if tag_type == 1:
            return self.number(">b")
        if tag_type == 2:
            return self.number(">h")
        if tag_type == 3:
            return self.number(">i")
        if tag_type == 4:
            return self.number(">q")
        if tag_type == 5:
            return self.number(">f")
        if tag_type == 6:
            return self.number(">d")
        if tag_type == 7:
            return self.take(self.number(">i"))
        if tag_type == 8:
            return self.string()
        if tag_type == 9:
            element = self.number(">B")
            return [self.payload(element) for _ in range(self.number(">i"))]
        if tag_type == 10:
            fields = {}
            while True:
                name, value = self.named()
                if name is None:
                    return fields
                fields[name] = value
        if tag_type == 11:
            return [self.number(">i") for _ in range(self.number(">i"))]
        raise ValueError(f"unsupported NBT tag {tag_type}")


def parse_level_dat(payload):
    raw = gzip.decompress(payload)
    name, value = NbtReader(raw).named()
    assert name == ""
    return value


class UiSaveFixtureTest(unittest.TestCase):
    def test_fixture_sha_matches_tool_and_v2_policy(self):
        raw = UI_SAVE_FIXTURE.read_bytes()
        self.assertEqual(hashlib.sha256(raw).hexdigest(), UI_SAVE_FIXTURE_SHA256)
        policy, _ = load_policy(POLICY_V2)
        self.assertEqual(policy["capture_constraints"]["save_fixture_sha256"],
                         UI_SAVE_FIXTURE_SHA256)
        self.assertEqual(policy["capture_constraints"]["save_fixture"],
                         "tests/fixtures/ui_parity/ui_saves.json")

    def test_fixture_content_is_the_pinned_contract(self):
        fixture, sha = load_ui_save_fixture()
        self.assertEqual(fixture, EXPECTED_UI_SAVE_FIXTURE)
        self.assertEqual(sha, UI_SAVE_FIXTURE_SHA256)
        world = fixture["world"]
        self.assertEqual(world["player"]["Pos"], [8.5, 66.62, 8.5])
        self.assertEqual(len(world["player"]["Inventory"]), 4)
        self.assertTrue(all(stack["Count"] == 1 and stack["Damage"] == 0
                            for stack in world["player"]["Inventory"]))

    def test_mutated_fixture_is_rejected(self):
        fixture = json.loads(UI_SAVE_FIXTURE.read_text(encoding="utf-8"))
        fixture["world"]["spawn"] = [9, 65, 8]
        with tempfile.TemporaryDirectory() as directory:
            candidate = Path(directory) / "ui_saves.json"
            candidate.write_text(json.dumps(fixture), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "hash differs"):
                load_ui_save_fixture(candidate)


class CaptureRetryTest(unittest.TestCase):
    profile = {"name": "test-8x8-gui1", "width": 8, "height": 8, "gui_scale": 1,
               "scale_factor": 1, "scaled_width": 8, "scaled_height": 8}

    def test_capture_frame_retries_and_removes_stale_frames(self):
        observed = []
        sleeps = []

        def fake_capture(window_id, path, profile):
            observed.append(path.read_bytes() if path.exists() else None)
            if len(observed) < 3:
                path.write_bytes(b"partial")
                raise ValueError("ImageMagick import failed for X window 1: BadMatch")
            path.write_bytes(b"\x89PNG\r\n\x1a\nok")
            return {"path": str(path), "sha256": "x", "bytes": 12, "dimensions": [8, 8]}

        with tempfile.TemporaryDirectory() as directory:
            destination = Path(directory) / "frame.png"
            destination.write_bytes(b"stale")
            with mock.patch.object(native_capture.menu, "capture_record",
                                   side_effect=fake_capture):
                record = native_capture.capture_frame(
                    1, destination, self.profile, delay=0.5, sleep=sleeps.append)
            self.assertEqual(destination.read_bytes(), b"\x89PNG\r\n\x1a\nok")
        self.assertEqual(record["capture_attempts"], 3)
        self.assertEqual(len(record["capture_retry_errors"]), 2)
        self.assertEqual(sleeps, [0.5, 1.0])
        # The stale file was gone before every attempt, including the first.
        self.assertEqual(observed, [None, None, None])

    def test_capture_frame_gives_up_after_bounded_attempts(self):
        calls = []

        def always_fails(window_id, path, profile):
            calls.append(path)
            raise ValueError("ImageMagick import failed for X window 1: BadMatch")

        with tempfile.TemporaryDirectory() as directory:
            with mock.patch.object(native_capture.menu, "capture_record",
                                   side_effect=always_fails):
                with self.assertRaisesRegex(ValueError, "import failed"):
                    native_capture.capture_frame(
                        1, Path(directory) / "frame.png", self.profile,
                        attempts=2, delay=0, sleep=lambda _: None)
        self.assertEqual(len(calls), 2)


class UiWorldGenerationTest(unittest.TestCase):
    def setUp(self):
        self.fixture, _ = load_ui_save_fixture()

    def test_generation_is_deterministic_and_spawn_centered(self):
        first = ui_world_files(self.fixture)
        second = ui_world_files(self.fixture)
        self.assertEqual(first, second)
        self.assertEqual(set(first), {
            "level.dat",
            "region/r.-1.-1.mcr", "region/r.-1.0.mcr",
            "region/r.0.-1.mcr", "region/r.0.0.mcr",
        })
        chunks = 0
        for name, payload in first.items():
            if name.startswith("region/"):
                chunks += sum(1 for slot in range(1024)
                              if int.from_bytes(payload[slot * 4:slot * 4 + 4], "big"))
        self.assertEqual(chunks, 25)

    def test_generated_world_files_are_pinned(self):
        files = ui_world_files(self.fixture)
        self.assertEqual(
            {name: hashlib.sha256(payload).hexdigest() for name, payload in files.items()},
            PINNED_WORLD_SHA256)

    def test_stone_platform_only_in_spawn_chunk(self):
        platform = self.fixture["world"]["platform"]
        spawn_chunk = (self.fixture["world"]["spawn"][0] // 16,
                       self.fixture["world"]["spawn"][2] // 16)
        marker = b"\x07\x00\x06Blocks"
        data = ui_chunk_nbt(0, 0, platform, spawn_chunk)
        start = data.index(marker) + len(marker) + 4
        blocks = data[start:start + 32768]
        min_x, min_z = platform["min_local"]
        max_x, max_z = platform["max_local"]
        expected = (max_x - min_x + 1) * (max_z - min_z + 1)
        self.assertEqual(sum(1 for value in blocks if value), expected)
        for z in range(min_z, max_z + 1):
            for x in range(min_x, max_x + 1):
                self.assertEqual(blocks[x * 2048 + z * 128 + platform["y"]],
                                 platform["block_id"])
        neighbour = ui_chunk_nbt(1, 0, platform, spawn_chunk)
        start = neighbour.index(marker) + len(marker) + 4
        self.assertEqual(sum(neighbour[start:start + 32768]), 0)

    def test_level_dat_pins_player_pos_rotation_health_and_stacks(self):
        fixture = self.fixture
        data = parse_level_dat(ui_world_files(fixture)["level.dat"])["Data"]
        self.assertEqual(data["LevelName"], "UI Parity")
        self.assertEqual([data["SpawnX"], data["SpawnY"], data["SpawnZ"]],
                         fixture["world"]["spawn"])
        self.assertEqual(data["version"], fixture["world"]["version"])
        player = data["Player"]
        f32 = lambda values: [struct.unpack(">f", struct.pack(">f", value))[0]
                             for value in values]
        # Native sn.d writes Pos as TAG_Double and Rotation as TAG_Float; the
        # player reader (saved_player::position_from_player) requires the same
        # types, so Pos keeps the exact double and Rotation is float-rounded.
        self.assertEqual(player["Pos"], fixture["world"]["player"]["Pos"])
        self.assertEqual(player["Rotation"], f32(fixture["world"]["player"]["Rotation"]))
        self.assertEqual(player["Health"], fixture["world"]["player"]["Health"])
        stacks = player["Inventory"]
        self.assertEqual([(stack["Slot"], stack["id"], stack["Count"], stack["Damage"])
                          for stack in stacks],
                         [(stack["Slot"], stack["id"], stack["Count"], stack["Damage"])
                          for stack in fixture["world"]["player"]["Inventory"]])

    def test_emit_prism_writes_matching_world_and_options(self):
        files = ui_world_files(self.fixture)
        profile = {"name": "1280x720-gui3", "width": 1280, "height": 720,
                   "gui_scale": 3, "scale_factor": 3,
                   "scaled_width": 427, "scaled_height": 240}
        saved_artifacts = menu.ARTIFACTS
        with tempfile.TemporaryDirectory() as directory:
            menu.ARTIFACTS = Path(directory).resolve()
            try:
                prism = Path(directory) / "rust-prism"
                first = emit_prism(prism, self.fixture, profile, files)
                second = emit_prism(prism, self.fixture, profile, files)
            finally:
                menu.ARTIFACTS = saved_artifacts
        self.assertEqual(first, second)
        self.assertEqual(first["gui_scale"], 3)
        self.assertEqual(first["level_dat_sha256"],
                         hashlib.sha256(files["level.dat"]).hexdigest())
        self.assertEqual(set(first["region_sha256"]),
                         {name for name in files if name.startswith("region/")})


@unittest.skipUnless(shutil.which("convert"),
                     "ImageMagick convert is required for atlas readiness frames")
class HotbarReadinessTest(unittest.TestCase):
    def test_hotbar_matches_atlas_opaque_texels_and_detects_a_mutation(self):
        atlas = bytearray(256 * 256 * 4)
        for ty in range(22):
            for tx in range(182):
                offset = (ty * 256 + tx) * 4
                atlas[offset:offset + 4] = bytes((tx % 256, (ty * 5) % 256, 128, 255))
        profile = {"name": "182x22-gui1", "width": 182, "height": 22, "gui_scale": 1,
                   "scale_factor": 1, "scaled_width": 182, "scaled_height": 22}
        frame = bytearray(182 * 22 * 3)
        for ty in range(22):
            for tx in range(182):
                frame[(ty * 182 + tx) * 3:(ty * 182 + tx) * 3 + 3] = bytes(
                    (tx % 256, (ty * 5) % 256, 128))
        with tempfile.TemporaryDirectory() as directory:
            directory = Path(directory)
            atlas_path = directory / "gui.png"
            frame_path = directory / "hud.png"
            for path, payload, mode in ((atlas_path, atlas, "rgba"),
                                        (frame_path, frame, "rgb")):
                subprocess.run(
                    ["convert", "-size", f"{256 if mode == 'rgba' else 182}x"
                     f"{256 if mode == 'rgba' else 22}", "-depth", "8", f"{mode}:-",
                     str(path)],
                    input=bytes(payload), check=True, capture_output=True, timeout=30)
            readiness = hotbar_readiness(frame_path, profile, atlas_path, profile["gui_scale"])
            self.assertEqual(readiness["fraction"], 1.0)
            mutated = bytearray(frame)
            mutated[(5 * 182 + 30) * 3:(5 * 182 + 30) * 3 + 3] = bytes((0, 0, 0))
            frame_path.write_bytes(b"")
            subprocess.run(
                ["convert", "-size", "182x22", "-depth", "8", "rgb:-", str(frame_path)],
                input=bytes(mutated), check=True, capture_output=True, timeout=30)
            mutated_readiness = hotbar_readiness(frame_path, profile, atlas_path, profile["gui_scale"])
            self.assertLess(mutated_readiness["fraction"], 1.0)


if __name__ == "__main__":
    unittest.main()
