#!/usr/bin/env python3
"""PRESENT-010-C01 native dispenser-GUI audit: strict pins and fixtures.

The reference is the pinned Beta 1.7.3 client JAR driven by
``tools/oracle/src/DispenserGuiOracle.java``: the real ``sh`` container and
``gq`` screen run over a real ``az`` dispenser tile and a real ``ix`` player
inventory; clicks and the close-with-cursor path execute the real
``dw.a(IIZLgs)`` / ``dw.a(Lgs)`` bytecode. Every slot row, screen dimension and
behavior row in the fixtures comes from those native objects.

``layout.tsv`` draw and title rows are bytecode-derived (they need GL/font
state at runtime): they are recomputed from the pinned ``gq.a(F)V`` and
``gq.k()V`` constants. The verifier also requires every pinned
``javap -p -s -c`` evidence snippet and method descriptor, compiles and runs
the oracle twice (60 s timeout, byte-identical stdout required), parses all
three TSV documents strictly, recomputes the 45 slot formulas from the
bytecode-derived constants and rejects mutated fixtures.

It only reads the pinned JAR, the oracle source and
tests/fixtures/dispenser_gui/; it never reads or writes a world or save.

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
ORACLE = ROOT / "tools/oracle/src/DispenserGuiOracle.java"
FIXTURE = ROOT / "tests/fixtures/dispenser_gui"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

#: Dispenser GUI classes and the shared dependencies whose bytecode is pinned.
CLASS_HASHES = {
    "gq": "29ab76f63967d6bc841a2cdc300d89ce1d30e5f9f8a2d0c4b2609623b7dddf64",
    "sh": "47d00202581e8c7754d79c201e9ef4c364ff2a9bc3f067d1b2902d697b987489",
    "az": "9422f2c0dd54fb29b1052f1d048426296a634fa051bc4a8bd750ce5815420eb5",
    "id": "934c3e5664d2113ab02b57ff73560bac66ff65fd5620f3754db69cffbe72792c",
    "da": "55349b76fb6119d1ea841fb3488b19b387a32abae0b2ce94b5e11706cc4b6890",
    "dw": "6fed57e852ed35892c165d37bb0dfe6b8585a3c2aa70b791d9316868e93f0f47",
    "gp": "1c5ab56b12dc83efc81c2fb058bc28bff1b10e64e4435ba1a31f3e3ce756d7c3",
    "lw": "ef9be2c86ddf931dfe3754f25178902588513688442605b6a178418e8fd10a11",
    "ix": "03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009",
    "gs": "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202",
    "iz": "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6",
    "ob": "c367f0a0b4467234a3d30690106b2adde8ad74f7c80db285fefe1f75101c3147",
    "dc": "87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493",
    "sj": "c1bec862504ca9b390810ac6eb4e3401032614bf24560757ffb11533ddb66ad3",
    "ji": "12e7e22d5555a4bc0d433a7c2203ace664c3fdae6e73dc2ae736ee4da6a7b86a",
    "ub": "b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670",
    "xq": "8b01667ccb849354193a77967360d08df120f79fed979dc23efdce6a98fc03cf",
    "Minecraft": "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3",
}
CLASS_NAMES = tuple(CLASS_HASHES)
SOURCE_FILE = "SourceFile"

#: The one resource the dispenser panel blits, verified from the archive.
RESOURCES = {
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

METHOD_DESCRIPTORS = {
    "gq_init": ("gq", "<init>", "(Lix;Laz;)V"),
    "gq_panel": ("gq", "a", "(F)V"),
    "gq_title": ("gq", "k", "()V"),
    "sh_init": ("sh", "<init>", "(Llw;Laz;)V"),
    "sh_interact": ("sh", "b", "(Lgs;)Z"),
    "id_init": ("id", "<init>", "(Ldw;)V"),
    "id_draw": ("id", "a", "(IIF)V"),
    "id_panel": ("id", "a", "(F)V"),
    "id_slot_hit": ("id", "a", "(Lgp;II)Z"),
    "id_click": ("id", "a", "(III)V"),
    "id_key": ("id", "a", "(CI)V"),
    "dw_add_slot": ("dw", "a", "(Lgp;)V"),
    "dw_click": ("dw", "a", "(IIZLgs;)Liz;"),
    "dw_close": ("dw", "a", "(Lgs;)V"),
    "lw_size": ("lw", "a", "()I"),
    "lw_title": ("lw", "c", "()Ljava/lang/String;"),
    "ix_cursor_get": ("ix", "i", "()Liz;"),
    "ix_cursor_set": ("ix", "b", "(Liz;)V"),
    "az_size": ("az", "a", "()I"),
    "az_title": ("az", "c", "()Ljava/lang/String;"),
    "ob_close": ("ob", "a", "(ILgs;)V"),
    "dc_open": ("dc", "a", "(Laz;)V"),
    "xq_use": ("xq", "a", "(Lfd;IIILgs;)Z"),
    "ub_blit": ("ub", "b", "(IIIIII)V"),
}

#: Exact instruction windows (javap -p -s -c, offsets stripped) that establish
#: every constant used by the slot/layout formulas and the reviewed behavior.
EVIDENCE = {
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
    "id_click_outside": ("id",
        "sipush -999 istore 8 iload 8 iconst_m1 if_icmpeq 183 iload 8 sipush -999 if_icmpeq 150"),
    "id_click_shift": ("id",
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
    "id_on_close": ("id",
        "aload_0 getfield #38 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #46 // Field net/minecraft/client/Minecraft.c:Lob; aload_0 "
        "getfield #43 // Field j:Ldw; getfield #33 // Field dw.f:I aload_0 "
        "getfield #38 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #47 // Field net/minecraft/client/Minecraft.h:Ldc; "
        "invokevirtual #84 // Method ob.a:(ILgs;)V"),
    "sh_dispenser_slots": ("sh",
        "bipush 62 iload 4 bipush 18 imul iadd bipush 17 iload_3 bipush 18 imul iadd "
        "invokespecial #8 // Method gp.\"<init>\":(Llw;III)V"),
    "sh_player_slots": ("sh",
        "bipush 9 iadd bipush 8 iload 4 bipush 18 imul iadd bipush 84 iload_3 bipush 18 imul iadd "
        "invokespecial #8 // Method gp.\"<init>\":(Llw;III)V"),
    "sh_hotbar_slots": ("sh",
        "bipush 8 iload_3 bipush 18 imul iadd sipush 142 invokespecial #8 // Method gp.\"<init>\":(Llw;III)V"),
    "sh_interact": ("sh",
        "getfield #5 // Field a:Laz; aload_1 invokevirtual #6 // Method az.a_:(Lgs;)Z ireturn"),
    "az_size": ("az",
        "public int a(); descriptor: ()I Code: bipush 9 ireturn"),
    "az_title": ("az",
        "public java.lang.String c(); descriptor: ()Ljava/lang/String; Code: ldc #3 // String Trap areturn"),
    "dw_slot_list": ("dw",
        "public java.util.List e; descriptor: Ljava/util/List;"),
    "dw_close_drop": ("dw",
        "aload_1 getfield #18 // Field gs.c:Lix; astore_2 aload_2 invokevirtual #34 // Method ix.i:()Liz; "
        "ifnull 25 aload_1 aload_2 invokevirtual #34 // Method ix.i:()Liz; "
        "invokevirtual #32 // Method gs.a:(Liz;)V aload_2 aconst_null "
        "invokevirtual #33 // Method ix.b:(Liz;)V"),
    "ob_close_container": ("ob",
        "aload_2 getfield #16 // Field gs.e:Ldw; aload_2 invokevirtual #30 // Method dw.a:(Lgs;)V "
        "aload_2 aload_2 getfield #15 // Field gs.d:Ldw; putfield #16 // Field gs.e:Ldw;"),
    "ix_cursor_get": ("ix",
        "public iz i(); descriptor: ()Liz; Code: aload_0 getfield #22 // Field f:Liz; areturn"),
    "ix_cursor_set": ("ix",
        "public void b(iz); descriptor: (Liz;)V Code: aload_0 aload_1 putfield #22 // Field f:Liz; "
        "aload_0 getfield #20 // Field d:Lgs; aload_1 invokevirtual #29 // Method gs.b:(Liz;)V"),
    "xq_use": ("xq",
        "aload 5 aload 6 invokevirtual #77 // Method gs.a:(Laz;)V iconst_1 ireturn"),
    "dc_open_dispenser": ("dc",
        "new #20 // class gq dup aload_0 getfield #76 // Field c:Lix; aload_1 "
        "invokespecial #106 // Method gq.\"<init>\":(Lix;Laz;)V "
        "invokevirtual #122 // Method net/minecraft/client/Minecraft.a:(Lda;)V"),
    "dc_close": ("dc",
        "aload_0 invokespecial #113 // Method gs.r:()V aload_0 "
        "getfield #67 // Field b:Lnet/minecraft/client/Minecraft; aconst_null "
        "invokevirtual #122 // Method net/minecraft/client/Minecraft.a:(Lda;)V"),
    "minecraft_set_screen": ("Minecraft",
        "aload_0 getfield #316 // Field r:Lda; ifnull 25 aload_0 getfield #316 // Field r:Lda; "
        "invokevirtual #372 // Method da.h:()V"),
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
DISPENSER_SIZE = 9
PLAYER_SLOTS = 36
PLAYER_ROWS = 3
HOTBAR_SLOTS = 9
CONTAINER_SLOTS = DISPENSER_SIZE + PLAYER_SLOTS

DISPENSER_SLOT_X = 62
DISPENSER_SLOT_Y = 17
DISPENSER_MAIN_Y = 84
DISPENSER_HOTBAR_Y = 142
PLAYER_SLOT_X = 8

GUI_XSIZE = 176
GUI_YSIZE = 166
TRAP_TEXTURE = "gui/trap.png"
TITLE_X = 8
TITLE_Y = 6
PLAYER_TITLE_DY = -96 + 2

SCENARIOS = (
    "left_move",
    "right_split",
    "merge",
    "left_swap",
    "right_swap",
    "full_stack",
    "tool_move",
    "main_slot_mapping",
    "outside_drop",
    "close_drop",
)

SLOTS_HEADER = "#DISPENSER_GUI_SLOTS 1 " + JAR_SHA256
SLOTS_ROW_HEADER = "#row container slot x y"
LAYOUT_HEADER = "#DISPENSER_GUI_LAYOUT 1 " + JAR_SHA256
SCREEN_ROW_HEADER = "#row screen xsize ysize allow_user_input"
DRAW_ROW_HEADER = "#row draw texture u v w h dx dy"
TITLE_ROW_HEADER = "#row title text x y source"
BEHAVIOR_HEADER = "#DISPENSER_GUI_BEHAVIOR 1 " + JAR_SHA256
BEHAVIOR_ROW_HEADER = "#row scenario cursor dispenser player dropped drop_calls"
TILE_HEADER = "#DISPENSER_GUI_TILE 1 " + JAR_SHA256
TILE_ROW_HEADER = "#row tile size title"

CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
TITLE_TEXT = re.compile(r"[ -~]{1,100}")
TITLE_SOURCES = ("constant", "player_name")
STACK = re.compile(r"([1-9][0-9]{0,4}):([0-9]{1,3}):([1-9][0-9]{0,4})")

MAX_BYTES = 16 * 1024 * 1024
JVM_TIMEOUT = 60
COMPILE_TIMEOUT = 180
JAVAP_TIMEOUT = 30

VERIFIER_COMMAND = "python3 tools/oracle/dispenser_gui_audit.py --jar " + JAR_SOURCE
CAPTURE_COMMAND = VERIFIER_COMMAND + " --write"
ORACLE_COMMAND = ("java -cp <compiled-classes>:" + JAR_SOURCE
                  + " DispenserGuiOracle " + JAR_SOURCE)


class DispenserGuiError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


# ------------------------------------------------------------------ JAR / classes / resources

def class_entry(name):
    return "net/minecraft/client/Minecraft.class" if name == "Minecraft" else name + ".class"


def pinned_jar(path):
    path = Path(path)
    if not path.is_file():
        raise DispenserGuiError("missing pinned client JAR")
    data = path.read_bytes()
    if len(data) != JAR_SIZE:
        raise DispenserGuiError("wrong client JAR size")
    if sha256(data) != JAR_SHA256:
        raise DispenserGuiError("wrong client JAR SHA-256")
    return path.resolve()


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(class_entry(name))) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as error:
        raise DispenserGuiError("cannot verify pinned JAR class entries: %s" % error) from error


def verify_classes(jar):
    found = class_hashes(jar)
    if found != CLASS_HASHES:
        wrong = sorted(name for name in CLASS_HASHES if found.get(name) != CLASS_HASHES[name])
        raise DispenserGuiError("pinned class SHA-256 mismatch: " + ",".join(wrong))
    return found


def resource_records(jar):
    records = {}
    try:
        with zipfile.ZipFile(jar) as archive:
            for name in RESOURCES:
                info = archive.getinfo(name)
                data = archive.read(name)
                if data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
                    raise DispenserGuiError(name + " has invalid PNG signature/IHDR")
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
        raise DispenserGuiError("pinned client JAR is missing a resource: %s" % error) from error
    if records != RESOURCES:
        for name in RESOURCES:
            if records.get(name) != RESOURCES[name]:
                raise DispenserGuiError("resource hash/size/dimensions differ: " + name)
    return records


def _constant_pool(data):
    if data[:4] != b"\xca\xfe\xba\xbe":
        raise DispenserGuiError("class file magic mismatch")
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
            raise DispenserGuiError("unsupported class constant pool tag %d" % tag)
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
        raise DispenserGuiError("missing oracle source: " + str(ORACLE))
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
        raise DispenserGuiError("javap unavailable")
    wanted = sorted(classes or {name for name, _ in EVIDENCE.values()} |
                    {entry[0] for entry in METHOD_DESCRIPTORS.values()})
    outputs = {}
    for class_name in wanted:
        native_name = ("net.minecraft.client.Minecraft"
                       if class_name == "Minecraft" else class_name)
        result = subprocess.run(
            [javap, "-classpath", str(jar), "-p", "-s", "-c", native_name],
            capture_output=True, text=True, timeout=JAVAP_TIMEOUT, check=False)
        if result.returncode:
            raise DispenserGuiError("javap rejected native class %s: %s"
                                    % (class_name, result.stderr.strip()[:1000]))
        outputs[class_name] = result.stdout
    return outputs


def verify_bytecode(jar):
    outputs = javap_outputs(jar)
    normalized = {name: normalise_javap(text) for name, text in outputs.items()}
    for label, (class_name, snippet) in EVIDENCE.items():
        needle = " ".join(snippet.split())
        if needle not in normalized[class_name]:
            raise DispenserGuiError("native bytecode evidence not found: " + label)
    for label, (class_name, name, descriptor) in METHOD_DESCRIPTORS.items():
        if (name, descriptor) not in parsed_methods(outputs[class_name], class_name):
            raise DispenserGuiError("native method descriptor missing: %s %s%s"
                                    % (label, name, descriptor))
    return outputs


# ------------------------------------------------------------------ formulas

def slot_formula_rows():
    """The exact rows of the pinned sh constructor loops."""
    rows = []
    for row in range(3):
        for column in range(3):
            rows.append((column + row * 3,
                         DISPENSER_SLOT_X + column * SLOT_PITCH,
                         DISPENSER_SLOT_Y + row * SLOT_PITCH))
    for row in range(PLAYER_ROWS):
        for column in range(9):
            rows.append((DISPENSER_SIZE + column + row * 9,
                         PLAYER_SLOT_X + column * SLOT_PITCH,
                         DISPENSER_MAIN_Y + row * SLOT_PITCH))
    for column in range(HOTBAR_SLOTS):
        rows.append((DISPENSER_SIZE + PLAYER_ROWS * 9 + column,
                     PLAYER_SLOT_X + column * SLOT_PITCH, DISPENSER_HOTBAR_Y))
    return rows


def screen_rows():
    return [("screen", GUI_XSIZE, GUI_YSIZE, 0)]


def draw_rows():
    return [("draw", TRAP_TEXTURE, 0, 0, GUI_XSIZE, GUI_YSIZE, 0, 0)]


def title_rows():
    return [
        ("title", "Dispenser", 60, TITLE_Y, "constant"),
        ("title", "Inventory", TITLE_X, GUI_YSIZE + PLAYER_TITLE_DY, "player_name"),
    ]


def expected_layout_rows():
    return (screen_rows() +
            draw_rows() +
            title_rows())


# ------------------------------------------------------------------ strict TSV parsing

def _lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise DispenserGuiError(label + " must be nonempty and <=16MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise DispenserGuiError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise DispenserGuiError(label + " requires final LF")
    if "\r" in text:
        raise DispenserGuiError(label + " must use LF endings")
    return text[:-1].split("\n")


def _columns(row, count, context):
    parts = row.split("\t")
    if len(parts) != count:
        raise DispenserGuiError(context + ": wrong column count")
    return parts


def _int(text, context, lo, hi):
    if not CANONICAL_INT.fullmatch(text):
        raise DispenserGuiError(context + ": noncanonical integer %r" % text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise DispenserGuiError(context + ": integer outside domain")
    return value


def _header(rows, expected, label):
    if not rows or rows[0] != expected:
        raise DispenserGuiError(label + " header magic/version/JAR mismatch")


def parse_slots(data):
    rows = _lines(data, "slots TSV")
    _header(rows, SLOTS_HEADER, "slots TSV")
    if len(rows) < 2 or rows[1] != SLOTS_ROW_HEADER:
        raise DispenserGuiError("slots row header mismatch")
    body = rows[2:]
    if len(body) != CONTAINER_SLOTS:
        raise DispenserGuiError("slots TSV must have exactly %d rows" % CONTAINER_SLOTS)
    parsed = []
    for number, row in enumerate(body, 3):
        context = "slots row %d" % number
        parts = _columns(row, 4, context)
        if parts[0] != "dispenser":
            raise DispenserGuiError(context + ": unknown container %r" % parts[0][:40])
        slot = _int(parts[1], context, 0, CONTAINER_SLOTS - 1)
        x = _int(parts[2], context, 0, 10000)
        y = _int(parts[3], context, 0, 10000)
        if slot != len(parsed):
            raise DispenserGuiError(context + ": slot rows must be ordered 0..%d" % (CONTAINER_SLOTS - 1))
        parsed.append((slot, x, y))
    formula = slot_formula_rows()
    if parsed != formula:
        for index, (got, want) in enumerate(zip(parsed, formula)):
            if got != want:
                raise DispenserGuiError("slot row %d differs from the bytecode formula: %r != %r"
                                        % (index, got, want))
        raise DispenserGuiError("slot rows differ from the bytecode formula")
    return parsed


def parse_screen_document(data):
    rows = _lines(data, "screen TSV")
    _header(rows, LAYOUT_HEADER, "screen TSV")
    if len(rows) < 2 or rows[1] != SCREEN_ROW_HEADER:
        raise DispenserGuiError("screen row header mismatch")
    body = rows[2:]
    if len(body) != len(screen_rows()):
        raise DispenserGuiError("screen TSV must have exactly %d rows" % len(screen_rows()))
    parsed = []
    for number, row in enumerate(body, 3):
        context = "screen row %d" % number
        parts = _columns(row, 4, context)
        if parts[0] != "screen":
            raise DispenserGuiError(context + ": row prefix is not screen")
        values = tuple(_int(part, context, 0, 100000) for part in parts[1:3])
        allow = _int(parts[3], context, 0, 1)
        parsed.append(values + (allow,))
    expected = [row[1:] for row in screen_rows()]
    if parsed != expected:
        raise DispenserGuiError("screen row differs from the pinned bytecode formula")
    return parsed


def parse_layout(data):
    rows = _lines(data, "layout TSV")
    _header(rows, LAYOUT_HEADER, "layout TSV")
    expected_length = 2 + len(screen_rows()) + 1 + len(draw_rows()) + 1 + len(title_rows())
    if len(rows) != expected_length:
        raise DispenserGuiError("layout TSV has the wrong number of rows")
    position = 1
    if rows[position] != SCREEN_ROW_HEADER:
        raise DispenserGuiError("layout screen row header mismatch")
    position += 1
    screens = []
    for number in range(len(screen_rows())):
        context = "layout screen row %d" % (number + 1)
        parts = _columns(rows[position], 4, context)
        if parts[0] != "screen":
            raise DispenserGuiError(context + ": row prefix is not screen")
        values = tuple(_int(part, context, 0, 100000) for part in parts[1:4])
        allow = _int(parts[3], context, 0, 1)
        screens.append(values[:2] + (allow,))
        position += 1
    if rows[position] != DRAW_ROW_HEADER:
        raise DispenserGuiError("layout draw row header mismatch")
    position += 1
    draws = []
    for number in range(len(draw_rows())):
        context = "layout draw row %d" % (number + 1)
        parts = _columns(rows[position], 8, context)
        if parts[0] != "draw":
            raise DispenserGuiError(context + ": malformed draw row")
        if parts[1] != TRAP_TEXTURE:
            raise DispenserGuiError(context + ": unknown texture")
        values = tuple(_int(part, context, 0, 100000) for part in parts[2:])
        key = (parts[1], values[0], values[1])
        if key in {(row[0], row[1], row[2]) for row in draws}:
            raise DispenserGuiError(context + ": duplicate draw row")
        draws.append((parts[1],) + values)
        position += 1
    if rows[position] != TITLE_ROW_HEADER:
        raise DispenserGuiError("layout title row header mismatch")
    position += 1
    titles = []
    for number in range(len(title_rows())):
        context = "layout title row %d" % (number + 1)
        parts = _columns(rows[position], 5, context)
        if parts[0] != "title":
            raise DispenserGuiError(context + ": malformed title row")
        if not TITLE_TEXT.fullmatch(parts[1]):
            raise DispenserGuiError(context + ": malformed title text")
        x = _int(parts[2], context, -100000, 100000)
        y = _int(parts[3], context, -100000, 100000)
        if parts[4] not in TITLE_SOURCES:
            raise DispenserGuiError(context + ": unknown title source")
        key = (parts[1],)
        if key in {(row[0],) for row in titles}:
            raise DispenserGuiError(context + ": duplicate title row")
        titles.append((parts[1], x, y, parts[4]))
        position += 1
    expected = expected_layout_rows()
    actual = ([("screen",) + row for row in screens] +
              [("draw",) + row for row in draws] +
              [("title",) + row for row in titles])
    if actual != expected:
        for number, (got, want) in enumerate(zip(actual, expected)):
            if got != want:
                raise DispenserGuiError("layout row %d differs from the pinned bytecode: %r != %r"
                                        % (number + 1, got, want))
        raise DispenserGuiError("layout rows differ from the pinned bytecode")
    return actual


def _stack_list(text, count, context):
    if text == "-":
        return [None] * count
    parts = text.split(",")
    if len(parts) != count:
        raise DispenserGuiError(context + ": wrong stack count")
    stacks = []
    for index, part in enumerate(parts):
        if part == "-":
            stacks.append(None)
            continue
        match = STACK.fullmatch(part)
        if not match:
            raise DispenserGuiError(context + ": malformed stack %r" % part[:40])
        item_count, damage, item_id = (int(value) for value in match.groups())
        if item_count > 127 or damage > 65535:
            raise DispenserGuiError(context + ": stack outside domain")
        stacks.append((item_id, item_count, damage))
    return stacks


def parse_behavior(data):
    rows = _lines(data, "behavior TSV")
    _header(rows, BEHAVIOR_HEADER, "behavior TSV")
    if len(rows) < 2 or rows[1] != BEHAVIOR_ROW_HEADER:
        raise DispenserGuiError("behavior row header mismatch")
    body = rows[2:]
    if len(body) != len(SCENARIOS):
        raise DispenserGuiError("behavior TSV must have exactly %d rows" % len(SCENARIOS))
    parsed = []
    for number, row in enumerate(body, 3):
        context = "behavior row %d" % number
        parts = _columns(row, 6, context)
        name = parts[0]
        if name != SCENARIOS[number - 3]:
            raise DispenserGuiError(context + ": unexpected scenario %r" % name[:40])
        cursor = _stack_list(parts[1], 1, context)[0]
        dispenser = _stack_list(parts[2], DISPENSER_SIZE, context)
        player = _stack_list(parts[3], PLAYER_SLOTS, context)
        dropped = _stack_list(parts[4], 1, context)[0]
        drop_calls = _int(parts[5], context, 0, 100)
        parsed.append((name, cursor, dispenser, player, dropped, drop_calls))
    by_name = {row[0]: row for row in parsed}
    left = by_name["left_move"]
    if left[1] is not None or any(left[2]) or left[3][0] is None:
        raise DispenserGuiError("left_move does not move a dispenser stack to the player hotbar")
    full = by_name["full_stack"]
    if full[3][0][1] != 64 or full[1][1] != 20 or full[2][0] is not None:
        raise DispenserGuiError("full_stack does not keep the overfull cursor")
    outside = by_name["outside_drop"]
    if outside[1] is not None or outside[5] != 2:
        raise DispenserGuiError("outside_drop does not drop twice and clear the cursor")
    close = by_name["close_drop"]
    if close[1] is not None or close[4] is None or close[5] != 1:
        raise DispenserGuiError("close_drop does not drop the cursor exactly once")
    return parsed


def parse_tile(data):
    rows = _lines(data, "tile TSV")
    _header(rows, TILE_HEADER, "tile TSV")
    if len(rows) != 3 or rows[1] != TILE_ROW_HEADER:
        raise DispenserGuiError("tile TSV shape mismatch")
    parts = _columns(rows[2], 3, "tile row")
    size = _int(parts[1], "tile row", 0, 1000)
    if parts[0] != "az" or size != DISPENSER_SIZE or parts[2] != "Trap":
        raise DispenserGuiError("tile row differs from the native az facts")
    return (parts[0], size, parts[2])


def split_output(data):
    """Split oracle stdout into the four documents, byte exactly."""
    markers = [SLOTS_HEADER, LAYOUT_HEADER, BEHAVIOR_HEADER, TILE_HEADER]
    positions = []
    for marker in markers:
        encoded = marker.encode("ascii")
        first = data.find(encoded)
        if first < 0 or data.find(encoded, first + 1) >= 0:
            raise DispenserGuiError("output must contain exactly one %r header" % marker[:24])
        positions.append(first)
    if positions != sorted(positions) or positions[0] != 0:
        raise DispenserGuiError("output documents are out of order")
    documents = []
    for index, start in enumerate(positions):
        end = positions[index + 1] if index + 1 < len(positions) else len(data)
        documents.append(data[start:end])
    return tuple(documents)


def parse_output(data):
    slots_bytes, screen_bytes, behavior_bytes, tile_bytes = split_output(data)
    return {
        "slots_bytes": slots_bytes,
        "screen_bytes": screen_bytes,
        "behavior_bytes": behavior_bytes,
        "tile_bytes": tile_bytes,
        "slots": parse_slots(slots_bytes),
        "screen": parse_screen_document(screen_bytes),
        "behavior": parse_behavior(behavior_bytes),
        "tile": parse_tile(tile_bytes),
    }


def layout_lines():
    lines = [LAYOUT_HEADER]
    lines.append(SCREEN_ROW_HEADER)
    lines.extend("\t".join(str(value) for value in row) for row in screen_rows())
    lines.append(DRAW_ROW_HEADER)
    lines.extend("\t".join(str(value) for value in row) for row in draw_rows())
    lines.append(TITLE_ROW_HEADER)
    lines.extend("\t".join(str(value) for value in row) for row in title_rows())
    return lines


def build_layout():
    return ("\n".join(layout_lines()) + "\n").encode("ascii")


# ------------------------------------------------------------------ live capture

def _compile(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise DispenserGuiError("javac unavailable")
    source = source_bytes()
    if not source:
        raise DispenserGuiError("empty oracle source")
    result = subprocess.run(
        [javac, "-encoding", "UTF-8", "-cp", str(jar), "-d", str(classes), str(ORACLE)],
        capture_output=True, check=False, timeout=COMPILE_TIMEOUT)
    if result.returncode:
        raise DispenserGuiError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def _run_jvm(jar, classes, timeout=JVM_TIMEOUT):
    java = shutil.which("java")
    if java is None:
        raise DispenserGuiError("java unavailable")
    command = [java, "-XX:-UsePerfData", "-Xmx256m", "-cp",
               os.pathsep.join((str(classes), str(jar))), "DispenserGuiOracle", str(jar)]
    return subprocess.run(command, capture_output=True, check=False, timeout=timeout)


def _require_clean(result, label):
    if result.returncode != 0:
        raise DispenserGuiError(label + " failed: " + result.stderr.decode("utf-8", "replace")[:3000])
    if result.stderr:
        raise DispenserGuiError(label + " wrote to stderr: "
                                + result.stderr.decode("utf-8", "replace")[:1000])
    if not result.stdout:
        raise DispenserGuiError(label + " produced no output")


def live_capture(jar, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar)
    verify_classes(jar)
    with tempfile.TemporaryDirectory(prefix="dispenser-gui-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        _compile(jar, classes)
        first = _run_jvm(jar, classes, timeout)
        second = _run_jvm(jar, classes, timeout)
        if first.stdout != second.stdout:
            raise DispenserGuiError("two JVM runs produced different stdout")
        if first.stderr != second.stderr:
            raise DispenserGuiError("two JVM runs produced different stderr")
        _require_clean(first, "dispenser GUI oracle")
        _require_clean(second, "dispenser GUI oracle")
        return first.stdout, first.stderr


# ------------------------------------------------------------------ manifest

def jar_source(jar):
    if Path(jar).resolve() == DEFAULT_JAR.resolve():
        return JAR_SOURCE
    return str(Path(jar).resolve())


def behavior_records():
    return {
        "container_slots": CONTAINER_SLOTS,
        "container_slot_sources": "sh: 9 dispenser + 27 player main + 9 hotbar",
        "screen": {
            "xsize": GUI_XSIZE,
            "ysize": GUI_YSIZE,
            "allow_user_input": 0,
            "note": "gq has no chest-row field; the panel is 176x166",
        },
        "slot_hitbox": {"width": 18, "height": 18, "offset": -1,
                        "note": "[slot.b-1,slot.b+17) x [slot.c-1,slot.c+17), 16px icon rect is not the hitbox"},
        "hover_fill_argb": "80FFFFFF",
        "outside_panel_slot": -999,
        "empty_slot": -1,
        "shift_keys": [42, 54],
        "close_keys": "key 1 (Escape) or kv.r.b (inventory binding) through dc.r()",
        "pause": "id.c() returns false: a container screen does not pause the game",
        "open_path": "xq.a(fd,III,gs) -> gs.a(az) -> dc.a(az): new gq(inventory, tile) -> Minecraft.a(screen)",
        "close_path": "id.h() -> ob.a(windowId, player) -> dw.a(player): drop cursor via gs.a(iz), clear ix cursor; dc.r() -> gs.r() + Minecraft.a(null)",
        "cursor_stack": "ix field f via ix.i()/ix.b(iz); native close drops it into the world (viewer returns it to the inventory instead)",
        "click_merge_limit": "iz.f(): a merge caps at the item max stack (64 for blocks)",
        "tile_title": "az.c() returns Trap (the tile name); the GUI title is gq.k()'s constant Dispenser",
        "player_title_source": "ix.c() returns the constant Inventory",
    }


def slot_formula_record():
    return {
        "container_size": DISPENSER_SIZE,
        "pitch": SLOT_PITCH,
        "dispenser": "index=col+row*3; x=62+col*18; y=17+row*18",
        "player_main": "index=9+col+row*9; x=8+col*18; y=84+row*18",
        "hotbar": "index=36+col; x=8+col*18; y=142",
    }


def build_manifest(jar, stdout):
    documents = parse_output(stdout)
    return {
        "schema_version": 1,
        "suite": "dispenser_gui",
        "task": "PRESENT-010-C01",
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
            "screens": [list(row[1:]) for row in screen_rows()],
            "draws": [list(row) for row in draw_rows()],
            "titles": [list(row) for row in title_rows()],
        },
        "behavior_rows": [json.loads(json.dumps(row)) for row in documents["behavior"]],
        "tile_row": list(documents["tile"]),
        "runtime_oracle": {
            "command": ORACLE_COMMAND,
            "runs": 2,
            "outputs_identical": True,
            "timeout_seconds": JVM_TIMEOUT,
            "rows": {
                "slots": CONTAINER_SLOTS,
                "layout": len(expected_layout_rows()),
                "behavior": len(SCENARIOS),
            },
            "output_sha256": sha256(stdout),
            "slots_sha256": sha256(documents["slots_bytes"]),
            "layout_sha256": sha256(build_layout()),
            "behavior_sha256": sha256(documents["behavior_bytes"]),
        },
        "oracle_source_sha256": sha256(source_bytes()),
        "verifier_command": VERIFIER_COMMAND,
        "capture_command": CAPTURE_COMMAND,
    }


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


def provenance_text(manifest):
    return "\n".join([
        "# Dispenser GUI native fixtures (PRESENT-010-C01)",
        "",
        "Native capture of the original Beta 1.7.3 dispenser screen `gq` and",
        "container `sh`, driven by `tools/oracle/src/DispenserGuiOracle.java`.",
        "The oracle constructs the real `sh` over a real `ix` player inventory and",
        "a real `az` dispenser tile, the real `gq` over the same objects, and runs",
        "the real `dw.a(IIZLgs)` click and `dw.a(Lgs)` close bytecode. The player is",
        "an `Unsafe`-allocated `gs` stub whose drop callback is recorded; no window,",
        "GL context, `Minecraft` instance or world is created.",
        "",
        "Pinned client JAR SHA-256: `%s` (size %d)." % (manifest["jar_sha256"], manifest["jar_size"]),
        "No server JAR, world or save is read or written.",
        "",
        "## slots.tsv",
        "",
        "45 rows from the reflected `dw.e` list of the real `sh` container",
        "(`gp.a` index, `gp.b` x, `gp.c` y): 9 dispenser slots at `(62+18c,17+18r)`,",
        "27 player main slots at `(8+18c,84+18r)` and 9 hotbar slots at",
        "`(8+18c,142)`. The verifier recomputes every row from the pinned",
        "constructor constants and rejects any row that differs from either the",
        "live oracle or that formula.",
        "",
        "## layout.tsv",
        "",
        "Screen row is a reflected runtime value: `gq 176x166 allow_user_input=0`",
        "(`gq` inherits the `da` default `f`). Draw and title rows are",
        "bytecode-derived, not executed: `gq` blits `gui/trap.png` at",
        "`(0,0,176,166)`; titles `Dispenser` `(60,6)` (constant) and `Inventory`",
        "`(8,72)` (`i - 96 + 2` from `ix.c()`). Nothing is drawn: there is no",
        "container text renderer in the viewer.",
        "",
        "## behavior.tsv",
        "",
        "Ten scenarios over the real container and inventory. Each row records",
        "the cursor (`ix.i()`), the 9 dispenser stacks, the 36 player stacks and",
        "the recorded `gs.a(iz)` drops. `close_drop` proves the native close",
        "policy: `dw.a(gs)` drops the cursor into the world and clears it. The",
        "viewer replaces that with a no-loss return to the inventory.",
        "",
        "## Provenance hashes",
        "",
        "```text",
        "jar                       %s" % manifest["jar_sha256"],
        "oracle source             %s" % manifest["oracle_source_sha256"],
        "oracle stdout             %s" % manifest["runtime_oracle"]["output_sha256"],
        "slots document            %s" % manifest["runtime_oracle"]["slots_sha256"],
        "layout document           %s" % manifest["runtime_oracle"]["layout_sha256"],
        "behavior document         %s" % manifest["runtime_oracle"]["behavior_sha256"],
        "```",
        "",
        "## Resources",
        "",
        "```text",
        "%s  sha256 %s  %d bytes  %dx%d  bit_depth %d  color_type %d"
        % ("gui/trap.png", manifest["resources"]["gui/trap.png"]["sha256"],
           manifest["resources"]["gui/trap.png"]["bytes"],
           manifest["resources"]["gui/trap.png"]["width"],
           manifest["resources"]["gui/trap.png"]["height"],
           manifest["resources"]["gui/trap.png"]["bit_depth"],
           manifest["resources"]["gui/trap.png"]["color_type"]),
        "```",
        "",
        "## Not claimed",
        "",
        "- No pixel parity: texture content, blending and the hover highlight are not",
        "  compared. Titles are pinned anchors only and are not rendered.",
        "- No dispenser firing parity and no world tile entity: the 9 slots are the",
        "  in-memory `dispenser_items` side table of the redstone runtime.",
        "- `sh.b(gs)` is pinned by bytecode only: the real distance check needs a",
        "  world, which this headless oracle does not create.",
        "- Only the pinned client JAR is used; no server JAR and no sound assets.",
        "",
    ])


def check_fixtures(manifest, stdout):
    documents = parse_output(stdout)
    slots_path = FIXTURE / "slots.tsv"
    layout_path = FIXTURE / "layout.tsv"
    behavior_path = FIXTURE / "behavior.tsv"
    for path in (slots_path, layout_path, behavior_path):
        if not path.is_file():
            raise DispenserGuiError("missing fixture " + str(path))
    if slots_path.read_bytes() != documents["slots_bytes"]:
        raise DispenserGuiError("slots.tsv differs from the live capture")
    if layout_path.read_bytes() != build_layout():
        raise DispenserGuiError("layout.tsv differs from the pinned rows")
    parse_layout(layout_path.read_bytes())
    if behavior_path.read_bytes() != documents["behavior_bytes"]:
        raise DispenserGuiError("behavior.tsv differs from the live capture")
    audit_path = FIXTURE / "audit.json"
    provenance_path = FIXTURE / "provenance.md"
    for path in (audit_path, provenance_path):
        if not path.is_file():
            raise DispenserGuiError("missing fixture " + str(path))
    stored = json.loads(audit_path.read_text("ascii"))
    if set(stored) != set(manifest):
        raise DispenserGuiError("audit.json field set differs")
    for key in manifest:
        if stored[key] != manifest[key]:
            raise DispenserGuiError("audit.json differs at " + key)
    if provenance_path.read_bytes() != provenance_text(manifest).encode("ascii"):
        raise DispenserGuiError("provenance.md differs from the manifest")
    return documents


def check_live(jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise DispenserGuiError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    resource_records(jar)
    verify_bytecode(jar)
    stdout, _ = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout)
    documents = check_fixtures(manifest, stdout)
    return manifest, documents


def write_fixtures(jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise DispenserGuiError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    resource_records(jar)
    verify_bytecode(jar)
    # live_capture returns only after two byte-identical JVM runs.
    stdout, _ = live_capture(jar, timeout)
    manifest = build_manifest(jar, stdout)
    documents = parse_output(stdout)
    FIXTURE.mkdir(parents=True, exist_ok=True)
    (FIXTURE / "slots.tsv").write_bytes(documents["slots_bytes"])
    (FIXTURE / "layout.tsv").write_bytes(build_layout())
    (FIXTURE / "behavior.tsv").write_bytes(documents["behavior_bytes"])
    (FIXTURE / "audit.json").write_bytes(manifest_bytes(manifest))
    (FIXTURE / "provenance.md").write_bytes(provenance_text(manifest).encode("ascii"))
    check_fixtures(manifest, stdout)
    return manifest, documents


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", default=str(DEFAULT_JAR), help="pinned Beta 1.7.3 client JAR")
    parser.add_argument("--write", action="store_true",
                        help="capture fixtures once after two identical JVM runs")
    parser.add_argument("--timeout", type=float, default=JVM_TIMEOUT,
                        help="per-JVM timeout in seconds")
    args = parser.parse_args(argv)
    try:
        manifest, documents = (write_fixtures if args.write else check_live)(
            jar=args.jar, timeout=args.timeout)
        print("PASS: %d dispenser slots, %d layout rows, %d behavior scenarios; "
              "two identical JVM runs"
              % (CONTAINER_SLOTS, len(expected_layout_rows()), len(SCENARIOS)))
        print("slots.tsv     " + manifest["runtime_oracle"]["slots_sha256"])
        print("layout.tsv    " + manifest["runtime_oracle"]["layout_sha256"])
        print("behavior.tsv  " + manifest["runtime_oracle"]["behavior_sha256"])
        print("audit.json    " + sha256(manifest_bytes(manifest)))
        return 0
    except (DispenserGuiError, OSError, ValueError, subprocess.TimeoutExpired,
            zipfile.BadZipFile, json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
