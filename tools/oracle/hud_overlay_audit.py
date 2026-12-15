#!/usr/bin/env python3
"""PRESENT-004-C01 native HUD overlay audit: vignette and pumpkin blur.

The reference is the pinned Beta 1.7.3 client JAR. This checker verifies the
JAR/class/resource hashes, requires the exact javap evidence for the two
full-screen overlays in uq, parses the derived TSV fixtures strictly and
recomputes them from the pinned bytecode facts.

No JVM execution of the overlay methods is possible here: both private methods
call GL11 and the render engine, so there is no GL-free native numeric capture.
layout.tsv is derived from the qq scale loop; vignette.tsv is the bytecode
arithmetic pin of uq.a(FII)V, explicitly not a native execution.

The checker never reads or writes a world or save.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import zipfile


ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fixtures/hud_overlay"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

CLASS_ENTRIES = {
    "uq": "uq.class",
    "ub": "ub.class",
    "qq": "qq.class",
    "kv": "kv.class",
    "Minecraft": "net/minecraft/client/Minecraft.class",
    "px": "px.class",
    "sn": "sn.class",
    "nw": "nw.class",
    "uu": "uu.class",
    "ix": "ix.class",
    "iz": "iz.class",
}
CLASS_HASHES = {
    "uq": "b4b61c370315e1ed95b42a24a01112afd7c2d44e387e48adc5e801edd4578f12",
    "ub": "b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670",
    "qq": "10c63e03905247af1fdc0fd6522e0069948a7735e87a2f8a5d0db65d3cbf03f1",
    "kv": "fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102",
    "Minecraft": "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3",
    "px": "18055a199b913c956e5f816be5195fd86814927a93299b3ca1b913d6070c90fa",
    "sn": "b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be",
    "nw": "2facc45feb91d0fea0c5888ac6793a87ffa6e4cdf5b0cc4e418c6c162ca8bf33",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "ix": "03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009",
    "iz": "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6",
}
# ji is outside the P4a class set but proves the %blur% loader path and the
# GL_LINEAR filter selection used by both overlay textures.
SUPPORTING_CLASS_HASHES = {
    "ji": "12e7e22d5555a4bc0d433a7c2203ace664c3fdae6e73dc2ae736ee4da6a7b86a",
}
SOURCE_FILE = "SourceFile"
JAVAP_TIMEOUT = 20

RESOURCE_PINS = {
    "misc/vignette.png": {
        "sha256": "528f3ccada4e3f79a6d1517778f18cf3028b6368ff81c4f51c1596b52058db71",
        "bytes": 24157,
        "width": 256,
        "height": 256,
        "bit_depth": 8,
        "color_type": 6,
        "compress_type": 8,
        "compress_size": 23133,
        "crc32": "3b1bd1fe",
    },
    "misc/pumpkinblur.png": {
        "sha256": "621a23795ed4749886bf74f7b5a6cd63a7a8911bad9db72f267ca011e116ce0c",
        "bytes": 42123,
        "width": 256,
        "height": 256,
        "bit_depth": 8,
        "color_type": 6,
        "compress_type": 8,
        "compress_size": 40940,
        "crc32": "71dd2f56",
    },
}
RESOURCE_FIELDS = (
    "sha256",
    "bytes",
    "width",
    "height",
    "bit_depth",
    "color_type",
    "compress_type",
    "compress_size",
    "crc32",
)

VIEWPORTS = ((320, 240), (854, 480), (1280, 720), (1281, 721), (1920, 1080), (2560, 1440))
OVERLAYS = ("pumpkin_blur", "vignette")
# Native Tessellator order in both private methods:
# (0,height,u0,v1), (width,height,u1,v1), (width,0,u1,v0), (0,0,u0,v0).
QUAD_CORNERS = (
    (0, "0", "height", 0, 1),
    (1, "width", "height", 1, 1),
    (2, "width", "0", 1, 0),
    (3, "0", "0", 0, 0),
)
QUAD_Z = -90.0
QQ_SCALE_RULE = "c=1; while c<1000 and w/(c+1)>=320 and h/(c+1)>=240: c++"
QQ_LOGICAL_RULE = "a=(double)w/c; b=(double)h/c; w=ceil(a); h=ceil(b)"
LAYOUT_ROW_COUNT = len(VIEWPORTS) * len(OVERLAYS) * len(QUAD_CORNERS)

# One update per rendered frame in uq.a(FII)V:
#   target = 1.0f - brightness; clamp to [0,1] with f32 compares (NaN passes);
#   diff = target - c (f32); c = (f32)((double)c + (double)diff * 0.01d).
VIGNETTE_BRIGHTNESS = (0.0,) * 8 + (0.5,) * 4 + (1.0,) * 4 + (0.25,) * 4
# The native constructor initialises uq.c to 1.0f (3f800000). The ramp pin
# starts at 0.0f, the A01 Vignette::new() state, so the sequence covers the
# full range; this is an arithmetic pin, not a boot trace.
VIGNETTE_INITIAL_BITS = "00000000"
VIGNETTE_CONSTRUCTOR_BITS = "3f800000"
VIGNETTE_TICKS = 1 + len(VIGNETTE_BRIGHTNESS)

LAYOUT_MAGIC = "#HUD_OVERLAY_LAYOUT"
VIGNETTE_MAGIC = "#HUD_VIGNETTE"
VIGNETTE_PROVENANCE = (
    "#provenance bytecode-derived from uq.a(FII)V instruction order (fsub, fcmpg/fcmpl clamps,",
    "#  f2d/fsub/f2d/dmul/dadd/d2f with 0.01d); NOT a native execution",
)
LAYOUT_ROW_HEADER = "#row viewport_w viewport_h scale overlay corner lx ly u v px py"
VIGNETTE_ROW_HEADER = "#row tick brightness_bits c_bits"

CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
HEX8 = re.compile(r"[0-9a-f]{8}")

SCENARIOS = (
    "resources",
    "classes",
    "bytecode_evidence",
    "layout_table",
    "vignette_table",
)

# Exact javap -p -s -c output snippets. The pinned bytecode is authoritative:
# the PRESENT-004 draft attributes the HUD call site to px.a(FJ)V, but offset
# 506 is inside px.b(F)V in this JAR.
EVIDENCE = {
    "uq": {
        "class_header": "public class uq extends ub {",
        "render_method": "public void a(float, boolean, int, int);\n    descriptor: (FZII)V",
        "pumpkin_method": "private void a(int, int);\n    descriptor: (II)V",
        "vignette_method": "private void a(float, int, int);\n    descriptor: (FII)V",
        "vignette_gate": "      69: invokestatic  #171                // Method net/minecraft/client/Minecraft.u:()Z\n      72: ifeq          94\n      75: aload_0\n      76: aload_0\n      77: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n      80: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;\n      83: fload_1\n      84: invokevirtual #142                // Method dc.a:(F)F\n      87: iload         6\n      89: iload         7\n      91: invokespecial #200                // Method a:(FII)V",
        "pumpkin_gate_helmet": "     101: getfield      #102                // Field dc.c:Lix;\n     104: iconst_3\n     105: invokevirtual #146                // Method ix.d:(I)Liz;\n     108: astore        9",
        "pumpkin_gate": "     110: aload_0\n     111: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n     114: getfield      #120                // Field net/minecraft/client/Minecraft.z:Lkv;\n     117: getfield      #107                // Field kv.A:Z\n     120: ifne          150\n     123: aload         9\n     125: ifnull        150\n     128: aload         9\n     130: getfield      #106                // Field iz.c:I\n     133: getstatic     #135                // Field uu.bb:Luu;\n     136: getfield      #137                // Field uu.bn:I\n     139: if_icmpne     150\n     142: aload_0\n     143: iload         6\n     145: iload         7\n     147: invokespecial #201                // Method a:(II)V",
        "vignette_resource": "      85: ldc           #26                 // String %blur%/misc/vignette.png",
        "pumpkin_resource": "      42: ldc           #25                 // String %blur%/misc/pumpkinblur.png",
        "vignette_arithmetic": "       0: fconst_1\n       1: fload_1\n       2: fsub\n       3: fstore_1\n       4: fload_1\n       5: fconst_0\n       6: fcmpg\n       7: ifge          12\n      10: fconst_0\n      11: fstore_1\n      12: fload_1\n      13: fconst_1\n      14: fcmpl\n      15: ifle          20\n      18: fconst_1\n      19: fstore_1\n      20: aload_0\n      21: dup\n      22: getfield      #125                // Field c:F\n      25: f2d\n      26: fload_1\n      27: aload_0\n      28: getfield      #125                // Field c:F\n      31: fsub\n      32: f2d\n      33: ldc2_w        #79                 // double 0.01d\n      36: dmul\n      37: dadd\n      38: d2f\n      39: putfield      #125                // Field c:F",
        "vignette_blend": "      52: iconst_0\n      53: sipush        769\n      56: invokestatic  #179                // Method org/lwjgl/opengl/GL11.glBlendFunc:(II)V",
        "vignette_restore_blend": "     177: sipush        770\n     180: sipush        771\n     183: invokestatic  #179                // Method org/lwjgl/opengl/GL11.glBlendFunc:(II)V",
        "vignette_quad_corner_0": "     103: aload         4\n     105: dconst_0\n     106: iload_3\n     107: i2d\n     108: ldc2_w        #77                 // double -90.0d\n     111: dconst_0\n     112: dconst_1\n     113: invokevirtual #175                // Method nw.a:(DDDDD)V",
        "vignette_quad_corner_1": "     116: aload         4\n     118: iload_2\n     119: i2d\n     120: iload_3\n     121: i2d\n     122: ldc2_w        #77                 // double -90.0d\n     125: dconst_1\n     126: dconst_1\n     127: invokevirtual #175                // Method nw.a:(DDDDD)V",
        "vignette_quad_corner_2": "     130: aload         4\n     132: iload_2\n     133: i2d\n     134: dconst_0\n     135: ldc2_w        #77                 // double -90.0d\n     138: dconst_1\n     139: dconst_0\n     140: invokevirtual #175                // Method nw.a:(DDDDD)V",
        "vignette_quad_corner_3": "     143: aload         4\n     145: dconst_0\n     146: dconst_0\n     147: ldc2_w        #77                 // double -90.0d\n     150: dconst_0\n     151: dconst_0\n     152: invokevirtual #175                // Method nw.a:(DDDDD)V",
        "pumpkin_blend": "      10: sipush        770\n      13: sipush        771\n      16: invokestatic  #179                // Method org/lwjgl/opengl/GL11.glBlendFunc:(II)V",
        "pumpkin_quad_corner_0": "      58: aload_3\n      59: dconst_0\n      60: iload_2\n      61: i2d\n      62: ldc2_w        #77                 // double -90.0d\n      65: dconst_0\n      66: dconst_1\n      67: invokevirtual #175                // Method nw.a:(DDDDD)V",
        "pumpkin_quad_corner_1": "      70: aload_3\n      71: iload_1\n      72: i2d\n      73: iload_2\n      74: i2d\n      75: ldc2_w        #77                 // double -90.0d\n      78: dconst_1\n      79: dconst_1\n      80: invokevirtual #175                // Method nw.a:(DDDDD)V",
        "pumpkin_quad_corner_2": "      83: aload_3\n      84: iload_1\n      85: i2d\n      86: dconst_0\n      87: ldc2_w        #77                 // double -90.0d\n      90: dconst_1\n      91: dconst_0\n      92: invokevirtual #175                // Method nw.a:(DDDDD)V",
        "pumpkin_quad_corner_3": "      95: aload_3\n      96: dconst_0\n      97: dconst_0\n      98: ldc2_w        #77                 // double -90.0d\n     101: dconst_0\n     102: dconst_0\n     103: invokevirtual #175                // Method nw.a:(DDDDD)V",
    },
    "qq": {
        "scale_loop": "      19: aload_1\n      20: getfield      #5                  // Field kv.I:I\n      23: istore        4\n      25: iload         4\n      27: ifne          35\n      30: sipush        1000\n      33: istore        4\n      35: aload_0\n      36: getfield      #8                  // Field c:I\n      39: iload         4\n      41: if_icmpge     91\n      44: aload_0\n      45: getfield      #9                  // Field d:I\n      48: aload_0\n      49: getfield      #8                  // Field c:I\n      52: iconst_1\n      53: iadd\n      54: idiv\n      55: sipush        320\n      58: if_icmplt     91\n      61: aload_0\n      62: getfield      #10                 // Field e:I\n      65: aload_0\n      66: getfield      #8                  // Field c:I\n      69: iconst_1\n      70: iadd\n      71: idiv\n      72: sipush        240\n      75: if_icmplt     91\n      78: aload_0\n      79: dup\n      80: getfield      #8                  // Field c:I\n      83: iconst_1\n      84: iadd\n      85: putfield      #8                  // Field c:I\n      88: goto          35",
        "logical_size": "      91: aload_0\n      92: aload_0\n      93: getfield      #9                  // Field d:I\n      96: i2d\n      97: aload_0\n      98: getfield      #8                  // Field c:I\n     101: i2d\n     102: ddiv\n     103: putfield      #6                  // Field a:D\n     106: aload_0\n     107: aload_0\n     108: getfield      #10                 // Field e:I\n     111: i2d\n     112: aload_0\n     113: getfield      #8                  // Field c:I\n     116: i2d\n     117: ddiv\n     118: putfield      #7                  // Field b:D\n     121: aload_0\n     122: aload_0\n     123: getfield      #6                  // Field a:D\n     126: invokestatic  #11                 // Method java/lang/Math.ceil:(D)D\n     129: d2i\n     130: putfield      #9                  // Field d:I\n     133: aload_0\n     134: aload_0\n     135: getfield      #7                  // Field b:D\n     138: invokestatic  #11                 // Method java/lang/Math.ceil:(D)D\n     141: d2i\n     142: putfield      #10                 // Field e:I",
    },
    "px": {
        "hud_call_method": "public void b(float);\n    descriptor: (F)V",
        "hud_call_site": "     479: aload_0\n     480: getfield      #214                // Field j:Lnet/minecraft/client/Minecraft;\n     483: getfield      #186                // Field net/minecraft/client/Minecraft.v:Luq;\n     486: fload_1\n     487: aload_0\n     488: getfield      #214                // Field j:Lnet/minecraft/client/Minecraft;\n     491: getfield      #185                // Field net/minecraft/client/Minecraft.r:Lda;\n     494: ifnull        501\n     497: iconst_1\n     498: goto          502\n     501: iconst_0\n     502: iload         5\n     504: iload         6\n     506: invokevirtual #376                // Method uq.a:(FZII)V\n     509: goto          641",
    },
    "Minecraft": {
        "fancy_graphics": "       0: getstatic     #291                // Field a:Lnet/minecraft/client/Minecraft;\n       3: ifnull        22\n       6: getstatic     #291                // Field a:Lnet/minecraft/client/Minecraft;\n       9: getfield      #324                // Field z:Lkv;\n      12: getfield      #257                // Field kv.j:Z\n      15: ifeq          22\n      18: iconst_1\n      19: goto          23\n      22: iconst_0\n      23: ireturn",
    },
    "ji": {
        "blur_prefix": "     128: aload_1\n     129: ldc           #5                  // String %blur%\n     131: invokevirtual #84                 // Method java/lang/String.startsWith:(Ljava/lang/String;)Z\n     134: ifeq          169\n     137: aload_0\n     138: iconst_1\n     139: putfield      #58                 // Field k:Z\n     142: aload_0\n     143: aload_0\n     144: aload_2\n     145: aload_1\n     146: bipush        6\n     148: invokevirtual #85                 // Method java/lang/String.substring:(I)Ljava/lang/String;\n     151: invokevirtual #68                 // Method i.a:(Ljava/lang/String;)Ljava/io/InputStream;\n     154: invokespecial #108                // Method a:(Ljava/io/InputStream;)Ljava/awt/image/BufferedImage;\n     157: iload_3\n     158: invokevirtual #106                // Method a:(Ljava/awt/image/BufferedImage;I)V\n     161: aload_0\n     162: iconst_0\n     163: putfield      #58                 // Field k:Z\n     166: goto          204",
        "blur_filter": "      64: aload_0\n      65: getfield      #58                 // Field k:Z\n      68: ifeq          95\n      71: sipush        3553\n      74: sipush        10241\n      77: sipush        9729\n      80: invokestatic  #116                // Method org/lwjgl/opengl/GL11.glTexParameteri:(III)V\n      83: sipush        3553\n      86: sipush        10240\n      89: sipush        9729\n      92: invokestatic  #116                // Method org/lwjgl/opengl/GL11.glTexParameteri:(III)V",
    },
    "kv": {
        "fancy_graphics_field": "public boolean j;\n    descriptor: Z",
        "hide_gui_field": "public boolean A;\n    descriptor: Z",
    },
    "ix": {
        "helmet_slot_method": "public iz d(int);\n    descriptor: (I)Liz;",
    },
    "iz": {
        "armor_item_field": "public int c;\n    descriptor: I",
    },
    "uu": {
        "pumpkin_item_class": "public static final uu bb;\n    descriptor: Luu;",
        "pumpkin_item_id": "public final int bn;\n    descriptor: I",
    },
}

DRAW_ORDER = (
    ("vignette", 69, 91),
    ("pumpkin_blur", 110, 147),
    ("portal", 150, 200),
    ("hotbar", 210, 302),
    ("crosshair", 305, 359),
    ("hearts_armor_air", 368, 943),
    ("item_name", 954, 1021),
    ("damage_tint", 1032, 1132),
    ("debug", 1135, 1645),
    ("record", 1648, 1791),
    ("chat", 1794, 2083),
)
DRAW_ORDER_ANCHORS = {
    "vignette": "      69: invokestatic  #171                // Method net/minecraft/client/Minecraft.u:()Z\n      72: ifeq          94\n      75: aload_0",
    "pumpkin_blur": "     110: aload_0\n     111: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n     114: getfield      #120                // Field net/minecraft/client/Minecraft.z:Lkv;",
    "portal": "     150: aload_0\n     151: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n     154: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;",
    "hotbar": "     210: sipush        3553\n     213: aload_0\n     214: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;",
    "crosshair": "     305: sipush        3553\n     308: aload_0\n     309: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;",
    "hearts_armor_air": "     368: aload_0\n     369: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n     372: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;",
    "item_name": "     954: invokestatic  #185                // Method org/lwjgl/opengl/GL11.glPushMatrix:()V\n     957: ldc           #19                 // float 120.0f\n     959: fconst_1",
    "damage_tint": "    1032: aload_0\n    1033: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n    1036: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;",
    "debug": "    1135: aload_0\n    1136: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n    1139: getfield      #120                // Field net/minecraft/client/Minecraft.z:Lkv;",
    "record": "    1648: aload_0\n    1649: getfield      #132                // Field j:I\n    1652: ifle          1794",
    "chat": "    1794: bipush        10\n    1796: istore        15\n    1798: iconst_0",
}
RENDER_METHOD_HEADER = "  public void a(float, boolean, int, int);"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def f32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def f32_bits(value):
    return struct.pack(">f", value).hex()


def bits_f32(text):
    return struct.unpack(">f", bytes.fromhex(text))[0]


def canonical_int(text):
    if not CANONICAL_INT.fullmatch(text):
        raise ValueError(f"non-canonical integer {text!r}")
    return int(text)


def qq_scale(width, height, gui_setting=0):
    """Pinned qq loop; gui_setting 0 is the automatic 1000."""
    limit = gui_setting or 1000
    scale = 1
    while scale < limit and width // (scale + 1) >= 320 and height // (scale + 1) >= 240:
        scale += 1
    return scale


def qq_logical(width, height):
    scale = qq_scale(width, height)
    # Native divides as double and takes Math.ceil; integer ceil is identical
    # for positive ints.
    return scale, (width + scale - 1) // scale, (height + scale - 1) // scale


def layout_rows():
    rows = []
    for width, height in VIEWPORTS:
        scale, logical_width, logical_height = qq_logical(width, height)
        for overlay in OVERLAYS:
            for corner, x_expr, y_expr, u, v in QUAD_CORNERS:
                lx = 0 if x_expr == "0" else logical_width
                ly = 0 if y_expr == "0" else logical_height
                rows.append(
                    (width, height, scale, overlay, corner, lx, ly, u, v, lx * scale, ly * scale)
                )
    return rows


def vignette_rows(brightness=None, initial_bits=VIGNETTE_INITIAL_BITS):
    values = VIGNETTE_BRIGHTNESS if brightness is None else brightness
    c = bits_f32(initial_bits)
    rows = [(0, "00000000", f32_bits(c))]
    for tick, brightness_value in enumerate(values, start=1):
        target = f32(1.0 - brightness_value)
        if target < 0.0:
            target = 0.0
        if target > 1.0:
            target = 1.0
        diff = f32(target - c)
        c = f32(float(c) + float(diff) * 0.01)
        rows.append((tick, f32_bits(brightness_value), f32_bits(c)))
    return rows


def layout_header():
    return (
        f"{LAYOUT_MAGIC} 1 {JAR_SHA256}",
        f"#qq_scale: {QQ_SCALE_RULE}",
        LAYOUT_ROW_HEADER,
    )


def vignette_header():
    return (f"{VIGNETTE_MAGIC} 1 {JAR_SHA256}",) + VIGNETTE_PROVENANCE + (VIGNETTE_ROW_HEADER,)


def layout_tsv():
    lines = list(layout_header())
    lines.extend("\t".join(str(value) for value in row) for row in layout_rows())
    return "\n".join(lines) + "\n"


def vignette_tsv():
    lines = list(vignette_header())
    lines.extend(f"{tick}\t{brightness}\t{c}" for tick, brightness, c in vignette_rows())
    return "\n".join(lines) + "\n"


def parse_layout(text):
    lines = text.splitlines()
    expected_rows = layout_rows()
    header = layout_header()
    if len(lines) != len(header) + len(expected_rows):
        raise ValueError(
            f"layout.tsv has {len(lines)} lines, expected {len(header) + len(expected_rows)}"
        )
    for index, expected in enumerate(header):
        if lines[index] != expected:
            raise ValueError(f"layout.tsv header line {index + 1} differs: {lines[index]!r}")
    parsed = {}
    for line_number, line in enumerate(lines[len(header):], start=len(header) + 1):
        fields = line.split("\t")
        if len(fields) != 11:
            raise ValueError(
                f"layout.tsv row {line_number} has {len(fields)} columns, expected 11"
            )
        viewport_w = canonical_int(fields[0])
        viewport_h = canonical_int(fields[1])
        scale = canonical_int(fields[2])
        overlay = fields[3]
        if overlay not in OVERLAYS:
            raise ValueError(f"layout.tsv row {line_number} has unknown overlay {overlay!r}")
        corner = canonical_int(fields[4])
        lx, ly, u, v, px, py = (canonical_int(field) for field in fields[5:])
        if u not in (0, 1) or v not in (0, 1):
            raise ValueError(f"layout.tsv row {line_number} has non-binary UV {u},{v}")
        key = (viewport_w, viewport_h, overlay, corner)
        if key in parsed:
            raise ValueError(f"layout.tsv has a duplicate row for {key}")
        parsed[key] = (scale, lx, ly, u, v, px, py)
    expected = {
        (w, h, overlay, corner): (scale, lx, ly, u, v, px, py)
        for w, h, scale, overlay, corner, lx, ly, u, v, px, py in expected_rows
    }
    if set(parsed) != set(expected):
        missing = sorted(set(expected) - set(parsed))
        extra = sorted(set(parsed) - set(expected))
        raise ValueError(f"layout.tsv row set differs: missing={missing} extra={extra}")
    for key, want in expected.items():
        if parsed[key] != want:
            raise ValueError(f"layout.tsv row {key} differs: {parsed[key]} != {want}")
    return parsed


def parse_vignette(text):
    lines = text.splitlines()
    expected_rows = vignette_rows()
    header = vignette_header()
    if len(lines) != len(header) + len(expected_rows):
        raise ValueError(
            f"vignette.tsv has {len(lines)} lines, expected {len(header) + len(expected_rows)}"
        )
    for index, expected in enumerate(header):
        if lines[index] != expected:
            raise ValueError(f"vignette.tsv header line {index + 1} differs: {lines[index]!r}")
    parsed = {}
    for line_number, line in enumerate(lines[len(header):], start=len(header) + 1):
        fields = line.split("\t")
        if len(fields) != 3:
            raise ValueError(
                f"vignette.tsv row {line_number} has {len(fields)} columns, expected 3"
            )
        tick = canonical_int(fields[0])
        if tick in parsed:
            raise ValueError(f"vignette.tsv has a duplicate tick {tick}")
        for label, value in (("brightness", fields[1]), ("c", fields[2])):
            if not HEX8.fullmatch(value):
                raise ValueError(
                    f"vignette.tsv row {line_number} {label} is not 8 lowercase hex digits: {value!r}"
                )
        parsed[tick] = (fields[1], fields[2])
    expected = {tick: (brightness, c) for tick, brightness, c in expected_rows}
    if set(parsed) != set(expected):
        missing = sorted(set(expected) - set(parsed))
        extra = sorted(set(parsed) - set(expected))
        raise ValueError(f"vignette.tsv tick set differs: missing={missing} extra={extra}")
    for tick, want in expected.items():
        if parsed[tick] != want:
            raise ValueError(f"vignette.tsv tick {tick} differs: {parsed[tick]} != {want}")
    return parsed


def png_header(data, name):
    if len(data) < 26 or data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        raise ValueError(f"{name} is missing a valid PNG signature/IHDR")
    width, height = struct.unpack(">II", data[16:24])
    return {
        "width": width,
        "height": height,
        "bit_depth": data[24],
        "color_type": data[25],
    }


def resource_record(archive, name):
    try:
        info = archive.getinfo(name)
        data = archive.read(name)
    except KeyError as error:
        raise ValueError(f"pinned client JAR is missing {name}") from error
    record = {"sha256": sha256(data), "bytes": len(data)}
    record.update(png_header(data, name))
    record.update(
        {
            "compress_type": info.compress_type,
            "compress_size": info.compress_size,
            "crc32": f"{info.CRC:08x}",
        }
    )
    return record


def check_resource_pin(name, record):
    pin = RESOURCE_PINS[name]
    for field in RESOURCE_FIELDS:
        if record.get(field) != pin[field]:
            raise ValueError(
                f"{name} {field} differs: {record.get(field)!r} != {pin[field]!r}"
            )


def verify_jar(jar_path):
    jar_path = Path(jar_path)
    try:
        data = jar_path.read_bytes()
    except OSError as error:
        raise ValueError(f"cannot read client JAR: {error}") from error
    if len(data) != JAR_SIZE or sha256(data) != JAR_SHA256:
        raise ValueError(
            f"JAR hash/size differs from the pinned Beta 1.7.3 client: "
            f"size={len(data)} sha256={sha256(data)}"
        )


def verify_archive(archive):
    for name, entry in CLASS_ENTRIES.items():
        try:
            data = archive.read(entry)
        except KeyError as error:
            raise ValueError(f"pinned client JAR is missing {entry}") from error
        digest = sha256(data)
        if digest != CLASS_HASHES[name]:
            raise ValueError(f"{entry} hash differs: {digest}")
    for name, digest in SUPPORTING_CLASS_HASHES.items():
        entry = f"{name}.class"
        try:
            data = archive.read(entry)
        except KeyError as error:
            raise ValueError(f"pinned client JAR is missing {entry}") from error
        if sha256(data) != digest:
            raise ValueError(f"{entry} hash differs: {sha256(data)}")
    for name in RESOURCE_PINS:
        check_resource_pin(name, resource_record(archive, name))


def javap_name(class_name):
    return "net.minecraft.client.Minecraft" if class_name == "Minecraft" else class_name


def disassemble(jar_path, class_name, timeout=JAVAP_TIMEOUT):
    javap = shutil.which("javap")
    if not javap:
        raise ValueError("javap is required to verify native bytecode provenance")
    try:
        result = subprocess.run(
            [javap, "-classpath", str(jar_path), "-p", "-s", "-c", javap_name(class_name)],
            check=False,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise ValueError(f"javap failed for {class_name}: {error}") from error
    if result.returncode != 0:
        raise ValueError(f"javap rejected {class_name}: {result.stderr.strip()}")
    return result.stdout


def disassemble_all(jar_path):
    return {
        name: disassemble(jar_path, name)
        for name in (*CLASS_ENTRIES, *SUPPORTING_CLASS_HASHES)
    }


def verify_bytecode(disassemblies):
    for class_name, snippets in EVIDENCE.items():
        text = disassemblies[class_name]
        if f'Compiled from "{SOURCE_FILE}"' not in text:
            raise ValueError(f"{class_name} is missing the SourceFile attribute")
        for label, snippet in snippets.items():
            if snippet not in text:
                raise ValueError(f"{class_name} bytecode evidence not found for {label}")
    render = disassemblies["uq"]
    offsets = set()
    in_render = False
    for line in render.splitlines():
        if line == RENDER_METHOD_HEADER:
            in_render = True
            continue
        if in_render and line.startswith("  ") and not line.startswith("   ") and line.strip():
            in_render = False
        match = re.match(r"\s+(\d+): ", line)
        if in_render and match:
            offsets.add(int(match.group(1)))
    previous_end = -1
    for label, start, end in DRAW_ORDER:
        if start not in offsets or end not in offsets:
            raise ValueError(f"draw order {label} offsets {start}..{end} are not instructions")
        if start <= previous_end:
            raise ValueError(f"draw order {label} is not strictly after the previous section")
        anchor = DRAW_ORDER_ANCHORS[label]
        if anchor not in render:
            raise ValueError(f"draw order anchor not found for {label}")
        previous_end = end


def quad_corners_json():
    return [
        {"corner": corner, "x": x_expr, "y": y_expr, "u": u, "v": v}
        for corner, x_expr, y_expr, u, v in QUAD_CORNERS
    ]


def class_record(name):
    record = {
        "entry": CLASS_ENTRIES[name],
        "sha256": CLASS_HASHES[name],
        "source_file": SOURCE_FILE,
    }
    if name == "uq":
        record["super"] = "ub"
    return record


def expected_audit():
    return {
        "schema_version": 1,
        "suite": "hud_overlay",
        "task": "PRESENT-004-C01",
        "reference": {
            "jar": JAR_SOURCE,
            "jar_sha256": JAR_SHA256,
            "jar_size": JAR_SIZE,
            "jar_source": "PrismLauncher local cache; verified against local Prism metadata",
            "classes": {name: class_record(name) for name in CLASS_ENTRIES},
            "supporting_classes": {
                name: {
                    "entry": f"{name}.class",
                    "sha256": digest,
                    "source_file": SOURCE_FILE,
                    "role": "texture loader %blur% prefix and GL_LINEAR filter selection",
                }
                for name, digest in SUPPORTING_CLASS_HASHES.items()
            },
        },
        "resources": json.loads(json.dumps(RESOURCE_PINS)),
        "call_site": {
            "class": "px",
            "method": "b",
            "descriptor": "(F)V",
            "offset": 506,
            "instruction": "506: invokevirtual #376                // Method uq.a:(FZII)V",
            "card_attribution": (
                "the PRESENT-004 draft names px.a(FJ)V; the pinned bytecode places "
                "offset 506 in px.b(F)V"
            ),
        },
        "layout": {
            "viewports": [list(viewport) for viewport in VIEWPORTS],
            "overlays": list(OVERLAYS),
            "corners": quad_corners_json(),
            "qq_scale": QQ_SCALE_RULE,
            "logical_size": QQ_LOGICAL_RULE,
            "quad_z": QUAD_Z,
        },
        "vignette": {
            "initial_c_bits": VIGNETTE_INITIAL_BITS,
            "native_constructor_c_bits": VIGNETTE_CONSTRUCTOR_BITS,
            "initial_state_note": (
                "the native constructor sets uq.c=1.0f; the ramp pin starts at 0.0f "
                "(the A01 Vignette::new state) to cover the full range"
            ),
            "brightness_bits": [f32_bits(value) for value in VIGNETTE_BRIGHTNESS],
            "ticks": VIGNETTE_TICKS,
        },
        "overlays": {
            "vignette": {
                "method": "a",
                "descriptor": "(FII)V",
                "resource_string": "%blur%/misc/vignette.png",
                "stripped_path": "/misc/vignette.png",
                "jar_entry": "misc/vignette.png",
                "gate": "Minecraft.u() -> Minecraft.z.j (kv.j, fancy graphics)",
                "clamp": (
                    "target=1.0f-brightness; if(target<0)target=0; if(target>1)target=1 "
                    "(f32 compares; NaN passes both)"
                ),
                "smoothing": (
                    "c=(f32)((double)c+(double)(f32)(target-c)*0.01d), once per rendered frame"
                ),
                "blend": [0, 769],
                "blend_restore": [770, 771],
                "color": "c,c,c,1",
                "depth_test": False,
                "depth_mask": False,
                "quad_z": QUAD_Z,
                "quad_corners": quad_corners_json(),
            },
            "pumpkin_blur": {
                "method": "a",
                "descriptor": "(II)V",
                "resource_string": "%blur%/misc/pumpkinblur.png",
                "stripped_path": "/misc/pumpkinblur.png",
                "jar_entry": "misc/pumpkinblur.png",
                "gate": "!kv.A && ix.d(3) != null && iz.c == uu.bb.bn",
                "blend": [770, 771],
                "color": "1,1,1,1",
                "depth_test": False,
                "depth_mask": False,
                "quad_z": QUAD_Z,
                "quad_corners": quad_corners_json(),
            },
        },
        "draw_order": [
            {
                "label": label,
                "start": start,
                "end": end,
                "anchor": DRAW_ORDER_ANCHORS[label],
            }
            for label, start, end in DRAW_ORDER
        ],
        "bytecode_evidence": EVIDENCE,
        "capture": {
            "native_execution": False,
            "reason": (
                "the private overlay methods call GL11 and the render engine; "
                "no GL-free entry point exists, so both tables are bytecode-derived"
            ),
        },
        "scenarios": list(SCENARIOS),
        "row_counts": {"layout": LAYOUT_ROW_COUNT, "vignette": VIGNETTE_TICKS},
        "verifier": (
            "python3 tools/oracle/hud_overlay_audit.py "
            "--jar ../.local/minecraft/client-b1.7.3.jar"
        ),
    }


def first_difference(want, got, path):
    if type(want) is not type(got):
        return f"{path}: type {type(got).__name__} != {type(want).__name__}"
    if isinstance(want, dict):
        if set(want) != set(got):
            missing = sorted(set(want) - set(got))
            extra = sorted(set(got) - set(want))
            return f"{path}: keys differ (missing={missing}, extra={extra})"
        for key in want:
            difference = first_difference(want[key], got[key], f"{path}.{key}")
            if difference:
                return difference
        return None
    if isinstance(want, list):
        if len(want) != len(got):
            return f"{path}: length {len(got)} != {len(want)}"
        for index, (want_item, got_item) in enumerate(zip(want, got)):
            difference = first_difference(want_item, got_item, f"{path}[{index}]")
            if difference:
                return difference
        return None
    if want != got:
        return f"{path}: {got!r} != {want!r}"
    return None


def load_audit(path):
    try:
        value = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, UnicodeError, json.JSONDecodeError) as error:
        raise ValueError(f"cannot read valid audit fixture: {error}") from error
    if not isinstance(value, dict):
        raise ValueError("audit fixture must be an object")
    if value.get("schema_version") != 1:
        raise ValueError("unsupported HUD overlay audit fixture schema")
    return value


def check_audit(path):
    value = load_audit(path)
    difference = first_difference(expected_audit(), value, "audit")
    if difference:
        raise ValueError(f"audit fixture differs from the pinned manifest at {difference}")
    return value


def verify(jar_path, fixture_dir=FIXTURE):
    jar_path = Path(jar_path)
    fixture_dir = Path(fixture_dir)
    verify_jar(jar_path)
    try:
        with zipfile.ZipFile(jar_path) as archive:
            verify_archive(archive)
    except zipfile.BadZipFile as error:
        raise ValueError(f"pinned client JAR is not a readable archive: {error}") from error
    verify_bytecode(disassemble_all(jar_path))
    layout = parse_layout((fixture_dir / "layout.tsv").read_text(encoding="ascii"))
    vignette = parse_vignette((fixture_dir / "vignette.tsv").read_text(encoding="ascii"))
    audit = check_audit(fixture_dir / "audit.json")
    provenance = fixture_dir / "provenance.md"
    if not provenance.is_file():
        raise ValueError("hud_overlay provenance.md is missing")
    if JAR_SHA256 not in provenance.read_text(encoding="utf-8"):
        raise ValueError("hud_overlay provenance.md does not pin the client JAR SHA-256")
    return {
        "jar_sha256": JAR_SHA256,
        "layout_rows": len(layout),
        "vignette_rows": len(vignette),
        "audit": audit,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, default=None, help="pinned Beta 1.7.3 client JAR")
    parser.add_argument("--fixture-dir", type=Path, default=FIXTURE)
    args = parser.parse_args()
    try:
        result = verify(args.jar or DEFAULT_JAR, args.fixture_dir)
    except (OSError, ValueError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    print(
        "PASS: pinned client JAR, 11 P4a + 1 supporting class hashes, "
        "2 overlay resources, uq/qq/px/Minecraft/ji bytecode evidence, "
        f"{result['layout_rows']} layout rows and {result['vignette_rows']} vignette rows"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
