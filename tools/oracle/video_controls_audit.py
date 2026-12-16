#!/usr/bin/env python3
"""PRESENT-012-C01 native Video Settings and Controls audit.

The reference is the pinned Beta 1.7.3 client JAR.  Unlike the runtime
``client_ui`` oracle, this audit is bytecode-only: it disassembles the pinned
classes with ``javap``, derives the widget order, kinds, labels, key bindings,
options.txt field set and geometry from the real instruction windows, and
checks the committed TSV documents against that derivation.  No oracle source
is compiled and no JVM is started; the pinned JAR is the oracle.

Verified native facts:

* ``nj`` (GuiVideoSettings) lays out the eight ``nj.l`` settings
  (GRAPHICS, RENDER_DISTANCE, AMBIENT_OCCLUSION, FRAMERATE_LIMIT, ANAGLYPH,
  VIEW_BOBBING, GUI_SCALE, ADVANCED_OPENGL) as ``ab`` buttons on a two-column
  grid plus Done 200.  Every click calls ``kv.a(ht, 1)`` (which itself saves
  through ``kv.b()``) and re-runs initGui; Done saves and reopens the parent.
* ``up`` (GuiControls) lays out one 70x20 ``ab`` per ``kv.w`` key binding with
  the action description drawn to the right, plus Done 200.  A click selects a
  binding (``l``), the next key press calls ``kv.a(index, keyCode)`` (which
  saves), and Done reopens the parent without saving.  There is no Reset
  widget in b1.7.3.
* ``kv`` writes the 15 scalar fields in a fixed order followed by the ten
  ``key_<qb.a>:<qb.b>`` lines.
* ``da.a(Minecraft, int, int)`` is the initGui entry: it clears the widget
  list, stores the scaled size and calls ``b()`` again.

The checker verifies JAR/class/resource hashes, requires every pinned
``javap`` evidence snippet and method descriptor, re-derives the tables from
the disassembly and rejects mutated fixtures.  It only reads the pinned JAR
and ``tests/fixtures/video_controls/``.

``--write`` captures the fixtures after the same verification.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fixtures/video_controls"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

#: Every class this audit disassembles or hashes.
CLASS_HASHES = {
    "nj": "5ce441179afad9c700c9be8d86028434137c4412abc66f4492874b9a9fb76bf1",
    "up": "481e40e519915877fc4c085579b0aa82a0201ce795faefb475f1b72ff3293b2d",
    "ht": "9ec64f7211d02d1add19a93f12dcd8a0d7927a4c0e67918acaf345ddd8a6ee9d",
    "kv": "fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102",
    "qb": "4c1524aeb93b82f91517c5ed5a3dcce02c1b110a9d65b3db7089cfc8a37cd7aa",
    "ke": "579a6c6f21a32752f3debc8d17f66abba9a7581f288f0e06603930ff7efef8d9",
    "ab": "b4b91aad80872be436a356cd57d7254bea9250349e53bb16fd14a3623eab7ced",
    "vz": "52eb7589330ff6cd492f16df54054201971e866e1033ccba63e3f634e1c72f6b",
    "da": "55349b76fb6119d1ea841fb3488b19b387a32abae0b2ce94b5e11706cc4b6890",
    "nh": "31a2a0650ae239f216faf7c26b45c94b3db07964b453a40baea6ee408ed3e9a4",
    "qq": "10c63e03905247af1fdc0fd6522e0069948a7735e87a2f8a5d0db65d3cbf03f1",
    "do": "c361dd8c809f5986c6d70a45c8e47a823d559316e5cc44228d4b9ee16f81bb41",
    "Minecraft": "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3",
}
CLASS_NAMES = tuple(CLASS_HASHES)
CLASS_ROLES = {
    "nj": "GuiVideoSettings",
    "up": "GuiControls",
    "ht": "settings enum",
    "kv": "GameSettings/options.txt",
    "qb": "KeyBinding",
    "ke": "GuiButton base",
    "ab": "GuiSmallButton/option button",
    "vz": "GuiSlider",
    "da": "GuiScreen",
    "nh": "I18n",
    "qq": "ScaledResolution",
    "do": "translation helper",
    "Minecraft": "window/display entry points",
}
JAVAP_NAMES = {"Minecraft": "net.minecraft.client.Minecraft"}

#: JAR resources the two screens read: translations for every label and the
#: widget texture.  Both are hashed and the translation values are pinned.
RESOURCE_HASHES = {
    "lang/en_US.lang": "15309f7acb72e9d08b81cf8ef0bfda31e127112cd506eea2e268a4348efeb68a",
    "gui/gui.png": "e223bea0b5004a3b5497607c6d529daf840396526a46eff75c299364cf9dc795",
}
LANG_KEYS = {
    "gui.done": "Done",
    "options.videoTitle": "Video Settings",
    "controls.title": "Controls",
    "options.graphics": "Graphics",
    "options.graphics.fancy": "Fancy",
    "options.graphics.fast": "Fast",
    "options.renderDistance": "Render Distance",
    "options.renderDistance.far": "Far",
    "options.renderDistance.normal": "Normal",
    "options.renderDistance.short": "Short",
    "options.renderDistance.tiny": "Tiny",
    "options.ao": "Smooth Lighting",
    "options.framerateLimit": "Performance",
    "performance.max": "Max FPS",
    "performance.balanced": "Balanced",
    "performance.powersaver": "Power saver",
    "options.anaglyph": "3D Anaglyph",
    "options.viewBobbing": "View Bobbing",
    "options.guiScale": "GUI Scale",
    "options.guiScale.auto": "Auto",
    "options.guiScale.small": "Small",
    "options.guiScale.normal": "Normal",
    "options.guiScale.large": "Large",
    "options.advancedOpengl": "Advanced OpenGL",
    "options.on": "ON",
    "options.off": "OFF",
    "key.forward": "Forward",
    "key.left": "Left",
    "key.back": "Back",
    "key.right": "Right",
    "key.jump": "Jump",
    "key.sneak": "Sneak",
    "key.drop": "Drop",
    "key.inventory": "Inventory",
    "key.chat": "Chat",
    "key.fog": "Toggle Fog",
}

#: Exact instruction windows (javap -p -s -c, offsets stripped and whitespace
#: collapsed) that establish every number, order and branch used below.
EVIDENCE = {
    "nj_ctor": ("nj",
        "public nj(da, kv); descriptor: (Lda;Lkv;)V Code: aload_0 "
        "invokespecial #41 // Method da.\"<init>\":()V aload_0 ldc #2 // String Video Settings "
        "putfield #30 // Field a:Ljava/lang/String; aload_0 aload_1 putfield #36 // Field i:Lda; "
        "aload_0 aload_2 putfield #37 // Field j:Lkv;"),
    "nj_settings": ("nj",
        "bipush 8 anewarray #7 // class ht dup iconst_0 getstatic #21 // Field ht.k:Lht; aastore "
        "dup iconst_1 getstatic #16 // Field ht.e:Lht; aastore "
        "dup iconst_2 getstatic #22 // Field ht.l:Lht; aastore "
        "dup iconst_3 getstatic #20 // Field ht.i:Lht; aastore"),
    "nj_settings_tail": ("nj",
        "dup iconst_4 getstatic #18 // Field ht.g:Lht; aastore "
        "dup iconst_5 getstatic #17 // Field ht.f:Lht; aastore "
        "dup bipush 6 getstatic #23 // Field ht.m:Lht; aastore "
        "dup bipush 7 getstatic #19 // Field ht.h:Lht; aastore "
        "putstatic #38 // Field l:[Lht;"),
    "nj_grid": ("nj",
        "iconst_2 idiv sipush 155 isub iload_2 iconst_2 irem sipush 160 imul iadd "
        "aload_0 getfield #33 // Field d:I bipush 6 idiv bipush 24 iload_2 iconst_1 ishr imul iadd"),
    "nj_button": ("nj", "ab.\"<init>\":(IIILht;Ljava/lang/String;)V"),
    "nj_slider_branch": ("nj", "invokevirtual #43 // Method ht.a:()Z ifne 116"),
    "nj_slider_ctor": ("nj",
        "vz.\"<init>\":(IIILht;Ljava/lang/String;F)V"),
    "nj_button_label": ("nj",
        "aload 6 invokevirtual #50 // Method kv.c:(Lht;)Ljava/lang/String; "
        "invokespecial #39 // Method ab.\"<init>\":(IIILht;Ljava/lang/String;)V"),
    "nj_click_button": ("nj",
        "bipush 100 if_icmpge 57 aload_1 instanceof #5 // class ab ifeq 57 "
        "aload_0 getfield #37 // Field j:Lkv; aload_1 checkcast #5 // class ab "
        "invokevirtual #40 // Method ab.a:()Lht; iconst_1 "
        "invokevirtual #48 // Method kv.a:(Lht;I)V aload_1 aload_0 getfield #37 // Field j:Lkv; "
        "aload_1 getfield #25 // Field ke.f:I invokestatic #44 // Method ht.a:(I)Lht; "
        "invokevirtual #50 // Method kv.c:(Lht;)Ljava/lang/String; "
        "putfield #24 // Field ke.e:Ljava/lang/String;"),
    "nj_done": ("nj",
        "aload_1 getfield #25 // Field ke.f:I sipush 200 if_icmpne 88 aload_0 "
        "getfield #31 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #29 // Field net/minecraft/client/Minecraft.z:Lkv; "
        "invokevirtual #49 // Method kv.b:()V aload_0 "
        "getfield #31 // Field b:Lnet/minecraft/client/Minecraft; "
        "aload_0 getfield #36 // Field i:Lda; "
        "invokevirtual #51 // Method net/minecraft/client/Minecraft.a:(Lda;)V"),
    "nj_reinit": ("nj",
        "new #14 // class qq dup aload_0 getfield #31 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #29 // Field net/minecraft/client/Minecraft.z:Lkv; aload_0 "
        "getfield #31 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #27 // Field net/minecraft/client/Minecraft.d:I aload_0 "
        "getfield #31 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #28 // Field net/minecraft/client/Minecraft.e:I "
        "invokespecial #57 // Method qq.\"<init>\":(Lkv;II)V"),
    "nj_draw_title": ("nj",
        "aload_0 getfield #35 // Field g:Lsj; aload_0 getfield #30 // Field a:Ljava/lang/String; "
        "aload_0 getfield #32 // Field c:I iconst_2 idiv bipush 20 ldc #1 // int 16777215"),
    "up_ctor": ("up",
        "aload_0 ldc #4 // String Controls putfield #19 // Field a:Ljava/lang/String; "
        "aload_0 iconst_m1 putfield #27 // Field l:I aload_0 aload_1 putfield #25 // Field i:Lda; "
        "aload_0 aload_2 putfield #26 // Field j:Lkv;"),
    "up_grid": ("up",
        "private int k(); descriptor: ()I Code: aload_0 getfield #21 // Field c:I "
        "iconst_2 idiv sipush 155 isub ireturn"),
    "up_buttons": ("up",
        "iload_3 iload_2 iload_3 iconst_2 irem sipush 160 imul iadd aload_0 "
        "getfield #22 // Field d:I bipush 6 idiv bipush 24 iload_3 iconst_1 ishr imul iadd "
        "bipush 70 bipush 20 aload_0 getfield #26 // Field j:Lkv; iload_3 "
        "invokevirtual #38 // Method kv.b:(I)Ljava/lang/String;"),
    "up_done": ("up",
        "sipush 200 aload_0 getfield #21 // Field c:I iconst_2 idiv bipush 100 isub "
        "aload_0 getfield #22 // Field d:I bipush 6 idiv sipush 168 iadd aload_1 "
        "ldc #6 // String gui.done"),
    "up_title": ("up",
        "aload_0 aload_1 ldc #5 // String controls.title "
        "invokevirtual #41 // Method nh.a:(Ljava/lang/String;)Ljava/lang/String; "
        "putfield #19 // Field a:Ljava/lang/String;"),
    "up_click_refresh": ("up",
        "iconst_0 istore_2 iload_2 aload_0 getfield #26 // Field j:Lkv; "
        "getfield #18 // Field kv.w:[Lqb; arraylength if_icmpge 44 aload_0 "
        "getfield #23 // Field e:Ljava/util/List; iload_2 "
        "invokeinterface #47, 2 // InterfaceMethod java/util/List.get:(I)Ljava/lang/Object; "
        "checkcast #11 // class ke aload_0 getfield #26 // Field j:Lkv; iload_2 "
        "invokevirtual #38 // Method kv.b:(I)Ljava/lang/String; "
        "putfield #16 // Field ke.e:Ljava/lang/String;"),
    "up_click_done": ("up",
        "sipush 200 if_icmpne 68 aload_0 getfield #20 // Field b:Lnet/minecraft/client/Minecraft; "
        "aload_0 getfield #25 // Field i:Lda; "
        "invokevirtual #39 // Method net/minecraft/client/Minecraft.a:(Lda;)V"),
    "up_click_select": ("up",
        "aload_0 aload_1 getfield #17 // Field ke.f:I putfield #27 // Field l:I aload_1 "
        "new #9 // class java/lang/StringBuilder dup "
        "invokespecial #32 // Method java/lang/StringBuilder.\"<init>\":()V "
        "ldc #3 // String >"),
    "up_key_assign": ("up",
        "aload_0 getfield #27 // Field l:I iflt 57 aload_0 getfield #26 // Field j:Lkv; "
        "aload_0 getfield #27 // Field l:I iload_2 invokevirtual #37 // Method kv.a:(II)V"),
    "up_key_clear": ("up", "aload_0 iconst_m1 putfield #27 // Field l:I"),
    "up_draw": ("up",
        "aload_0 getfield #24 // Field g:Lsj; aload_0 getfield #26 // Field j:Lkv; "
        "iload 5 invokevirtual #36 // Method kv.a:(I)Ljava/lang/String; iload 4 "
        "iload 5 iconst_2 irem sipush 160 imul iadd bipush 70 iadd bipush 6 iadd aload_0 "
        "getfield #22 // Field d:I bipush 6 idiv bipush 24 iload 5 iconst_1 ishr imul iadd "
        "bipush 7 iadd iconst_m1"),
    "kv_ctor_forward": ("kv",
        "new #99 // class qb dup ldc #35 // String key.forward bipush 17 "
        "invokespecial #199 // Method qb.\"<init>\":(Ljava/lang/String;I)V "
        "putfield #142 // Field m:Lqb;"),
    "kv_bindings_array": ("kv",
        "bipush 10 anewarray #99 // class qb dup iconst_0 aload_0 getfield #142 // Field m:Lqb; "
        "aastore dup iconst_1 aload_0 getfield #143 // Field n:Lqb; aastore"),
    "kv_key_name": ("kv",
        "public java.lang.String b(int); descriptor: (I)Ljava/lang/String; Code: aload_0 "
        "getfield #152 // Field w:[Lqb; iload_1 aaload getfield #160 // Field qb.b:I "
        "invokestatic #198 // Method org/lwjgl/input/Keyboard.getKeyName:(I)Ljava/lang/String; "
        "areturn"),
    "kv_key_desc": ("kv",
        "public java.lang.String a(int); descriptor: (I)Ljava/lang/String; Code: "
        "invokestatic #196 // Method nh.a:()Lnh; astore_2 aload_2 aload_0 "
        "getfield #152 // Field w:[Lqb; iload_1 aaload getfield #159 // Field qb.a:Ljava/lang/String; "
        "invokevirtual #197 // Method nh.a:(Ljava/lang/String;)Ljava/lang/String; areturn"),
    "kv_set_key": ("kv",
        "public void a(int, int); descriptor: (II)V Code: aload_0 getfield #152 // Field w:[Lqb; "
        "iload_1 aaload iload_2 putfield #160 // Field qb.b:I aload_0 "
        "invokevirtual #193 // Method b:()V"),
    "kv_save_key": ("kv",
        "ldc #41 // String key_ invokevirtual #186 // Method java/lang/StringBuilder.append:"
        "(Ljava/lang/String;)Ljava/lang/StringBuilder; aload_0 getfield #152 // Field w:[Lqb; "
        "iload_2 aaload getfield #159 // Field qb.a:Ljava/lang/String;"),
    "kv_save_key_code": ("kv",
        "aload_0 getfield #152 // Field w:[Lqb; iload_2 aaload getfield #160 // Field qb.b:I "
        "invokevirtual #185 // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;"),
    "kv_cycle_distance": ("kv",
        "getfield #134 // Field e:I iload_2 iadd iconst_3 iand putfield #134 // Field e:I"),
    "kv_cycle_gui": ("kv",
        "getfield #124 // Field I:I iload_2 iadd iconst_3 iand putfield #124 // Field I:I"),
    "kv_cycle_fps": ("kv",
        "getfield #138 // Field i:I iload_2 iadd iconst_3 iadd iconst_3 irem putfield #138 // Field i:I"),
    "kv_toggle": ("kv",
        "getfield #133 // Field d:Z ifne 19 iconst_1 goto 20 iconst_0 putfield #133 // Field d:Z"),
    "kv_activate_save": ("kv", "aload_0 invokevirtual #193 // Method b:()V return"),
    "qb_fields": ("qb",
        "public java.lang.String a; descriptor: Ljava/lang/String; "
        "public int b; descriptor: I"),
    "qq_gui_scale": ("qq",
        "aload_1 getfield #5 // Field kv.I:I istore 4 iload 4 ifne 35 sipush 1000 istore 4"),
    "da_set_world": ("da",
        "public void a(net.minecraft.client.Minecraft, int, int); "
        "descriptor: (Lnet/minecraft/client/Minecraft;II)V Code: aload_0 new #8 // class du dup "
        "aload_1 invokespecial #52 // Method du.\"<init>\":(Lnet/minecraft/client/Minecraft;)V "
        "putfield #33 // Field h:Ldu; aload_0 aload_1 putfield #27 // Field b:Lnet/minecraft/client/Minecraft; "
        "aload_0 aload_1 getfield #40 // Field net/minecraft/client/Minecraft.q:Lsj; "
        "putfield #32 // Field g:Lsj; aload_0 iload_2 putfield #28 // Field c:I "
        "aload_0 iload_3 putfield #29 // Field d:I aload_0 "
        "getfield #30 // Field e:Ljava/util/List; "
        "invokeinterface #84, 1 // InterfaceMethod java/util/List.clear:()V aload_0 "
        "invokevirtual #47 // Method b:()V"),
    "da_key_escape": ("da",
        "iload_2 iconst_1 if_icmpne 20 aload_0 getfield #27 // Field b:Lnet/minecraft/client/Minecraft; "
        "aconst_null invokevirtual #61 // Method net/minecraft/client/Minecraft.a:(Lda;)V aload_0 "
        "getfield #27 // Field b:Lnet/minecraft/client/Minecraft; "
        "invokevirtual #62 // Method net/minecraft/client/Minecraft.g:()V"),
    "do_lookup": ("do",
        "public static java.lang.String a(java.lang.String); "
        "descriptor: (Ljava/lang/String;)Ljava/lang/String; Code: getstatic #4 // Field a:Lnh; "
        "aload_0 invokevirtual #7 // Method nh.a:(Ljava/lang/String;)Ljava/lang/String; areturn"),
    "nh_lookup": ("nh",
        "public java.lang.String a(java.lang.String); "
        "descriptor: (Ljava/lang/String;)Ljava/lang/String;"),
}

#: Methods that must exist with these exact descriptors.
METHOD_DESCRIPTORS = {
    "nj_init": ("nj", "<init>", "(Lda;Lkv;)V"),
    "nj_init_gui": ("nj", "b", "()V"),
    "nj_action": ("nj", "a", "(Lke;)V"),
    "nj_draw": ("nj", "a", "(IIF)V"),
    "up_init": ("up", "<init>", "(Lda;Lkv;)V"),
    "up_init_gui": ("up", "b", "()V"),
    "up_grid": ("up", "k", "()I"),
    "up_action": ("up", "a", "(Lke;)V"),
    "up_key": ("up", "a", "(CI)V"),
    "up_draw": ("up", "a", "(IIF)V"),
    "kv_key_name": ("kv", "b", "(I)Ljava/lang/String;"),
    "kv_key_desc": ("kv", "a", "(I)Ljava/lang/String;"),
    "kv_set_key": ("kv", "a", "(II)V"),
    "kv_activate": ("kv", "a", "(Lht;I)V"),
    "kv_label": ("kv", "c", "(Lht;)Ljava/lang/String;"),
    "kv_save": ("kv", "b", "()V"),
    "ht_lookup": ("ht", "a", "(I)Lht;"),
    "qb_init": ("qb", "<init>", "(Ljava/lang/String;I)V"),
    "qq_init": ("qq", "<init>", "(Lkv;II)V"),
    "qq_width": ("qq", "a", "()I"),
    "qq_height": ("qq", "b", "()I"),
    "da_set_world": ("da", "a", "(Lnet/minecraft/client/Minecraft;II)V"),
    "da_key": ("da", "a", "(CI)V"),
    "do_lookup": ("do", "a", "(Ljava/lang/String;)Ljava/lang/String;"),
    "nh_lookup": ("nh", "a", "(Ljava/lang/String;)Ljava/lang/String;"),
}

VIEWPORTS = ((320, 240), (854, 480), (1024, 768))
VIEWPORT_NAMES = tuple("%dx%d" % size for size in VIEWPORTS)

#: Local WGJGL key names for the native default codes.  LWJGL is not part of
#: the pinned JAR, so ``Keyboard.getKeyName`` cannot be executed here; only
#: these ten defaults are mapped and any other code renders as ``KEY<code>``.
KEY_NAMES = {17: "W", 30: "A", 31: "S", 32: "D", 57: "SPACE", 42: "LSHIFT",
             16: "Q", 18: "E", 20: "T", 33: "F"}

LAYOUT_HEADER = "#VIDEO_CONTROLS_LAYOUT 1 " + JAR_SHA256
SETTINGS_HEADER = "#VIDEO_CONTROLS_SETTINGS 1 " + JAR_SHA256

CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
PRINTABLE = re.compile(r"[ -~]{1,200}")
MAX_BYTES = 4 * 1024 * 1024
JAVAP_TIMEOUT = 30

VERIFIER_COMMAND = "python3 tools/oracle/video_controls_audit.py --jar " + JAR_SOURCE
CAPTURE_COMMAND = VERIFIER_COMMAND + " --write"


class VideoControlsError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


# --------------------------------------------------------------- JAR/classes

def class_entry(name):
    return "net/minecraft/client/Minecraft.class" if name == "Minecraft" else name + ".class"


def pinned_jar(path):
    path = Path(path)
    if not path.is_file():
        raise VideoControlsError("missing pinned client JAR")
    data = path.read_bytes()
    if len(data) != JAR_SIZE:
        raise VideoControlsError("wrong client JAR size")
    if sha256(data) != JAR_SHA256:
        raise VideoControlsError("wrong client JAR SHA-256")
    return path.resolve()


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(class_entry(name))) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as error:
        raise VideoControlsError("cannot verify pinned JAR class entries: %s" % error) from error


def verify_classes(jar):
    found = class_hashes(jar)
    if found != CLASS_HASHES:
        wrong = sorted(name for name in CLASS_HASHES if found.get(name) != CLASS_HASHES[name])
        raise VideoControlsError("pinned class SHA-256 mismatch: " + ",".join(wrong))
    return found


def resource_bytes(jar, name):
    try:
        with zipfile.ZipFile(jar) as archive:
            return archive.read(name)
    except (KeyError, zipfile.BadZipFile) as error:
        raise VideoControlsError("cannot read pinned resource %s: %s" % (name, error)) from error


def translation_table(jar):
    text = resource_bytes(jar, "lang/en_US.lang").decode("utf-8")
    table = {}
    for line in text.splitlines():
        if "=" in line and not line.startswith("#"):
            key, value = line.split("=", 1)
            table[key] = value
    return table


def verify_resources(jar):
    found = {name: sha256(resource_bytes(jar, name)) for name in RESOURCE_HASHES}
    if found != RESOURCE_HASHES:
        wrong = sorted(name for name in RESOURCE_HASHES
                       if found.get(name) != RESOURCE_HASHES[name])
        raise VideoControlsError("pinned resource SHA-256 mismatch: " + ",".join(wrong))
    translations = translation_table(jar)
    for key, value in LANG_KEYS.items():
        if translations.get(key) != value:
            raise VideoControlsError("translation mismatch for " + key)
    return found


# -------------------------------------------------------------- javap evidence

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
                if name.split(".")[-1] == class_name:
                    name = "<init>"
                found.add((name, match.group(1)))
                break
    return found


def javap_outputs(jar, classes=None):
    javap = shutil.which("javap")
    if javap is None:
        raise VideoControlsError("javap unavailable")
    wanted = sorted(classes or CLASS_NAMES)
    outputs = {}
    for class_name in wanted:
        result = subprocess.run(
            [javap, "-classpath", str(jar), "-p", "-s", "-c",
             JAVAP_NAMES.get(class_name, class_name)],
            capture_output=True, text=True, timeout=JAVAP_TIMEOUT, check=False)
        if result.returncode:
            raise VideoControlsError("javap rejected native class %s: %s"
                                     % (class_name, result.stderr.strip()[:1000]))
        outputs[class_name] = result.stdout
    return outputs


def verify_bytecode(jar):
    outputs = javap_outputs(jar)
    normalized = {name: normalise_javap(text) for name, text in outputs.items()}
    for label, (class_name, snippet) in EVIDENCE.items():
        needle = " ".join(snippet.split())
        if needle not in normalized[class_name]:
            raise VideoControlsError("native bytecode evidence not found: " + label)
    for label, (class_name, name, descriptor) in METHOD_DESCRIPTORS.items():
        if (name, descriptor) not in parsed_methods(outputs[class_name], class_name):
            raise VideoControlsError("native method descriptor missing: %s %s%s"
                                     % (label, name, descriptor))
    return outputs


# ------------------------------------------------------ bytecode derivations

def _method_window(text, declaration):
    start = text.find(declaration)
    if start < 0:
        raise VideoControlsError("javap method declaration not found: " + declaration)
    return text[start:]


def _int_token(token):
    if token.startswith("iconst_m"):
        return -int(token[-1])
    if token.startswith("iconst_"):
        return int(token[-1])
    if token.split()[0] in ("bipush", "sipush"):
        return int(token.split()[1])
    raise VideoControlsError("unsupported integer token " + token)


HT_ENTRY = re.compile(
    r"ldc #\d+ // String ([A-Z_]+) (iconst_\d|bipush \d+) "
    r"ldc #\d+ // String (options\.\w+) (iconst_\d) (iconst_\d) "
    r"invokespecial #\d+ // Method \"<init>\":\(Ljava/lang/String;ILjava/lang/String;ZZ\)V "
    r"putstatic #\d+ // Field ([a-m]):Lht;")


def derive_ht(outputs):
    """The 13-entry ht enum table from its real static initializer."""
    text = normalise_javap(outputs["ht"])
    entries = []
    for name, ordinal, key, slider, toggle, field in HT_ENTRY.findall(text):
        entries.append({
            "ordinal": _int_token(ordinal),
            "name": name,
            "slider": _int_token(slider) == 1,
            "toggle": _int_token(toggle) == 1,
            "key": key,
            "field": field,
        })
    names = [entry["name"] for entry in entries]
    if len(entries) != 13 or len(set(names)) != 13:
        raise VideoControlsError("ht table is not 13 unique entries")
    if [entry["ordinal"] for entry in entries] != list(range(13)):
        raise VideoControlsError("ht ordinals are not the declaration order")
    return {entry["name"]: entry for entry in entries}


def derive_video_order(outputs, ht):
    """nj.l order from the getstatic sequence in nj's static initializer."""
    text = normalise_javap(outputs["nj"])
    block = _method_window(text, "static {}; descriptor: ()V Code:")
    fields = re.findall(r"getstatic #\d+ // Field (?:ht\.)?([a-m]):Lht;", block)
    by_field = {entry["field"]: name for name, entry in ht.items()}
    order = [by_field[field] for field in fields]
    if len(order) != 8 or len(set(order)) != 8:
        raise VideoControlsError("nj.l is not eight unique ht entries")
    return order


def derive_bindings(outputs):
    """kv.w order and qb defaults from the real kv constructor."""
    text = normalise_javap(outputs["kv"])
    ctor = text[text.find("public kv();"):text.find("public java.lang.String a(int);")]
    constructed = {}
    for name, code, field in re.findall(
            r"new #\d+ // class qb dup ldc #\d+ // String (key\.\w+) "
            r"(iconst_m?\d|bipush \d+) invokespecial #\d+ // Method "
            r"qb\.\"<init>\":\(Ljava/lang/String;I\)V putfield #\d+ // Field ([a-z]):Lqb;",
            ctor):
        constructed[field] = {"name": name, "code": _int_token(code)}
    if len(constructed) != 10:
        raise VideoControlsError("kv constructor does not build ten key bindings")
    array_block = ctor[ctor.find("bipush 10 anewarray #99 // class qb"):
                       ctor.find("putfield #152 // Field w:[Lqb;")]
    order = re.findall(r"getfield #\d+ // Field ([a-z]):Lqb;", array_block)
    if len(order) != 10 or set(order) != set(constructed):
        raise VideoControlsError("kv.w is not the ten constructed bindings")
    return [dict(constructed[field], field=field, index=index)
            for index, field in enumerate(order)]


def derive_save_order(outputs):
    """Scalar options.txt keys in the exact kv.b() write order."""
    text = normalise_javap(outputs["kv"])
    save = text[text.find("public void b();"):text.find("static {};")]
    keys = re.findall(r"ldc #\d+ // String (\w+):", save)
    if len(keys) != 15 or len(set(keys)) != 15:
        raise VideoControlsError("kv.b() does not write fifteen unique scalar keys")
    return keys


def derive_video_fields(outputs, ht):
    """ht setting -> kv field, from the comparisons in kv.a(ht, int)."""
    text = normalise_javap(outputs["kv"])
    window = text[text.find("public void a(ht, int);"):text.find("public float a(ht);")]
    by_field = {}
    for letter, rest in re.findall(
            r"getstatic #\d+ // Field ht\.([a-m]):Lht; if_acmpne \d+ (.*?)"
            r"(?=getstatic #\d+ // Field ht\.|aload_0 invokevirtual #193)", window):
        field = re.search(r"putfield #\d+ // Field ([A-Za-z]+):[ZI]", rest)
        if field:
            by_field[letter] = field.group(1)
    names = {entry["field"]: name for name, entry in ht.items()}
    return {names[letter]: field for letter, field in by_field.items()}


def derive_defaults(outputs):
    """kv constructor defaults for the boolean/int fields."""
    text = normalise_javap(outputs["kv"])
    ctor = text[text.find("public kv();"):text.find("public java.lang.String a(int);")]
    defaults = {}
    for token, field in re.findall(
            r"(fconst_[01]|iconst_\d|bipush \d+) putfield #\d+ // Field ([A-Za-z]+):[ZI]", ctor):
        value = _int_token(token)
        defaults[field] = value
    return defaults


def derive_scale_arrays(outputs):
    """The J/L/M translation-key arrays from the kv static initializer."""
    text = normalise_javap(outputs["kv"])
    block = text[text.find("static {};"):]
    arrays = {}
    for body, field in re.findall(
            r"anewarray #\d+ // class java/lang/String ((?:(?!anewarray).)*?) "
            r"putstatic #\d+ // Field ([JLM]):\[Ljava/lang/String;", block):
        arrays[field] = re.findall(r"ldc #\d+ // String (\S+)", body)
    if set(arrays) != {"J", "L", "M"} or [len(arrays[name]) for name in "JLM"] != [4, 4, 3]:
        raise VideoControlsError("kv static arrays are not J[4] L[4] M[3]")
    return arrays


def derive_geometry(outputs):
    """Widget geometry constants read out of the two initGui methods."""
    nj_text = normalise_javap(outputs["nj"])
    match = re.search(
        r"iconst_2 idiv sipush (\d+) isub iload_2 iconst_2 irem sipush (\d+) imul iadd "
        r"aload_0 getfield #\d+ // Field d:I bipush (\d+) idiv bipush (\d+) iload_2 "
        r"iconst_1 ishr imul iadd", nj_text)
    if not match:
        raise VideoControlsError("nj grid formula not found")
    grid_x, column, sixth, row = (int(value) for value in match.groups())
    done = re.search(
        r"sipush (\d+) aload_0 getfield #\d+ // Field c:I iconst_2 idiv bipush (\d+) isub "
        r"aload_0 getfield #\d+ // Field d:I bipush 6 idiv sipush (\d+) iadd", nj_text)
    if not done:
        raise VideoControlsError("nj Done geometry not found")
    done_id, done_x, done_y = (int(value) for value in done.groups())
    up_text = normalise_javap(outputs["up"])
    up_grid = re.search(r"private int k\(\); descriptor: \(\)I Code: aload_0 "
                        r"getfield #\d+ // Field c:I iconst_2 idiv sipush (\d+) isub ireturn", up_text)
    up_buttons = re.search(
        r"iload_3 iload_2 iload_3 iconst_2 irem sipush (\d+) imul iadd aload_0 "
        r"getfield #\d+ // Field d:I bipush (\d+) idiv bipush (\d+) iload_3 iconst_1 ishr "
        r"imul iadd bipush (\d+) bipush (\d+)", up_text)
    if not up_grid or not up_buttons:
        raise VideoControlsError("up grid formula not found")
    up_done = re.search(
        r"sipush (\d+) aload_0 getfield #\d+ // Field c:I iconst_2 idiv bipush (\d+) isub "
        r"aload_0 getfield #\d+ // Field d:I bipush 6 idiv sipush (\d+) iadd", up_text)
    if not up_done:
        raise VideoControlsError("up Done geometry not found")
    if int(up_done.group(1)) != done_id or int(up_done.group(2)) != done_x \
            or int(up_done.group(3)) != done_y:
        raise VideoControlsError("video and controls Done geometry disagree")
    title = re.search(r"bipush (\d+) ldc #1 // int 16777215", nj_text)
    if not title:
        raise VideoControlsError("nj title anchor not found")
    return {
        "grid_left": grid_x,
        "column": column,
        "sixth": sixth,
        "row": row,
        "video_widget": (150, 20),
        "done": (done_id, done_x, done_y, 200, 20),
        "up_grid_left": int(up_grid.group(1)),
        "up_column": int(up_buttons.group(1)),
        "up_row": int(up_buttons.group(3)),
        "up_sixth": int(up_buttons.group(2)),
        "binding_widget": (int(up_buttons.group(4)), int(up_buttons.group(5))),
        "title_y": int(title.group(1)),
    }


def derive_tables(outputs):
    ht = derive_ht(outputs)
    video_order = derive_video_order(outputs, ht)
    bindings = derive_bindings(outputs)
    save_order = derive_save_order(outputs)
    video_fields = derive_video_fields(outputs, ht)
    defaults = derive_defaults(outputs)
    scales = derive_scale_arrays(outputs)
    geometry = derive_geometry(outputs)
    video_defaults = {}
    for name in video_order:
        field = video_fields.get(name)
        if field is None or field not in defaults:
            raise VideoControlsError("no kv default for video setting " + name)
        video_defaults[name] = defaults[field]
    return {
        "ht": ht,
        "video_order": video_order,
        "video_fields": dict(video_fields),
        "video_defaults": video_defaults,
        "bindings": bindings,
        "save_order": save_order,
        "scales": scales,
        "geometry": geometry,
    }


# ------------------------------------------------------------- labels/values

def video_label(tables, name, value):
    translations = LANG_KEYS
    ht = tables["ht"][name]
    base = translations[ht["key"]]
    if name == "GRAPHICS":
        suffix = "options.graphics.fancy" if value else "options.graphics.fast"
    elif name == "RENDER_DISTANCE":
        suffix = tables["scales"]["J"][value]
    elif name == "FRAMERATE_LIMIT":
        suffix = tables["scales"]["M"][value]
    elif name == "GUI_SCALE":
        suffix = tables["scales"]["L"][value]
    elif ht["toggle"]:
        suffix = "options.on" if value else "options.off"
    else:
        raise VideoControlsError("no native label rule for " + name)
    return base + ": " + translations[suffix]


def video_range(tables, name):
    if name in ("RENDER_DISTANCE", "GUI_SCALE"):
        return (0, 3)
    if name == "FRAMERATE_LIMIT":
        return (0, 2)
    return (0, 1)


def video_cycle(tables, name, value):
    if name in ("RENDER_DISTANCE", "GUI_SCALE"):
        return (value + 1) & 3
    if name == "FRAMERATE_LIMIT":
        return (value + 1 + 3) % 3
    return 1 - value


def video_kind(tables, name):
    return "slider" if tables["ht"][name]["slider"] else "button"


def key_name(code):
    return KEY_NAMES.get(code, "KEY%d" % code)


# ---------------------------------------------------------- expected documents

def title_anchor(width, geometry):
    return width // 2, geometry["title_y"]


def layout_rows(tables):
    geometry = tables["geometry"]
    rows = []
    for width, height in VIEWPORTS:
        viewport = "%dx%d" % (width, height)
        for index, name in enumerate(tables["video_order"]):
            ht = tables["ht"][name]
            rows.append(("video", viewport, index, video_kind(tables, name), ht["ordinal"],
                         width // 2 - geometry["grid_left"] + (index % 2) * geometry["column"],
                         height // geometry["sixth"] + geometry["row"] * (index >> 1),
                         geometry["video_widget"][0], geometry["video_widget"][1],
                         name, ht["field"],
                         video_label(tables, name, tables["video_defaults"][name])))
        done_id, done_x, done_y, done_w, done_h = geometry["done"]
        rows.append(("plain", viewport, "video", done_id,
                     width // 2 - done_x, height // 6 + done_y, done_w, done_h, "Done"))
        for binding in tables["bindings"]:
            index = binding["index"]
            rows.append(("controls", viewport, index, "button", index,
                         width // 2 - geometry["up_grid_left"] + (index % 2) * geometry["up_column"],
                         height // geometry["up_sixth"] + geometry["up_row"] * (index >> 1),
                         geometry["binding_widget"][0], geometry["binding_widget"][1],
                         binding["name"], key_name(binding["code"]),
                         LANG_KEYS[binding["name"]],
                         width // 2 - geometry["up_grid_left"]
                         + (index % 2) * geometry["up_column"]
                         + geometry["binding_widget"][0] + 6,
                         height // geometry["up_sixth"] + geometry["up_row"] * (index >> 1) + 7))
        rows.append(("plain", viewport, "controls", done_id,
                     width // 2 - done_x, height // 6 + done_y, done_w, done_h, "Done"))
        x, y = title_anchor(width, geometry)
        rows.append(("title", viewport, "video", LANG_KEYS["options.videoTitle"], x, y))
        rows.append(("title", viewport, "controls", LANG_KEYS["controls.title"], x, y))
    return rows


def default_option_lines(tables):
    values = {
        "music": "1.0",
        "sound": "1.0",
        "invertYMouse": "false",
        "mouseSensitivity": "0.5",
        "viewDistance": "0",
        "guiScale": "0",
        "bobView": "true",
        "anaglyph3d": "false",
        "advancedOpengl": "false",
        "fpsLimit": "1",
        "difficulty": "2",
        "fancyGraphics": "true",
        "ao": "true",
        "skin": "Default",
        "lastServer": "",
    }
    lines = ["%s:%s" % (key, values[key]) for key in tables["save_order"]]
    lines.extend("key_%s:%d" % (binding["name"], binding["code"])
                 for binding in tables["bindings"])
    return lines


def settings_rows(tables):
    rows = []
    for name in tables["video_order"]:
        ht = tables["ht"][name]
        rows.append(("ht", ht["ordinal"], name, int(ht["slider"]), int(ht["toggle"]), ht["key"]))
    for name in tables["video_order"]:
        value = tables["video_defaults"][name]
        rows.append(("video_default", name, ht_options_key(tables, name), value,
                     video_label(tables, name, value)))
    for name in tables["video_order"]:
        value = tables["video_defaults"][name]
        cycled = video_cycle(tables, name, value)
        rows.append(("video_cycle", name, value, cycled,
                     video_label(tables, name, value), video_label(tables, name, cycled)))
    for binding in tables["bindings"]:
        rows.append(("key_binding", binding["index"], binding["field"], binding["name"],
                     binding["code"], key_name(binding["code"]),
                     LANG_KEYS[binding["name"]]))
    lines = default_option_lines(tables)
    for index, line in enumerate(lines):
        rows.append(("options_default", index, line))
    return rows


def ht_options_key(tables, name):
    return tables["video_fields"].get(name, "-")


# ----------------------------------------------------- strict fixture parsing

def _lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise VideoControlsError(label + " must be nonempty and <=%d bytes" % MAX_BYTES)
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise VideoControlsError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise VideoControlsError(label + " requires final LF")
    if "\r" in text:
        raise VideoControlsError(label + " must use LF endings")
    return text[:-1].split("\n")


def _columns(row, count, context):
    parts = row.split("\t")
    if len(parts) != count:
        raise VideoControlsError(context + ": wrong column count")
    return parts


def _int(text, context, lo, hi):
    if not CANONICAL_INT.fullmatch(text):
        raise VideoControlsError(context + ": noncanonical integer %r" % text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise VideoControlsError(context + ": integer outside domain")
    return value


def _printable(text, context, allow_empty=False):
    if allow_empty and text == "":
        return text
    if not PRINTABLE.fullmatch(text):
        raise VideoControlsError(context + ": malformed text field")
    return text


def _first_difference(actual, expected, label):
    for number, (got, want) in enumerate(zip(actual, expected), 1):
        if got != want:
            raise VideoControlsError("%s row %d differs: %r != %r" % (label, number, got, want))
    raise VideoControlsError("%s row count differs: %d != %d"
                             % (label, len(actual), len(expected)))


def parse_layout(data, tables):
    rows = _lines(data, "layout TSV")
    if rows[0] != LAYOUT_HEADER:
        raise VideoControlsError("layout header magic/version/JAR mismatch")
    parsed = []
    for number, row in enumerate(rows[1:], 2):
        context = "layout row %d" % number
        parts = row.split("\t")
        token = parts[0]
        if token == "video":
            _columns(row, 12, context)
            _, viewport, index, kind, ident, x, y, width, height, name, field, label = parts
            if viewport not in VIEWPORT_NAMES:
                raise VideoControlsError(context + ": unknown viewport")
            _int(index, context, 0, 100)
            if kind not in ("slider", "button"):
                raise VideoControlsError(context + ": bad kind")
            _int(ident, context, 0, 1000)
            _int(x, context, 0, 100000)
            _int(y, context, 0, 100000)
            _int(width, context, 1, 10000)
            _int(height, context, 1, 10000)
            if name not in tables["ht"]:
                raise VideoControlsError(context + ": unknown setting")
            if field != tables["ht"][name]["field"]:
                raise VideoControlsError(context + ": ht field mismatch")
            _printable(label, context)
        elif token == "controls":
            _columns(row, 14, context)
            _, viewport, index, kind, ident, x, y, width, height, name, key, description, \
                text_x, text_y = parts
            if viewport not in VIEWPORT_NAMES:
                raise VideoControlsError(context + ": unknown viewport")
            _int(index, context, 0, 100)
            if kind != "button":
                raise VideoControlsError(context + ": controls widgets are buttons")
            _int(ident, context, 0, 1000)
            _int(x, context, 0, 100000)
            _int(y, context, 0, 100000)
            _int(width, context, 1, 10000)
            _int(height, context, 1, 10000)
            if name not in {binding["name"] for binding in tables["bindings"]}:
                raise VideoControlsError(context + ": unknown binding")
            _printable(key, context)
            _printable(description, context)
            _int(text_x, context, 0, 100000)
            _int(text_y, context, 0, 100000)
        elif token == "plain":
            _columns(row, 9, context)
            _, viewport, screen, ident, x, y, width, height, label = parts
            if viewport not in VIEWPORT_NAMES:
                raise VideoControlsError(context + ": unknown viewport")
            if screen not in ("video", "controls"):
                raise VideoControlsError(context + ": unknown plain screen")
            _int(ident, context, 0, 1000)
            _int(x, context, 0, 100000)
            _int(y, context, 0, 100000)
            _int(width, context, 1, 10000)
            _int(height, context, 1, 10000)
            _printable(label, context)
        elif token == "title":
            _columns(row, 6, context)
            _, viewport, screen, text, x, y = parts
            if viewport not in VIEWPORT_NAMES:
                raise VideoControlsError(context + ": unknown viewport")
            if screen not in ("video", "controls"):
                raise VideoControlsError(context + ": unknown title screen")
            _printable(text, context)
            _int(x, context, 0, 100000)
            _int(y, context, 0, 100000)
        else:
            raise VideoControlsError(context + ": unknown row token %r" % token[:40])
        parsed.append(tuple(str(value) for value in parts))
    expected = [tuple(str(value) for value in row) for row in layout_rows(tables)]
    if parsed != expected:
        _first_difference(parsed, expected, "layout")
    return parsed


def parse_settings(data, tables):
    rows = _lines(data, "settings TSV")
    if rows[0] != SETTINGS_HEADER:
        raise VideoControlsError("settings header magic/version/JAR mismatch")
    parsed = []
    for number, row in enumerate(rows[1:], 2):
        context = "settings row %d" % number
        parts = row.split("\t")
        token = parts[0]
        if token == "ht":
            _columns(row, 6, context)
            _, ordinal, name, slider, toggle, key = parts
            _int(ordinal, context, 0, 12)
            if name not in tables["ht"]:
                raise VideoControlsError(context + ": unknown ht")
            if slider not in ("0", "1") or toggle not in ("0", "1"):
                raise VideoControlsError(context + ": bad flag")
            _printable(key, context)
        elif token == "video_default":
            _columns(row, 5, context)
            _, name, key, value, label = parts
            if name not in tables["ht"]:
                raise VideoControlsError(context + ": unknown setting")
            _printable(key, context)
            _int(value, context, -100, 100)
            _printable(label, context)
        elif token == "video_cycle":
            _columns(row, 6, context)
            _, name, before, after, before_label, after_label = parts
            if name not in tables["ht"]:
                raise VideoControlsError(context + ": unknown setting")
            _int(before, context, -100, 100)
            _int(after, context, -100, 100)
            _printable(before_label, context)
            _printable(after_label, context)
        elif token == "key_binding":
            _columns(row, 7, context)
            _, index, field, name, code, key, description = parts
            _int(index, context, 0, 9)
            _printable(field, context)
            _printable(name, context)
            _int(code, context, -1000, 1000)
            _printable(key, context)
            _printable(description, context)
        elif token == "options_default":
            _columns(row, 3, context)
            _int(parts[1], context, 0, 1000)
            _printable(parts[2], context, allow_empty=True)
        else:
            raise VideoControlsError(context + ": unknown row token %r" % token[:40])
        parsed.append(tuple(parts))
    expected = [tuple(str(value) for value in row) for row in settings_rows(tables)]
    if parsed != expected:
        _first_difference(parsed, expected, "settings")
    return parsed


# ------------------------------------------------------------------ manifest

def behavior_records(tables):
    geometry = tables["geometry"]
    return {
        "options_screen": {
            "video_button": "id 101: kv.b() save then open nj(parent=co, settings=kv)",
            "controls_button": "id 100: kv.b() save then open up(parent=co, settings=kv)",
            "done": "id 200: kv.b() save then reopen parent",
        },
        "video_screen": {
            "title": LANG_KEYS["options.videoTitle"],
            "title_anchor": "(w/2, %d)" % geometry["title_y"],
            "widget_order": list(tables["video_order"]),
            "widget_kinds": {name: video_kind(tables, name) for name in tables["video_order"]},
            "geometry": "x=w/2-%d+(k%%2)*%d, y=h/%d+%d*(k>>1), %dx%d"
                        % (geometry["grid_left"], geometry["column"], geometry["sixth"],
                           geometry["row"], geometry["video_widget"][0],
                           geometry["video_widget"][1]),
            "done": {"id": geometry["done"][0],
                     "geometry": "%dx%d at (w/2-%d, h/6+%d)"
                                 % (geometry["done"][3], geometry["done"][4],
                                    geometry["done"][1], geometry["done"][2])},
            "click_setting": "id<100 and ab: kv.a(ht.a(), 1); kv.a ends with kv.b() save",
            "click_done": "200: kv.b() save then Minecraft.a(parent)",
            "reinit": "after every action qq(mc.z,mc.d,mc.e) then da.a(mc, qq.a(), qq.b())",
            "escape": "da.a(CI): key code 1 -> Minecraft.a(null); no parent return",
            "reset": "none",
        },
        "controls_screen": {
            "title": LANG_KEYS["controls.title"],
            "title_anchor": "(w/2, %d)" % geometry["title_y"],
            "bindings": [binding["name"] for binding in tables["bindings"]],
            "geometry": "x=w/2-%d+(i%%2)*%d, y=h/%d+%d*(i>>1), %dx%d"
                        % (geometry["up_grid_left"], geometry["up_column"],
                           geometry["up_sixth"], geometry["up_row"],
                           geometry["binding_widget"][0], geometry["binding_widget"][1]),
            "description_anchor": "x=w/2-%d+(i%%2)*%d+%d+6, y=h/%d+%d*(i>>1)+7, colour -1"
                                  % (geometry["up_grid_left"], geometry["up_column"],
                                     geometry["binding_widget"][0], geometry["up_sixth"],
                                     geometry["up_row"]),
            "done": {"id": geometry["done"][0],
                     "geometry": "%dx%d at (w/2-%d, h/6+%d)"
                                 % (geometry["done"][3], geometry["done"][4],
                                    geometry["done"][1], geometry["done"][2])},
            "click_binding": "l=id; label='>'+kv.b(id)+' <'",
            "click_done": "200: Minecraft.a(parent), no save",
            "key_assign": "if l>=0: kv.a(l, keyCode) sets qb.b and saves; label=kv.b(l); l=-1",
            "reset": "none",
        },
        "options_txt": {
            "save_order": list(tables["save_order"]),
            "key_prefix": "key_",
            "key_line": "key_<qb.a>:<qb.b>",
        },
    }


def layout_document(tables):
    return ("\n".join([LAYOUT_HEADER]
                      + ["\t".join(str(value) for value in row) for row in layout_rows(tables)])
            + "\n").encode("ascii")


def settings_document(tables):
    return ("\n".join([SETTINGS_HEADER]
                      + ["\t".join(str(value) for value in row)
                         for row in settings_rows(tables)])
            + "\n").encode("ascii")


def build_manifest(jar, tables):
    layout = layout_document(tables)
    settings = settings_document(tables)
    return {
        "schema_version": 1,
        "suite": "video_controls",
        "task": "PRESENT-012-C01",
        "jar_sha256": JAR_SHA256,
        "jar_size": JAR_SIZE,
        "jar_source": JAR_SOURCE,
        "class_sha256": dict(CLASS_HASHES),
        "class_roles": dict(CLASS_ROLES),
        "resource_sha256": dict(RESOURCE_HASHES),
        "translation_keys": dict(LANG_KEYS),
        "method_descriptors": {label: {"class": entry[0], "name": entry[1],
                                       "descriptor": entry[2]}
                               for label, entry in METHOD_DESCRIPTORS.items()},
        "bytecode_evidence": {label: {"class": entry[0], "snippet": entry[1]}
                              for label, entry in EVIDENCE.items()},
        "viewports": [list(size) for size in VIEWPORTS],
        "derived": {
            "ht_table": [dict(entry) for entry in tables["ht"].values()],
            "video_order": list(tables["video_order"]),
            "video_fields": dict(tables["video_fields"]),
            "video_defaults": dict(tables["video_defaults"]),
            "bindings": [dict(binding) for binding in tables["bindings"]],
            "save_order": list(tables["save_order"]),
            "scale_arrays": {key: list(value) for key, value in tables["scales"].items()},
            "geometry": json.loads(json.dumps(tables["geometry"])),
        },
        "behavior": behavior_records(tables),
        "layout": {"rows": len(layout_rows(tables)),
                   "video_order": list(tables["video_order"]),
                   "binding_order": [binding["name"] for binding in tables["bindings"]]},
        "settings": {"rows": len(settings_rows(tables)),
                     "video_defaults": len(tables["video_defaults"]),
                     "bindings": len(tables["bindings"]),
                     "options_lines": len(default_option_lines(tables))},
        "documents": {
            "layout": {"rows": len(layout_rows(tables)), "sha256": sha256(layout)},
            "settings": {"rows": len(settings_rows(tables)), "sha256": sha256(settings)},
        },
        "verifier_command": VERIFIER_COMMAND,
        "capture_command": CAPTURE_COMMAND,
    }


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


# ---------------------------------------------------------------- provenance

def provenance_text(manifest):
    documents = manifest["documents"]
    lines = [
        "# Video Settings and Controls native fixtures (PRESENT-012-C01)",
        "",
        "Bytecode audit of the original Beta 1.7.3 client `nj` (GuiVideoSettings)",
        "and `up` (GuiControls) classes.  Unlike the client_ui corpus, no Java",
        "oracle is compiled or executed: `javap` disassembly of the pinned JAR is",
        "the oracle, and every table below is re-derived from it by",
        "`tools/oracle/video_controls_audit.py`.",
        "",
        "Pinned client JAR SHA-256: `%s` (size %d)."
        % (manifest["jar_sha256"], manifest["jar_size"]),
        "No server JAR, user world or save is read or written.",
        "",
        "## What is established",
        "",
        "- `nj.l` order, `ht` flags and `kv.c(ht)` label sources.",
        "- Two-column `ab` widget grid, Done 200, title anchors and the",
        "  re-init after every action.",
        "- `up` binding grid over `kv.w`, description text anchors and the",
        "  select/assign key flow.",
        "- The 15 scalar and 10 key lines written by `kv.b()`.",
        "- Every translation string the two screens display, read from the",
        "  pinned `lang/en_US.lang`.",
        "",
        "## Documents",
        "",
        "```text",
        "layout.tsv   %4d rows  sha256 %s"
        % (documents["layout"]["rows"], documents["layout"]["sha256"]),
        "settings.tsv %4d rows  sha256 %s"
        % (documents["settings"]["rows"], documents["settings"]["sha256"]),
        "```",
        "",
        "## Fixture format",
        "",
        "ASCII TSV with LF endings and a final LF; the first line is",
        "`#<DOCUMENT> 1 <pinned JAR SHA-256>`.  Rows are recomputed from the",
        "javap derivation and compared exactly.",
        "",
        "layout.tsv:",
        "",
        "```text",
        "video     viewport index kind id x y width height setting ht_field label",
        "controls  viewport index kind id x y width height binding key_name description text_x text_y",
        "plain     viewport screen id x y width height label",
        "title     viewport screen text x y",
        "```",
        "",
        "settings.tsv:",
        "",
        "```text",
        "ht               ordinal name slider toggle label_key",
        "video_default    name options_key value label",
        "video_cycle      name before after before_label after_label",
        "key_binding      index qb_field name default_code key_name description",
        "options_default  index line",
        "```",
        "",
        "## Not claimed",
        "",
        "- No pixel parity: the widget texture hash is pinned but nothing is drawn.",
        "- LWJGL is absent from the pinned JAR, so `Keyboard.getKeyName` cannot be",
        "  executed; the ten default key names are a local mapping and other",
        "  codes render as `KEY<code>` in the viewer.",
        "- The click branches are pinned as bytecode windows, not executed.",
        "- `nj`/`up` have no Reset widget in b1.7.3; Reset Keys is a viewer",
        "  extension outside this native corpus.",
        "- Only the pinned client JAR is used.",
        "",
    ]
    return "\n".join(lines)


# ------------------------------------------------------------------ fixtures

def check_fixtures(manifest, tables):
    parse_layout(layout_document(tables), tables)
    parse_settings(settings_document(tables), tables)
    for name, document in (("layout.tsv", layout_document(tables)),
                           ("settings.tsv", settings_document(tables))):
        path = FIXTURE / name
        if not path.is_file():
            raise VideoControlsError("missing fixture " + str(path))
        if path.read_bytes() != document:
            raise VideoControlsError(name + " differs from the bytecode derivation")
    audit_path = FIXTURE / "audit.json"
    provenance_path = FIXTURE / "provenance.md"
    if not audit_path.is_file() or not provenance_path.is_file():
        raise VideoControlsError("missing audit.json or provenance.md")
    stored = json.loads(audit_path.read_text("ascii"))
    if set(stored) != set(manifest):
        raise VideoControlsError("audit.json field set differs")
    for key in manifest:
        if stored[key] != manifest[key]:
            raise VideoControlsError("audit.json differs at " + key)
    if provenance_path.read_bytes() != provenance_text(manifest).encode("ascii"):
        raise VideoControlsError("provenance.md differs from the manifest")
    return manifest


def check(jar=None):
    jar = pinned_jar(jar or DEFAULT_JAR)
    verify_classes(jar)
    verify_resources(jar)
    outputs = verify_bytecode(jar)
    tables = derive_tables(outputs)
    manifest = build_manifest(jar, tables)
    return check_fixtures(manifest, tables)


def write_fixtures(jar=None):
    jar = pinned_jar(jar or DEFAULT_JAR)
    verify_classes(jar)
    verify_resources(jar)
    outputs = verify_bytecode(jar)
    tables = derive_tables(outputs)
    manifest = build_manifest(jar, tables)
    FIXTURE.mkdir(parents=True, exist_ok=True)
    (FIXTURE / "layout.tsv").write_bytes(layout_document(tables))
    (FIXTURE / "settings.tsv").write_bytes(settings_document(tables))
    (FIXTURE / "audit.json").write_bytes(manifest_bytes(manifest))
    (FIXTURE / "provenance.md").write_bytes(provenance_text(manifest).encode("ascii"))
    return check_fixtures(manifest, tables)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", default=str(DEFAULT_JAR), help="pinned Beta 1.7.3 client JAR")
    parser.add_argument("--write", action="store_true", help="capture fixtures")
    args = parser.parse_args(argv)
    try:
        manifest = (write_fixtures if args.write else check)(jar=args.jar)
        print("PASS: %d classes, %d resources, %d layout rows, %d settings rows"
              % (len(CLASS_HASHES), len(RESOURCE_HASHES),
                 manifest["documents"]["layout"]["rows"],
                 manifest["documents"]["settings"]["rows"]))
        print("layout.tsv    " + manifest["documents"]["layout"]["sha256"])
        print("settings.tsv  " + manifest["documents"]["settings"]["sha256"])
        print("audit.json    " + sha256(manifest_bytes(manifest)))
        return 0
    except (VideoControlsError, OSError, ValueError, subprocess.TimeoutExpired,
            zipfile.BadZipFile, json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
