#!/usr/bin/env python3
"""Capture an original Beta 1.7.3 in-world frame (and optionally the inventory) from a disposable save.

Reuses the pinned native menu harness: same Java 8 runtime, classpath, proxy and
audio policy, and the same verified Singleplayer -> row -> Play clicks, but all
click coordinates come from gui_to_physical(profile) instead of a hardcoded
854x480 layout. The window title never changes, so readiness is detected from
the captured image. Nothing is written outside ignored artifacts and the user's
Prism instance and live displays are never touched.

--screen inventory additionally generates the pinned UI-PIXEL-PARITY fixture
world (tests/fixtures/ui_parity/ui_saves.json), can emit the identical Prism
house for the Rust viewer (--emit-prism), waits for HUD readiness (the hotbar
widget matches gui.png opaque texels), presses E, waits until the chrome
regions match gui/inventory.png, and keeps two consecutive inventory captures
that must be byte-identical inside the v2 region union.

Run under a caller-owned isolated X11 display:
  env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
    python3 tools/oracle/native_world_frame_capture.py --world DIR --output DIR
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import time
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import light_replay_pose_check as pose
import menu_pixel_parity as parity
import native_menu_capture as menu

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = (ROOT / 'artifacts').resolve()
PROFILES = {profile['name']: profile for profile in menu.PROFILES}
DEFAULT_PROFILE = menu.PROFILES[0]  # 854x480, guiScale 1
SAVE_NAME = 'light-replay-frame'
UI_SAVE_FIXTURE = ROOT / 'tests/fixtures/ui_parity/ui_saves.json'
# SHA-256 of the pinned fixture bytes; the v2 policy pins the same value.
UI_SAVE_FIXTURE_SHA256 = 'd23bb1a5a829618a422ef692cae701eb46e4d0584f0b848c9379c591acd7069d'
CLICKS = {
    'singleplayer': (427, 178),
    'first_row': (427, 226),
    'play': (348, 438),
}
REGIONS = ('r.-1.-1.mcr', 'r.-1.0.mcr', 'r.0.-1.mcr', 'r.0.0.mcr')

# Exact canonical fixture content. A file with the right SHA but different
# parsed content (or vice versa) is rejected; both pins must move together.
EXPECTED_UI_SAVE_FIXTURE = {
    "schema_version": 1,
    "world": {
        "directory": "ui-parity",
        "level_name": "UI Parity",
        "version": 19132,
        "random_seed": 1234567,
        "last_played": 0,
        "size_on_disk": 0,
        "spawn": [8, 65, 8],
        "player": {
            "Pos": [8.5, 66.62, 8.5],
            "Rotation": [0.0, 0.0],
            "Health": 20,
            "Inventory": [
                {"Slot": 1, "id": 280, "Count": 1, "Damage": 0},
                {"Slot": 9, "id": 260, "Count": 1, "Damage": 0},
                {"Slot": 20, "id": 263, "Count": 1, "Damage": 0},
                {"Slot": 35, "id": 265, "Count": 1, "Damage": 0},
            ],
        },
        "platform": {"block_id": 1, "y": 64, "min_local": [3, 3], "max_local": [13, 13]},
    },
    "region_generation": {"chunks": "5x5 spawn-centered", "terrain_populated": True},
}

# HUD hotbar widget geometry in gui.png (native uu.blit uses UV 0,0 size 182x22).
class CaptureRetry(Exception):
    """A disposable client launch that must be repeated (empty list, EBADF)."""


HOTBAR_SIZE = (182, 22)
HOTBAR_OPAQUE_MATCH_MIN = 0.95
PANEL_OPAQUE_MATCH_MIN = 0.95

# ImageMagick's import intermittently fails on a just-created or just-resized X
# window (BadMatch / "unable to read X window image"). Every capture in this
# tool goes through capture_frame, which retries a bounded number of times.
CAPTURE_ATTEMPTS = 5
CAPTURE_RETRY_DELAY = 1.0
CAPTURE_ERROR_MARKERS = (
    'ImageMagick import failed',
    'capture is not a PNG image',
    'capture is not a valid PNG image',
    'capture dimensions are',
)
# A full relaunch is the last resort for a world/screen that never became
# ready; each rejected attempt is recorded in the manifest.
LAUNCH_ATTEMPTS = 3


def digest_bytes(payload):
    return hashlib.sha256(payload).hexdigest()


def is_capture_error(error):
    """True for transient import/PNG/size failures that a recapture may fix."""
    return any(marker in str(error) for marker in CAPTURE_ERROR_MARKERS)


def capture_frame(window_id, destination, profile, attempts=CAPTURE_ATTEMPTS,
                  delay=CAPTURE_RETRY_DELAY, sleep=time.sleep):
    """menu.capture_record with bounded retries for a flaky X11 import.

    The destination is removed before every attempt so a failed import can
    never leave an older frame behind that a later read would mistake for the
    fresh capture. The returned record keeps the retry evidence.
    """
    destination = Path(destination)
    errors = []
    for attempt in range(1, attempts + 1):
        try:
            destination.unlink(missing_ok=True)
            record = menu.capture_record(window_id, destination, profile)
        except ValueError as error:
            errors.append(str(error))
            if attempt == attempts:
                raise
            sleep(delay * attempt)
            continue
        return {**record, 'capture_attempts': attempt,
                'capture_retry_errors': errors}
    raise AssertionError('unreachable')


def stage_save(context, world):
    world = world.resolve(strict=True)
    if not world.is_dir() or not world.is_relative_to(ARTIFACTS):
        raise ValueError('world must be a disposable directory under artifacts')
    save = context['minecraft_home'] / 'saves' / SAVE_NAME
    if save.exists():
        shutil.rmtree(save)
    (save / 'region').mkdir(parents=True)
    shutil.copyfile(world / 'level.dat', save / 'level.dat')
    for name in REGIONS:
        path = world / name
        if path.is_symlink() or not path.is_file() or path.resolve().parent != world:
            raise ValueError(f'unsafe or missing region copy: {name}')
        shutil.copyfile(path, save / 'region' / name)
    return {
        'save_directory': str(save),
        'level_dat_sha256': menu.digest(save / 'level.dat'),
        'region_sha256': {name: menu.digest(save / 'region' / name) for name in REGIONS},
    }


def load_ui_save_fixture(path=UI_SAVE_FIXTURE):
    raw = Path(path).read_bytes()
    sha = digest_bytes(raw)
    if sha != UI_SAVE_FIXTURE_SHA256:
        raise ValueError('UI save fixture hash differs from the pinned v2 policy fixture')
    try:
        fixture = json.loads(raw.decode('utf-8'))
    except (UnicodeError, json.JSONDecodeError) as error:
        raise ValueError(f'cannot read UI save fixture: {error}') from error
    if fixture != EXPECTED_UI_SAVE_FIXTURE:
        raise ValueError('UI save fixture content differs from the pinned contract')
    return fixture, sha


def _nbt_compound(fields):
    return bytes(fields) + b'\x00'


def _nbt_list(element_type, elements):
    return bytes([element_type]) + struct.pack('>i', len(elements)) + b''.join(elements)


def _stack_compound(stack):
    fields = bytearray()
    fields.extend(menu.tag(1, 'Slot', struct.pack('>b', stack['Slot'])))
    fields.extend(menu.tag(2, 'id', struct.pack('>h', stack['id'])))
    fields.extend(menu.tag(1, 'Count', struct.pack('>b', stack['Count'])))
    fields.extend(menu.tag(2, 'Damage', struct.pack('>h', stack['Damage'])))
    return _nbt_compound(fields)


def ui_level_dat(world):
    """Minimal MENU-PARITY level.dat plus the pinned Player compound."""
    children = bytearray()
    for field, key in (('RandomSeed', 'random_seed'), ('LastPlayed', 'last_played'),
                       ('SizeOnDisk', 'size_on_disk')):
        children.extend(menu.tag(4, field, struct.pack('>q', world[key])))
    for axis, value in zip(('SpawnX', 'SpawnY', 'SpawnZ'), world['spawn']):
        children.extend(menu.tag(3, axis, struct.pack('>i', value)))
    children.extend(menu.tag(3, 'version', struct.pack('>i', world['version'])))
    encoded_name = world['level_name'].encode('utf-8')
    children.extend(menu.tag(8, 'LevelName', struct.pack('>H', len(encoded_name)) + encoded_name))
    player = world['player']
    player_fields = bytearray()
    # Native sn.d writes Pos as a list of doubles; Rotation as floats. The
    # player reader (Rust saved_player::position_from_player) requires the same
    # types. sn.e also unconditionally reads Motion from the Pos/Motion/
    # Rotation lists; nu.l returns an empty list for a missing key and
    # sp.a(0) then throws, so an explicit Motion is required. The small upward
    # y is deliberate: the player starts exactly on the platform surface
    # (feet 65.0 on the y=64 block), and the client's bounding-box sweep from
    # an exact block top resolves to no y offset, so the player tunnels
    # through the platform. Motion is not part of the pinned pose.
    player_fields.extend(menu.tag(9, 'Pos', _nbt_list(
        6, [struct.pack('>d', value) for value in player['Pos']])))
    player_fields.extend(menu.tag(9, 'Motion', _nbt_list(
        6, [struct.pack('>d', value) for value in (0.0, 0.1, 0.0)])))
    player_fields.extend(menu.tag(9, 'Rotation', _nbt_list(
        5, [struct.pack('>f', value) for value in player['Rotation']])))
    player_fields.extend(menu.tag(2, 'Health', struct.pack('>h', player['Health'])))
    # sn.d always writes FallDistance and OnGround; keep them so the Player
    # compound matches a real saved standing player.
    player_fields.extend(menu.tag(5, 'FallDistance', struct.pack('>f', 0.0)))
    player_fields.extend(menu.tag(1, 'OnGround', b'\x01'))
    player_fields.extend(menu.tag(9, 'Inventory', _nbt_list(
        10, [_stack_compound(stack) for stack in player['Inventory']])))
    children.extend(menu.tag(10, 'Player', _nbt_compound(player_fields)))
    children.append(0)  # End Data compound.
    raw = b'\x0a\x00\x00' + menu.tag(10, 'Data', bytes(children)) + b'\x00'
    return gzip.compress(raw, mtime=0)


def ui_chunk_nbt(chunk_x, chunk_z, platform, spawn_chunk):
    """Chunk NBT with the fixture stone platform in the spawn chunk only."""
    blocks = bytearray(32768)
    height_map = bytearray(256)
    if (chunk_x, chunk_z) == spawn_chunk:
        min_x, min_z = platform['min_local']
        max_x, max_z = platform['max_local']
        y = platform['y']
        for z in range(min_z, max_z + 1):
            for x in range(min_x, max_x + 1):
                blocks[x * 2048 + z * 128 + y] = platform['block_id']
                height_map[z * 16 + x] = y + 1
    level = bytearray()
    level.extend(menu.tag(3, 'xPos', struct.pack('>i', chunk_x)))
    level.extend(menu.tag(3, 'zPos', struct.pack('>i', chunk_z)))
    for name, length, payload in (
            ('Blocks', 32768, bytes(blocks)),
            ('Data', 16384, bytes(16384)),
            ('BlockLight', 16384, bytes(16384)),
            ('SkyLight', 16384, bytes([0xFF]) * 16384),
            ('HeightMap', 256, bytes(height_map))):
        level.extend(menu.tag(7, name, struct.pack('>i', length) + payload))
    level.extend(menu.tag(4, 'LastUpdate', struct.pack('>q', 0)))
    level.extend(menu.tag(1, 'TerrainPopulated', b'\x01'))
    level.append(0)
    return b'\x0a\x00\x00' + menu.tag(10, 'Level', bytes(level)) + b'\x00'


def ui_world_files(fixture):
    """Deterministic {relative path: bytes} for the pinned fixture world."""
    world = fixture['world']
    spawn = world['spawn']
    spawn_chunk = (spawn[0] // 16, spawn[2] // 16)
    center_x, center_z = spawn_chunk
    slots = {}
    for chunk_z in range(center_z - 2, center_z + 3):
        for chunk_x in range(center_x - 2, center_x + 3):
            region_x, region_z = chunk_x >> 5, chunk_z >> 5
            slot = (chunk_x & 31) + (chunk_z & 31) * 32
            slots.setdefault((region_x, region_z), {})[slot] = ui_chunk_nbt(
                chunk_x, chunk_z, world['platform'], spawn_chunk)
    files = {'level.dat': ui_level_dat(world)}
    for (region_x, region_z), region_slots in slots.items():
        files[f'region/r.{region_x}.{region_z}.mcr'] = menu.region_payload(region_slots)
    return files


def write_ui_world(directory, files):
    directory = Path(directory)
    for name, payload in files.items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        if path.exists():
            if path.read_bytes() != payload:
                raise ValueError(f'disposable world file already contains different bytes: {path}')
        else:
            path.write_bytes(payload)
    return {
        'level_dat_sha256': digest_bytes(files['level.dat']),
        'region_sha256': {name: digest_bytes(payload)
                          for name, payload in files.items() if name.startswith('region/')},
    }


def stage_ui_save(context, fixture):
    files = ui_world_files(fixture)
    save = context['minecraft_home'] / 'saves' / fixture['world']['directory']
    if save.exists():
        shutil.rmtree(save)
    hashes = write_ui_world(save, files)
    return {'save_directory': str(save), **hashes}


def write_capture_options(minecraft_dir, profile):
    """Same minimal options for the native runtime and the Rust Prism house.

    viewDistance:3 is Beta's tiny render distance (2-chunk radius, a 5x5
    window) so the client only needs the 25 pinned fixture chunks; the GUI
    scale is the profile's.
    """
    path = Path(minecraft_dir) / 'options.txt'
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(f"guiScale:{profile['gui_scale']}\nviewDistance:3\n", encoding='ascii')
    return path


def emit_prism(path, fixture, profile, files):
    """Write the identical world plus options.txt as a disposable Prism house."""
    prism = menu.inside_artifacts(path, 'rust prism instance')
    minecraft = prism / 'minecraft'
    saves = minecraft / 'saves' / fixture['world']['directory']
    if saves.exists():
        shutil.rmtree(saves)
    hashes = write_ui_world(saves, files)
    options = write_capture_options(minecraft, profile)
    return {
        'path': str(prism),
        'options_sha256': menu.digest(options),
        'gui_scale': profile['gui_scale'],
        **hashes,
    }


def tree_sha256(directory):
    directory = Path(directory)
    return {str(path.relative_to(directory)): menu.digest(path)
            for path in sorted(directory.rglob('*')) if path.is_file()}


# Native oz.b() button y offsets from h/4: Back, Achievements/Statistics,
# Options, Save and quit (crates/beta-viewer/src/menu.rs mirrors this layout).
PAUSE_BUTTON_OFFSETS = (8, 32, 80, 104)


def pause_button_counts(frame, profile):
    """Bright text pixels in the pause-menu button bands."""
    return [
        menu.bright_pixels_in_band(frame, profile, profile['scaled_width'] // 2 - 100,
                                   profile['scaled_height'] // 4 + offset + 6, 200, 8)
        for offset in PAUSE_BUTTON_OFFSETS
    ]


def looks_paused(frame, profile):
    """Pause draws a labelled button in every oz.b() row."""
    counts = pause_button_counts(frame, profile)
    return all(count > 50 for count in counts)


def _input_focus(x11):
    import ctypes
    window = ctypes.c_ulong()
    revert = ctypes.c_int()
    x11.lib.XGetInputFocus.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_ulong),
                                      ctypes.POINTER(ctypes.c_int)]
    x11.lib.XGetInputFocus(x11.display, ctypes.byref(window), ctypes.byref(revert))
    return int(window.value)


def window_position(window):
    """Root-relative X11 window position, for the policy window_position pin."""
    info = subprocess.run(['xwininfo', '-id', window['id']], capture_output=True,
                          text=True, timeout=10)
    if info.returncode:
        raise ValueError(f'xwininfo failed for {window["id"]}: {info.stderr.strip()}')
    position = {}
    for key, label in (('x', 'Absolute upper-left X'), ('y', 'Absolute upper-left Y')):
        match = re.search(rf'{label}:\s+(-?\d+)', info.stdout)
        if not match:
            raise ValueError(f'xwininfo did not report {label} for {window["id"]}')
        position[key] = int(match.group(1))
    return position


def lwjgl_window_id():
    """LWJGL's own X window (a child of the AWT frame), or None.

    Display.isActive() follows this window's focus. Focusing the AWT shell
    instead makes the game auto-pause as soon as a GUI closes.
    """
    tree = subprocess.run(['xwininfo', '-root', '-tree'], capture_output=True,
                          text=True, timeout=10)
    if tree.returncode:
        return None
    match = re.search(r'(0x[0-9a-fA-F]+) "Minecraft Minecraft Beta', tree.stdout)
    return int(match.group(1), 16) if match else None


def input_window(x11, window_id):
    """The LWJGL child window that receives key focus (the frame is only a shell)."""
    import ctypes
    root = ctypes.c_ulong()
    parent = ctypes.c_ulong()
    children = ctypes.POINTER(ctypes.c_ulong)()
    count = ctypes.c_uint()
    x11.lib.XQueryTree.argtypes = [ctypes.c_void_p, ctypes.c_ulong,
                                   ctypes.POINTER(ctypes.c_ulong),
                                   ctypes.POINTER(ctypes.c_ulong),
                                   ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
                                   ctypes.POINTER(ctypes.c_uint)]
    if not x11.lib.XQueryTree(x11.display, window_id, ctypes.byref(root),
                             ctypes.byref(parent), ctypes.byref(children),
                             ctypes.byref(count)):
        return window_id, []
    candidates = [int(children[index]) for index in range(count.value)]
    x11.lib.XFree(children)
    best, best_area = window_id, 0
    for candidate in candidates:
        info = subprocess.run(['xwininfo', '-id', hex(candidate)], capture_output=True,
                              text=True, timeout=10).stdout
        width = re.search(r'Width:\s+(\d+)', info)
        height = re.search(r'Height:\s+(\d+)', info)
        area = int(width.group(1)) * int(height.group(1)) if width and height else 0
        if area > best_area:
            best, best_area = candidate, area
    return best, candidates


def ensure_in_world(x11, window_id, input_id, output, profile, attempts=3):
    """Capture the world frame, resuming via 'Back to game' if the pause is shown."""
    history = []
    for _ in range(attempts):
        capture_frame(window_id, output / 'world-preview.png', profile)
        counts = pause_button_counts(output / 'world-preview.png', profile)
        paused = all(count > 50 for count in counts)
        entry = {'button_text_counts': counts, 'paused': paused,
                 'window_id': window_id, 'input_id': input_id,
                 'focus_before': _input_focus(x11)}
        history.append(entry)
        if not paused:
            return history
        # native oz.b(): 'Back to game' at (width/2-100, height/4+8), 200x20.
        point = menu.gui_to_physical(
            profile, profile['scaled_width'] // 2,
            profile['scaled_height'] // 4 + 8 + 10)
        x11.focus_and_click(input_id, *point)
        time.sleep(1.0)
        entry['focus_after'] = _input_focus(x11)
        capture_frame(window_id, output / 'world-after-back.png', profile)
        entry['counts_after_back'] = pause_button_counts(
            output / 'world-after-back.png', profile)
    raise TimeoutError(f'native client stayed on the pause screen: {history}')


def extract_jar_png(jar_path, name, destination):
    with zipfile.ZipFile(jar_path) as archive:
        payload = archive.read(name)
    destination.write_bytes(payload)
    return {'path': str(destination), 'sha256': digest_bytes(payload), 'bytes': len(payload)}


def decode_rgba(path):
    result = subprocess.run(['convert', str(path), '-depth', '8', 'rgba:-'],
                            capture_output=True, timeout=60)
    if result.returncode:
        raise ValueError(f'ImageMagick convert failed for {path}: '
                         f'{result.stderr.decode(errors="replace").strip()}')
    return result.stdout


def decode_rgb(path):
    result = subprocess.run(['convert', str(path), '-depth', '8', 'rgb:-'],
                            capture_output=True, timeout=60)
    if result.returncode:
        raise ValueError(f'ImageMagick convert failed for {path}: '
                         f'{result.stderr.decode(errors="replace").strip()}')
    return result.stdout


def widget_opaque_match(frame_path, atlas_path, profile, scale, origin, widget,
                        exclusions=()):
    """Fraction of atlas-opaque widget texels reproduced in the captured frame."""
    frame = decode_rgb(frame_path)
    width, height = profile['width'], profile['height']
    if len(frame) != width * height * 3:
        raise ValueError(f'frame {frame_path} is not {width}x{height}')
    atlas = decode_rgba(atlas_path)
    atlas_width = int.from_bytes(Path(atlas_path).read_bytes()[16:20], 'big')
    return parity.atlas_opaque_match(
        frame, width, height, atlas, atlas_width, scale, origin, widget,
        exclusions=exclusions)


def hotbar_readiness(frame_path, profile, gui_png, scale, selected_slot=0,
                     occupied_slots=()):
    """HUD readiness: the hotbar widget matches gui.png opaque texels >=95%.

    The selection frame and occupied slot interiors are excluded because they
    are overlays, not widget texels; hearts and the crosshair are not part of
    the hotbar widget and never enter this check.
    """
    origin = (profile['scaled_width'] // 2 - 91, profile['scaled_height'] - 22)
    exclusions = [(selected_slot * 20, 0, 24, 24)]
    exclusions += [(slot * 20 + 3, 3, 16, 16) for slot in occupied_slots]
    return widget_opaque_match(
        frame_path, gui_png, profile, scale, origin,
        {'uv': (0, 0), 'size': HOTBAR_SIZE}, exclusions)


def chrome_readiness(frame_path, profile, inventory_png, scale):
    """Wait for the inventory chrome regions to match gui/inventory.png."""
    screen = parity.inventory_region_logical_rects(profile)
    results = {}
    for name, panel_rect in parity.INVENTORY_REGION_RECTS.items():
        if '.chrome.' not in name:
            continue
        results[name] = widget_opaque_match(
            frame_path, inventory_png, profile, scale,
            (screen[name][0], screen[name][1]),
            {'uv': (panel_rect[0], panel_rect[1]), 'size': (panel_rect[2], panel_rect[3])})
    total = sum(item['total'] for item in results.values())
    matched = sum(item['matched'] for item in results.values())
    return {'fraction': (matched / total) if total else 0.0,
            'matched': matched, 'total': total, 'regions': results}


def region_union_stability(first_path, second_path, profile):
    width, height = profile['width'], profile['height']
    spans = parity._union_spans(parity.region_union_rects(profile), width, height)
    first = decode_rgb(first_path)
    second = decode_rgb(second_path)
    identical, differing, first_diff = parity.region_union_identical(
        first, second, width, spans)
    return {'identical_in_region_union': identical,
            'differing_pixels': differing,
            'first_diff': first_diff,
            'region_union_pixels': parity._spans_pixel_count(spans)}


def await_ready_menu(process, window_id, profile, output, timeout_seconds):
    """Retrying menu readiness (native_menu_capture.await_ready_menu uses a raw import)."""
    deadline = time.monotonic() + timeout_seconds
    polls = 0
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise ValueError(f'Minecraft exited during startup ({process.returncode})')
        polls += 1
        path = output / f"{profile['name']}-startup-poll.png"
        capture_frame(window_id, path, profile)
        mean = menu.frame_mean(path)
        # The Mojang/loading screen is nearly white; both menus are dark dirt.
        if mean < 0.5:
            return {'polls': polls, 'mean_brightness': mean}
        time.sleep(1.0)
    raise TimeoutError(
        f'menu frame did not become ready within {timeout_seconds}s ({polls} polls)')


def wait_for_chrome(x11, window_id, input_id, output, profile, inventory_png, scale,
                    timeout=10.0):
    """Poll until the inventory chrome matches the atlas and the pause is gone.

    A frame is only accepted when it is not the pause screen: losing focus can
    auto-pause the client, and the pause menu replaces the inventory. In that
    case the click resumes the game and E reopens the inventory.
    """
    deadline = time.monotonic() + timeout
    history = []
    pause_reopens = 0
    while True:
        capture_frame(window_id, output / 'inventory-poll.png', profile)
        frame = output / 'inventory-poll.png'
        readiness = chrome_readiness(frame, profile, inventory_png, scale)
        counts = pause_button_counts(frame, profile)
        paused = all(count > 50 for count in counts)
        history.append({'chrome_fraction': readiness['fraction'],
                        'pause_bands_look_paused': paused,
                        'pause_button_text_counts': counts})
        if readiness['fraction'] >= PANEL_OPAQUE_MATCH_MIN:
            # A perfect chrome match proves the inventory is drawn; the pause
            # text-band heuristic also fires on inventory slots, so it must not
            # veto an open panel.
            return readiness, history
        if paused and pause_reopens < 3:
            pause_reopens += 1
            # native oz.b(): 'Back to game' at (width/2-100, height/4+8), 200x20.
            x11.focus_and_click(input_id, *menu.gui_to_physical(
                profile, profile['scaled_width'] // 2,
                profile['scaled_height'] // 4 + 18))
            time.sleep(1.0)
            x11.focus_and_press_key(input_id, 0x65)  # XK_e reopens the inventory
            time.sleep(0.5)
            continue
        if time.monotonic() >= deadline:
            raise TimeoutError(
                f'native inventory chrome did not appear; polls={history}')
        time.sleep(0.5)


def await_hud(x11, window_id, input_id, output, profile, gui_png,
              world_list_path, row, timeout=240):
    """Wait for the in-world HUD hotbar, recovering from pause and list retries."""
    deadline = time.monotonic() + timeout
    history = []
    pause_clicks = 0
    list_retries = 0
    while time.monotonic() < deadline:
        capture_frame(window_id, output / 'hud-poll.png', profile)
        frame = output / 'hud-poll.png'
        hud = hotbar_readiness(frame, profile, gui_png, profile['gui_scale'],
                               selected_slot=0, occupied_slots=(8,))
        counts = pause_button_counts(frame, profile)
        paused = all(count > 50 for count in counts)
        history.append({'hotbar_fraction': hud['fraction'], 'paused': paused,
                        'pause_button_text_counts': counts})
        if hud['fraction'] >= HOTBAR_OPAQUE_MATCH_MIN:
            shutil.copyfile(frame, output / 'hud.png')
            return hud, history
        if paused:
            if pause_clicks < 3:
                pause_clicks += 1
                x11.focus_and_click(input_id, *menu.gui_to_physical(
                    profile, profile['scaled_width'] // 2,
                    profile['scaled_height'] // 4 + 18))
                time.sleep(1.0)
                continue
        elif list_retries < 2 and image_diff(world_list_path, frame) < 10000:
            list_retries += 1
            x11.focus_and_double_click(input_id, *row)
        time.sleep(1.0)
    raise TimeoutError(f'native HUD hotbar did not become opaque: {history}')


def capture_inventory(context, output, log, profile, jar_path, debug_inventory=False):
    stream = None
    process = None
    try:
        process, argv, stream = launch(context, log)
        window = menu.await_window(process, 40, log)
        time.sleep(6.0)
        actual = menu.set_window_size(window, profile['width'], profile['height'])
        position = window_position(window)
        details = {'clicks': {}, 'debug_inventory': debug_inventory,
                   'actual_viewport_window': {'width': actual[0], 'height': actual[1],
                                              'x': position['x'], 'y': position['y']}}
        with menu.XSession() as x11:
            window_id = int(window['id'], 16)
            input_id, children = input_window(x11, window_id)
            # LWJGL owns its own X window; Display.isActive() follows its
            # focus. Focusing the AWT shell instead makes the game auto-pause
            # as soon as a GUI closes, so prefer the LWJGL child.
            lwjgl_id = lwjgl_window_id()
            details['lwjgl_window_id'] = lwjgl_id
            if lwjgl_id is not None:
                input_id = lwjgl_id
            else:
                focused = _input_focus(x11)
                if focused not in (0, 1):
                    input_id = focused
            x11.focus_window(input_id)
            details['window_id'] = window_id
            details['input_window_id'] = input_id
            details['frame_children'] = children
            x11.focus_and_move(input_id, 0, 0)
            details['menu_ready'] = await_ready_menu(
                process, window_id, profile, output, 45)
            point = menu.gui_to_physical(
                profile, profile['scaled_width'] // 2, profile['scaled_height'] // 4 + 48 + 10)
            details['clicks']['singleplayer'] = {'gui': [profile['scaled_width'] // 2,
                                                         profile['scaled_height'] // 4 + 58],
                                                'physical': list(point)}
            x11.focus_and_click(input_id, *point)
            time.sleep(4.0)
            details['world_list_frame'] = capture_frame(
                window_id, output / 'world-list.png', profile)
            row_top = menu.native_first_row_top(profile['scaled_height'], 1)
            row_text = menu.bright_pixels_in_band(
                output / 'world-list.png', profile, profile['scaled_width'] // 2 - 106,
                row_top + 1, 212, 8)
            details['world_list_row_text_pixels'] = row_text
            if row_text < 4:
                raise CaptureRetry('world list is empty (level.dat was not readable)')
            row = menu.gui_to_physical(profile, profile['scaled_width'] // 2, row_top + 18)
            details['clicks']['first_row'] = {'gui': [profile['scaled_width'] // 2,
                                                      row_top + 18],
                                              'physical': list(row)}
            x11.focus_and_click(input_id, *row)
            time.sleep(1.0)
            play = menu.gui_to_physical(profile, profile['scaled_width'] // 2 - 79,
                                       profile['scaled_height'] - 42)
            details['clicks']['play'] = {'gui': [profile['scaled_width'] // 2 - 79,
                                                 profile['scaled_height'] - 42],
                                         'physical': list(play)}
            gui_png = output / 'gui.png'
            details['gui_png'] = extract_jar_png(jar_path, 'gui/gui.png', gui_png)
            x11.focus_and_click(input_id, *play)
            # The title stays constant. Poll until the real HUD hotbar is
            # visible; this doubles as the in-world readiness check because the
            # loading screen and the pause menu both hide it.
            hud, hud_history = await_hud(
                x11, window_id, input_id, output, profile, gui_png,
                output / 'world-list.png', row)
            details['hud_readiness'] = hud
            details['hud_frame'] = capture_frame(window_id, output / 'hud.png', profile)
            details['hud_match_history'] = hud_history
            if details.get('debug_inventory'):
                x11.focus_and_press_key(input_id, 0xFFC0)  # XK_F3
                time.sleep(0.8)
                capture_frame(window_id, output / 'debug.png', profile)
                subprocess.run(['convert', str(output / 'debug.png'), '-crop',
                                '900x300+0+0', '+repage', '-resize', '200%',
                                '-colorspace', 'Gray', '-level', '20%,90%',
                                str(output / 'debug-ocr.png')], check=True, timeout=30)
                ocr = subprocess.run(['tesseract', str(output / 'debug-ocr.png'), 'stdout',
                                      '--psm', '6'], capture_output=True, text=True, timeout=60)
                details['debug_ocr'] = ocr.stdout.splitlines()
                x11.focus_and_press_key(input_id, 0xFFC0)

            x11.focus_and_move(input_id, 0, 0)
            time.sleep(0.3)
            details['focus_before_e'] = _input_focus(x11)
            x11.focus_and_press_key(input_id, 0x65)  # XK_e
            details['focus_after_e'] = _input_focus(x11)
            details['open_action'] = {'keysym': 'e', 'code': 0x65}
            capture_frame(window_id, output / 'post-e.png', profile)
            details['post_e_pause_counts'] = pause_button_counts(
                output / 'post-e.png', profile)
            (output / 'x-tree.txt').write_text(subprocess.run(
                ['xwininfo', '-root', '-tree'], capture_output=True,
                text=True, timeout=10).stdout, encoding='utf-8')
            inventory_png = output / 'inventory-atlas.png'
            details['inventory_png'] = extract_jar_png(
                jar_path, 'gui/inventory.png', inventory_png)
            chrome, chrome_history = wait_for_chrome(
                x11, window_id, input_id, output, profile, inventory_png,
                profile['gui_scale'])
            details['chrome_readiness'] = chrome
            details['chrome_match_history'] = chrome_history
            # Opening the panel releases the mouse grab; park the pointer away
            # from the panel so no slot is hovered in either client.
            x11.focus_and_move(input_id, 0, 0)
            time.sleep(0.3)
            pair_history = []
            for pair_attempt in range(1, 4):
                first = capture_frame(window_id, output / 'inventory-1.png', profile)
                time.sleep(0.5)
                second = capture_frame(window_id, output / 'inventory-2.png', profile)
                stability = region_union_stability(first['path'], second['path'], profile)
                chrome_first = chrome_readiness(first['path'], profile, inventory_png,
                                                profile['gui_scale'])
                chrome_second = chrome_readiness(second['path'], profile, inventory_png,
                                                 profile['gui_scale'])
                paused = (
                    all(count > 50 for count in pause_button_counts(first['path'], profile))
                    or all(count > 50 for count in pause_button_counts(second['path'], profile)))
                entry = {'attempt': pair_attempt,
                         'stable': stability['identical_in_region_union'],
                         'differing_pixels': stability['differing_pixels'],
                         'chrome_fractions': [chrome_first['fraction'],
                                              chrome_second['fraction']],
                         'pause_bands_look_paused': paused}
                pair_history.append(entry)
                chrome_ok = min(entry['chrome_fractions']) >= PANEL_OPAQUE_MATCH_MIN
                if entry['stable'] and chrome_ok:
                    break
                # The pause text-band heuristic also fires on inventory slots;
                # only use it for recovery when the panel is not actually drawn.
                if paused and not chrome_ok:
                    x11.focus_and_click(input_id, *menu.gui_to_physical(
                        profile, profile['scaled_width'] // 2,
                        profile['scaled_height'] // 4 + 18))
                    time.sleep(1.0)
                    x11.focus_and_press_key(input_id, 0x65)  # XK_e
                x11.focus_and_move(input_id, 0, 0)
                time.sleep(0.5)
            else:
                raise CaptureRetry(
                    f'inventory panel did not stabilize cleanly: {pair_history}')
            details['inventory_pair_history'] = pair_history
            details['inventory_frames'] = [first, second]
            details['inventory_frame'] = second
            details['inventory_stability'] = stability

            x11.focus_and_press_key(input_id, 0xFF1B)  # XK_Escape
            time.sleep(1.0)
            escape_history = []
            final_escape = output / 'after-escape.png'
            for escape_attempt in range(1, 4):
                record = capture_frame(window_id, final_escape, profile)
                counts = pause_button_counts(final_escape, profile)
                hud_now = hotbar_readiness(
                    final_escape, profile, gui_png, profile['gui_scale'],
                    selected_slot=0, occupied_slots=(8,))
                escape_history.append({
                    'attempt': escape_attempt,
                    'sha256': record['sha256'],
                    'pause_button_text_counts': counts,
                    'hotbar_fraction': hud_now['fraction']})
                if hud_now['fraction'] >= HOTBAR_OPAQUE_MATCH_MIN:
                    break
                if not all(count > 50 for count in counts):
                    break
                # Beta can land on the pause menu after Escape closed the
                # inventory; resume so the HUD check sees the game screen.
                x11.focus_and_click(input_id, *menu.gui_to_physical(
                    profile, profile['scaled_width'] // 2,
                    profile['scaled_height'] // 4 + 18))
                time.sleep(1.0)
            details['escape_history'] = escape_history
            details['escape_frame'] = record
            details['escape_hotbar_readiness'] = hotbar_readiness(
                final_escape, profile, gui_png, profile['gui_scale'],
                selected_slot=0, occupied_slots=(8,))
            details['escape_chrome_readiness'] = chrome_readiness(
                final_escape, profile, inventory_png,
                profile['gui_scale'])
            details['escape_returns_hud'] = (
                details['escape_hotbar_readiness']['fraction'] >= HOTBAR_OPAQUE_MATCH_MIN
                and details['escape_chrome_readiness']['fraction'] < PANEL_OPAQUE_MATCH_MIN)
        if stream is not None:
            stream.flush()
        log_path = output / 'native.log'
        log_text = log_path.read_text(encoding='utf-8', errors='replace')
        return {
            'argv': argv,
            'window': window,
            'environment': {'TZ': os.environ.get('TZ'),
                            'jvm_locale': 'en_US',
                            'pointer': [0, 0],
                            'window_position': [0, 0]},
            'bad_file_descriptor_in_log': 'Bad file descriptor' in log_text,
            **details,
        }
    finally:
        if process is not None and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
        if stream is not None:
            stream.close()


def debug_overlay(x11, window_id, output, profile):
    """Toggle F3, capture the overlay and OCR x/y/z from its top-left text."""
    before = capture_frame(window_id, output / 'world-before-debug.png', profile)
    # XK_F3 is 0xffc0; the card's 0xffc5 is XK_F8 (verified in keysymdef.h).
    x11.focus_and_press_key(window_id, 0xFFC0)
    time.sleep(0.8)
    record = capture_frame(window_id, output / 'world-debug.png', profile)
    crop = output / 'world-debug-crop.png'
    subprocess.run(['convert', str(output / 'world-debug.png'),
                    '-crop', '520x180+0+0', '+repage', '-resize', '300%',
                    '-colorspace', 'Gray', '-threshold', '60%', str(crop)],
                   check=True, timeout=30)
    ocr = subprocess.run(['tesseract', str(crop), 'stdout', '--psm', '6'],
                         capture_output=True, text=True, timeout=60)
    text = ocr.stdout
    parsed = {}
    for axis in ('x', 'y', 'z'):
        match = re.search(rf'\b{axis}\s*:\s*(-?\d+(?:\.\d+)?)', text)
        if match:
            parsed[axis] = float(match.group(1))
    return {
        'sha256': record['sha256'],
        'before_sha256': before['sha256'],
        'dimensions': record['dimensions'],
        'ocr_text': text.splitlines(),
        'parsed': parsed,
        'note': ('OCR is advisory; the level.dat readback after Save and quit is exact.'
                 if not parsed else 'OCR parsed x/y/z; level.dat readback remains exact.'),
    }


def save_and_quit_readback(x11, window_id, output, staged, profile):
    """Escape -> click 'Save and quit to title' -> read the written level.dat."""
    save = Path(staged['save_directory'])
    before_sha = menu.digest(save / 'level.dat')
    before_mtime = (save / 'level.dat').stat().st_mtime_ns
    x11.focus_and_press_key(window_id, 0xFF1B)  # XK_Escape
    time.sleep(0.8)
    pause = capture_frame(window_id, output / 'pause.png', profile)
    # native oz.b(): first button at (width/2-100, height/4+120-16), size 200x20.
    point = menu.gui_to_physical(profile, profile['scaled_width'] // 2,
                                profile['scaled_height'] // 4 + 120 - 16 + 10)
    x11.focus_and_click(window_id, *point)
    deadline = time.monotonic() + 25
    changed = False
    while time.monotonic() < deadline:
        time.sleep(0.5)
        current = (save / 'level.dat').stat().st_mtime_ns
        if current != before_mtime or menu.digest(save / 'level.dat') != before_sha:
            changed = True
            break
    result = {
        'pause_sha256': pause['sha256'],
        'save_and_quit_click': list(point),
        'level_dat_changed': changed,
        'level_dat_before_sha256': before_sha,
    }
    if changed:
        result['level_dat_sha256'] = menu.digest(save / 'level.dat')
        rotation, position = pose.player_values(save)
        result['rotation'] = list(rotation)
        result['position'] = list(position)
    return result


def launch(context, log):
    argv = [
        str(menu.JAVA8),
        f'-Duser.home={context["game_home"]}',
        '-Duser.language=en', '-Duser.country=US',
        f'-Djava.library.path={context["native_dir"]}',
        f'-Dorg.lwjgl.librarypath={context["native_dir"]}',
        f'-Dnet.java.games.input.librarypath={context["native_dir"]}',
        '-Dhttp.proxyHost=127.0.0.1', '-Dhttp.proxyPort=9',
        '-Dhttps.proxyHost=127.0.0.1', '-Dhttps.proxyPort=9',
        '-Djava.net.useSystemProxies=false',
        '-Xms256m', '-Xmx1024m', '-cp', context['classpath'],
        'net.minecraft.client.Minecraft', 'MenuParityC01', '-',
    ]
    environment = os.environ.copy()
    environment.pop('WAYLAND_DISPLAY', None)
    environment['ALSOFT_DRIVERS'] = 'null'
    environment['TZ'] = 'UTC'
    stream = log.open('wb')
    process = subprocess.Popen(argv, cwd=context['game_cwd'], env=environment,
                               stdout=stream, stderr=subprocess.STDOUT,
                               start_new_session=True)
    return process, argv, stream


def image_diff(a, b):
    result = subprocess.run(['compare', '-metric', 'AE', str(a), str(b), 'null:'],
                            capture_output=True, text=True, timeout=20)
    if result.returncode not in (0, 1):
        raise ValueError(f'compare failed: {result.stderr.strip()}')
    metric = (result.stderr.strip() or result.stdout.strip()).splitlines()[0]
    return int(float(metric.split()[0]))


def capture_world(context, output, log, staged, debug=False):
    stream = None
    process = None
    try:
        process, argv, stream = launch(context, log)
        window = menu.await_window(process, 40, log)
        time.sleep(6.0)  # let the first screen frame initialize (matches the proven menu harness)
        menu.set_window_size(window, DEFAULT_PROFILE['width'], DEFAULT_PROFILE['height'])
        details = {}
        with menu.XSession() as x11:
            window_id = int(window['id'], 16)
            for key, (x, y) in CLICKS.items():
                if key == 'first_row':
                    time.sleep(4.0)
                if key == 'play':
                    time.sleep(0.6)
                x11.focus_and_click(window_id, x, y)
            capture_frame(window['id'], output / 'world-list.png', DEFAULT_PROFILE)
            # The title stays constant; wait until in-world pixels replace the list.
            deadline = time.monotonic() + 25
            while True:
                time.sleep(2.0)
                capture_frame(window['id'], output / 'world-preview.png', DEFAULT_PROFILE)
                if image_diff(output / 'world-list.png', output / 'world-preview.png') > 10000:
                    break
                if time.monotonic() >= deadline:
                    raise TimeoutError('in-world frame did not replace the world list')
            time.sleep(3.0)  # let the remaining chunk/light queue settle
            details['pause_check'] = ensure_in_world(
                x11, window_id, output, DEFAULT_PROFILE)
            preview = capture_frame(window['id'], output / 'world-preview.png', DEFAULT_PROFILE)
            if debug:
                details['debug_overlay'] = debug_overlay(x11, window_id, output, DEFAULT_PROFILE)
                details['pose_readback'] = save_and_quit_readback(
                    x11, window_id, output, staged, DEFAULT_PROFILE)
                # Under Xvfb without a window manager the synthetic key focus can
                # leave LWJGL Display.isActive() false; the client then shows the
                # pause menu instead of the F3 overlay. Record that honestly.
                try:
                    pause_ae = image_diff(output / 'world-debug.png', output / 'pause.png')
                except (ValueError, OSError):
                    pause_ae = None
                details['debug_overlay']['pause_ae'] = pause_ae
                details['debug_overlay']['screen_matches_pause'] = (
                    pause_ae is not None and pause_ae < 5000)
                if details['debug_overlay']['screen_matches_pause']:
                    details['debug_overlay']['note'] = (
                        'world-debug.png matches the pause screen: F3 overlay was not '
                        'delivered under this display; level.dat readback is the pose authority.')
        return {
            'argv': argv,
            'window': window,
            'world_list_sha256': menu.digest(output / 'world-list.png'),
            'world_preview': preview,
            'world_preview_mean': subprocess.run(
                ['identify', '-format', '%[fx:mean]', str(output / 'world-preview.png')],
                check=True, stdout=subprocess.PIPE, text=True).stdout.strip(),
            **details,
        }
    finally:
        if process is not None and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
        if stream is not None:
            stream.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--world', type=Path,
                        help='disposable world directory for --screen world (under artifacts)')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--runtime', type=Path,
                        default=ARTIFACTS / 'native-replay-capture/runtime')
    parser.add_argument('--jar', type=Path, default=menu.DEFAULT_JAR)
    parser.add_argument('--profile', choices=sorted(PROFILES),
                        default=DEFAULT_PROFILE['name'],
                        help='display profile (window size and native guiScale)')
    parser.add_argument('--screen', choices=('world', 'inventory'), default='world')
    parser.add_argument('--save-fixture', type=Path, default=UI_SAVE_FIXTURE,
                        help='pinned ui_parity save fixture (inventory screen)')
    parser.add_argument('--emit-prism', type=Path,
                        help='write the identical world plus options.txt as a disposable Prism house')
    parser.add_argument('--debug-overlay', action='store_true',
                        help='press F3, keep world-debug.png, then Save and quit for an exact level.dat pose')
    args = parser.parse_args()
    if os.environ.get('WAYLAND_DISPLAY'):
        raise ValueError('unset WAYLAND_DISPLAY and run under an isolated X11 display')
    if args.screen == 'world' and args.world is None:
        raise ValueError('--screen world requires --world')
    output = menu.inside_artifacts(args.output, 'output')
    output.mkdir(parents=True, exist_ok=True)
    profile = PROFILES[args.profile]
    if args.screen == 'inventory':
        # The inventory fixture world is regenerated from the pinned fixture on
        # every run; drop the previous disposable saves so prepare() can assert
        # an empty save set instead of reusing stale world bytes.
        stale_saves = menu.inside_artifacts(args.runtime, 'runtime') / 'home/.minecraft/saves'
        if stale_saves.exists():
            shutil.rmtree(stale_saves)
    context = menu.prepare(args.runtime, args.jar, 'empty')
    if args.screen == 'world':
        menu.write_options(context['game_home'], profile['gui_scale'])
    else:
        options = write_capture_options(context['minecraft_home'], profile)
    if args.screen == 'world':
        staged = stage_save(context, args.world)
        result = capture_world(context, output, output / 'native.log', staged,
                               debug=args.debug_overlay)
        report = {
            'scope': 'Original Beta 1.7.3 in-world frame on a disposable replay save',
            'client_sha256': context['client_sha256'],
            'java': context['java_version'],
            'world': str(args.world.resolve()),
            'staged_save': staged,
            'profile': DEFAULT_PROFILE,
            'clicks': CLICKS,
            'debug_overlay_requested': args.debug_overlay,
            **result,
        }
        (output / 'native-report.json').write_text(json.dumps(report, indent=2) + '\n')
        print(f'PASS: native in-world frame {result["world_preview"]["sha256"]} '
              f'(mean {result["world_preview_mean"]})')
        return 0
    fixture, fixture_sha = load_ui_save_fixture(args.save_fixture)
    files = ui_world_files(fixture)
    prism = (emit_prism(args.emit_prism, fixture, profile, files)
             if args.emit_prism is not None else None)
    attempts = []
    result = None
    for attempt in range(1, LAUNCH_ATTEMPTS + 1):
        # Regenerate the disposable save so a rejected launch leaves no state.
        staged = stage_ui_save(context, fixture)
        result = None
        try:
            result = capture_inventory(context, output, output / 'native.log', profile,
                                       args.jar, debug_inventory=args.debug_overlay)
        except CaptureRetry as error:
            attempts.append({'attempt': attempt, 'reason': str(error)})
            continue
        except (TimeoutError, ValueError) as error:
            # Import failures are retried inside capture_frame; a content
            # timeout or a still-flaky import gets a bounded relaunch.
            if isinstance(error, ValueError) and not is_capture_error(error):
                raise
            attempts.append({'attempt': attempt,
                             'reason': f'{type(error).__name__}: {error}'})
            continue
        if result['bad_file_descriptor_in_log']:
            attempts.append({'attempt': attempt, 'reason': 'Bad file descriptor in log'})
            continue
        break
    if result is None or result['bad_file_descriptor_in_log']:
        raise ValueError(f'native inventory capture failed after retries: {attempts}')
    report = {
        'schema_version': 2,
        'scope': 'Original Beta 1.7.3 inventory screen on a disposable fixture world',
        'client': {'path': str(context['jar']), 'sha256': context['client_sha256']},
        'java': context['java_version'],
        'profile': profile,
        'options': {'path': str(options), 'sha256': menu.digest(options),
                    'gui_scale': profile['gui_scale']},
        'save_fixture': str(Path(args.save_fixture).resolve()),
        'save_fixture_sha256': fixture_sha,
        'staged_level_dat_sha256': staged['level_dat_sha256'],
        'staged_region_sha256': staged['region_sha256'],
        'staged_save_directory': staged['save_directory'],
        'rust_prism': prism,
        'rejected_attempts': attempts,
        'attempt': len(attempts) + 1,
        **result,
    }
    (output / 'manifest.json').write_text(json.dumps(report, indent=2) + '\n')
    print(f'PASS: native inventory {result["inventory_frame"]["sha256"]} '
          f'profile={profile["name"]}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
