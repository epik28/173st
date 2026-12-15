#!/usr/bin/env python3
"""Opt-in viewer flow check inside a caller-owned isolated X11 display.

Run under xvfb-run. The chooser mirrors native Beta 1.7.3 input: the main menu
and the world list are mouse-driven (Enter and the arrow keys do nothing) and
the window title never changes, so page transitions are detected from changed
frames rather than titles. After a transition the frame must differ from the
previous page and, for the non-animated world list, be stable across two
identical consecutive captures. Default: main menu -> list -> cancel -> quit. With
--enter-world: explicitly select a listed world, open its disposable snapshot
and capture the game. This checks Rust UI integration, not native pixel parity.
"""

from __future__ import annotations

import argparse
import ctypes as c
from ctypes.util import find_library
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time


class Display:
    def __init__(self):
        self.x = c.CDLL(find_library("X11") or "libX11.so.6")
        self.test = c.CDLL(find_library("Xtst") or "libXtst.so.6")
        signatures = {
            "XOpenDisplay": ([c.c_char_p], c.c_void_p),
            "XDefaultRootWindow": ([c.c_void_p], c.c_ulong),
            "XQueryTree": ([c.c_void_p, c.c_ulong, c.POINTER(c.c_ulong),
                            c.POINTER(c.c_ulong), c.POINTER(c.POINTER(c.c_ulong)),
                            c.POINTER(c.c_uint)], c.c_int),
            "XFetchName": ([c.c_void_p, c.c_ulong, c.POINTER(c.c_char_p)], c.c_int),
            "XFree": ([c.c_void_p], c.c_int),
            "XSetInputFocus": ([c.c_void_p, c.c_ulong, c.c_int, c.c_ulong], c.c_int),
            "XSync": ([c.c_void_p, c.c_int], c.c_int),
            "XCloseDisplay": ([c.c_void_p], c.c_int),
            "XStringToKeysym": ([c.c_char_p], c.c_ulong),
            "XKeysymToKeycode": ([c.c_void_p, c.c_ulong], c.c_ubyte),
        }
        for name, (args, result) in signatures.items():
            function = getattr(self.x, name)
            function.argtypes, function.restype = args, result
        self.test.XTestFakeMotionEvent.argtypes = [c.c_void_p, c.c_int, c.c_int, c.c_int, c.c_ulong]
        self.test.XTestFakeMotionEvent.restype = c.c_int
        self.test.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
        self.test.XTestFakeButtonEvent.restype = c.c_int
        self.test.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
        self.test.XTestFakeKeyEvent.restype = c.c_int
        self.display = self.x.XOpenDisplay(None)
        if not self.display:
            raise RuntimeError("cannot open the caller's X11 display")

    def windows(self):
        root = self.x.XDefaultRootWindow(self.display)
        root_out, parent, count = c.c_ulong(), c.c_ulong(), c.c_uint()
        children = c.POINTER(c.c_ulong)()
        if not self.x.XQueryTree(self.display, root, c.byref(root_out),
                                 c.byref(parent), c.byref(children), c.byref(count)):
            raise RuntimeError("XQueryTree failed")
        result = []
        try:
            for index in range(count.value):
                name = c.c_char_p()
                window = children[index]
                if self.x.XFetchName(self.display, window, c.byref(name)) and name:
                    result.append((window, name.value.decode("utf-8", errors="replace")))
                    self.x.XFree(c.cast(name, c.c_void_p))
        finally:
            if children:
                self.x.XFree(children)
        return result

    def geometry(self, window):
        """Root-relative window geometry, as XTest coordinates need it."""
        info = subprocess.run(
            ["xwininfo", "-id", str(window)],
            check=True, capture_output=True, text=True, timeout=5,
        ).stdout
        fields = {}
        for line in info.splitlines():
            key, _, value = line.strip().partition(":")
            if key in ("Absolute upper-left X", "Absolute upper-left Y", "Width", "Height"):
                fields[key] = int(value.strip())
        return fields

    def move_pointer(self, x, y):
        """Move the pointer to root coordinates (used to park it at (0, 0))."""
        if not self.test.XTestFakeMotionEvent(self.display, -1, int(x), int(y), 0):
            raise RuntimeError("XTestFakeMotionEvent failed")
        self.x.XSync(self.display, 0)

    def click(self, window, x, y):
        geometry = self.geometry(window)
        root_x = geometry["Absolute upper-left X"] + int(round(x))
        root_y = geometry["Absolute upper-left Y"] + int(round(y))
        self.x.XSetInputFocus(self.display, window, 2, 0)
        if not self.test.XTestFakeMotionEvent(self.display, -1, root_x, root_y, 0):
            raise RuntimeError("XTestFakeMotionEvent failed")
        self.x.XSync(self.display, 0)
        time.sleep(0.15)
        for pressed in (1, 0):
            if not self.test.XTestFakeButtonEvent(self.display, 1, pressed, 0):
                raise RuntimeError("XTestFakeButtonEvent failed")
            self.x.XSync(self.display, 0)
            time.sleep(0.05)

    def key(self, window, name, pressed):
        keysym = self.x.XStringToKeysym(name.encode())
        keycode = self.x.XKeysymToKeycode(self.display, keysym)
        if not keycode:
            raise RuntimeError(f"no keycode for {name}")
        self.x.XSetInputFocus(self.display, window, 2, 0)
        if not self.test.XTestFakeKeyEvent(self.display, keycode, int(pressed), 0):
            raise RuntimeError("XTestFakeKeyEvent failed")
        self.x.XSync(self.display, 0)
        time.sleep(0.1)

    def tap(self, window, name):
        self.key(window, name, True)
        self.key(window, name, False)

    def close(self):
        self.x.XCloseDisplay(self.display)


def wait_for_rendered_frame(capture, is_rendered, timeout=5.0, interval=0.1,
                           clock=time.monotonic, sleep=time.sleep):
    """Retry captures until the window has presented visible pixels.

    X11 can expose a newly-created window before its first wgpu presentation.
    A title-only readiness check can therefore save the initial black buffer.
    """
    deadline = clock() + timeout
    attempts = 0
    while True:
        attempts += 1
        capture()
        if is_rendered():
            return attempts
        if clock() >= deadline:
            raise TimeoutError("viewer window did not present a rendered frame")
        sleep(interval)


def gui_scale(width, height, setting):
    """Native qq: the setting is an upper bound (0 = auto) with a 320x240 floor."""
    scale = 1
    maximum = setting if setting else 1000
    while scale < maximum and width // (scale + 1) >= 320 and height // (scale + 1) >= 240:
        scale += 1
    return scale


def logical_size(width, height, setting):
    scale = gui_scale(width, height, setting)
    return (width + scale - 1) // scale, (height + scale - 1) // scale


def physical_point(point, logical, display):
    """Rough inverse of native da.f, which maps physical mouse to logical."""
    return (
        int((point[0] + 0.5) * display[0] / logical[0]),
        int((point[1] + 0.5) * display[1] / logical[1]),
    )


def frame_signature(path):
    """Small grayscale fingerprint used to detect page changes."""
    result = subprocess.run(
        ["convert", str(path), "-resize", "32x32!", "-depth", "8", "gray:-"],
        check=True, capture_output=True, timeout=8,
    )
    return result.stdout


def signature_changed(previous, current, threshold=60):
    return sum(abs(a - b) > 16 for a, b in zip(previous, current)) >= threshold


def wait_for_page_transition(capture, is_rendered, signature, pixel_hash,
                             previous_signature, timeout=8.0, interval=0.1,
                             require_stable=True, clock=time.monotonic,
                             sleep=time.sleep):
    """Retry captures until the frame differs from ``previous_signature``.

    With ``require_stable`` (the non-animated world list), the differing
    frame must also be stable: two consecutive captures with identical pixel
    hashes. A single changed frame is not enough, because X11 can expose a
    transitional or not-yet-presented buffer that merely differs from the
    previous page (previously, a scale-3 "world-list" capture was in fact
    still the main menu). Returns (attempts, signature, pixel_hash, stable).
    """
    deadline = clock() + timeout
    attempts = 0
    candidate_hash = None
    while True:
        attempts += 1
        capture()
        if is_rendered():
            current = signature()
            if signature_changed(previous_signature, current):
                if not require_stable:
                    return attempts, current, None, False
                current_hash = pixel_hash()
                if candidate_hash is not None and current_hash == candidate_hash:
                    return attempts, current, current_hash, True
                candidate_hash = current_hash
            else:
                candidate_hash = None
        else:
            candidate_hash = None
        if clock() >= deadline:
            detail = ("did not change and stabilize" if require_stable
                      else "did not change")
            raise TimeoutError(f"viewer page {detail} after mouse input")
        sleep(interval)


def frame_pixel_sha256(path):
    """Hash of the full RGBA pixel data, used for stability detection."""
    result = subprocess.run(
        ["convert", str(path), "-depth", "8", "rgba:-"],
        check=True, capture_output=True, timeout=8,
    )
    return hashlib.sha256(result.stdout).hexdigest()


def rendered_frame(path):
    result = subprocess.run(
        ["identify", "-format", "%[fx:mean]", str(path)],
        check=True, capture_output=True, text=True, timeout=8,
    )
    return float(result.stdout.strip()) > 0.0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/beta-viewer"))
    parser.add_argument("--output", type=Path, default=Path("artifacts/viewer-smoke"))
    parser.add_argument("--enter-world", action="store_true")
    parser.add_argument(
        "--single-window",
        action="store_true",
        help="require exactly one X11 window before and after entering the world, "
        "with the same window id",
    )
    parser.add_argument(
        "--options",
        action="store_true",
        help="open Options from the main menu, capture it and press Done first",
    )
    parser.add_argument(
        "--pause-options",
        action="store_true",
        help="after entering the world, open pause with Escape, visit Options and resume",
    )
    parser.add_argument(
        "--pause-quit",
        action="store_true",
        help="with --pause-options, leave the pause menu for the title screen instead of resuming",
    )
    args = parser.parse_args()
    if os.environ.get("WAYLAND_DISPLAY") or not os.environ.get("DISPLAY"):
        parser.error("use an isolated X11 display; unset WAYLAND_DISPLAY")
    args.output.mkdir(parents=True, exist_ok=True)
    gui_setting = int(os.environ.get("BETA_MENU_GUI_SCALE", "0"))
    display = Display()
    report = {"scope": "Rust UI flow only; no native pixel parity",
              "captures": [], "actions": [],
              "gui_scale_setting": gui_setting,
              "window_size_env": os.environ.get("BETA_MENU_WINDOW_SIZE"),
              "environment": {"TZ": os.environ.get("TZ"),
                              "LANG": os.environ.get("LANG"),
                              "LC_ALL": os.environ.get("LC_ALL")}}
    process = None
    try:
        with (args.output / "viewer.log").open("w") as log:
            process = subprocess.Popen([str(args.binary.resolve())], stdout=log, stderr=log)

            def ensure_running():
                if process.poll() is not None:
                    raise RuntimeError(
                        f"viewer exited {process.returncode}; see viewer.log"
                    )

            def wait_for_window(predicate):
                deadline = time.monotonic() + 25
                while time.monotonic() < deadline:
                    if process.poll() is not None:
                        raise RuntimeError(f"viewer exited {process.returncode}; see viewer.log")
                    for window, title in display.windows():
                        if predicate(title):
                            return window
                    time.sleep(0.05)
                raise TimeoutError("expected viewer window did not appear")

            def capture(window, name):
                path = args.output / f"{name}.png"

                def capture_frame():
                    subprocess.run(["import", "-window", str(window), str(path)],
                                   check=True, timeout=8)

                attempts = wait_for_rendered_frame(
                    capture_frame, lambda: rendered_frame(path))
                report["captures"].append(str(path))
                report.setdefault("capture_attempts", {})[name] = attempts
                return frame_signature(path)

            def click_logical(window, point):
                geometry = display.geometry(window)
                display_size = (geometry["Width"], geometry["Height"])
                logical = logical_size(*display_size, gui_setting)
                physical = physical_point(point, logical, display_size)
                display.click(window, *physical)
                report["actions"].append(
                    {"logical": list(point), "physical": list(physical)})

            def wait_for_page(window, previous, name, timeout=8.0, require_stable=True):
                path = args.output / f"{name}.png"

                def capture_frame():
                    subprocess.run(["import", "-window", str(window), str(path)],
                                   check=True, timeout=8)

                attempts, current, pixel_hash, stable = wait_for_page_transition(
                    capture_frame, lambda: rendered_frame(path),
                    lambda: frame_signature(path),
                    lambda: frame_pixel_sha256(path),
                    previous, timeout=timeout, interval=0.1,
                    require_stable=require_stable)
                report["captures"].append(str(path))
                report.setdefault("page_transitions", {})[name] = {
                    "attempts": attempts, "stable": stable,
                    "require_stable": require_stable,
                    "pixel_sha256": pixel_hash,
                    "differs_from_previous": True}
                return current

            menu = wait_for_window(lambda title: title == "Minecraft Minecraft Beta 1.7.3")
            initial_windows = display.windows()
            report["windows_before"] = [window for window, _ in initial_windows]
            if args.single_window and len(initial_windows) != 1:
                raise RuntimeError(
                    f"expected exactly one X11 window, found {len(initial_windows)}"
                )
            geometry = display.geometry(menu)
            logical = logical_size(geometry["Width"], geometry["Height"], gui_setting)
            report["window_size"] = {"width": geometry["Width"], "height": geometry["Height"]}
            report["logical_size"] = list(logical)
            # Park the pointer at the root origin before the main frame so no
            # button is hovered, matching the pinned native capture.
            display.move_pointer(0, 0)
            report["pointer_before_main"] = [0, 0]
            time.sleep(0.2)
            main_signature = capture(menu, "main-menu")
            if args.options:
                # Options... is the left half of the bottom row.
                click_logical(menu, (logical[0] / 2 - 51, logical[1] / 4 + 142))
                options_signature = wait_for_page(
                    menu, main_signature, "options", require_stable=False
                )
                # Drag the music slider to ~75% so Done has something to save.
                click_logical(
                    menu,
                    (
                        logical[0] / 2 - 155 + 4 + (150 - 8) * 0.75,
                        logical[1] / 6 + 10,
                    ),
                )
                time.sleep(0.2)
                # Done sits under Video/Controls at h/6+168.
                click_logical(
                    menu, (logical[0] / 2, logical[1] / 6 + 178)
                )
                main_signature = wait_for_page(
                    menu, options_signature, "options-done", require_stable=False
                )
            # Native main menu: Singleplayer is at (width/2, height/4+48+10).
            click_logical(menu, (logical[0] / 2, logical[1] / 4 + 58))
            list_signature = wait_for_page(menu, main_signature, "world-list")
            if args.enter_world:
                # Select the row in the middle of the viewport, then Play.
                click_logical(menu, (logical[0] / 2, (32 + logical[1] - 64) / 2))
                before_play = display.windows()
                click_logical(menu, (logical[0] / 2 - 79, logical[1] - 42))
                # The same OS window switches from menu to world; only its
                # title/content changes.
                game = wait_for_window(
                    lambda title: "WASD" in title or "sandbox" in title
                )
                after_play = display.windows()
                report["window_switch"] = {
                    "before": [window for window, _ in before_play],
                    "after": [window for window, _ in after_play],
                    "same_window": game == menu
                    and [window for window, _ in before_play] == [menu],
                    "single_window": len(after_play) == 1,
                }
                if game != menu:
                    raise RuntimeError("entering the world created a different X11 window")
                if args.single_window and len(after_play) != 1:
                    raise RuntimeError(
                        f"expected exactly one X11 window after entering the world, "
                        f"found {len(after_play)}"
                    )
                after_geometry = display.geometry(game)
                report["window_size_after"] = {
                    "width": after_geometry["Width"],
                    "height": after_geometry["Height"],
                }
                if args.single_window and (
                    after_geometry["Width"],
                    after_geometry["Height"],
                ) != (report["window_size"]["width"], report["window_size"]["height"]):
                    raise RuntimeError("window size changed when entering the world")
                world_signature = capture(game, "world-preview")
                if args.pause_options:
                    display.tap(game, "Escape")
                    pause_signature = wait_for_page(
                        game, world_signature, "pause", require_stable=False
                    )
                    # Options... in pause is centered at h/4+90.
                    click_logical(game, (logical[0] / 2, logical[1] / 4 + 90))
                    options_signature = wait_for_page(
                        game, pause_signature, "pause-options", require_stable=False
                    )
                    # Done, then Escape resumes the world.
                    click_logical(game, (logical[0] / 2, logical[1] / 6 + 178))
                    wait_for_page(game, options_signature, "pause-again", require_stable=False)
                    if args.pause_quit:
                        # Save and quit to title recreates the menu swapchain
                        # after the world surface is dropped.
                        click_logical(game, (logical[0] / 2, logical[1] / 4 + 114))
                        wait_for_page(game, pause_signature, "title-again", require_stable=False)
                    else:
                        display.tap(game, "Escape")
                        wait_for_page(
                            game, pause_signature, "world-resumed", require_stable=False
                        )
                    ensure_running()
                report["result"] = "opened disposable world preview in the same window"
            else:
                # Cancel is at (width/2+4+75, height-28+10).
                click_logical(menu, (logical[0] / 2 + 79, logical[1] - 18))
                # Back on the main menu the splash animates, so consecutive
                # frames are never identical; require only a changed page.
                wait_for_page(menu, list_signature, "cancel-to-menu", require_stable=False)
                # Quit is at (width/2+2+49, height/4+132+10).
                click_logical(menu, (logical[0] / 2 + 51, logical[1] / 4 + 142))
                if process.wait(timeout=8) != 0:
                    raise RuntimeError("menu quit did not exit successfully")
                report["result"] = "list cancel and menu quit passed"
        (args.output / "report.json").write_text(json.dumps(report, indent=2) + "\n")
        print(json.dumps(report))
    finally:
        if process is not None and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        display.close()


if __name__ == "__main__":
    main()
