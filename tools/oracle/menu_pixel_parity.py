#!/usr/bin/env python3
"""Paired native/Rust pixel comparison for the Beta 1.7.3 menu and world list.

Inputs are a native capture manifest (tools/oracle/native_menu_capture.py),
one or more Rust viewer_smoke report.json files, and the immutable v1 pixel
policy (tests/fixtures/menu_parity/pixel_policy.json). The output JSON report
records the policy SHA-256, both frame hashes, every splash mask bbox, global
and per-region metrics, every residual pixel over the policy delta-8
threshold (with sub-threshold differences counted and histogrammed in the
metrics, never masked away), and a PASS/FAIL verdict computed only from the
fixed policy thresholds.

Masking is deliberately narrow: only the policy splash rule (union of the two
per-frame yellow-text bounding boxes, expanded 6 px) is excluded from the
metrics, and every mask bbox is recorded. No hover mask is applied to the
non-hover paired frames. Region centroid shift is the Euclidean distance
between the native and Rust ink centroids in that region, where ink means a
pixel whose maximum channel is >= 128; masked pixels take part in neither
centroid. Structural geometry (logical rects / text baselines) is not
evaluated from pixels here: the policy sources it to a Rust vertex dump plus
the menu_parity_audit fixture, which are accepted prerequisites of this run.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import subprocess
import sys


# Canonical copy of pixel policy v1. validate_policy() rejects any deviation;
# changing a threshold therefore requires a new schema_version, updated pinned
# constants here and in the unit test, and a fresh full run.
EXPECTED_POLICY = {
    "schema_version": 1,
    "scope": "menu/world-list client area only",
    "capture_constraints": {
        "locale": "en_US",
        "timezone": "UTC",
        "pointer": [0, 0],
        "same_pinned_jar_sha256": "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c",
        "profiles": [[854, 480, 1], [1280, 720, 3], [1024, 768, 2]],
    },
    "masks": {
        "splash": {
            "detect_rgb": {"r_min": 180, "g_min": 180, "b_max": 80},
            "rule": "union of per-frame yellow-text bboxes, expanded 6 px; bbox recorded",
        },
        "hover": "only explicitly named hover cases; exact button rect",
    },
    "structural": {
        "logical_rects": "must equal native fixture exactly (0 px)",
        "text_baselines": "exact",
        "source": "Rust vertex dump + menu_parity_audit fixture, not pixels",
    },
    "global": {
        "dimensions": "exact",
        "exact_fraction_min": 0.999,
        "mean_absolute_error_max": 0.05,
        "p99_channel_delta_max": 8,
        "max_channel_delta": 64,
        "pixels_over_delta_8_max": 8,
        "component_over_delta_8_max_px": 2,
    },
    "regions": {
        "exact_fraction_min": 0.99,
        "centroid_shift_px_max": 0.25,
        "named": ["title", "logo", "footer", "button.menu.singleplayer",
                  "button.menu.multiplayer", "button.menu.mods", "button.menu.options",
                  "button.menu.quit", "button.list.select", "button.list.rename",
                  "button.list.delete", "button.list.create", "button.list.cancel",
                  "row.<index>"],
    },
    "report_required": ["policy_sha256", "jar_sha256", "frame_sha256",
                        "mask_bboxes", "global_metrics", "region_metrics", "residual_pixels",
                        "verdict"],
    "immutability": "policy hash recorded before evaluation; change requires a new policy version and a fresh full run",
}

INK_THRESHOLD = 128
MASK_EXPAND_PX = 6
# Integrity guard, not a policy threshold: a splash mask covering more than a
# quarter of the client area cannot be a splash string and would hide content.
MASK_MAX_FRACTION = 0.25
COMPARE_KINDS = ("main", "world-list", "cancel")
NATIVE_FRAME_KEYS = {
    "main": "main_frame",
    "world-list": "world_list_initial_frame",
    "cancel": "cancel_frame",
}
RUST_FRAME_STEMS = {
    "main-menu": "main",
    "world-list": "world-list",
    "cancel-to-menu": "cancel",
}


def policy_sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def validate_policy(data):
    """Reject any pixel policy that is not exactly the pinned v1 policy."""
    if not isinstance(data, dict):
        raise ValueError("pixel policy must be a JSON object")
    if data != EXPECTED_POLICY:
        raise ValueError(
            "pixel policy differs from pinned v1; changing thresholds, masks, "
            "regions or constraints requires a new policy version, updated "
            "pinned constants, and a fresh full run")
    return data


def load_policy(path):
    raw = Path(path).read_bytes()
    try:
        data = json.loads(raw.decode("utf-8"))
    except (UnicodeError, json.JSONDecodeError) as error:
        raise ValueError(f"cannot read pixel policy {path}: {error}") from error
    return validate_policy(data), policy_sha256(raw)


def sha256_file(path) -> str:
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def png_dimensions(path):
    with Path(path).open("rb") as stream:
        header = stream.read(24)
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n" or header[12:16] != b"IHDR":
        raise ValueError(f"capture is not a valid PNG image: {path}")
    return (int.from_bytes(header[16:20], "big"), int.from_bytes(header[20:24], "big"))


def decode_rgb(path) -> tuple[int, int, bytes]:
    width, height = png_dimensions(path)
    result = subprocess.run(
        ["convert", str(path), "-depth", "8", "rgb:-"],
        capture_output=True, timeout=60,
    )
    if result.returncode:
        raise ValueError(
            f"ImageMagick convert failed for {path}: {result.stderr.decode(errors='replace').strip()}")
    if len(result.stdout) != width * height * 3:
        raise ValueError(f"unexpected raw RGB size from {path}: {len(result.stdout)}")
    return width, height, result.stdout


def yellow_bbox(rgb: bytes, width: int, height: int, detect) -> list[int] | None:
    r_min, g_min, b_max = detect["r_min"], detect["g_min"], detect["b_max"]
    min_x, min_y, max_x, max_y = width, height, -1, -1
    offset = 0
    for y in range(height):
        for x in range(width):
            if rgb[offset] >= r_min and rgb[offset + 1] >= g_min and rgb[offset + 2] <= b_max:
                if x < min_x:
                    min_x = x
                if x > max_x:
                    max_x = x
                if y < min_y:
                    min_y = y
                if y > max_y:
                    max_y = y
            offset += 3
    if max_x < 0:
        return None
    return [min_x, min_y, max_x - min_x + 1, max_y - min_y + 1]


def expand_bbox(bbox, expand, width, height):
    if bbox is None:
        return None
    x0 = max(0, bbox[0] - expand)
    y0 = max(0, bbox[1] - expand)
    x1 = min(width, bbox[0] + bbox[2] + expand)
    y1 = min(height, bbox[1] + bbox[3] + expand)
    if x1 <= x0 or y1 <= y0:
        return None
    return [x0, y0, x1 - x0, y1 - y0]


def _in_rects(x, y, rects) -> bool:
    for rx, ry, rw, rh in rects:
        if rx <= x < rx + rw and ry <= y < ry + rh:
            return True
    return False


def _masked_pixel_count(rects, width, height) -> int:
    # Rects are few (at most two); count the set union exactly per scanline.
    count = 0
    for y in range(height):
        spans = sorted((rx, rx + rw) for rx, ry, rw, rh in rects if ry <= y < ry + rh)
        if not spans:
            continue
        start, end = spans[0]
        for lo, hi in spans[1:]:
            if lo > end:
                count += end - start
                start, end = lo, hi
            else:
                end = max(end, hi)
        count += end - start
    return count


def native_first_row_top(scaled_height: int, row_count: int, row_height: int = 36) -> int:
    """GuiSlot short-list centering, as in native_menu_capture.py."""
    top = 32
    bottom = scaled_height - 64
    available = bottom - top - 4
    max_scroll = row_count * row_height - available
    if max_scroll < 0:
        max_scroll = -(abs(max_scroll) // 2)
    initial_scroll = min(0, max_scroll)
    return top + 4 - initial_scroll


def region_rects(profile, frame_kind, row_count=0):
    """Logical (scaled) rects for the policy's named regions.

    Coordinates follow the pinned native layout in menu_parity_audit.py:
    Java int division for width/2 and height/4, list title at y=20, rows at
    the native first-row top with 36 px height, and the native button grid.
    The footer region is the bottom-right copyright string, drawn at
    (width - stringWidth - 2, height - 10); its nominal 300 px width only
    bounds the region, the ink centroid comes from the glyphs themselves.
    """
    scaled_w = int(profile["scaled_width"])
    scaled_h = int(profile["scaled_height"])
    center = scaled_w // 2
    quarter = scaled_h // 4
    if frame_kind in ("main", "cancel"):
        return {
            "logo": [center - 137, 30, 310, 44],
            "footer": [scaled_w - 302, scaled_h - 12, 300, 10],
            "button.menu.singleplayer": [center - 100, quarter + 48, 200, 20],
            "button.menu.multiplayer": [center - 100, quarter + 72, 200, 20],
            "button.menu.mods": [center - 100, quarter + 96, 200, 20],
            "button.menu.options": [center - 100, quarter + 132, 98, 20],
            "button.menu.quit": [center + 2, quarter + 132, 98, 20],
        }
    if frame_kind == "world-list":
        regions = {"title": [center - 110, 16, 220, 12]}
        row_top = native_first_row_top(scaled_h, row_count)
        for index in range(row_count):
            regions[f"row.{index}"] = [center - 110, row_top + index * 36, 220, 36]
        regions["button.list.select"] = [center - 154, scaled_h - 52, 150, 20]
        regions["button.list.rename"] = [center - 154, scaled_h - 28, 70, 20]
        regions["button.list.delete"] = [center - 74, scaled_h - 28, 70, 20]
        regions["button.list.create"] = [center + 4, scaled_h - 52, 150, 20]
        regions["button.list.cancel"] = [center + 4, scaled_h - 28, 150, 20]
        return regions
    raise ValueError(f"unknown frame kind: {frame_kind}")


def _physical_rect(logical, profile, width, height):
    factor = int(profile.get("scale_factor") or profile.get("gui_scale") or 1)
    x0 = max(0, round(logical[0] * factor))
    y0 = max(0, round(logical[1] * factor))
    x1 = min(width, round((logical[0] + logical[2]) * factor))
    y1 = min(height, round((logical[1] + logical[3]) * factor))
    if x1 <= x0 or y1 <= y0:
        return None
    return [x0, y0, x1 - x0, y1 - y0]


def _components_over(pixels, width, height, max_px):
    remaining = set(pixels)
    components = []
    largest = 0
    while remaining:
        seed = remaining.pop()
        stack = [seed]
        members = [seed]
        while stack:
            x, y = stack.pop()
            for neighbor in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
                if neighbor in remaining:
                    remaining.remove(neighbor)
                    stack.append(neighbor)
                    members.append(neighbor)
        largest = max(largest, len(members))
        if len(members) > max_px:
            xs = [x for x, _ in members]
            ys = [y for _, y in members]
            components.append({
                "size_px": len(members),
                "bbox": [min(xs), min(ys), max(xs) - min(xs) + 1, max(ys) - min(ys) + 1],
            })
    components.sort(key=lambda item: (-item["size_px"], item["bbox"][1], item["bbox"][0]))
    return components, largest


def compare_pixel_buffers(native_rgb, rust_rgb, width, height, profile, frame_kind,
                          policy, row_count=0):
    """Compare two RGB buffers under the fixed policy. Returns pair metrics."""
    if len(native_rgb) != width * height * 3 or len(rust_rgb) != width * height * 3:
        raise ValueError("pixel buffer size does not match frame dimensions")
    detect = policy["masks"]["splash"]["detect_rgb"]
    native_yellow = yellow_bbox(native_rgb, width, height, detect)
    rust_yellow = yellow_bbox(rust_rgb, width, height, detect)
    mask_rects = []
    for bbox in (native_yellow, rust_yellow):
        expanded = expand_bbox(bbox, MASK_EXPAND_PX, width, height)
        if expanded is not None:
            mask_rects.append(expanded)
    masked_count = _masked_pixel_count(mask_rects, width, height)
    total_pixels = width * height
    unmasked = total_pixels - masked_count

    histogram = [0] * 256
    pixel_histogram = [0] * 256
    exact_count = 0
    non_exact_count = 0
    sum_abs = 0
    max_delta = 0
    over8_count = 0
    over8_pixels = []
    residual_pixels = []
    offset = 0
    for y in range(height):
        for x in range(width):
            if mask_rects and _in_rects(x, y, mask_rects):
                offset += 3
                continue
            d0 = abs(native_rgb[offset] - rust_rgb[offset])
            d1 = abs(native_rgb[offset + 1] - rust_rgb[offset + 1])
            d2 = abs(native_rgb[offset + 2] - rust_rgb[offset + 2])
            histogram[d0] += 1
            histogram[d1] += 1
            histogram[d2] += 1
            sum_abs += d0 + d1 + d2
            pixel_max = max(d0, d1, d2)
            pixel_histogram[pixel_max] += 1
            if pixel_max > max_delta:
                max_delta = pixel_max
            if pixel_max == 0:
                exact_count += 1
            else:
                non_exact_count += 1
                if pixel_max > 8:
                    # Compact encoding: [x, y, native_rgb, rust_rgb, max_delta].
                    # Only over-threshold pixels are listed individually;
                    # sub-threshold differences are counted in
                    # non_exact_pixels_le_delta_8 and the delta histogram.
                    residual_pixels.append([
                        x, y,
                        [native_rgb[offset], native_rgb[offset + 1], native_rgb[offset + 2]],
                        [rust_rgb[offset], rust_rgb[offset + 1], rust_rgb[offset + 2]],
                        pixel_max,
                    ])
                    over8_count += 1
                    over8_pixels.append((x, y))
            offset += 3

    def percentile99():
        if unmasked == 0:
            return 0
        needed = math.ceil(0.99 * unmasked * 3)
        cumulative = 0
        for delta, count in enumerate(histogram):
            cumulative += count
            if cumulative >= needed:
                return delta
        return 255

    global_policy = policy["global"]
    components, largest_component = _components_over(
        over8_pixels, width, height, global_policy["component_over_delta_8_max_px"])
    p99 = percentile99()
    global_metrics = {
        "dimensions": [width, height],
        "total_pixels": total_pixels,
        "masked_pixels": masked_count,
        "unmasked_pixels": unmasked,
        "exact_pixels": exact_count,
        "exact_fraction": (exact_count / unmasked) if unmasked else 0.0,
        "mean_absolute_error": (sum_abs / (unmasked * 3)) if unmasked else 0.0,
        "p99_channel_delta": p99,
        "max_channel_delta": max_delta,
        "pixels_over_delta_8": over8_count,
        "components_over_delta_8_count": len(components),
        "largest_component_over_delta_8_px": largest_component,
        "components_over_delta_8": components,
        "non_exact_pixels_le_delta_8": non_exact_count - over8_count,
        "pixel_max_delta_histogram": {
            str(delta): count for delta, count in enumerate(pixel_histogram)
            if delta > 0 and count},
    }

    region_policy = policy["regions"]
    region_metrics = {}
    for name, logical in region_rects(profile, frame_kind, row_count).items():
        rect = _physical_rect(logical, profile, width, height)
        if rect is None:
            region_metrics[name] = {"status": "skipped_out_of_frame",
                                    "logical_rect": logical, "physical_rect": None}
            continue
        rx, ry, rw, rh = rect
        r_total = r_exact = r_sum = r_over8 = 0
        n_ink = r_ink = 0
        n_ink_x = n_ink_y = r_ink_x = r_ink_y = 0
        for y in range(ry, ry + rh):
            row_offset = (y * width + rx) * 3
            for x in range(rx, rx + rw):
                if mask_rects and _in_rects(x, y, mask_rects):
                    continue
                off = row_offset + (x - rx) * 3
                d = max(abs(native_rgb[off] - rust_rgb[off]),
                        abs(native_rgb[off + 1] - rust_rgb[off + 1]),
                        abs(native_rgb[off + 2] - rust_rgb[off + 2]))
                r_total += 1
                r_sum += (abs(native_rgb[off] - rust_rgb[off])
                          + abs(native_rgb[off + 1] - rust_rgb[off + 1])
                          + abs(native_rgb[off + 2] - rust_rgb[off + 2]))
                if d == 0:
                    r_exact += 1
                elif d > 8:
                    r_over8 += 1
                if max(native_rgb[off], native_rgb[off + 1], native_rgb[off + 2]) >= INK_THRESHOLD:
                    n_ink += 1
                    n_ink_x += x
                    n_ink_y += y
                if max(rust_rgb[off], rust_rgb[off + 1], rust_rgb[off + 2]) >= INK_THRESHOLD:
                    r_ink += 1
                    r_ink_x += x
                    r_ink_y += y
        if n_ink and r_ink:
            centroid_shift = math.hypot(n_ink_x / n_ink - r_ink_x / r_ink,
                                        n_ink_y / n_ink - r_ink_y / r_ink)
            centroid_native = [n_ink_x / n_ink, n_ink_y / n_ink]
            centroid_rust = [r_ink_x / r_ink, r_ink_y / r_ink]
        elif not n_ink and not r_ink:
            centroid_shift = 0.0
            centroid_native = centroid_rust = None
        else:
            centroid_shift = None
            centroid_native = [n_ink_x / n_ink, n_ink_y / n_ink] if n_ink else None
            centroid_rust = [r_ink_x / r_ink, r_ink_y / r_ink] if r_ink else None
        exact_fraction = (r_exact / r_total) if r_total else 0.0
        region_metrics[name] = {
            "status": "evaluated",
            "logical_rect": logical,
            "physical_rect": rect,
            "unmasked_pixels": r_total,
            "exact_fraction": exact_fraction,
            "mean_absolute_error": (r_sum / (r_total * 3)) if r_total else 0.0,
            "pixels_over_delta_8": r_over8,
            "ink_threshold_max_channel_min": INK_THRESHOLD,
            "native_ink_pixels": n_ink,
            "rust_ink_pixels": r_ink,
            "native_ink_centroid": centroid_native,
            "rust_ink_centroid": centroid_rust,
            "centroid_shift_px": centroid_shift,
        }

    reasons = []
    if unmasked == 0:
        reasons.append("all pixels are masked; nothing was compared")
    if global_metrics["exact_fraction"] < global_policy["exact_fraction_min"]:
        reasons.append(
            f"exact_fraction {global_metrics['exact_fraction']:.6f} < "
            f"{global_policy['exact_fraction_min']}")
    if global_metrics["mean_absolute_error"] > global_policy["mean_absolute_error_max"]:
        reasons.append(
            f"mean_absolute_error {global_metrics['mean_absolute_error']:.6f} > "
            f"{global_policy['mean_absolute_error_max']}")
    if p99 > global_policy["p99_channel_delta_max"]:
        reasons.append(f"p99_channel_delta {p99} > {global_policy['p99_channel_delta_max']}")
    if max_delta > global_policy["max_channel_delta"]:
        reasons.append(f"max_channel_delta {max_delta} > {global_policy['max_channel_delta']}")
    if over8_count > global_policy["pixels_over_delta_8_max"]:
        reasons.append(f"pixels_over_delta_8 {over8_count} > {global_policy['pixels_over_delta_8_max']}")
    if largest_component > global_policy["component_over_delta_8_max_px"]:
        reasons.append(
            f"largest_component_over_delta_8_px {largest_component} > "
            f"{global_policy['component_over_delta_8_max_px']}")
    mask_fraction = (masked_count / total_pixels) if total_pixels else 0.0
    if mask_fraction > MASK_MAX_FRACTION:
        reasons.append(
            f"splash mask fraction {mask_fraction:.4f} > {MASK_MAX_FRACTION}; "
            "mask is implausibly large for a splash string")
    for name, metrics in region_metrics.items():
        if metrics["status"] != "evaluated":
            continue
        if metrics["exact_fraction"] < region_policy["exact_fraction_min"]:
            reasons.append(
                f"region {name}: exact_fraction {metrics['exact_fraction']:.6f} < "
                f"{region_policy['exact_fraction_min']}")
        shift = metrics["centroid_shift_px"]
        if shift is None:
            reasons.append(f"region {name}: ink present on only one side; centroid shift undefined")
        elif shift > region_policy["centroid_shift_px_max"]:
            reasons.append(
                f"region {name}: centroid_shift_px {shift:.4f} > "
                f"{region_policy['centroid_shift_px_max']}")

    return {
        "mask_bboxes": {
            "splash_expand_px": MASK_EXPAND_PX,
            "native_yellow_bbox": native_yellow,
            "rust_yellow_bbox": rust_yellow,
            "mask_rects": mask_rects,
            "hover_applied": None,
        },
        "masked_fraction": mask_fraction,
        "global_metrics": global_metrics,
        "region_metrics": region_metrics,
        "residual_pixels": residual_pixels,
        "residual_count": len(residual_pixels),
        "verdict": "PASS" if not reasons else "FAIL",
        "failure_reasons": reasons,
    }


def compare_pair_files(native_path, rust_path, profile, frame_kind, policy,
                       row_count=0, expected_native_sha256=None):
    native_path = Path(native_path)
    rust_path = Path(rust_path)
    pair = {
        "profile": profile["name"],
        "frame_kind": frame_kind,
        "native_path": str(native_path),
        "rust_path": str(rust_path),
        "expected_dimensions": [profile["width"], profile["height"]],
    }
    reasons = []
    try:
        native_dims = png_dimensions(native_path)
    except (OSError, ValueError) as error:
        pair.update({"verdict": "FAIL", "failure_reasons": [f"native frame unreadable: {error}"],
                     "frame_sha256": {}, "mask_bboxes": {}, "global_metrics": {},
                     "region_metrics": {}, "residual_pixels": [], "residual_count": 0})
        return pair
    try:
        rust_dims = png_dimensions(rust_path)
    except (OSError, ValueError) as error:
        pair.update({"verdict": "FAIL", "failure_reasons": [f"rust frame unreadable: {error}"],
                     "frame_sha256": {"native": sha256_file(native_path)},
                     "mask_bboxes": {}, "global_metrics": {},
                     "region_metrics": {}, "residual_pixels": [], "residual_count": 0})
        return pair
    native_sha = sha256_file(native_path)
    rust_sha = sha256_file(rust_path)
    pair["frame_sha256"] = {"native": native_sha, "rust": rust_sha}
    pair["native_dimensions"] = list(native_dims)
    pair["rust_dimensions"] = list(rust_dims)
    if list(native_dims) != [profile["width"], profile["height"]]:
        reasons.append(f"native dimensions {list(native_dims)} != profile {[profile['width'], profile['height']]}")
    if list(rust_dims) != [profile["width"], profile["height"]]:
        reasons.append(f"rust dimensions {list(rust_dims)} != profile {[profile['width'], profile['height']]}")
    if native_dims != rust_dims:
        reasons.append(f"native/rust dimensions differ: {native_dims} vs {rust_dims}")
    if expected_native_sha256 is not None and expected_native_sha256 != native_sha:
        reasons.append("native frame sha256 differs from the native manifest")
    if reasons:
        pair.update({"verdict": "FAIL", "failure_reasons": reasons,
                     "mask_bboxes": {}, "global_metrics": {}, "region_metrics": {},
                     "residual_pixels": [], "residual_count": 0})
        return pair
    try:
        _, _, native_rgb = decode_rgb(native_path)
        _, _, rust_rgb = decode_rgb(rust_path)
        result = compare_pixel_buffers(native_rgb, rust_rgb, native_dims[0], native_dims[1],
                                       profile, frame_kind, policy, row_count=row_count)
    except (OSError, ValueError) as error:
        pair.update({"verdict": "FAIL", "failure_reasons": [f"pixel comparison failed: {error}"],
                     "mask_bboxes": {}, "global_metrics": {}, "region_metrics": {},
                     "residual_pixels": [], "residual_count": 0})
        return pair
    pair.update(result)
    return pair


def _resolve_capture_path(raw, report_dir: Path) -> Path:
    path = Path(raw)
    if path.is_absolute():
        return path
    for candidate in (Path.cwd() / path, report_dir / path, report_dir.parent / path):
        if candidate.exists():
            return candidate.resolve()
    return (Path.cwd() / path)


def _native_row_count(manifest, capture) -> int:
    if isinstance(capture.get("verified_world_rows"), list):
        return len(capture["verified_world_rows"])
    for key in ("world_row_hover", "world_row_click"):
        value = capture.get(key)
        if isinstance(value, dict) and isinstance(value.get("row_count"), int):
            return value["row_count"]
    fixture = manifest.get("save_fixture")
    if isinstance(fixture, dict) and isinstance(fixture.get("cases"), list):
        return sum(1 for case in fixture["cases"] if case.get("expected_native_row"))
    return 0


def _rust_captures(report_path: Path):
    data = json.loads(report_path.read_text(encoding="utf-8"))
    by_kind = {}
    for entry in data.get("captures", []):
        raw = entry.get("path") if isinstance(entry, dict) else entry
        if not isinstance(raw, str):
            continue
        kind = RUST_FRAME_STEMS.get(Path(raw).stem)
        if kind is not None:
            by_kind[kind] = _resolve_capture_path(raw, report_path.parent)
    return data, by_kind


def _rust_profile_keys(data, by_kind):
    keys = set()
    window = data.get("window_size")
    dims = None
    if isinstance(window, list) and len(window) == 2:
        dims = (int(window[0]), int(window[1]))
    elif isinstance(window, dict) and "width" in window and "height" in window:
        dims = (int(window["width"]), int(window["height"]))
    if dims is None and "main" in by_kind:
        try:
            dims = png_dimensions(by_kind["main"])
        except (OSError, ValueError):
            dims = None
    gui_scale = data.get("gui_scale_setting", data.get("gui_scale"))
    if dims is not None:
        keys.add((dims[0], dims[1], gui_scale))
        keys.add((dims[0], dims[1], None))
    return keys


def _pair_constraint_reasons(manifest_capture, rust_data, profile, policy):
    reasons = []
    constraints = policy["capture_constraints"]
    environment = manifest_capture.get("environment", {})
    if environment.get("timezone", environment.get("TZ")) not in (None, constraints["timezone"]):
        reasons.append("native capture timezone differs from the pinned policy")
    if environment.get("jvm_locale") not in (None, constraints["locale"]):
        reasons.append("native JVM locale differs from the pinned policy")
    if manifest_capture.get("pointer_before_main") not in (None, constraints["pointer"]):
        reasons.append("native pointer_before_main differs from the pinned policy")
    if manifest_capture.get("bad_file_descriptor_in_log"):
        reasons.append("native log contains 'Bad file descriptor'; frame is rejected by policy")
    viewport = manifest_capture.get("actual_viewport_window", {})
    if viewport and [viewport.get("width"), viewport.get("height")] != [profile["width"], profile["height"]]:
        reasons.append("native actual_viewport_window differs from the profile")
    rust_env = rust_data.get("environment", {}) if isinstance(rust_data, dict) else {}
    if rust_env.get("TZ") not in (None, constraints["timezone"]):
        reasons.append("rust TZ differs from the pinned policy")
    if "gui_scale_setting" in rust_data and rust_data["gui_scale_setting"] != profile["gui_scale"]:
        reasons.append("rust gui_scale_setting differs from the profile")
    if "logical_size" in rust_data and list(rust_data["logical_size"]) != [profile["scaled_width"], profile["scaled_height"]]:
        reasons.append("rust logical_size differs from the profile")
    if "pointer_before_main" in rust_data and list(rust_data["pointer_before_main"]) != constraints["pointer"]:
        reasons.append("rust pointer_before_main differs from the pinned policy")
    return reasons


def evaluate(native_manifest_path, rust_report_paths, policy, policy_hash,
             require_all_profiles=True):
    native_manifest_path = Path(native_manifest_path)
    manifest = json.loads(native_manifest_path.read_text(encoding="utf-8"))
    jar_sha = manifest.get("client", {}).get("sha256")
    constraints = policy["capture_constraints"]
    overall_reasons = []
    if jar_sha != constraints["same_pinned_jar_sha256"]:
        overall_reasons.append("native manifest client JAR SHA-256 differs from the pinned policy JAR")
    policy_profiles = [tuple(item) for item in constraints["profiles"]]
    captures = manifest.get("captures", [])

    rust_index = {}
    rust_load_errors = []
    for report_path in rust_report_paths:
        report_path = Path(report_path)
        try:
            data, by_kind = _rust_captures(report_path)
        except (OSError, ValueError, json.JSONDecodeError) as error:
            rust_load_errors.append(f"rust report {report_path}: {error}")
            continue
        for key in _rust_profile_keys(data, by_kind):
            rust_index.setdefault(key, []).append((report_path, data, by_kind))
    overall_reasons.extend(rust_load_errors)

    pairs = []
    for capture in captures:
        profile = capture.get("profile", {})
        profile_key = (profile.get("width"), profile.get("height"), profile.get("gui_scale"))
        if tuple(profile_key) not in policy_profiles:
            overall_reasons.append(f"native profile {profile.get('name')} is not a pinned policy profile")
            continue
        row_count = _native_row_count(manifest, capture)
        candidates = (rust_index.get((profile["width"], profile["height"], profile["gui_scale"]))
                      or rust_index.get((profile["width"], profile["height"], None)) or [])
        if not candidates:
            pairs.append({
                "profile": profile["name"], "frame_kind": "main",
                "native_path": None, "rust_path": None,
                "verdict": "FAIL",
                "failure_reasons": ["no rust report matches this native profile"],
                "frame_sha256": {}, "mask_bboxes": {}, "global_metrics": {},
                "region_metrics": {}, "residual_pixels": [], "residual_count": 0,
            })
            continue
        if len(candidates) > 1:
            overall_reasons.append(f"multiple rust reports match profile {profile['name']}")
        _, rust_data, by_kind = candidates[0]
        constraint_reasons = _pair_constraint_reasons(capture, rust_data, profile, policy)
        for kind in COMPARE_KINDS:
            frame = capture.get(NATIVE_FRAME_KEYS[kind])
            if frame is None:
                if kind in ("main", "world-list"):
                    pairs.append({
                        "profile": profile["name"], "frame_kind": kind,
                        "native_path": None, "rust_path": None, "verdict": "FAIL",
                        "failure_reasons": ["native manifest has no frame for this kind"],
                        "frame_sha256": {}, "mask_bboxes": {}, "global_metrics": {},
                        "region_metrics": {}, "residual_pixels": [], "residual_count": 0,
                    })
                continue
            rust_path = by_kind.get(kind)
            if rust_path is None:
                pairs.append({
                    "profile": profile["name"], "frame_kind": kind,
                    "native_path": frame.get("path"), "rust_path": None, "verdict": "FAIL",
                    "failure_reasons": ["rust report has no capture for this kind"],
                    "frame_sha256": {"native": frame.get("sha256")},
                    "mask_bboxes": {}, "global_metrics": {}, "region_metrics": {},
                    "residual_pixels": [], "residual_count": 0,
                })
                continue
            native_path = _resolve_capture_path(frame["path"], native_manifest_path.parent)
            pair = compare_pair_files(
                native_path, rust_path, profile, kind, policy,
                row_count=row_count, expected_native_sha256=frame.get("sha256"))
            if constraint_reasons:
                pair["verdict"] = "FAIL"
                pair.setdefault("failure_reasons", [])
                pair["failure_reasons"] = constraint_reasons + pair["failure_reasons"]
            pairs.append(pair)

    seen = {(capture.get("profile", {}).get("width"),
             capture.get("profile", {}).get("height"),
             capture.get("profile", {}).get("gui_scale")) for capture in captures}
    if require_all_profiles:
        # A missing pinned profile fails the full run: the paired capture
        # must cover every profile in the policy, not a subset.
        for pinned in policy_profiles:
            if pinned not in seen:
                overall_reasons.append(
                    f"pinned policy profile {list(pinned)} has no native capture in this run")

    for pair in pairs:
        if pair["verdict"] != "PASS":
            for reason in pair.get("failure_reasons", []):
                overall_reasons.append(f"{pair['profile']}/{pair['frame_kind']}: {reason}")

    def aggregate(field):
        out = {}
        for pair in pairs:
            key = f"{pair['profile']}/{pair['frame_kind']}"
            out[key] = pair.get(field)
        return out

    residual_aggregate = aggregate("residual_pixels")
    # Residual lists are stored once, in the top-level aggregate. Pair entries
    # keep only the count and a reference, so a failing list frame with
    # hundreds of thousands of residual pixels does not double the report.
    report_pairs = []
    for pair in pairs:
        key = f"{pair['profile']}/{pair['frame_kind']}"
        entry = {field: value for field, value in pair.items() if field != "residual_pixels"}
        entry["residual_pixels_ref"] = key
        report_pairs.append(entry)

    verdict = "PASS" if not overall_reasons and pairs else "FAIL"
    if not pairs:
        overall_reasons.append("no native/Rust pairs were evaluated")
        verdict = "FAIL"
    return {
        "schema_version": 1,
        "policy_sha256": policy_hash,
        "jar_sha256": jar_sha,
        "policy_schema_version": policy["schema_version"],
        "scope": policy["scope"],
        "frame_sha256": aggregate("frame_sha256"),
        "mask_bboxes": aggregate("mask_bboxes"),
        "global_metrics": aggregate("global_metrics"),
        "region_metrics": aggregate("region_metrics"),
        "residual_pixels": residual_aggregate,
        "verdict": verdict,
        "failure_reasons": overall_reasons,
        "pairs": report_pairs,
        "compared_kinds": list(COMPARE_KINDS),
        "native_manifest": str(native_manifest_path),
        "rust_reports": [str(path) for path in rust_report_paths],
        "centroid_definition": (
            "Euclidean distance between native and Rust ink centroids per region; "
            f"ink = max channel >= {INK_THRESHOLD}, masked pixels excluded"),
        "residual_definition": (
            "every unmasked pixel with max_channel_delta > 8 (the policy "
            "residual threshold), encoded as [x, y, native_rgb, rust_rgb, "
            "max_channel_delta] and stored once under the top-level "
            "residual_pixels aggregate (pairs reference it by key); "
            "non-exact pixels with delta <= 8 are counted in "
            "non_exact_pixels_le_delta_8 and distributed in "
            "pixel_max_delta_histogram, and are reflected in exact_fraction, "
            "mean_absolute_error and p99"),
        "structural": {
            "status": "not_evaluated_by_pixel_tool",
            "source": policy["structural"]["source"],
            "note": ("logical rects and text baselines are sourced to the Rust vertex "
                     "dump and menu_parity_audit fixture (accepted C01/A01 evidence), "
                     "not derived from pixels"),
        },
        "coverage": {
            "require_all_policy_profiles": require_all_profiles,
            "policy_profiles": [list(item) for item in policy_profiles],
            "native_profiles_seen": sorted(
                [capture.get("profile", {}).get("name") for capture in captures if capture.get("profile")]),
            "native_profile_tuples_seen": sorted(
                [list(item) for item in seen]) if captures else [],
        },
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", action="append", required=True,
                        help="native capture manifest.json (repeatable for per-profile manifests)")
    parser.add_argument("--rust", action="append", required=True,
                        help="rust viewer_smoke report.json (repeatable, one per profile)")
    parser.add_argument("--policy", type=Path, required=True)
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--allow-partial-profiles", action="store_true",
                        help="do not fail when a pinned policy profile was not captured")
    args = parser.parse_args(argv)
    try:
        policy, policy_hash = load_policy(args.policy)
        # Normally one manifest captures every policy profile. If a caller
        # supplies several per-profile manifests, evaluate each and merge;
        # the pinned-profile coverage check then applies to their union.
        multiple = len(args.native) > 1
        report = None
        seen_tuples = set()
        for native_manifest in args.native:
            current = evaluate(
                native_manifest, args.rust, policy, policy_hash,
                require_all_profiles=(not args.allow_partial_profiles and not multiple))
            seen_tuples.update(tuple(item) for item in
                               current["coverage"]["native_profile_tuples_seen"])
            if report is None:
                report = current
            else:
                report["pairs"].extend(current["pairs"])
                for field in ("frame_sha256", "mask_bboxes", "global_metrics",
                              "region_metrics", "residual_pixels"):
                    report[field].update(current[field])
                report["failure_reasons"].extend(current["failure_reasons"])
                report["coverage"]["native_profiles_seen"] = sorted(
                    set(report["coverage"]["native_profiles_seen"])
                    | set(current["coverage"]["native_profiles_seen"]))
                if current["verdict"] != "PASS":
                    report["verdict"] = "FAIL"
        if multiple:
            report["coverage"]["native_profile_tuples_seen"] = sorted(
                [list(item) for item in seen_tuples])
            report["native_manifest"] = list(args.native)
            if not args.allow_partial_profiles:
                for pinned in [tuple(item) for item in policy["capture_constraints"]["profiles"]]:
                    if pinned not in seen_tuples:
                        report["failure_reasons"].append(
                            f"pinned policy profile {list(pinned)} has no native capture in this run")
                        report["verdict"] = "FAIL"
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 2
    args.report.parent.mkdir(parents=True, exist_ok=True)
    # Compact JSON: a failing frame can list hundreds of thousands of
    # residual pixels, and indented output would inflate the report several
    # times over without adding information.
    args.report.write_text(json.dumps(report, separators=(",", ":")) + "\n", encoding="utf-8")
    for pair in report["pairs"]:
        print(f"{pair['profile']}/{pair['frame_kind']}: {pair['verdict']} "
              f"residual={pair.get('residual_count', 0)}")
        for reason in pair.get("failure_reasons", []):
            print(f"  - {reason}")
    print(f"VERDICT: {report['verdict']} report={args.report} policy_sha256={policy_hash}")
    return 0 if report["verdict"] == "PASS" else 1


if __name__ == "__main__":
    raise SystemExit(main())
