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
import shutil
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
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
        'level_dat_sha256': menu.digest(save / 'level.dat'),
        'region_sha256': {name: menu.digest(save / 'region' / name) for name in REGIONS},
    }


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


def capture_world(context, output, log):
    stream = None
    process = None
    try:
        process, argv, stream = launch(context, output, log)
        window = menu.await_window(process, 40, log)
        time.sleep(6.0)  # let the first screen frame initialize (matches the proven menu harness)
        menu.set_window_size(window, PROFILE['width'], PROFILE['height'])
        with menu.XSession() as x11:
            for key, (x, y) in CLICKS.items():
                if key == 'first_row':
                    time.sleep(4.0)
                if key == 'play':
                    time.sleep(0.6)
                x11.focus_and_click(int(window['id'], 16), x, y)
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
        preview = menu.capture_record(window['id'], output / 'world-preview.png', PROFILE)
        return {
            'argv': argv,
            'window': window,
            'world_list_sha256': menu.digest(output / 'world-list.png'),
            'world_preview': preview,
            'world_preview_mean': subprocess.run(
                ['identify', '-format', '%[fx:mean]', str(output / 'world-preview.png')],
                check=True, stdout=subprocess.PIPE, text=True).stdout.strip(),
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
    args = parser.parse_args()
    if os.environ.get('WAYLAND_DISPLAY'):
        raise ValueError('unset WAYLAND_DISPLAY and run under an isolated X11 display')
    output = menu.inside_artifacts(args.output, 'output')
    output.mkdir(parents=True, exist_ok=True)
    context = menu.prepare(args.runtime, args.jar, 'empty')
    menu.write_options(context['game_home'], PROFILE['gui_scale'])
    staged = stage_save(context, args.world)
    result = capture_world(context, output, output / 'native.log')
    report = {
        'scope': 'Original Beta 1.7.3 in-world frame on a disposable replay save',
        'client_sha256': context['client_sha256'],
        'java': context['java_version'],
        'staged_save': staged,
        'profile': PROFILE,
        'clicks': CLICKS,
        **result,
    }
    (output / 'native-report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(f'PASS: native in-world frame {result["world_preview"]["sha256"]} '
          f'(mean {result["world_preview_mean"]})')
    return 0


if __name__ == '__main__':
    sys.exit(main())
