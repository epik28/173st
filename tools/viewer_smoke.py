#!/usr/bin/env python3
"""Opt-in viewer flow check inside a caller-owned isolated X11 display.

Run under xvfb-run. The chooser mirrors native Beta 1.7.3 input: the main menu
and the world list are mouse-driven (Enter and the arrow keys do nothing) and
the window title never changes, so page transitions are detected from changed
frames rather than titles. Default: main menu -> list -> cancel -> quit. With
--enter-world: explicitly select a listed world, open its disposable snapshot
and capture the game. This checks Rust UI integration, not native pixel parity.
"""

from __future__ import annotations

import argparse
import ctypes as c
from ctypes.util import find_library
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
        }
        for name, (args, result) in signatures.items():
            function = getattr(self.x, name)
            function.argtypes, function.restype = args, result
        self.test.XTestFakeMotionEvent.argtypes = [c.c_void_p, c.c_int, c.c_int, c.c_int, c.c_ulong]
        self.test.XTestFakeMotionEvent.restype = c.c_int
        self.test.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
        self.test.XTestFakeButtonEvent.restype = c.c_int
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
    args = parser.parse_args()
    if os.environ.get("WAYLAND_DISPLAY") or not os.environ.get("DISPLAY"):
        parser.error("use an isolated X11 display; unset WAYLAND_DISPLAY")
    args.output.mkdir(parents=True, exist_ok=True)
    gui_setting = int(os.environ.get("BETA_MENU_GUI_SCALE", "0"))
    display = Display()
    report = {"scope": "Rust UI flow only; no native pixel parity",
              "captures": [], "actions": []}
    process = None
    try:
        with (args.output / "viewer.log").open("w") as log:
            process = subprocess.Popen([str(args.binary.resolve())], stdout=log, stderr=log)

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

            def wait_for_page(window, previous, name, timeout=8.0):
                path = args.output / f"{name}.png"
                deadline = time.monotonic() + timeout
                while time.monotonic() < deadline:
                    subprocess.run(["import", "-window", str(window), str(path)],
                                   check=True, timeout=8)
                    if rendered_frame(path):
                        current = frame_signature(path)
                        if signature_changed(previous, current):
                            report["captures"].append(str(path))
                            return current
                    time.sleep(0.1)
                raise TimeoutError("viewer page did not change after mouse input")

            menu = wait_for_window(lambda title: title == "Minecraft Minecraft Beta 1.7.3")
            main_signature = capture(menu, "main-menu")
            geometry = display.geometry(menu)
            logical = logical_size(geometry["Width"], geometry["Height"], gui_setting)
            # Native main menu: Singleplayer is at (width/2, height/4+48+10).
            click_logical(menu, (logical[0] / 2, logical[1] / 4 + 58))
            list_signature = wait_for_page(menu, main_signature, "world-list")
            if args.enter_world:
                # Select the row in the middle of the viewport, then Play.
                click_logical(menu, (logical[0] / 2, (32 + logical[1] - 64) / 2))
                click_logical(menu, (logical[0] / 2 - 79, logical[1] - 42))
                game = wait_for_window(lambda title: "WASD" in title or "sandbox" in title)
                capture(game, "world-preview")
                report["result"] = "opened disposable world preview"
            else:
                # Cancel is at (width/2+4+75, height-28+10).
                click_logical(menu, (logical[0] / 2 + 79, logical[1] - 18))
                wait_for_page(menu, list_signature, "cancel-to-menu")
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
