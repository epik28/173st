#!/usr/bin/env python3
"""Capture an original Beta 1.7.3 in-world frame from a disposable save copy.

Reuses the pinned native menu harness: same Java 8 runtime, classpath, proxy and
audio policy, and the same verified Singleplayer -> row -> Play clicks. The
window title never changes, so readiness is detected from the captured image.
Nothing is written outside ignored artifacts and the user's Prism instance and
live displays are never touched.

Run under a caller-owned isolated X11 display:
  env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
    python3 tools/oracle/native_world_frame_capture.py --world DIR --output DIR
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import light_replay_pose_check as pose
import native_menu_capture as menu

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = (ROOT / 'artifacts').resolve()
PROFILE = menu.PROFILES[0]  # 854x480, guiScale 1
SAVE_NAME = 'light-replay-frame'
CLICKS = {
    'singleplayer': (427, 178),
    'first_row': (427, 226),
    'play': (348, 438),
}
REGIONS = ('r.-1.-1.mcr', 'r.-1.0.mcr', 'r.0.-1.mcr', 'r.0.0.mcr')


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


PAUSE_BAND_OFFSETS = (120, 24, 96, 48)  # native oz.b() button y offsets


def pause_button_counts(frame, profile):
    """Bright text pixels in the four pause-menu button bands (854x480/gui1)."""
    return [
        menu.bright_pixels_in_band(frame, profile, profile['width'] // 2 - 100,
                                   profile['height'] // 4 + offset - 16, 200, 18)
        for offset in PAUSE_BAND_OFFSETS
    ]


def looks_paused(frame, profile):
    """Pause is the only screen with text in all three lower button bands."""
    counts = pause_button_counts(frame, profile)
    return all(count > 50 for count in counts[1:])


def ensure_in_world(x11, window_id, output, profile, attempts=3):
    """Capture the world frame, resuming via 'Back to game' if the pause is shown."""
    history = []
    for _ in range(attempts):
        menu.capture_window(window_id, output / 'world-preview.png')
        counts = pause_button_counts(output / 'world-preview.png', profile)
        paused = all(count > 50 for count in counts[1:])
        history.append({'button_text_counts': counts, 'paused': paused})
        if not paused:
            return history
        # native oz.b(): 'Back to game' at (width/2-100, height/4+24-16), 200x20.
        x11.focus_and_click(window_id, profile['width'] // 2,
                            profile['height'] // 4 + 24 - 16 + 10)
        time.sleep(1.0)
    raise TimeoutError(f'native client stayed on the pause screen: {history}')


def debug_overlay(x11, window_id, output, profile):
    """Toggle F3, capture the overlay and OCR x/y/z from its top-left text."""
    before = menu.capture_record(window_id, output / 'world-before-debug.png', profile)
    # XK_F3 is 0xffc0; the card's 0xffc5 is XK_F8 (verified in keysymdef.h).
    x11.focus_and_press_key(window_id, 0xFFC0)
    time.sleep(0.8)
    record = menu.capture_record(window_id, output / 'world-debug.png', profile)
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
    pause = menu.capture_record(window_id, output / 'pause.png', profile)
    # native oz.b(): first button at (width/2-100, height/4+120-16), size 200x20.
    point = (profile['width'] // 2, profile['height'] // 4 + 120 - 16 + 10)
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


def launch(context, output, log):
    argv = [
        str(menu.JAVA8),
        f'-Duser.home={context["game_home"]}',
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
        process, argv, stream = launch(context, output, log)
        window = menu.await_window(process, 40, log)
        time.sleep(6.0)  # let the first screen frame initialize (matches the proven menu harness)
        menu.set_window_size(window, PROFILE['width'], PROFILE['height'])
        details = {}
        with menu.XSession() as x11:
            window_id = int(window['id'], 16)
            for key, (x, y) in CLICKS.items():
                if key == 'first_row':
                    time.sleep(4.0)
                if key == 'play':
                    time.sleep(0.6)
                x11.focus_and_click(window_id, x, y)
            menu.capture_record(window['id'], output / 'world-list.png', PROFILE)
            # The title stays constant; wait until in-world pixels replace the list.
            deadline = time.monotonic() + 25
            while True:
                time.sleep(2.0)
                menu.capture_window(window['id'], output / 'world-preview.png')
                if image_diff(output / 'world-list.png', output / 'world-preview.png') > 10000:
                    break
                if time.monotonic() >= deadline:
                    raise TimeoutError('in-world frame did not replace the world list')
            time.sleep(3.0)  # let the remaining chunk/light queue settle
            details['pause_check'] = ensure_in_world(
                x11, window_id, output, PROFILE)
            preview = menu.capture_record(window['id'], output / 'world-preview.png', PROFILE)
            if debug:
                details['debug_overlay'] = debug_overlay(x11, window_id, output, PROFILE)
                details['pose_readback'] = save_and_quit_readback(
                    x11, window_id, output, staged, PROFILE)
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
    parser.add_argument('--world', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--runtime', type=Path,
                        default=ARTIFACTS / 'native-replay-capture/runtime')
    parser.add_argument('--jar', type=Path, default=menu.DEFAULT_JAR)
    parser.add_argument('--debug-overlay', action='store_true',
                        help='press F3, keep world-debug.png, then Save and quit for an exact level.dat pose')
    args = parser.parse_args()
    if os.environ.get('WAYLAND_DISPLAY'):
        raise ValueError('unset WAYLAND_DISPLAY and run under an isolated X11 display')
    output = menu.inside_artifacts(args.output, 'output')
    output.mkdir(parents=True, exist_ok=True)
    context = menu.prepare(args.runtime, args.jar, 'empty')
    menu.write_options(context['game_home'], PROFILE['gui_scale'])
    staged = stage_save(context, args.world)
    result = capture_world(context, output, output / 'native.log', staged,
                           debug=args.debug_overlay)
    report = {
        'scope': 'Original Beta 1.7.3 in-world frame on a disposable replay save',
        'client_sha256': context['client_sha256'],
        'java': context['java_version'],
        'world': str(args.world.resolve()),
        'staged_save': staged,
        'profile': PROFILE,
        'clicks': CLICKS,
        'debug_overlay_requested': args.debug_overlay,
        **result,
    }
    (output / 'native-report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(f'PASS: native in-world frame {result["world_preview"]["sha256"]} '
          f'(mean {result["world_preview_mean"]})')
    return 0


if __name__ == '__main__':
    sys.exit(main())
