#!/usr/bin/env python3
"""PRESENT-005-C01 native container-screen audit: strict pins and fixtures.

The reference is the pinned Beta 1.7.3 client JAR driven by
``tools/oracle/src/ContainerUiOracle.java``: the real ``cd``/``hp`` classes run
over a real ``ix`` player inventory and a real ``js`` chest tile entity, and the
real ``sh``/``gq`` classes run over an ``Unsafe``-allocated ``az`` dispenser.
Every slot row and screen dimension in ``slots.tsv``/``layout.tsv`` comes from
those native objects, never from a rewritten formula.

``layout.tsv`` draw and title rows are bytecode-derived (they need GL/font
state at runtime): they are recomputed from the pinned ``hp.a(F)V``,
``hp.k()V``, ``gq.a(F)V`` and ``gq.k()V`` constants, while the screen rows are
the reflected runtime values.

This checker verifies the JAR/class/resource hashes, requires every pinned
``javap -p -s -c`` evidence snippet and method descriptor, compiles and runs
the oracle twice (60 s timeout, byte-identical stdout and stderr required),
parses both TSV documents strictly, recomputes the slot formulas from the
bytecode-derived constants, compares ``audit.json``/``provenance.md`` and
rejects mutated fixtures. It only reads the pinned JAR, the oracle source and
tests/fixtures/container_ui/; it never reads or writes a world or save.

``--write`` captures fixtures only after two byte-identical live runs.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
ORACLE = ROOT / "tools/oracle/src/ContainerUiOracle.java"
FIXTURE = ROOT / "tests/fixtures/container_ui"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

#: Card order: container classes first, then their dependencies, then the
#: classes pinned for the follow-up pause/options package.
CLASS_HASHES = {
    "id": "934c3e5664d2113ab02b57ff73560bac66ff65fd5620f3754db69cffbe72792c",
    "da": "55349b76fb6119d1ea841fb3488b19b387a32abae0b2ce94b5e11706cc4b6890",
    "hp": "173c1dbaeca5f3dde05d3faa50777aa9b3dfb81995b03a65270729bdf588773d",
    "gq": "29ab76f63967d6bc841a2cdc300d89ce1d30e5f9f8a2d0c4b2609623b7dddf64",
    "cd": "099532f1c3e400537e2207712db1d68ca7491af28fe5ec99882b4db9f1cbe610",
    "sh": "47d00202581e8c7754d79c201e9ef4c364ff2a9bc3f067d1b2902d697b987489",
    "lw": "ef9be2c86ddf931dfe3754f25178902588513688442605b6a178418e8fd10a11",
    "dw": "6fed57e852ed35892c165d37bb0dfe6b8585a3c2aa70b791d9316868e93f0f47",
    "gp": "1c5ab56b12dc83efc81c2fb058bc28bff1b10e64e4435ba1a31f3e3ce756d7c3",
    "js": "e824c6eb1748ec11aca5cd5db7f252b847c504fd68495b7b47100454cf5b1353",
    "az": "9422f2c0dd54fb29b1052f1d048426296a634fa051bc4a8bd750ce5815420eb5",
    "ix": "03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009",
    "gs": "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202",
    "ke": "579a6c6f21a32752f3debc8d17f66abba9a7581f288f0e06603930ff7efef8d9",
    "ht": "9ec64f7211d02d1add19a93f12dcd8a0d7927a4c0e67918acaf345ddd8a6ee9d",
    "oz": "cc8f7789e10db045a9760df75705b342f5c52dc93c30b82d8734da3b8b67ca7e",
    "co": "fbed2b85003f6657636b82d7c38b288fbe9905d33876f72e4e40c7da5b1b9edf",
    "ub": "b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670",
    "Minecraft": "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3",
}
CLASS_NAMES = tuple(CLASS_HASHES)
SOURCE_FILE = "SourceFile"

#: PNG records verified from the pinned archive. width/height are the IHDR
#: dimensions; bit depth/color type come from the same header.
RESOURCES = {
    "gui/container.png": {
        "sha256": "8840838eec59d15bf96a7b26f77e07dc865ca4b392a68c391e7c95ed45cb060a",
        "bytes": 2795,
        "width": 256,
        "height": 256,
        "bit_depth": 8,
        "color_type": 6,
        "compress_type": 8,
        "compress_size": 1578,
        "crc32": "b159e8a1",
    },
    "gui/trap.png": {
        "sha256": "077b435683913d75da8e9df777b3ac7b007509b61155f6789d57f229b25bf64a",
        "bytes": 2121,
        "width": 256,
        "height": 256,
        "bit_depth": 8,
        "color_type": 3,
        "compress_type": 8,
        "compress_size": 876,
        "crc32": "6443cb39",
    },
}

#: id/da/hp/gq/cd/sh methods named by the card, plus the shared dw/lw/ub API.
METHOD_DESCRIPTORS = {
    "id_init": ("id", "<init>", "(Ldw;)V"),
    "id_draw": ("id", "a", "(IIF)V"),
    "id_panel": ("id", "a", "(F)V"),
    "id_slot_icon": ("id", "a", "(Lgp;)V"),
    "id_slot_hit": ("id", "a", "(Lgp;II)Z"),
    "id_click": ("id", "a", "(III)V"),
    "id_key": ("id", "a", "(CI)V"),
    "hp_init": ("hp", "<init>", "(Llw;Llw;)V"),
    "hp_panel": ("hp", "a", "(F)V"),
    "hp_title": ("hp", "k", "()V"),
    "gq_init": ("gq", "<init>", "(Lix;Laz;)V"),
    "gq_panel": ("gq", "a", "(F)V"),
    "gq_title": ("gq", "k", "()V"),
    "cd_init": ("cd", "<init>", "(Llw;Llw;)V"),
    "sh_init": ("sh", "<init>", "(Llw;Laz;)V"),
    "dw_add_slot": ("dw", "a", "(Lgp;)V"),
    "lw_size": ("lw", "a", "()I"),
    "lw_title": ("lw", "c", "()Ljava/lang/String;"),
    "ub_blit": ("ub", "b", "(IIIIII)V"),
}

#: Exact instruction windows (javap -p -s -c, offsets stripped) that establish
#: every constant used by the slot/layout formulas and the reviewed behavior.
EVIDENCE = {
    "id_dimensions": ("id",
        "sipush 176 putfield #37 // Field a:I aload_0 sipush 166 putfield #42 // Field i:I"),
    "id_center": ("id",
        "getfield #39 // Field c:I aload_0 getfield #37 // Field a:I isub iconst_2 idiv istore 4 "
        "aload_0 getfield #40 // Field d:I aload_0 getfield #42 // Field i:I isub iconst_2 idiv istore 5"),
    "id_hitbox": ("id",
        "iload_2 aload_1 getfield #35 // Field gp.b:I iconst_1 isub if_icmplt 86 "
        "iload_2 aload_1 getfield #35 // Field gp.b:I bipush 16 iadd iconst_1 iadd if_icmpge 86 "
        "iload_3 aload_1 getfield #36 // Field gp.c:I iconst_1 isub if_icmplt 86 "
        "iload_3 aload_1 getfield #36 // Field gp.c:I bipush 16 iadd iconst_1 iadd if_icmpge 86"),
    "id_hover_fill": ("id",
        "ldc #1 // int -2130706433 ldc #1 // int -2130706433 invokevirtual #66 // Method a:(IIIIII)V"),
    "id_click_slot": ("id",
        "sipush -999 istore 8 iload 8 iconst_m1 if_icmpeq 183 iload 8 sipush -999 if_icmpeq 150 "
        "bipush 42 invokestatic #85 // Method org/lwjgl/input/Keyboard.isKeyDown:(I)Z ifne 146 "
        "bipush 54 invokestatic #85 // Method org/lwjgl/input/Keyboard.isKeyDown:(I)Z ifeq 150"),
    "id_click_forward": ("id",
        "getfield #33 // Field dw.f:I iload 8 iload_3 iload 9 aload_0 "
        "getfield #38 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #47 // Field net/minecraft/client/Minecraft.h:Ldc; "
        "invokevirtual #83 // Method ob.a:(IIIZLgs;)Liz;"),
    "id_key_close": ("id",
        "iload_2 iconst_1 if_icmpeq 22 iload_2 aload_0 "
        "getfield #38 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #49 // Field net/minecraft/client/Minecraft.z:Lkv; "
        "getfield #45 // Field kv.r:Lqb; getfield #50 // Field qb.b:I if_icmpne 32"),
    "id_key_close_call": ("id",
        "aload_0 getfield #38 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #47 // Field net/minecraft/client/Minecraft.h:Ldc; invokevirtual #60 // Method dc.r:()V"),
    "id_no_pause": ("id",
        "public boolean c(); descriptor: ()Z Code: iconst_0 ireturn"),
    "hp_size": ("hp",
        "sipush 222 istore_3 iload_3 bipush 108 isub istore 4 aload_0 aload_2 "
        "invokeinterface #29, 1 // InterfaceMethod lw.a:()I bipush 9 idiv "
        "putfield #20 // Field n:I aload_0 iload 4 aload_0 getfield #20 // Field n:I "
        "bipush 18 imul iadd putfield #17 // Field i:I"),
    "hp_no_user_input": ("hp",
        "aload_0 iconst_0 putfield #15 // Field f:Z"),
    "hp_container_texture": ("hp",
        "ldc #2 // String /gui/container.png"),
    "hp_draw_upper": ("hp",
        "aload_0 iload_3 iload 4 iconst_0 iconst_0 aload_0 getfield #11 // Field a:I aload_0 "
        "getfield #20 // Field n:I bipush 18 imul bipush 17 iadd invokevirtual #23 // Method b:(IIIIII)V"),
    "hp_draw_lower": ("hp",
        "aload_0 iload_3 iload 4 aload_0 getfield #20 // Field n:I bipush 18 imul iadd bipush 17 iadd "
        "iconst_0 bipush 126 aload_0 getfield #11 // Field a:I bipush 96 invokevirtual #23 // Method b:(IIIIII)V"),
    "hp_title_chest": ("hp",
        "getfield #16 // Field g:Lsj; aload_0 getfield #19 // Field m:Llw; "
        "invokeinterface #30, 1 // InterfaceMethod lw.c:()Ljava/lang/String; "
        "bipush 8 bipush 6 ldc #1 // int 4210752 invokevirtual #28 // Method sj.b:(Ljava/lang/String;III)V"),
    "hp_title_player": ("hp",
        "getfield #18 // Field l:Llw; invokeinterface #30, 1 // InterfaceMethod lw.c:()Ljava/lang/String; "
        "bipush 8 aload_0 getfield #17 // Field i:I bipush 96 isub iconst_2 iadd ldc #1 // int 4210752"),
    "gq_constructor": ("gq",
        "new #10 // class sh dup aload_1 aload_2 invokespecial #24 // Method sh.\"<init>\":(Llw;Laz;)V "
        "invokespecial #20 // Method id.\"<init>\":(Ldw;)V"),
    "gq_texture": ("gq",
        "ldc #2 // String /gui/trap.png"),
    "gq_draw_panel": ("gq",
        "aload_0 iload_3 iload 4 iconst_0 iconst_0 aload_0 getfield #12 // Field a:I aload_0 "
        "getfield #17 // Field i:I invokevirtual #19 // Method b:(IIIIII)V"),
    "gq_title_dispenser": ("gq",
        "ldc #3 // String Dispenser bipush 60 bipush 6 ldc #1 // int 4210752 "
        "invokevirtual #25 // Method sj.b:(Ljava/lang/String;III)V"),
    "gq_title_player": ("gq",
        "ldc #4 // String Inventory bipush 8 aload_0 getfield #17 // Field i:I bipush 96 isub iconst_2 iadd"),
    "cd_rows": ("cd",
        "aload_2 invokeinterface #22, 1 // InterfaceMethod lw.a:()I bipush 9 idiv "
        "putfield #8 // Field b:I"),
    "cd_row_offset": ("cd",
        "getfield #8 // Field b:I iconst_4 isub bipush 18 imul istore_3"),
    "cd_chest_slots": ("cd",
        "bipush 8 iload 5 bipush 18 imul iadd bipush 18 iload 4 bipush 18 imul iadd "
        "invokespecial #14 // Method gp.\"<init>\":(Llw;III)V"),
    "cd_player_slots": ("cd",
        "bipush 9 iadd bipush 8 iload 5 bipush 18 imul iadd bipush 103 iload 4 bipush 18 imul iadd "
        "iload_3 iadd invokespecial #14 // Method gp.\"<init>\":(Llw;III)V"),
    "cd_hotbar_slots": ("cd",
        "bipush 8 iload 4 bipush 18 imul iadd sipush 161 iload_3 iadd "
        "invokespecial #14 // Method gp.\"<init>\":(Llw;III)V"),
    "sh_dispenser_slots": ("sh",
        "bipush 62 iload 4 bipush 18 imul iadd bipush 17 iload_3 bipush 18 imul iadd "
        "invokespecial #8 // Method gp.\"<init>\":(Llw;III)V"),
    "sh_player_slots": ("sh",
        "bipush 9 iadd bipush 8 iload 4 bipush 18 imul iadd bipush 84 iload_3 bipush 18 imul iadd "
        "invokespecial #8 // Method gp.\"<init>\":(Llw;III)V"),
    "sh_hotbar_slots": ("sh",
        "bipush 8 iload_3 bipush 18 imul iadd sipush 142 invokespecial #8 // Method gp.\"<init>\":(Llw;III)V"),
    "js_size": ("js",
        "public int a(); descriptor: ()I Code: bipush 27 ireturn"),
    "js_title": ("js",
        "public java.lang.String c(); descriptor: ()Ljava/lang/String; Code: ldc #1 // String Chest areturn"),
    "az_size": ("az",
        "public int a(); descriptor: ()I Code: bipush 9 ireturn"),
    "ix_title": ("ix",
        "public java.lang.String c(); descriptor: ()Ljava/lang/String; Code: ldc #1 // String Inventory areturn"),
    "dw_slot_list": ("dw",
        "public java.util.List e; descriptor: Ljava/util/List;"),
    "dw_add_slot": ("dw",
        "protected void a(gp); descriptor: (Lgp;)V"),
    "lw_interface": ("lw",
        "public abstract int a(); descriptor: ()I public abstract iz f_(int); descriptor: (I)Liz; "
        "public abstract iz a(int, int); descriptor: (II)Liz; "
        "public abstract void a(int, iz); descriptor: (ILiz;)V "
        "public abstract java.lang.String c(); descriptor: ()Ljava/lang/String;"),
    "da_fields": ("da",
        "public int c; descriptor: I public int d; descriptor: I "
        "protected java.util.List e; descriptor: Ljava/util/List; public boolean f; descriptor: Z"),
    "ub_blit": ("ub",
        "public void b(int, int, int, int, int, int); descriptor: (IIIIII)V"),
}

# ------------------------------------------------------------------ formulas

SLOT_PITCH = 18
CHEST_SIZE = 27
DISPENSER_SIZE = 9
PLAYER_SLOTS = 36
PLAYER_ROWS = 3
HOTBAR_SLOTS = 9
CHEST_CONTAINER_SLOTS = CHEST_SIZE + PLAYER_SLOTS
DISPENSER_CONTAINER_SLOTS = DISPENSER_SIZE + PLAYER_SLOTS

CHEST_SLOT_X = 8
CHEST_SLOT_Y = 18
CHEST_MAIN_Y = 103
CHEST_HOTBAR_Y = 161
CHEST_ROW_ADJUST = 4

DISPENSER_SLOT_X = 62
DISPENSER_SLOT_Y = 17
DISPENSER_MAIN_Y = 84
DISPENSER_HOTBAR_Y = 142

GUI_XSIZE = 176
GUI_YSIZE = 166
CHEST_PANEL_BASE = 108
CHEST_SCREEN_BASE = 222
CHEST_UPPER_V = 0
CHEST_LOWER_V = 126
CHEST_LOWER_H = 96
CONTAINER_TEXTURE = "gui/container.png"
TRAP_TEXTURE = "gui/trap.png"
TITLE_X = 8
TITLE_Y = 6
PLAYER_TITLE_DY = -96 + 2

CONTAINERS = {"chest": CHEST_CONTAINER_SLOTS, "dispenser": DISPENSER_CONTAINER_SLOTS}
SCREENS = ("hp", "gq")

SLOTS_HEADER = "#CONTAINER_UI_SLOTS 1 " + JAR_SHA256
SLOTS_ROW_HEADER = "#row container slot x y"
SCREEN_HEADER = "#CONTAINER_UI_SCREEN 1 " + JAR_SHA256
SCREEN_ROW_HEADER = "#row screen xsize ysize rows allow_user_input"
LAYOUT_HEADER = "#CONTAINER_UI_LAYOUT 1 " + JAR_SHA256
DRAW_ROW_HEADER = "#row draw screen texture u v w h dx dy"
TITLE_ROW_HEADER = "#row title screen text x y source"

CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
TITLE_TEXT = re.compile(r"[ -~]{1,100}")
TITLE_SOURCES = ("tile_name", "player_name", "constant")

MAX_BYTES = 16 * 1024 * 1024
JVM_TIMEOUT = 60
COMPILE_TIMEOUT = 180
JAVAP_TIMEOUT = 30

VERIFIER_COMMAND = "python3 tools/oracle/container_ui_audit.py --jar " + JAR_SOURCE
CAPTURE_COMMAND = VERIFIER_COMMAND + " --write"
ORACLE_COMMAND = ("java -cp <compiled-classes>:" + JAR_SOURCE
                  + " ContainerUiOracle " + JAR_SOURCE)


class ContainerUiError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


# ------------------------------------------------------------------ JAR / classes / resources

def class_entry(name):
    return "net/minecraft/client/Minecraft.class" if name == "Minecraft" else name + ".class"


def pinned_jar(path):
    path = Path(path)
    if not path.is_file():
        raise ContainerUiError("missing pinned client JAR")
    data = path.read_bytes()
    if len(data) != JAR_SIZE:
        raise ContainerUiError("wrong client JAR size")
    if sha256(data) != JAR_SHA256:
        raise ContainerUiError("wrong client JAR SHA-256")
    return path.resolve()


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(class_entry(name))) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as error:
        raise ContainerUiError("cannot verify pinned JAR class entries: %s" % error) from error


def verify_classes(jar):
    found = class_hashes(jar)
    if found != CLASS_HASHES:
        wrong = sorted(name for name in CLASS_HASHES if found.get(name) != CLASS_HASHES[name])
        raise ContainerUiError("pinned class SHA-256 mismatch: " + ",".join(wrong))
    return found


def resource_records(jar):
    records = {}
    try:
        with zipfile.ZipFile(jar) as archive:
            for name in RESOURCES:
                info = archive.getinfo(name)
                data = archive.read(name)
                if data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
                    raise ContainerUiError(name + " has invalid PNG signature/IHDR")
                width, height = struct.unpack(">II", data[16:24])
                records[name] = {
                    "sha256": sha256(data),
                    "bytes": len(data),
                    "width": width,
                    "height": height,
                    "bit_depth": data[24],
                    "color_type": data[25],
                    "compress_type": info.compress_type,
                    "compress_size": info.compress_size,
                    "crc32": format(info.CRC, "08x"),
                }
    except (KeyError, zipfile.BadZipFile) as error:
        raise ContainerUiError("pinned client JAR is missing a resource: %s" % error) from error
    if records != RESOURCES:
        for name in RESOURCES:
            if records.get(name) != RESOURCES[name]:
                raise ContainerUiError("resource hash/size/dimensions differ: " + name)
    return records


def _constant_pool(data):
    if data[:4] != b"\xca\xfe\xba\xbe":
        raise ContainerUiError("class file magic mismatch")
    count = struct.unpack(">H", data[8:10])[0]
    pool = {}
    position = 10
    index = 1
    while index < count:
        tag = data[position]
        position += 1
        if tag == 1:
            length = struct.unpack(">H", data[position:position + 2])[0]
            position += 2
            pool[index] = data[position:position + length]
            position += length
        elif tag in (7, 8, 16, 19, 20):
            position += 2
        elif tag == 15:
            position += 3
        elif tag in (3, 4, 9, 10, 11, 12, 17, 18):
            position += 4
        elif tag in (5, 6):
            position += 8
            index += 1
        else:
            raise ContainerUiError("unsupported class constant pool tag %d" % tag)
        index += 1
    return pool, position


def source_file_attribute(data):
    """Extract the SourceFile attribute of one class file (u2 name index -> UTF-8)."""
    pool, position = _constant_pool(data)
    position += 6  # access_flags, this_class, super_class
    interfaces = struct.unpack(">H", data[position:position + 2])[0]
    position += 2 + 2 * interfaces
    for _ in range(2):  # fields, methods
        members = struct.unpack(">H", data[position:position + 2])[0]
        position += 2
        for _ in range(members):
            position += 6
            attributes = struct.unpack(">H", data[position:position + 2])[0]
            position += 2
            for _ in range(attributes):
                length = struct.unpack(">I", data[position + 2:position + 6])[0]
                position += 6 + length
    attributes = struct.unpack(">H", data[position:position + 2])[0]
    position += 2
    for _ in range(attributes):
        name = struct.unpack(">H", data[position:position + 2])[0]
        length = struct.unpack(">I", data[position + 2:position + 6])[0]
        if pool.get(name) == b"SourceFile":
            index = struct.unpack(">H", data[position + 6:position + 8])[0]
            return pool[index].decode("ascii")
        position += 6 + length
    return None


def source_files(jar):
    with zipfile.ZipFile(jar) as archive:
        return {name: source_file_attribute(archive.read(class_entry(name))) for name in CLASS_NAMES}


def source_bytes():
    if not ORACLE.is_file():
        raise ContainerUiError("missing oracle source: " + str(ORACLE))
    return ORACLE.read_bytes()


# ------------------------------------------------------------------ javap evidence

def normalise_javap(text):
    """Drop instruction offsets and collapse whitespace so snippets are stable."""
    without_offsets = re.sub(r"(?m)^\s*\d+:\s*", "", text)
    return " ".join(without_offsets.split())


def parsed_methods(text, class_name):
    found = set()
    lines = text.splitlines()
    for index, line in enumerate(lines):
        stripped = line.strip()
        if not stripped.endswith(";") or "(" not in stripped or stripped.startswith("Code"):
            continue
        for following in lines[index + 1:index + 3]:
            match = re.match(r"\s*descriptor: (\S+)", following)
            if match:
                name = stripped.split("(")[0].split()[-1]
                if name == class_name:
                    name = "<init>"
                found.add((name, match.group(1)))
                break
    return found


def javap_outputs(jar, classes=None):
    javap = shutil.which("javap")
    if javap is None:
        raise ContainerUiError("javap unavailable")
    wanted = sorted(classes or {name for name, _ in EVIDENCE.values()} |
                    {entry[0] for entry in METHOD_DESCRIPTORS.values()})
    outputs = {}
    for class_name in wanted:
        result = subprocess.run(
            [javap, "-classpath", str(jar), "-p", "-s", "-c", class_name],
            capture_output=True, text=True, timeout=JAVAP_TIMEOUT, check=False)
        if result.returncode:
            raise ContainerUiError("javap rejected native class %s: %s"
                                   % (class_name, result.stderr.strip()[:1000]))
        outputs[class_name] = result.stdout
    return outputs


def verify_bytecode(jar):
    outputs = javap_outputs(jar)
    normalized = {name: normalise_javap(text) for name, text in outputs.items()}
    for label, (class_name, snippet) in EVIDENCE.items():
        needle = " ".join(snippet.split())
        if needle not in normalized[class_name]:
            raise ContainerUiError("native bytecode evidence not found: " + label)
    for label, (class_name, name, descriptor) in METHOD_DESCRIPTORS.items():
        if (name, descriptor) not in parsed_methods(outputs[class_name], class_name):
            raise ContainerUiError("native method descriptor missing: %s %s%s"
                                   % (label, name, descriptor))
    return outputs


# ------------------------------------------------------------------ formulas

def slot_formula_rows():
    """The exact rows of the pinned cd/sh constructor loops."""
    rows = []
    chest_rows = CHEST_SIZE // 9
    row_offset = (chest_rows - CHEST_ROW_ADJUST) * SLOT_PITCH
    for row in range(chest_rows):
        for column in range(9):
            rows.append(("chest", column + row * 9,
                         CHEST_SLOT_X + column * SLOT_PITCH, CHEST_SLOT_Y + row * SLOT_PITCH))
    for row in range(PLAYER_ROWS):
        for column in range(9):
            rows.append(("chest", CHEST_SIZE + column + row * 9,
                         CHEST_SLOT_X + column * SLOT_PITCH,
                         CHEST_MAIN_Y + row * SLOT_PITCH + row_offset))
    for column in range(HOTBAR_SLOTS):
        rows.append(("chest", CHEST_SIZE + PLAYER_ROWS * 9 + column,
                     CHEST_SLOT_X + column * SLOT_PITCH, CHEST_HOTBAR_Y + row_offset))
    for row in range(3):
        for column in range(3):
            rows.append(("dispenser", column + row * 3,
                         DISPENSER_SLOT_X + column * SLOT_PITCH,
                         DISPENSER_SLOT_Y + row * SLOT_PITCH))
    for row in range(PLAYER_ROWS):
        for column in range(9):
            rows.append(("dispenser", DISPENSER_SIZE + column + row * 9,
                         CHEST_SLOT_X + column * SLOT_PITCH,
                         DISPENSER_MAIN_Y + row * SLOT_PITCH))
    for column in range(HOTBAR_SLOTS):
        rows.append(("dispenser", DISPENSER_SIZE + PLAYER_ROWS * 9 + column,
                     CHEST_SLOT_X + column * SLOT_PITCH, DISPENSER_HOTBAR_Y))
    return rows


def chest_screen_rows():
    rows = CHEST_SIZE // 9
    return (rows, (CHEST_SCREEN_BASE - CHEST_PANEL_BASE) + rows * SLOT_PITCH)


def screen_rows():
    chest_rows, chest_ysize = chest_screen_rows()
    return [
        ("hp", GUI_XSIZE, chest_ysize, chest_rows, 0),
        ("gq", GUI_XSIZE, GUI_YSIZE, 0, 0),
    ]


def draw_rows():
    chest_rows, _ = chest_screen_rows()
    lower_dy = chest_rows * SLOT_PITCH + 17
    return [
        ("hp", CONTAINER_TEXTURE, 0, CHEST_UPPER_V, GUI_XSIZE,
         chest_rows * SLOT_PITCH + 17, 0, 0),
        ("hp", CONTAINER_TEXTURE, 0, CHEST_LOWER_V, GUI_XSIZE, CHEST_LOWER_H, 0, lower_dy),
        ("gq", TRAP_TEXTURE, 0, 0, GUI_XSIZE, GUI_YSIZE, 0, 0),
    ]


def title_rows():
    _, chest_ysize = chest_screen_rows()
    return [
        ("hp", "Chest", TITLE_X, TITLE_Y, "tile_name"),
        ("hp", "Inventory", TITLE_X, chest_ysize + PLAYER_TITLE_DY, "player_name"),
        ("gq", "Dispenser", 60, TITLE_Y, "constant"),
        ("gq", "Inventory", TITLE_X, GUI_YSIZE + PLAYER_TITLE_DY, "player_name"),
    ]


def expected_layout_rows():
    screens = [("screen",) + row for row in screen_rows()]
    draws = [("draw",) + row for row in draw_rows()]
    titles = [("title",) + row for row in title_rows()]
    return screens + draws + titles


# ------------------------------------------------------------------ strict TSV parsing

def _lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise ContainerUiError(label + " must be nonempty and <=16MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise ContainerUiError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise ContainerUiError(label + " requires final LF")
    if "\r" in text:
        raise ContainerUiError(label + " must use LF endings")
    return text[:-1].split("\n")


def _columns(row, count, context):
    parts = row.split("\t")
    if len(parts) != count:
        raise ContainerUiError(context + ": wrong column count")
    return parts


def _int(text, context, lo, hi):
    if not CANONICAL_INT.fullmatch(text):
        raise ContainerUiError(context + ": noncanonical integer %r" % text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise ContainerUiError(context + ": integer outside domain")
    return value


def _header(rows, expected, label):
    if not rows or rows[0] != expected:
        raise ContainerUiError(label + " header magic/version/JAR mismatch")


def parse_slots(data):
    rows = _lines(data, "slots TSV")
    _header(rows, SLOTS_HEADER, "slots TSV")
    if len(rows) < 2 or rows[1] != SLOTS_ROW_HEADER:
        raise ContainerUiError("slots row header mismatch")
    body = rows[2:]
    expected_count = CHEST_CONTAINER_SLOTS + DISPENSER_CONTAINER_SLOTS
    if len(body) != expected_count:
        raise ContainerUiError("slots TSV must have exactly %d rows" % expected_count)
    parsed = {}
    order = []
    for number, row in enumerate(body, 3):
        context = "slots row %d" % number
        parts = _columns(row, 4, context)
        container = parts[0]
        if container not in CONTAINERS:
            raise ContainerUiError(context + ": unknown container %r" % container[:40])
        limit = CONTAINERS[container]
        slot = _int(parts[1], context, 0, limit - 1)
        x = _int(parts[2], context, 0, 10000)
        y = _int(parts[3], context, 0, 10000)
        key = (container, slot)
        if key in parsed:
            raise ContainerUiError(context + ": duplicate container/slot row")
        parsed[key] = (x, y)
        order.append(key)
    expected_order = ([("chest", index) for index in range(CHEST_CONTAINER_SLOTS)] +
                      [("dispenser", index) for index in range(DISPENSER_CONTAINER_SLOTS)])
    if order != expected_order:
        missing = len(set(expected_order) - set(order))
        extra = len(set(order) - set(expected_order))
        raise ContainerUiError("slot rows are not the exact ordered 63+45 set "
                               "(missing=%d extra=%d)" % (missing, extra))
    formula = {(container, slot): (x, y) for container, slot, x, y in slot_formula_rows()}
    if parsed != formula:
        for key in expected_order:
            if parsed.get(key) != formula.get(key):
                raise ContainerUiError("slot row differs from the bytecode formula: %r %r"
                                       % (key, parsed.get(key)))
    return parsed


def parse_screen(data):
    rows = _lines(data, "screen TSV")
    _header(rows, SCREEN_HEADER, "screen TSV")
    if len(rows) < 2 or rows[1] != SCREEN_ROW_HEADER:
        raise ContainerUiError("screen row header mismatch")
    body = rows[2:]
    if len(body) != len(SCREENS):
        raise ContainerUiError("screen TSV must have exactly %d rows" % len(SCREENS))
    parsed = {}
    order = []
    for number, row in enumerate(body, 3):
        context = "screen row %d" % number
        parts = _columns(row, 6, context)
        if parts[0] != "screen":
            raise ContainerUiError(context + ": row prefix is not screen")
        name = parts[1]
        if name not in SCREENS:
            raise ContainerUiError(context + ": unknown screen %r" % name[:40])
        xsize = _int(parts[2], context, 0, 100000)
        ysize = _int(parts[3], context, 0, 100000)
        row_count = _int(parts[4], context, 0, 1000)
        allow = _int(parts[5], context, 0, 1)
        if name in parsed:
            raise ContainerUiError(context + ": duplicate screen row")
        parsed[name] = (xsize, ysize, row_count, allow)
        order.append(name)
    if tuple(order) != SCREENS:
        raise ContainerUiError("screen rows are not the exact ordered hp/gq set")
    expected = {row[0]: row[1:] for row in screen_rows()}
    if parsed != expected:
        raise ContainerUiError("screen row differs from the pinned bytecode formula")
    return parsed


def split_output(data):
    """Split oracle stdout into the slots and screen documents, byte exactly."""
    marker = SCREEN_HEADER.encode("ascii")
    first = data.find(marker)
    if first < 0 or data.find(marker, first + 1) >= 0:
        raise ContainerUiError("output must contain exactly one screen header")
    if not data.startswith(SLOTS_HEADER.encode("ascii")):
        raise ContainerUiError("output must start with the slots header")
    return data[:first], data[first:]


def parse_output(data):
    slots_bytes, screen_bytes = split_output(data)
    return slots_bytes, screen_bytes, parse_slots(slots_bytes), parse_screen(screen_bytes)


def expected_layout_lines(screen):
    lines = [LAYOUT_HEADER, SCREEN_ROW_HEADER]
    for name in SCREENS:
        xsize, ysize, rows, allow = screen[name]
        lines.append("\t".join(("screen", name, str(xsize), str(ysize), str(rows), str(allow))))
    lines.append(DRAW_ROW_HEADER)
    lines.extend("\t".join(("draw",) + tuple(str(value) for value in row)) for row in draw_rows())
    lines.append(TITLE_ROW_HEADER)
    lines.extend("\t".join(("title",) + tuple(str(value) for value in row)) for row in title_rows())
    return lines


def build_layout(screen):
    return ("\n".join(expected_layout_lines(screen)) + "\n").encode("ascii")


def parse_layout(data):
    rows = _lines(data, "layout TSV")
    _header(rows, LAYOUT_HEADER, "layout TSV")
    expected_length = 2 + len(SCREENS) + 1 + len(draw_rows()) + 1 + len(title_rows())
    if len(rows) != expected_length:
        raise ContainerUiError("layout TSV has the wrong number of rows")
    position = 1
    if rows[position] != SCREEN_ROW_HEADER:
        raise ContainerUiError("layout screen row header mismatch")
    position += 1
    screens = {}
    for number in range(len(SCREENS)):
        context = "layout screen row %d" % (number + 1)
        parts = _columns(rows[position], 6, context)
        if parts[0] != "screen":
            raise ContainerUiError(context + ": row prefix is not screen")
        name = parts[1]
        if name not in SCREENS or name in screens:
            raise ContainerUiError(context + ": unknown or duplicate screen")
        values = tuple(_int(part, context, 0, 100000) for part in parts[2:5])
        allow = _int(parts[5], context, 0, 1)
        screens[name] = values + (allow,)
        position += 1
    if rows[position] != DRAW_ROW_HEADER:
        raise ContainerUiError("layout draw row header mismatch")
    position += 1
    draws = []
    for number in range(len(draw_rows())):
        context = "layout draw row %d" % (number + 1)
        parts = _columns(rows[position], 9, context)
        if parts[0] != "draw" or parts[1] not in SCREENS:
            raise ContainerUiError(context + ": malformed draw row")
        if parts[2] not in (CONTAINER_TEXTURE, TRAP_TEXTURE):
            raise ContainerUiError(context + ": unknown texture")
        values = tuple(_int(part, context, 0, 100000) for part in parts[3:])
        key = (parts[1], parts[2], values[0], values[1])
        if key in {(row[0], row[1], row[2], row[3]) for row in draws}:
            raise ContainerUiError(context + ": duplicate draw row")
        draws.append((parts[1], parts[2]) + values)
        position += 1
    if rows[position] != TITLE_ROW_HEADER:
        raise ContainerUiError("layout title row header mismatch")
    position += 1
    titles = []
    for number in range(len(title_rows())):
        context = "layout title row %d" % (number + 1)
        parts = _columns(rows[position], 6, context)
        if parts[0] != "title" or parts[1] not in SCREENS:
            raise ContainerUiError(context + ": malformed title row")
        if not TITLE_TEXT.fullmatch(parts[2]):
            raise ContainerUiError(context + ": malformed title text")
        x = _int(parts[3], context, -100000, 100000)
        y = _int(parts[4], context, -100000, 100000)
        if parts[5] not in TITLE_SOURCES:
            raise ContainerUiError(context + ": unknown title source")
        key = (parts[1], parts[2])
        if key in {(row[0], row[1]) for row in titles}:
            raise ContainerUiError(context + ": duplicate title row")
        titles.append((parts[1], parts[2], x, y, parts[5]))
        position += 1
    expected = expected_layout_rows()
    actual = ([("screen", name) + screens[name] for name in SCREENS] +
              [("draw",) + row for row in draws] +
              [("title",) + row for row in titles])
    if actual != expected:
        for number, (got, want) in enumerate(zip(actual, expected)):
            if got != want:
                raise ContainerUiError("layout row %d differs from the pinned bytecode: %r != %r"
                                       % (number + 1, got, want))
        raise ContainerUiError("layout rows differ from the pinned bytecode")
    return actual


# ------------------------------------------------------------------ live capture

def _compile(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise ContainerUiError("javac unavailable")
    source = source_bytes()
    if not source:
        raise ContainerUiError("empty oracle source")
    result = subprocess.run(
        [javac, "-encoding", "UTF-8", "-cp", str(jar), "-d", str(classes), str(ORACLE)],
        capture_output=True, check=False, timeout=COMPILE_TIMEOUT)
    if result.returncode:
        raise ContainerUiError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def _run_jvm(jar, classes, timeout=JVM_TIMEOUT):
    java = shutil.which("java")
    if java is None:
        raise ContainerUiError("java unavailable")
    command = [java, "-XX:-UsePerfData", "-Xmx256m", "-cp",
               os.pathsep.join((str(classes), str(jar))), "ContainerUiOracle", str(jar)]
    return subprocess.run(command, capture_output=True, check=False, timeout=timeout)


def _require_clean(result, label):
    if result.returncode != 0:
        raise ContainerUiError(label + " failed: " + result.stderr.decode("utf-8", "replace")[:3000])
    if result.stderr:
        raise ContainerUiError(label + " wrote to stderr: "
                               + result.stderr.decode("utf-8", "replace")[:1000])
    if not result.stdout:
        raise ContainerUiError(label + " produced no output")


def live_capture(jar, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar)
    verify_classes(jar)
    with tempfile.TemporaryDirectory(prefix="container-ui-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        _compile(jar, classes)
        first = _run_jvm(jar, classes, timeout)
        second = _run_jvm(jar, classes, timeout)
        if first.stdout != second.stdout:
            raise ContainerUiError("two JVM runs produced different stdout")
        if first.stderr != second.stderr:
            raise ContainerUiError("two JVM runs produced different stderr")
        _require_clean(first, "container UI oracle")
        _require_clean(second, "container UI oracle")
        return first.stdout, first.stderr


# ------------------------------------------------------------------ manifest

def jar_source(jar):
    if Path(jar).resolve() == DEFAULT_JAR.resolve():
        return JAR_SOURCE
    return str(Path(jar).resolve())


def behavior_records():
    chest_rows, chest_ysize = chest_screen_rows()
    return {
        "container_slots": {"chest": CHEST_CONTAINER_SLOTS,
                            "dispenser": DISPENSER_CONTAINER_SLOTS},
        "container_slot_sources": {
            "chest": "cd: 27 chest + 27 player main + 9 hotbar",
            "dispenser": "sh: 9 dispenser + 27 player main + 9 hotbar",
        },
        "chest_screen": {
            "xsize": GUI_XSIZE,
            "ysize": chest_ysize,
            "rows": chest_rows,
            "allow_user_input": 0,
            "ysize_formula": "(222-108)+rows*18",
        },
        "dispenser_screen": {
            "xsize": GUI_XSIZE,
            "ysize": GUI_YSIZE,
            "rows": 0,
            "allow_user_input": 0,
            "rows_note": "gq has no chest-row field; the oracle records 0",
        },
        "slot_hitbox": {"width": 18, "height": 18, "offset": -1,
                        "note": "[slot.b-1,slot.b+17) x [slot.c-1,slot.c+17), 16px icon rect is not the hitbox"},
        "hover_fill_argb": "80FFFFFF",
        "outside_panel_slot": -999,
        "empty_slot": -1,
        "shift_keys": [42, 54],
        "close_keys": "key 1 (Escape) or kv.r.b (inventory binding) through dc.r()",
        "pause": "id.c() returns false: a container screen does not pause the game",
        "chest_title_source": "js.c() returns the constant Chest",
        "player_title_source": "ix.c() returns the constant Inventory",
        "dispenser_title_source": "gq.k() constant Dispenser",
    }


def slot_formula_record():
    chest_rows = CHEST_SIZE // 9
    return {
        "chest": {
            "container_size": CHEST_SIZE,
            "row_count": chest_rows,
            "row_divisor": 9,
            "row_adjust_base": CHEST_ROW_ADJUST,
            "row_offset": (chest_rows - CHEST_ROW_ADJUST) * SLOT_PITCH,
            "chest": "index=col+row*9; x=8+col*18; y=18+row*18",
            "player_main": "index=27+col+row*9; x=8+col*18; y=103+row*18+(rows-4)*18",
            "hotbar": "index=54+col; x=8+col*18; y=161+(rows-4)*18",
        },
        "dispenser": {
            "container_size": DISPENSER_SIZE,
            "dispenser": "index=col+row*3; x=62+col*18; y=17+row*18",
            "player_main": "index=9+col+row*9; x=8+col*18; y=84+row*18",
            "hotbar": "index=36+col; x=8+col*18; y=142",
        },
    }


def build_manifest(jar, stdout):
    slots_bytes, screen_bytes, slots, screen = parse_output(stdout)
    return {
        "schema_version": 1,
        "suite": "container_ui",
        "task": "PRESENT-005-C01",
        "jar_sha256": JAR_SHA256,
        "jar_size": JAR_SIZE,
        "jar_source": jar_source(jar),
        "source_file": SOURCE_FILE,
        "class_sha256": dict(CLASS_HASHES),
        "resources": json.loads(json.dumps(RESOURCES)),
        "method_descriptors": {label: {"class": entry[0], "name": entry[1], "descriptor": entry[2]}
                               for label, entry in METHOD_DESCRIPTORS.items()},
        "bytecode_evidence": {label: {"class": entry[0], "snippet": entry[1]}
                              for label, entry in EVIDENCE.items()},
        "behavior": behavior_records(),
        "slot_formulas": slot_formula_record(),
        "layout": {
            "screens": [list(row) for row in screen_rows()],
            "draws": [list(row) for row in draw_rows()],
            "titles": [list(row) for row in title_rows()],
        },
        "runtime_oracle": {
            "command": ORACLE_COMMAND,
            "runs": 2,
            "outputs_identical": True,
            "timeout_seconds": JVM_TIMEOUT,
            "rows": {
                "chest_slots": CHEST_CONTAINER_SLOTS,
                "dispenser_slots": DISPENSER_CONTAINER_SLOTS,
                "slots_total": CHEST_CONTAINER_SLOTS + DISPENSER_CONTAINER_SLOTS,
                "screens": len(SCREENS),
            },
            "output_sha256": sha256(stdout),
            "slots_sha256": sha256(slots_bytes),
            "screen_sha256": sha256(screen_bytes),
        },
        "oracle_source_sha256": sha256(source_bytes()),
        "verifier_command": VERIFIER_COMMAND,
        "capture_command": CAPTURE_COMMAND,
    }


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


def provenance_text(manifest):
    chest_rows = manifest["slot_formulas"]["chest"]["row_count"]
    chest_ysize = manifest["behavior"]["chest_screen"]["ysize"]
    lines = [
        "# Container UI native fixtures (PRESENT-005-C01)",
        "",
        "Native capture of the original Beta 1.7.3 client container classes",
        "`cd` (ContainerChest), `hp` (GuiChest), `sh` (ContainerDispenser) and",
        "`gq` (GuiDispenser), driven by `tools/oracle/src/ContainerUiOracle.java`.",
        "The oracle constructs the real `cd` over a real `ix` player inventory and a",
        "real `js` chest tile entity, the real `hp` over the same objects, and the",
        "real `sh`/`gq` over an `Unsafe`-allocated `az` dispenser; no slot formula is",
        "re-implemented in Java. No window, GL context, `Minecraft` instance or world",
        "is created.",
        "",
        "Pinned client JAR SHA-256: `%s` (size %d)." % (manifest["jar_sha256"], manifest["jar_size"]),
        "No server JAR, world or save is read or written.",
        "",
        "## slots.tsv",
        "",
        "108 rows from the reflected `dw.e` list of the two real containers",
        "(`gp.a` index, `gp.b` x, `gp.c` y): %d chest rows and %d dispenser rows."
        % (manifest["runtime_oracle"]["rows"]["chest_slots"],
           manifest["runtime_oracle"]["rows"]["dispenser_slots"]),
        "Chest: 27 chest slots, 27 player main slots and 9 hotbar slots; the",
        "constructor offset is `(rows-4)*18` with `rows=chest.a()/9=%d`." % chest_rows,
        "Dispenser: 9 dispenser slots, 27 player main slots and 9 hotbar slots.",
        "The verifier recomputes every row from the pinned constructor constants and",
        "rejects any row that disagrees with either the live oracle or that formula.",
        "",
        "## layout.tsv",
        "",
        "Screen rows are reflected runtime values: `hp 176x%d rows=%d` and"
        % (chest_ysize, chest_rows),
        "`gq 176x166 rows=0` (gq has no chest-row field), both with",
        "`allow_user_input=0` (`hp` sets `f=false`; `gq` inherits the `da` default).",
        "Draw and title rows are bytecode-derived, not executed: `hp` blits",
        "`gui/container.png` at `(0,0,176,%d)` and `(0,126,176,96)` at `y=%d`;"
        % (chest_rows * 18 + 17, chest_rows * 18 + 17),
        "`gq` blits `gui/trap.png` at `(0,0,176,166)`. Titles: chest `Chest` `(8,6)`",
        "from `js.c()`, `Inventory` `(8,%d)` from `ix.c()`; dispenser `Dispenser`"
        % (chest_ysize - 96 + 2),
        "`(60,6)` constant and `Inventory` `(8,72)` from `ix.c()`. Nothing is drawn:",
        "there is no container text renderer in the viewer.",
        "",
        "## Provenance hashes",
        "",
        "```text",
        "jar                       %s" % manifest["jar_sha256"],
        "oracle source             %s" % manifest["oracle_source_sha256"],
        "oracle stdout             %s" % manifest["runtime_oracle"]["output_sha256"],
        "slots document            %s" % manifest["runtime_oracle"]["slots_sha256"],
        "screen document           %s" % manifest["runtime_oracle"]["screen_sha256"],
        "```",
        "",
        "## Resources",
        "",
        "```text",
    ]
    for name, record in manifest["resources"].items():
        lines.append("%s  sha256 %s  %d bytes  %dx%d  bit_depth %d  color_type %d"
                     % (name, record["sha256"], record["bytes"], record["width"],
                        record["height"], record["bit_depth"], record["color_type"]))
    lines += [
        "```",
        "",
        "## Not claimed",
        "",
        "- No pixel parity: texture content, blending and the hover highlight are not",
        "  compared. Titles are pinned anchors only and are not rendered.",
        "- Only a single 27-slot chest; double/large chests are out of scope.",
        "- Chest contents are in memory only: the viewer discards chunk TileEntities.",
        "- The dispenser rows are pinned for the F01 follow-up; no dispenser screen is",
        "  implemented here.",
        "- Pause/options screens (`oz`, `co`) are only pinned by class hash for F02.",
        "- Only the pinned client JAR is used; no server JAR and no sound assets.",
        "",
    ]
    return "\n".join(lines)


def check_fixtures(manifest, stdout):
    slots_bytes, screen_bytes, _, screen = parse_output(stdout)
    slots_path = FIXTURE / "slots.tsv"
    layout_path = FIXTURE / "layout.tsv"
    audit_path = FIXTURE / "audit.json"
    provenance_path = FIXTURE / "provenance.md"
    for path in (slots_path, layout_path, audit_path, provenance_path):
        if not path.is_file():
            raise ContainerUiError("missing fixture " + str(path))
    if slots_path.read_bytes() != slots_bytes:
        raise ContainerUiError("slots.tsv differs from the live capture")
    layout = build_layout(screen)
    if layout_path.read_bytes() != layout:
        raise ContainerUiError("layout.tsv differs from the pinned rows")
    parse_layout(layout)
    stored = json.loads(audit_path.read_text("ascii"))
    if set(stored) != set(manifest):
        raise ContainerUiError("audit.json field set differs")
    for key in manifest:
        if stored[key] != manifest[key]:
            raise ContainerUiError("audit.json differs at " + key)
    if provenance_path.read_bytes() != provenance_text(manifest).encode("ascii"):
        raise ContainerUiError("provenance.md differs from the manifest")
    return screen


def check_live(jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise ContainerUiError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    resource_records(jar)
    verify_bytecode(jar)
    stdout, _ = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout)
    screen = check_fixtures(manifest, stdout)
    return manifest, screen


def write_fixtures(jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise ContainerUiError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    resource_records(jar)
    verify_bytecode(jar)
    # live_capture returns only after two byte-identical JVM runs.
    stdout, _ = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout)
    slots_bytes, _, _, screen = parse_output(stdout)
    FIXTURE.mkdir(parents=True, exist_ok=True)
    (FIXTURE / "slots.tsv").write_bytes(slots_bytes)
    (FIXTURE / "layout.tsv").write_bytes(build_layout(screen))
    (FIXTURE / "audit.json").write_bytes(manifest_bytes(manifest))
    (FIXTURE / "provenance.md").write_bytes(provenance_text(manifest).encode("ascii"))
    check_fixtures(manifest, stdout)
    return manifest, screen


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", default=str(DEFAULT_JAR), help="pinned Beta 1.7.3 client JAR")
    parser.add_argument("--write", action="store_true",
                        help="capture fixtures once after two identical JVM runs")
    parser.add_argument("--timeout", type=float, default=JVM_TIMEOUT,
                        help="per-JVM timeout in seconds")
    args = parser.parse_args(argv)
    try:
        manifest, screen = (write_fixtures if args.write else check_live)(jar=args.jar,
                                                                         timeout=args.timeout)
        print("PASS: %d chest slots, %d dispenser slots, %d screens; two identical JVM runs"
              % (CHEST_CONTAINER_SLOTS, DISPENSER_CONTAINER_SLOTS, len(screen)))
        print("slots.tsv   " + manifest["runtime_oracle"]["slots_sha256"])
        print("layout.tsv  " + sha256(build_layout(screen)))
        print("audit.json  " + sha256(manifest_bytes(manifest)))
        return 0
    except (ContainerUiError, OSError, ValueError, subprocess.TimeoutExpired,
            zipfile.BadZipFile, json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
