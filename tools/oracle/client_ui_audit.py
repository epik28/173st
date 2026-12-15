#!/usr/bin/env python3
"""CLIENT-UI-001-C01 native options, world-creation and window audit.

The reference is the pinned Beta 1.7.3 client JAR driven by
``tools/oracle/src/ClientUiOracle.java``:

* ``co``/``nj``/``up``/``oz`` are real screen objects whose ``b()`` initGui runs
  over a real ``kv``; every widget id, position, size and label is read back
  from the real ``ke``/``ab``/``vz`` instances.
* ``fj`` runs over an ``Unsafe``-allocated ``Minecraft`` whose only overrides
  are the entry points that would otherwise need a window, a session or a
  world.  The real ``ro`` fields, the real ``fj.k()`` folder sanitizer and the
  real ``fj.a(nl,String)`` collision loop are executed.
* ``ht`` is the real enum and every label is ``kv.c(ht)`` on a real ``kv``.
* ``kv`` parses and serializes a synthetic options.txt through its real
  ``a()``/``b()``.
* ``hi`` -> ``mx`` -> ``fm`` write a real gzip ``level.dat`` into a disposable
  directory, read back with the real NBT reader ``as`` and a real ``ei``.

Window facts are bytecode-derived: the only ``new java.awt.Frame`` in the JAR
is in ``Minecraft.a(String,String,String)``; ``kq`` only stores that Frame, and
``Minecraft.a(fd)`` creates no window.

The checker verifies JAR/class hashes, requires every pinned ``javap``
evidence snippet and method descriptor, compiles and runs the oracle twice
(byte-identical stdout/stderr), parses all three TSV documents strictly,
recomputes the whole layout from the pinned formulas, compares
``audit.json``/``provenance.md`` and rejects mutated fixtures.  It only reads
the pinned JAR, the oracle sources and tests/fixtures/client_ui/; it never
reads or writes a world or save.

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
ORACLE = ROOT / "tools/oracle/src/ClientUiOracle.java"
STUBS = ROOT / "tools/oracle/src/client_ui_stubs"
FIXTURE = ROOT / "tests/fixtures/client_ui"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

#: Card classes first, then the supporting classes the capture touches.
CLASS_HASHES = {
    "Minecraft": "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3",
    "co": "fbed2b85003f6657636b82d7c38b288fbe9905d33876f72e4e40c7da5b1b9edf",
    "kv": "fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102",
    "ht": "9ec64f7211d02d1add19a93f12dcd8a0d7927a4c0e67918acaf345ddd8a6ee9d",
    "fj": "08f5fdc97bd5ea61ad89e7c4555f84ef2e65f51e974300a870bada283b99b4e7",
    "ro": "a2116d3ef14a01fe4c8f0244906e191419b4d526bd99cdb41afb005c463dbe67",
    "ke": "579a6c6f21a32752f3debc8d17f66abba9a7581f288f0e06603930ff7efef8d9",
    "ab": "b4b91aad80872be436a356cd57d7254bea9250349e53bb16fd14a3623eab7ced",
    "vz": "52eb7589330ff6cd492f16df54054201971e866e1033ccba63e3f634e1c72f6b",
    "da": "55349b76fb6119d1ea841fb3488b19b387a32abae0b2ce94b5e11706cc4b6890",
    "oz": "cc8f7789e10db045a9760df75705b342f5c52dc93c30b82d8734da3b8b67ca7e",
    "nj": "5ce441179afad9c700c9be8d86028434137c4412abc66f4492874b9a9fb76bf1",
    "up": "481e40e519915877fc4c085579b0aa82a0201ce795faefb475f1b72ff3293b2d",
    "hi": "f4a89d4268ba827357b151cc73c404be042d76132090224a3834a4ef2b5f43cf",
    "mx": "a0b3d564fd55705c52fc2fca350afcad516b224d03ca21ea9485908764f85417",
    "fm": "82f848599887eaf5cd033d6886db167a3abdf1680151ac9e61fd4ca71a22b529",
    "ei": "5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef",
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "fp": "3749b3ed11fd0ab6fd46c68645a897d6132350aa87346c745c220ce42f696e77",
    "nl": "80b95efa75075475687b8f121adb0df4f551f9d2a1d09fb27997eaad48ab6815",
    "nh": "31a2a0650ae239f216faf7c26b45c94b3db07964b453a40baea6ee408ed3e9a4",
    "in": "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63",
    "do": "c361dd8c809f5986c6d70a45c8e47a823d559316e5cc44228d4b9ee16f81bb41",
    "qb": "4c1524aeb93b82f91517c5ed5a3dcce02c1b110a9d65b3db7089cfc8a37cd7aa",
    "fq": "3f7aa8b27bb2075fd9e9a1414d5664248072a9c894a2a214cd55c6a795bbc40a",
    "nu": "a1a5701ec2180d01ddc604cc8c2e5aff1176b10faf83bdb64d2f1cc8c806ac4a",
    "as": "c840daad77df4a1ad92367abce5b3d2035362bc2b010df1ff7b4faee3bbfb652",
    "ij": "9db862e2ee83e95a2db7a8495594d2c0e0bbe904d96c3f09f167f2b47b72b8d0",
    "kq": "8ad0e039fb5636595214188cd83ac15a9cafad775802e788ccb2559ee9d4c6e5",
    "os": "d53eb2ca4c005c2dbc2fbdb752611f33615ebf403d031109b901482814238b1f",
    "px": "18055a199b913c956e5f816be5195fd86814927a93299b3ca1b913d6070c90fa",
}
CLASS_NAMES = tuple(CLASS_HASHES)
CLASS_ROLES = {
    "Minecraft": "window/Display/enter-world entry points",
    "co": "GuiOptions",
    "kv": "GameSettings/options.txt",
    "ht": "settings enum",
    "fj": "GuiCreateWorld",
    "ro": "GuiTextField",
    "ke": "GuiButton base",
    "ab": "GuiSmallButton/option button",
    "vz": "GuiSlider",
    "da": "GuiScreen",
    "oz": "GuiIngameMenu (pause)",
    "nj": "GuiVideoSettings",
    "up": "GuiControls",
    "hi": "SaveFormatOld",
    "mx": "SaveHandler (version 19132)",
    "fm": "SaveHandler/McRegion level.dat IO",
    "ei": "WorldInfo/level.dat Data",
    "fd": "World",
    "fp": "allowed file-name characters",
    "nl": "save-format interface (session stub)",
    "nh": "I18n translations",
    "in": "trig/blank helper",
    "do": "translation helper",
    "qb": "KeyBinding",
    "fq": "enum switch map",
    "nu": "NBT compound",
    "as": "NBT stream IO",
    "ij": "NBT tag base",
    "kq": "Minecraft subclass holding the single Frame",
    "os": "PlayerController stub target",
    "px": "mouse-look sensitivity formula",
}
SOURCE_FILE = "SourceFile"

#: Exact instruction windows (javap -p -s -c, offsets stripped) that establish
#: every constant used by the fixture rows and the reviewed behavior.
EVIDENCE = {
    "ht_ctor": ("ht",
        "private ht(java.lang.String, int, java.lang.String, boolean, boolean); "
        "descriptor: (Ljava/lang/String;ILjava/lang/String;ZZ)V Code: aload_0 aload_1 iload_2 "
        "invokespecial #53 // Method java/lang/Enum.\"<init>\":(Ljava/lang/String;I)V "
        "aload_0 aload_3 putfield #46 // Field p:Ljava/lang/String; "
        "aload_0 iload 4 putfield #44 // Field n:Z "
        "aload_0 iload 5 putfield #45 // Field o:Z"),
    "ht_slider": ("ht",
        "public boolean a(); descriptor: ()Z Code: aload_0 getfield #44 // Field n:Z ireturn"),
    "ht_toggle": ("ht",
        "public boolean b(); descriptor: ()Z Code: aload_0 getfield #45 // Field o:Z ireturn"),
    "ht_id": ("ht",
        "public int c(); descriptor: ()I Code: aload_0 invokevirtual #51 // Method ordinal:()I ireturn"),
    "ht_key": ("ht",
        "public java.lang.String d(); descriptor: ()Ljava/lang/String; Code: "
        "aload_0 getfield #46 // Field p:Ljava/lang/String; areturn"),
    "ht_music": ("ht",
        "ldc #9 // String MUSIC iconst_0 ldc #22 // String options.music iconst_1 iconst_0 "
        "invokespecial #49 // Method \"<init>\":(Ljava/lang/String;ILjava/lang/String;ZZ)V"),
    "ht_difficulty": ("ht",
        "ldc #4 // String DIFFICULTY bipush 9 ldc #17 // String options.difficulty iconst_0 iconst_0 "
        "invokespecial #49 // Method \"<init>\":(Ljava/lang/String;ILjava/lang/String;ZZ)V"),
    "ht_values": ("ht",
        "bipush 13 anewarray #28 // class ht"),
    "co_ctor": ("co",
        "public co(da, kv); descriptor: (Lda;Lkv;)V Code: aload_0 "
        "invokespecial #41 // Method da.\"<init>\":()V aload_0 ldc #2 // String Options "
        "putfield #19 // Field a:Ljava/lang/String; aload_0 aload_1 putfield #25 // Field i:Lda; "
        "aload_0 aload_2 putfield #26 // Field j:Lkv;"),
    "co_settings": ("co",
        "iconst_5 anewarray #10 // class ht dup iconst_0 getstatic #28 // Field ht.a:Lht; "
        "aastore dup iconst_1 getstatic #29 // Field ht.b:Lht; aastore "
        "dup iconst_2 getstatic #30 // Field ht.c:Lht; aastore "
        "dup iconst_3 getstatic #31 // Field ht.d:Lht; aastore "
        "dup iconst_4 getstatic #32 // Field ht.j:Lht; aastore putstatic #27 // Field l:[Lht;"),
    "co_position": ("co",
        "aload_0 getfield #21 // Field c:I iconst_2 idiv sipush 155 isub "
        "iload_2 iconst_2 irem sipush 160 imul iadd "
        "aload_0 getfield #22 // Field d:I bipush 6 idiv "
        "bipush 24 iload_2 iconst_1 ishr imul iadd"),
    "co_button": ("co",
        "ab.\"<init>\":(IIILht;Ljava/lang/String;)V"),
    "co_slider": ("co",
        "vz.\"<init>\":(IIILht;Ljava/lang/String;F)V"),
    "co_ids": ("co",
        "invokevirtual #45 // Method ht.c:()I"),
    "co_click_setting": ("co",
        "bipush 100 if_icmpge 57 aload_1 instanceof #7 // class ab ifeq 57 "
        "aload_0 getfield #26 // Field j:Lkv; aload_1 checkcast #7 // class ab "
        "invokevirtual #38 // Method ab.a:()Lht; iconst_1 "
        "invokevirtual #48 // Method kv.a:(Lht;I)V aload_1 aload_0 getfield #26 // Field j:Lkv; "
        "aload_1 getfield #34 // Field ke.f:I invokestatic #44 // Method ht.a:(I)Lht; "
        "invokevirtual #50 // Method kv.c:(Lht;)Ljava/lang/String; "
        "putfield #33 // Field ke.e:Ljava/lang/String;"),
    "co_click_video": ("co",
        "bipush 101 if_icmpne 95 aload_0 getfield #20 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #36 // Field net/minecraft/client/Minecraft.z:Lkv; "
        "invokevirtual #49 // Method kv.b:()V "
        "aload_0 getfield #20 // Field b:Lnet/minecraft/client/Minecraft; "
        "new #16 // class nj dup aload_0 aload_0 getfield #26 // Field j:Lkv; "
        "invokespecial #54 // Method nj.\"<init>\":(Lda;Lkv;)V "
        "invokevirtual #51 // Method net/minecraft/client/Minecraft.a:(Lda;)V"),
    "co_click_controls": ("co",
        "bipush 100 if_icmpne 133 aload_0 getfield #20 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #36 // Field net/minecraft/client/Minecraft.z:Lkv; "
        "invokevirtual #49 // Method kv.b:()V "
        "aload_0 getfield #20 // Field b:Lnet/minecraft/client/Minecraft; "
        "new #17 // class up dup aload_0 aload_0 getfield #26 // Field j:Lkv; "
        "invokespecial #55 // Method up.\"<init>\":(Lda;Lkv;)V "
        "invokevirtual #51 // Method net/minecraft/client/Minecraft.a:(Lda;)V"),
    "co_click_done": ("co",
        "sipush 200 if_icmpne 164 aload_0 getfield #20 // Field b:Lnet/minecraft/client/Minecraft; "
        "getfield #36 // Field net/minecraft/client/Minecraft.z:Lkv; "
        "invokevirtual #49 // Method kv.b:()V "
        "aload_0 getfield #20 // Field b:Lnet/minecraft/client/Minecraft; "
        "aload_0 getfield #25 // Field i:Lda; "
        "invokevirtual #51 // Method net/minecraft/client/Minecraft.a:(Lda;)V"),
    "co_title": ("co",
        "aload_0 getfield #24 // Field g:Lsj; aload_0 getfield #19 // Field a:Ljava/lang/String; "
        "aload_0 getfield #21 // Field c:I iconst_2 idiv bipush 20 ldc #1 // int 16777215 "
        "invokevirtual #39 // Method a:(Lsj;Ljava/lang/String;III)V"),
    "kv_noarg": ("kv",
        "public kv(); descriptor: ()V Code: aload_0 invokespecial #180 // Method java/lang/Object.\"<init>\":()V"),
    "kv_split": ("kv",
        "ldc #6 // String : invokevirtual #182 // Method java/lang/String.split:(Ljava/lang/String;)[Ljava/lang/String;"),
    "kv_load_music": ("kv",
        "ldc #46 // String music invokevirtual #181 // Method java/lang/String.equals:(Ljava/lang/Object;)Z "
        "ifeq 71 aload_0 aload_0 aload_3 iconst_1 aaload "
        "invokespecial #192 // Method a:(Ljava/lang/String;)F putfield #130 // Field a:F"),
    "kv_load_bool": ("kv",
        "ldc #29 // String invertYMouse invokevirtual #181 // Method java/lang/String.equals:(Ljava/lang/Object;)Z "
        "ifeq 138 aload_0 aload_3 iconst_1 aaload ldc #74 // String true "
        "invokevirtual #181 // Method java/lang/String.equals:(Ljava/lang/Object;)Z "
        "putfield #133 // Field d:Z"),
    "kv_load_lastserver": ("kv",
        "ldc #42 // String lastServer invokevirtual #181 // Method java/lang/String.equals:(Ljava/lang/Object;)Z "
        "ifeq 379 aload_3 arraylength iconst_2 if_icmplt 379"),
    "kv_load_keys": ("kv",
        "ldc #41 // String key_ invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "aload_0 getfield #152 // Field w:[Lqb; iload 4 aaload getfield #159 // Field qb.a:Ljava/lang/String; "
        "invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "invokevirtual #188 // Method java/lang/StringBuilder.toString:()Ljava/lang/String; "
        "invokevirtual #181 // Method java/lang/String.equals:(Ljava/lang/Object;)Z ifeq 445 "
        "aload_0 getfield #152 // Field w:[Lqb; iload 4 aaload aload_3 iconst_1 aaload "
        "invokestatic #179 // Method java/lang/Integer.parseInt:(Ljava/lang/String;)I putfield #160 // Field qb.b:I"),
    "kv_load_catch": ("kv",
        "ldc #11 // String Skipping bad option: invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "aload_2 invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "invokevirtual #188 // Method java/lang/StringBuilder.toString:()Ljava/lang/String; "
        "invokevirtual #173 // Method java/io/PrintStream.println:(Ljava/lang/String;)V"),
    "kv_float_parse": ("kv",
        "private float a(java.lang.String); descriptor: (Ljava/lang/String;)F Code: "
        "aload_1 ldc #74 // String true invokevirtual #181 // Method java/lang/String.equals:(Ljava/lang/Object;)Z "
        "ifeq 11 fconst_1 freturn aload_1 ldc #22 // String false "
        "invokevirtual #181 // Method java/lang/String.equals:(Ljava/lang/Object;)Z ifeq 22 fconst_0 freturn "
        "aload_1 invokestatic #178 // Method java/lang/Float.parseFloat:(Ljava/lang/String;)F freturn"),
    "kv_save_music": ("kv",
        "ldc #47 // String music: invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "aload_0 getfield #130 // Field a:F invokevirtual #184 // Method java/lang/StringBuilder.append:(F)Ljava/lang/StringBuilder;"),
    "kv_save_bool": ("kv",
        "ldc #30 // String invertYMouse: invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "aload_0 getfield #133 // Field d:Z invokevirtual #187 // Method java/lang/StringBuilder.append:(Z)Ljava/lang/StringBuilder;"),
    "kv_save_key": ("kv",
        "ldc #41 // String key_ invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "aload_0 getfield #152 // Field w:[Lqb; iload_2 aaload getfield #159 // Field qb.a:Ljava/lang/String; "
        "invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "ldc #6 // String : invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "aload_0 getfield #152 // Field w:[Lqb; iload_2 aaload getfield #160 // Field qb.b:I "
        "invokevirtual #185 // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;"),
    "kv_label_slider": ("kv",
        "fload 4 ldc #3 // float 200.0f fmul f2i invokevirtual #185 // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder; "
        "ldc #5 // String %"),
    "kv_label_off": ("kv",
        "ldc #58 // String options.off"),
    "kv_label_on": ("kv",
        "ldc #59 // String options.on"),
    "kv_label_minmax": ("kv",
        "fload 4 fconst_1 fcmpl ifne 114 new #91 // class java/lang/StringBuilder dup "
        "invokespecial #183 // Method java/lang/StringBuilder.\"<init>\":()V aload_3 "
        "invokevirtual #186 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "aload_2 ldc #64 // String options.sensitivity.max"),
    "fj_init": ("fj",
        "public fj(da); descriptor: (Lda;)V Code: aload_0 "
        "invokespecial #46 // Method da.\"<init>\":()V aload_0 aload_1 putfield #31 // Field a:Lda;"),
    "fj_create": ("fj",
        "iconst_0 aload_0 getfield #33 // Field c:I iconst_2 idiv bipush 100 isub "
        "aload_0 getfield #34 // Field d:I iconst_4 idiv bipush 96 iadd bipush 12 iadd"),
    "fj_cancel": ("fj",
        "iconst_1 aload_0 getfield #33 // Field c:I iconst_2 idiv bipush 100 isub "
        "aload_0 getfield #34 // Field d:I iconst_4 idiv bipush 120 iadd bipush 12 iadd"),
    "fj_name": ("fj",
        "new #30 // class ro dup aload_0 aload_0 getfield #36 // Field g:Lsj; "
        "aload_0 getfield #33 // Field c:I iconst_2 idiv bipush 100 isub bipush 60 "
        "sipush 200 bipush 20 aload_1 ldc #11 // String selectWorld.newWorld"),
    "fj_name_max": ("fj",
        "bipush 32 invokevirtual #77 // Method ro.a:(I)V"),
    "fj_seed": ("fj",
        "bipush 116 sipush 200 bipush 20 ldc #3 // String"),
    "fj_title": ("fj",
        "aload_0 getfield #36 // Field g:Lsj; aload 4 ldc #8 // String selectWorld.create "
        "invokevirtual #71 // Method nh.a:(Ljava/lang/String;)Ljava/lang/String; "
        "aload_0 getfield #33 // Field c:I iconst_2 idiv "
        "aload_0 getfield #34 // Field d:I iconst_4 idiv bipush 60 isub bipush 20 iadd"),
    "fj_name_label": ("fj",
        "ldc #9 // String selectWorld.enterName invokevirtual #71 // Method nh.a:(Ljava/lang/String;)Ljava/lang/String; "
        "aload_0 getfield #33 // Field c:I iconst_2 idiv bipush 100 isub bipush 47"),
    "fj_folder_label": ("fj",
        "ldc #12 // String selectWorld.resultFolder invokevirtual #71 // Method nh.a:(Ljava/lang/String;)Ljava/lang/String; "
        "invokevirtual #62 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "ldc #4 // String  invokevirtual #62 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "aload_0 getfield #39 // Field l:Ljava/lang/String; invokevirtual #62 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "invokevirtual #63 // Method java/lang/StringBuilder.toString:()Ljava/lang/String; "
        "aload_0 getfield #33 // Field c:I iconst_2 idiv bipush 100 isub bipush 85 "
        "ldc #1 // int 10526880 invokevirtual #52 // Method b:(Lsj;Ljava/lang/String;III)V"),
    "fj_seed_label": ("fj",
        "ldc #10 // String selectWorld.enterSeed invokevirtual #71 // Method nh.a:(Ljava/lang/String;)Ljava/lang/String; "
        "aload_0 getfield #33 // Field c:I iconst_2 idiv bipush 100 isub bipush 104"),
    "fj_seed_info": ("fj",
        "ldc #13 // String selectWorld.seedInfo invokevirtual #71 // Method nh.a:(Ljava/lang/String;)Ljava/lang/String; "
        "aload_0 getfield #33 // Field c:I iconst_2 idiv bipush 100 isub sipush 140"),
    "fj_folder_loop": ("fj",
        "getstatic #41 // Field fp.b:[C astore_1 aload_1 arraylength istore_2 iconst_0 istore_3 "
        "iload_3 iload_2 if_icmpge 54 aload_1 iload_3 caload istore 4 "
        "aload_0 aload_0 getfield #39 // Field l:Ljava/lang/String; iload 4 bipush 95 "
        "invokevirtual #59 // Method java/lang/String.replace:(CC)Ljava/lang/String; "
        "putfield #39 // Field l:Ljava/lang/String;"),
    "fj_blank": ("fj",
        "aload_0 getfield #39 // Field l:Ljava/lang/String; "
        "invokestatic #55 // Method in.a:(Ljava/lang/String;)Z ifeq 70 "
        "aload_0 ldc #6 // String World putfield #39 // Field l:Ljava/lang/String;"),
    "fj_collision": ("fj",
        "public static java.lang.String a(nl, java.lang.String); "
        "descriptor: (Lnl;Ljava/lang/String;)Ljava/lang/String; Code: "
        "aload_0 aload_1 invokeinterface #85, 2 // InterfaceMethod nl.b:(Ljava/lang/String;)Lei; ifnull 33 "
        "new #21 // class java/lang/StringBuilder dup "
        "invokespecial #61 // Method java/lang/StringBuilder.\"<init>\":()V aload_1 "
        "invokevirtual #62 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "ldc #5 // String - invokevirtual #62 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder; "
        "invokevirtual #63 // Method java/lang/StringBuilder.toString:()Ljava/lang/String; astore_1 goto 0 aload_1 areturn"),
    "fj_seed_random": ("fj",
        "new #23 // class java/util/Random dup invokespecial #64 // Method java/util/Random.\"<init>\":()V "
        "invokevirtual #65 // Method java/util/Random.nextLong:()J lstore_2"),
    "fj_seed_parse": ("fj",
        "aload 4 invokestatic #55 // Method in.a:(Ljava/lang/String;)Z ifne 115 "
        "aload 4 invokestatic #56 // Method java/lang/Long.parseLong:(Ljava/lang/String;)J lstore 5 "
        "lload 5 lconst_0 lcmp ifeq 103 lload 5 lstore_2"),
    "fj_seed_hash": ("fj",
        "invokevirtual #57 // Method java/lang/String.hashCode:()I i2l lstore_2"),
    "fj_seed_exception": ("fj",
        "Exception table: from to target type 86 103 106 Class java/lang/NumberFormatException"),
    "ab_init": ("ab",
        "public ab(int, int, int, ht, java.lang.String); descriptor: (IIILht;Ljava/lang/String;)V Code: "
        "aload_0 iload_1 iload_2 iload_3 sipush 150 bipush 20 aload 5 "
        "invokespecial #7 // Method ke.\"<init>\":(IIIIILjava/lang/String;)V"),
    "ab_setting": ("ab",
        "public ht a(); descriptor: ()Lht; Code: aload_0 getfield #5 // Field i:Lht; areturn"),
    "vz_init": ("vz",
        "public vz(int, int, int, ht, java.lang.String, float); descriptor: (IIILht;Ljava/lang/String;F)V Code: "
        "aload_0 iload_1 iload_2 iload_3 sipush 150 bipush 20 aload 5 "
        "invokespecial #16 // Method ke.\"<init>\":(IIIIILjava/lang/String;)V "
        "aload_0 fconst_1 putfield #13 // Field i:F aload_0 iconst_0 putfield #14 // Field j:Z "
        "aload_0 aconst_null putfield #15 // Field l:Lht; aload_0 aload 4 putfield #15 // Field l:Lht; "
        "aload_0 fload 6 putfield #13 // Field i:F"),
    "vz_clamp": ("vz",
        "iload_2 aload_0 getfield #9 // Field c:I iconst_4 iadd isub i2f "
        "aload_0 getfield #8 // Field a:I bipush 8 isub i2f fdiv putfield #13 // Field i:F "
        "aload_0 getfield #13 // Field i:F fconst_0 fcmpg ifge 51 "
        "aload_0 fconst_0 putfield #13 // Field i:F "
        "aload_0 getfield #13 // Field i:F fconst_1 fcmpl ifle 65 "
        "aload_0 fconst_1 putfield #13 // Field i:F"),
    "vz_click": ("vz",
        "public boolean c(net.minecraft.client.Minecraft, int, int); "
        "descriptor: (Lnet/minecraft/client/Minecraft;II)Z"),
    "ke_fields": ("ke",
        "public int c; descriptor: I public int d; descriptor: I "
        "public java.lang.String e; descriptor: Ljava/lang/String; "
        "public int f; descriptor: I public boolean g; descriptor: Z"),
    "ke_init": ("ke",
        "public ke(int, int, int, java.lang.String); descriptor: (IIILjava/lang/String;)V Code: "
        "aload_0 iload_1 iload_2 iload_3 sipush 200 bipush 20 aload 4 invokespecial #21 // Method \"<init>\":(IIIIILjava/lang/String;)V"),
    "ro_init": ("ro",
        "public ro(da, sj, int, int, int, int, java.lang.String); "
        "descriptor: (Lda;Lsj;IIIILjava/lang/String;)V"),
    "ro_max": ("ro",
        "public void a(int); descriptor: (I)V Code: aload_0 iload_1 putfield #22 // Field i:I"),
    "ro_append_limit": ("ro",
        "aload_0 getfield #21 // Field h:Ljava/lang/String; invokevirtual #28 // Method java/lang/String.length:()I "
        "aload_0 getfield #22 // Field i:I if_icmplt 176 aload_0 getfield #22 // Field i:I ifne 201"),
    "da_init": ("da",
        "public da(); descriptor: ()V Code: aload_0 invokespecial #80 // Method ub.\"<init>\":()V "
        "aload_0 new #15 // class java/util/ArrayList dup invokespecial #56 // Method java/util/ArrayList.\"<init>\":()V "
        "putfield #30 // Field e:Ljava/util/List;"),
    "da_fields": ("da",
        "public int c; descriptor: I public int d; descriptor: I "
        "protected java.util.List e; descriptor: Ljava/util/List; public boolean f; descriptor: Z"),
    "oz_layout": ("oz",
        "bipush -16 istore_1 aload_0 getfield #39 // Field e:Ljava/util/List; new #24 // class ke dup "
        "iconst_1 aload_0 getfield #37 // Field c:I iconst_2 idiv bipush 100 isub "
        "aload_0 getfield #38 // Field d:I iconst_4 idiv bipush 120 iadd iload_1 iadd"),
    "oz_options": ("oz",
        "iconst_0 aload_0 getfield #37 // Field c:I iconst_2 idiv bipush 100 isub "
        "aload_0 getfield #38 // Field d:I iconst_4 idiv bipush 96 iadd iload_1 iadd "
        "ldc #10 // String Options..."),
    "oz_buttons": ("oz",
        "iconst_4 aload_0 getfield #37 // Field c:I iconst_2 idiv bipush 100 isub "
        "aload_0 getfield #38 // Field d:I iconst_4 idiv bipush 24 iadd iload_1 iadd "
        "ldc #7 // String Back to game"),
    "nj_settings": ("nj",
        "bipush 8 anewarray #7 // class ht dup iconst_0 getstatic #21 // Field ht.k:Lht; aastore "
        "dup iconst_1 getstatic #16 // Field ht.e:Lht; aastore dup iconst_2 getstatic #22 // Field ht.l:Lht; aastore "
        "dup iconst_3 getstatic #20 // Field ht.i:Lht; aastore dup iconst_4 getstatic #18 // Field ht.g:Lht; aastore "
        "dup iconst_5 getstatic #17 // Field ht.f:Lht; aastore dup bipush 6 getstatic #23 // Field ht.m:Lht; aastore "
        "dup bipush 7 getstatic #19 // Field ht.h:Lht; aastore putstatic #38 // Field l:[Lht;"),
    "up_grid": ("up",
        "private int k(); descriptor: ()I Code: aload_0 getfield #21 // Field c:I iconst_2 idiv sipush 155 isub ireturn"),
    "up_buttons": ("up",
        "iload_3 iload_2 iload_3 iconst_2 irem sipush 160 imul iadd "
        "aload_0 getfield #22 // Field d:I bipush 6 idiv bipush 24 iload_3 iconst_1 ishr imul iadd "
        "bipush 70 bipush 20"),
    "hi_open": ("hi",
        "new #24 // class mx dup aload_0 getfield #34 // Field a:Ljava/io/File; aload_1 iload_2 "
        "invokespecial #80 // Method mx.\"<init>\":(Ljava/io/File;Ljava/lang/String;Z)V"),
    "mx_init": ("mx",
        "public mx(java.io.File, java.lang.String, boolean); descriptor: (Ljava/io/File;Ljava/lang/String;Z)V"),
    "mx_version": ("mx",
        "aload_1 sipush 19132 invokevirtual #8 // Method ei.d:(I)V"),
    "fm_data_dir": ("fm",
        "new #18 // class java/io/File dup aload_0 getfield #34 // Field b:Ljava/io/File; "
        "ldc #7 // String data invokespecial #50 // Method java/io/File.\"<init>\":(Ljava/io/File;Ljava/lang/String;)V "
        "putfield #36 // Field d:Ljava/io/File;"),
    "fm_session": ("fm",
        "ldc #12 // String session.lock invokespecial #50 // Method java/io/File.\"<init>\":(Ljava/io/File;Ljava/lang/String;)V "
        "astore_1 new #17 // class java/io/DataOutputStream dup new #20 // class java/io/FileOutputStream "
        "dup aload_1 invokespecial #56 // Method java/io/FileOutputStream.\"<init>\":(Ljava/io/File;)V "
        "invokespecial #47 // Method java/io/DataOutputStream.\"<init>\":(Ljava/io/OutputStream;)V astore_2 "
        "aload_2 aload_0 getfield #37 // Field e:J invokevirtual #49 // Method java/io/DataOutputStream.writeLong:(J)V"),
    "fm_atomic": ("fm",
        "aload 6 invokevirtual #52 // Method java/io/File.exists:()Z ifeq 96 "
        "aload 6 invokevirtual #51 // Method java/io/File.delete:()Z pop "
        "aload 7 aload 6 invokevirtual #54 // Method java/io/File.renameTo:(Ljava/io/File;)Z pop "
        "aload 7 invokevirtual #52 // Method java/io/File.exists:()Z ifeq 118 "
        "aload 7 invokevirtual #51 // Method java/io/File.delete:()Z"),
    "fm_atomic_new": ("fm",
        "ldc #9 // String level.dat_new invokespecial #50 // Method java/io/File.\"<init>\":(Ljava/io/File;Ljava/lang/String;)V"),
    "fm_atomic_old": ("fm",
        "ldc #10 // String level.dat_old invokespecial #50 // Method java/io/File.\"<init>\":(Ljava/io/File;Ljava/lang/String;)V"),
    "fm_data": ("fm",
        "ldc #3 // String Data aload_3 invokevirtual #67 // Method nu.a:(Ljava/lang/String;Lij;)V"),
    "ei_ctor": ("ei",
        "public ei(long, java.lang.String); descriptor: (JLjava/lang/String;)V Code: aload_0 "
        "invokespecial #39 // Method java/lang/Object.\"<init>\":()V aload_0 lload_1 putfield #22 // Field a:J "
        "aload_0 aload_3 putfield #31 // Field j:Ljava/lang/String;"),
    "ei_data": ("ei",
        "private void a(nu, nu); descriptor: (Lnu;Lnu;)V Code: aload_1 ldc #5 // String RandomSeed "
        "aload_0 getfield #22 // Field a:J invokevirtual #43 // Method nu.a:(Ljava/lang/String;J)V "
        "aload_1 ldc #7 // String SpawnX aload_0 getfield #23 // Field b:I invokevirtual #42 // Method nu.a:(Ljava/lang/String;I)V "
        "aload_1 ldc #8 // String SpawnY aload_0 getfield #24 // Field c:I invokevirtual #42 // Method nu.a:(Ljava/lang/String;I)V "
        "aload_1 ldc #9 // String SpawnZ aload_0 getfield #25 // Field d:I invokevirtual #42 // Method nu.a:(Ljava/lang/String;I)V "
        "aload_1 ldc #10 // String Time aload_0 getfield #26 // Field e:J invokevirtual #43 // Method nu.a:(Ljava/lang/String;J)V "
        "aload_1 ldc #6 // String SizeOnDisk aload_0 getfield #28 // Field g:J invokevirtual #43 // Method nu.a:(Ljava/lang/String;J)V "
        "aload_1 ldc #2 // String LastPlayed invokestatic #40 // Method java/lang/System.currentTimeMillis:()J invokevirtual #43 // Method nu.a:(Ljava/lang/String;J)V "
        "aload_1 ldc #3 // String LevelName aload_0 getfield #31 // Field j:Ljava/lang/String; invokevirtual #44 // Method nu.a:(Ljava/lang/String;Ljava/lang/String;)V "
        "aload_1 ldc #15 // String version aload_0 getfield #32 // Field k:I invokevirtual #42 // Method nu.a:(Ljava/lang/String;I)V "
        "aload_1 ldc #11 // String rainTime aload_0 getfield #34 // Field m:I invokevirtual #42 // Method nu.a:(Ljava/lang/String;I)V "
        "aload_1 ldc #12 // String raining aload_0 getfield #33 // Field l:Z invokevirtual #46 // Method nu.a:(Ljava/lang/String;Z)V "
        "aload_1 ldc #13 // String thunderTime aload_0 getfield #36 // Field o:I invokevirtual #42 // Method nu.a:(Ljava/lang/String;I)V "
        "aload_1 ldc #14 // String thundering aload_0 getfield #35 // Field n:Z invokevirtual #46 // Method nu.a:(Ljava/lang/String;Z)V"),
    "ei_player": ("ei",
        "aload_2 ifnull 140 aload_1 ldc #4 // String Player aload_2 invokevirtual #45 // Method nu.a:(Ljava/lang/String;Lnu;)V"),
    "fp_chars": ("fp",
        "bipush 15 newarray char dup iconst_0 bipush 47 castore dup iconst_1 bipush 10 castore "
        "dup iconst_2 bipush 13 castore dup iconst_3 bipush 9 castore dup iconst_4 iconst_0 castore "
        "dup iconst_5 bipush 12 castore dup bipush 6 bipush 96 castore dup bipush 7 bipush 63 castore "
        "dup bipush 8 bipush 42 castore dup bipush 9 bipush 92 castore dup bipush 10 bipush 60 castore "
        "dup bipush 11 bipush 62 castore dup bipush 12 bipush 124 castore dup bipush 13 bipush 34 castore "
        "dup bipush 14 bipush 58 castore putstatic #14 // Field b:[C"),
    "mc_frame": ("Minecraft",
        "new #119 // class java/awt/Frame dup ldc #43 // String Minecraft "
        "invokespecial #443 // Method java/awt/Frame.\"<init>\":(Ljava/lang/String;)V"),
    "mc_canvas": ("Minecraft",
        "new #116 // class java/awt/Canvas dup invokespecial #437 // Method java/awt/Canvas.\"<init>\":()V astore 6 "
        "aload 5 new #115 // class java/awt/BorderLayout dup invokespecial #436 // Method java/awt/BorderLayout.\"<init>\":()V "
        "invokevirtual #447 // Method java/awt/Frame.setLayout:(Ljava/awt/LayoutManager;)V "
        "aload 5 aload 6 ldc #34 // String Center invokevirtual #444 // Method java/awt/Frame.add:(Ljava/awt/Component;Ljava/lang/Object;)V "
        "aload 6 new #118 // class java/awt/Dimension dup sipush 854 sipush 480 "
        "invokespecial #442 // Method java/awt/Dimension.\"<init>\":(II)V "
        "invokevirtual #441 // Method java/awt/Canvas.setPreferredSize:(Ljava/awt/Dimension;)V"),
    "mc_kq": ("Minecraft",
        "new #145 // class kq dup aload 5 aload 6 aconst_null sipush 854 sipush 480 iload_3 aload 5 "
        "invokespecial #503 // Method kq.\"<init>\":(Ljava/awt/Component;Ljava/awt/Canvas;Lnet/minecraft/client/MinecraftApplet;IIZLjava/awt/Frame;)V"),
    "mc_visible": ("Minecraft",
        "aload 5 iconst_1 invokevirtual #449 // Method java/awt/Frame.setVisible:(Z)V"),
    "mc_listener": ("Minecraft",
        "aload 5 new #142 // class kj dup aload 7 aload 8 "
        "invokespecial #500 // Method kj.\"<init>\":(Lnet/minecraft/client/Minecraft;Ljava/lang/Thread;)V "
        "invokevirtual #445 // Method java/awt/Frame.addWindowListener:(Ljava/awt/event/WindowListener;)V"),
    "mc_display_parent": ("Minecraft",
        "aload_0 getfield #311 // Field m:Ljava/awt/Canvas; "
        "invokestatic #604 // Method org/lwjgl/opengl/Display.setParent:(Ljava/awt/Canvas;)V"),
    "mc_display_create": ("Minecraft",
        "ldc #44 // String Minecraft Minecraft Beta 1.7.3 "
        "invokestatic #605 // Method org/lwjgl/opengl/Display.setTitle:(Ljava/lang/String;)V "
        "invokestatic #596 // Method org/lwjgl/opengl/Display.create:()V"),
    "mc_enter_world": ("Minecraft",
        "public void a(fd); descriptor: (Lfd;)V"),
    "px_sensitivity": ("px",
        "getfield #189 // Field net/minecraft/client/Minecraft.z:Lkv; getfield #143 // Field kv.c:F "
        "ldc #22 // float 0.6f fmul ldc #17 // float 0.2f fadd fstore_2 "
        "fload_2 fload_2 fmul fload_2 fmul ldc #31 // float 8.0f fmul fstore_3 "
        "aload_0 getfield #214 // Field j:Lnet/minecraft/client/Minecraft; "
        "getfield #174 // Field net/minecraft/client/Minecraft.C:Lvy; getfield #240 // Field vy.a:I "
        "i2f fload_3 fmul fstore 4 "
        "aload_0 getfield #214 // Field j:Lnet/minecraft/client/Minecraft; "
        "getfield #174 // Field net/minecraft/client/Minecraft.C:Lvy; getfield #241 // Field vy.b:I "
        "i2f fload_3 fmul fstore 5"),
    "kq_frame_field": ("kq",
        "final java.awt.Frame a; descriptor: Ljava/awt/Frame;"),
    "kq_screen": ("kq",
        "public void a(mh); descriptor: (Lmh;)V Code: aload_0 getfield #6 // Field a:Ljava/awt/Frame; "
        "invokevirtual #9 // Method java/awt/Frame.removeAll:()V aload_0 getfield #6 // Field a:Ljava/awt/Frame; "
        "new #2 // class cb dup aload_1 invokespecial #7 // Method cb.\"<init>\":(Lmh;)V "
        "ldc #1 // String Center invokevirtual #8 // Method java/awt/Frame.add:(Ljava/awt/Component;Ljava/lang/Object;)V "
        "aload_0 getfield #6 // Field a:Ljava/awt/Frame; invokevirtual #10 // Method java/awt/Frame.validate:()V"),
}

#: Methods that must exist with these exact descriptors.
METHOD_DESCRIPTORS = {
    "co_init": ("co", "<init>", "(Lda;Lkv;)V"),
    "co_init_gui": ("co", "b", "()V"),
    "co_action": ("co", "a", "(Lke;)V"),
    "co_draw": ("co", "a", "(IIF)V"),
    "ht_slider": ("ht", "a", "()Z"),
    "ht_toggle": ("ht", "b", "()Z"),
    "ht_id": ("ht", "c", "()I"),
    "ht_key": ("ht", "d", "()Ljava/lang/String;"),
    "ht_lookup": ("ht", "a", "(I)Lht;"),
    "kv_noarg": ("kv", "<init>", "()V"),
    "kv_load": ("kv", "a", "()V"),
    "kv_save": ("kv", "b", "()V"),
    "kv_set_float": ("kv", "a", "(Lht;F)V"),
    "kv_set_int": ("kv", "a", "(Lht;I)V"),
    "kv_get_float": ("kv", "a", "(Lht;)F"),
    "kv_get_bool": ("kv", "b", "(Lht;)Z"),
    "kv_label": ("kv", "c", "(Lht;)Ljava/lang/String;"),
    "kv_key_name": ("kv", "b", "(I)Ljava/lang/String;"),
    "fj_init": ("fj", "<init>", "(Lda;)V"),
    "fj_init_gui": ("fj", "b", "()V"),
    "fj_action": ("fj", "a", "(Lke;)V"),
    "fj_folder": ("fj", "a", "(Lnl;Ljava/lang/String;)Ljava/lang/String;"),
    "fj_key": ("fj", "a", "(CI)V"),
    "fj_mouse": ("fj", "a", "(III)V"),
    "fj_draw": ("fj", "a", "(IIF)V"),
    "fj_close": ("fj", "j", "()V"),
    "ro_init": ("ro", "<init>", "(Lda;Lsj;IIIILjava/lang/String;)V"),
    "ro_max": ("ro", "a", "(I)V"),
    "ro_text": ("ro", "a", "()Ljava/lang/String;"),
    "ke_init": ("ke", "<init>", "(IIILjava/lang/String;)V"),
    "ke_init_full": ("ke", "<init>", "(IIIIILjava/lang/String;)V"),
    "ab_init": ("ab", "<init>", "(IIILht;Ljava/lang/String;)V"),
    "ab_setting": ("ab", "a", "()Lht;"),
    "vz_init": ("vz", "<init>", "(IIILht;Ljava/lang/String;F)V"),
    "vz_click": ("vz", "c", "(Lnet/minecraft/client/Minecraft;II)Z"),
    "da_init": ("da", "<init>", "()V"),
    "da_draw_widgets": ("da", "a", "(IIF)V"),
    "da_click": ("da", "a", "(III)V"),
    "oz_init": ("oz", "<init>", "()V"),
    "oz_init_gui": ("oz", "b", "()V"),
    "nj_init": ("nj", "<init>", "(Lda;Lkv;)V"),
    "nj_init_gui": ("nj", "b", "()V"),
    "up_init": ("up", "<init>", "(Lda;Lkv;)V"),
    "up_init_gui": ("up", "b", "()V"),
    "up_key": ("up", "a", "(CI)V"),
    "hi_init": ("hi", "<init>", "(Ljava/io/File;)V"),
    "hi_world": ("hi", "a", "(Ljava/lang/String;Z)Lwt;"),
    "mx_init": ("mx", "<init>", "(Ljava/io/File;Ljava/lang/String;Z)V"),
    "mx_save": ("mx", "a", "(Lei;Ljava/util/List;)V"),
    "fm_init": ("fm", "<init>", "(Ljava/io/File;Ljava/lang/String;Z)V"),
    "fm_level": ("fm", "c", "()Lei;"),
    "fm_save": ("fm", "a", "(Lei;Ljava/util/List;)V"),
    "ei_init": ("ei", "<init>", "(JLjava/lang/String;)V"),
    "ei_nbt": ("ei", "a", "(Ljava/util/List;)Lnu;"),
    "mc_launch": ("Minecraft", "a", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"),
    "mc_display_init": ("Minecraft", "a", "()V"),
    "mc_enter_world": ("Minecraft", "a", "(Lfd;)V"),
    "mc_set_screen": ("Minecraft", "a", "(Lda;)V"),
    "mc_create_world": ("Minecraft", "a", "(Ljava/lang/String;Ljava/lang/String;J)V"),
    "px_mouse": ("px", "b", "(F)V"),
}

#: Positive window plus substrings that must NOT appear inside that method.
NEGATIVE_EVIDENCE = {
    "mc_enter_world_no_window": ("Minecraft", "public void a(fd);",
                                 ["java/awt/Frame", "org/lwjgl/opengl/Display"]),
}

VIEWPORTS = ((320, 240), (854, 480), (1024, 768))
VIEWPORT_NAMES = tuple("%dx%d" % size for size in VIEWPORTS)

HT_TABLE = [
    (0, "MUSIC", 1, 0, "options.music"),
    (1, "SOUND", 1, 0, "options.sound"),
    (2, "INVERT_MOUSE", 0, 1, "options.invertMouse"),
    (3, "SENSITIVITY", 1, 0, "options.sensitivity"),
    (4, "RENDER_DISTANCE", 0, 0, "options.renderDistance"),
    (5, "VIEW_BOBBING", 0, 1, "options.viewBobbing"),
    (6, "ANAGLYPH", 0, 1, "options.anaglyph"),
    (7, "ADVANCED_OPENGL", 0, 1, "options.advancedOpengl"),
    (8, "FRAMERATE_LIMIT", 0, 0, "options.framerateLimit"),
    (9, "DIFFICULTY", 0, 0, "options.difficulty"),
    (10, "GRAPHICS", 0, 0, "options.graphics"),
    (11, "AMBIENT_OCCLUSION", 0, 1, "options.ao"),
    (12, "GUI_SCALE", 0, 0, "options.guiScale"),
]
HT_BY_NAME = {row[1]: row for row in HT_TABLE}

LABEL_ROWS = [
    ("MUSIC", "default", "-", "Music: 100%"),
    ("SOUND", "default", "-", "Sound: 100%"),
    ("INVERT_MOUSE", "default", "-", "Invert Mouse: OFF"),
    ("SENSITIVITY", "default", "-", "Sensitivity: 100%"),
    ("RENDER_DISTANCE", "default", "-", "Render Distance: Far"),
    ("VIEW_BOBBING", "default", "-", "View Bobbing: ON"),
    ("ANAGLYPH", "default", "-", "3D Anaglyph: OFF"),
    ("ADVANCED_OPENGL", "default", "-", "Advanced OpenGL: OFF"),
    ("FRAMERATE_LIMIT", "default", "-", "Performance: Balanced"),
    ("DIFFICULTY", "default", "-", "Difficulty: Normal"),
    ("GRAPHICS", "default", "-", "Graphics: Fancy"),
    ("AMBIENT_OCCLUSION", "default", "-", "Smooth Lighting: ON"),
    ("GUI_SCALE", "default", "-", "GUI Scale: Auto"),
    ("MUSIC", "variant_a", "bits:00000000", "Music: OFF"),
    ("SOUND", "variant_b", "bits:3f000000", "Sound: 50%"),
    ("SENSITIVITY", "variant_c", "bits:00000000", "Sensitivity: *yawn*"),
    ("SENSITIVITY", "variant_c", "bits:3f800000", "Sensitivity: HYPERSPEED!!!"),
    ("INVERT_MOUSE", "variant_d", "int:1", "Invert Mouse: ON"),
    ("VIEW_BOBBING", "variant_f", "int:0", "View Bobbing: OFF"),
    ("ANAGLYPH", "variant_g", "int:1", "3D Anaglyph: ON"),
    ("ADVANCED_OPENGL", "variant_h", "int:1", "Advanced OpenGL: ON"),
    ("GRAPHICS", "variant_j", "int:0", "Graphics: Fast"),
    ("AMBIENT_OCCLUSION", "variant_k", "int:0", "Smooth Lighting: OFF"),
    ("RENDER_DISTANCE", "variant_e", "int:2", "Render Distance: Short"),
    ("DIFFICULTY", "variant_y", "int:3", "Difficulty: Hard"),
    ("GUI_SCALE", "variant_I", "int:3", "GUI Scale: Large"),
    ("FRAMERATE_LIMIT", "variant_i", "int:0", "Performance: Max FPS"),
]
DEFAULT_LABEL = {name: label for ht_name, variant, _, label in LABEL_ROWS
                 if variant == "default" for name in [ht_name]}

OPTIONS_DEFAULT_LINES = [
    "music:1.0", "sound:1.0", "invertYMouse:false", "mouseSensitivity:0.5",
    "viewDistance:0", "guiScale:0", "bobView:true", "anaglyph3d:false",
    "advancedOpengl:false", "fpsLimit:1", "difficulty:2", "fancyGraphics:true",
    "ao:true", "skin:Default", "lastServer:", "key_key.forward:17",
    "key_key.left:30", "key_key.back:31", "key_key.right:32", "key_key.jump:57",
    "key_key.sneak:42", "key_key.drop:16", "key_key.inventory:18",
    "key_key.chat:20", "key_key.fog:33",
]
OPTIONS_INPUT_LINES = [
    "music:0.5", "sound:true", "mouseSensitivity:0.25", "invertYMouse:true",
    "viewDistance:3", "guiScale:2", "bobView:false", "anaglyph3d:true",
    "advancedOpengl:false", "fpsLimit:0", "difficulty:3", "fancyGraphics:false",
    "ao:true", "skin:test/skin.png", "lastServer:example.com:25565",
    "key_forward:17", "key_left:30", "key_back:31", "key_right:32",
    "key_jump:57", "key_sneak:42", "key_drop:16", "key_inventory:18",
    "key_chat:20", "key_fog:33", "unknownKey:42", "music:0.75",
    "viewDistance:abc", "music", "sound:",
]
OPTIONS_SKIPPED = [
    "Skipping bad option: viewDistance:abc",
    "Skipping bad option: music",
    "Skipping bad option: sound:",
]
OPTIONS_FIELDS = [
    ("a", "float", "3f400000"), ("b", "float", "3f800000"),
    ("c", "float", "3e800000"), ("d", "bool", "1"), ("e", "int", "3"),
    ("f", "bool", "0"), ("g", "bool", "1"), ("h", "bool", "0"),
    ("i", "int", "0"), ("j", "bool", "0"), ("k", "bool", "1"),
    ("l", "string", "test/skin.png"), ("C", "string", "example.com"),
    ("I", "int", "2"), ("y", "int", "3"),
    ("key_forward", "int", "17"), ("key_left", "int", "30"),
    ("key_back", "int", "31"), ("key_right", "int", "32"),
    ("key_jump", "int", "57"), ("key_sneak", "int", "42"),
    ("key_drop", "int", "16"), ("key_inventory", "int", "18"),
    ("key_chat", "int", "20"), ("key_fog", "int", "33"),
]
OPTIONS_SAVE_LINES = [
    "music:0.75", "sound:1.0", "invertYMouse:true", "mouseSensitivity:0.25",
    "viewDistance:3", "guiScale:2", "bobView:false", "anaglyph3d:true",
    "advancedOpengl:false", "fpsLimit:0", "difficulty:3", "fancyGraphics:false",
    "ao:true", "skin:test/skin.png", "lastServer:example.com",
    "key_key.forward:17", "key_key.left:30", "key_key.back:31",
    "key_key.right:32", "key_key.jump:57", "key_key.sneak:42",
    "key_key.drop:16", "key_key.inventory:18", "key_key.chat:20",
    "key_key.fog:33",
]
OPTIONS_ROUNDTRIP = [(name, kind, value, "1") for name, kind, value in OPTIONS_FIELDS]

FP_ROWS = [
    (0, 47, "/"), (1, 10, "\\n"), (2, 13, "\\r"), (3, 9, "\\t"),
    (4, 0, "\\0"), (5, 12, "\\f"), (6, 96, "`"), (7, 63, "?"),
    (8, 42, "*"), (9, 92, "\\\\"), (10, 60, "<"), (11, 62, ">"),
    (12, 124, "|"), (13, 34, "\""), (14, 58, ":"),
]
FP_COMBINED = ("17", "a_______________b")
FP_BLANK = ("World", "World")
FOLDER_COLLISION = [
    ("-", "World", "World"),
    ("World", "World", "World-"),
    ("World,World-", "World", "World--"),
    ("a_b", "a_b", "a_b-"),
]
SEED_ROWS = [
    ("(empty)", "random"), ("'0'", "random"), ("'123'", "123"),
    ("'-42'", "-42"), ("'abc'", "96354"), ("' 123 '", "31062094"),
    ("'0x10'", "1546855"),
]
LEVEL_DAT_FILE_ROWS = [
    ("data", "dir", "0"), ("level.dat", "file", "gzip"),
    ("level.dat_old", "file", "3"), ("session.lock", "file", "8"),
    ("level.dat_old", "content", "OLD"), ("level.dat_new", "exists", "false"),
    ("level.dat", "magic", "1f8b"),
]
LEVEL_DAT_FIELDS = [
    ("LastPlayed", 4, "long", "now"),
    ("LevelName", 8, "string", "Test World"),
    ("RandomSeed", 4, "long", "1234"),
    ("SizeOnDisk", 4, "long", "4096"),
    ("SpawnX", 3, "int", "10"),
    ("SpawnY", 3, "int", "64"),
    ("SpawnZ", 3, "int", "-3"),
    ("Time", 4, "long", "6000"),
    ("rainTime", 3, "int", "100"),
    ("raining", 1, "byte", "1"),
    ("thunderTime", 3, "int", "200"),
    ("thundering", 1, "byte", "0"),
    ("version", 3, "int", "19132"),
]
LEVEL_DAT_READBACK = [
    ("RandomSeed", "1234"), ("SpawnX", "10"), ("SpawnY", "64"),
    ("SpawnZ", "-3"), ("Time", "6000"), ("SizeOnDisk", "4096"),
    ("LevelName", "Test World"), ("version", "19132"),
    ("thundering", "false"), ("thunderTime", "200"),
    ("raining", "true"), ("rainTime", "100"),
]
WINDOW_ROWS = [
    ("frame_sites", "1"), ("frame_class", "Minecraft"),
    ("frame_method", "a(String,String,String)"), ("frame_holder", "kq.a"),
    ("display_parent", "Minecraft.a()"),
    ("enter_world", "Minecraft.a(fd) creates no Frame/Display"),
]

LAYOUT_HEADER = "#CLIENT_UI_LAYOUT 1 " + JAR_SHA256
SETTINGS_HEADER = "#CLIENT_UI_SETTINGS 1 " + JAR_SHA256
WORLD_HEADER = "#CLIENT_UI_WORLD_CREATE 1 " + JAR_SHA256

OPTIONS_ORDER = ("MUSIC", "SOUND", "INVERT_MOUSE", "SENSITIVITY", "DIFFICULTY")
VIDEO_ORDER = ("GRAPHICS", "RENDER_DISTANCE", "AMBIENT_OCCLUSION", "FRAMERATE_LIMIT",
               "ANAGLYPH", "VIEW_BOBBING", "GUI_SCALE", "ADVANCED_OPENGL")
KEY_CODES = (17, 30, 31, 32, 57, 42, 16, 18, 20, 33)
OPTIONS_SLIDER_BITS = {"MUSIC": "3f800000", "SOUND": "3f800000",
                       "SENSITIVITY": "3f000000"}

WORLD_CREATE_TEXTS = (
    ("title", "selectWorld.create", "Create New World"),
    ("name_label", "selectWorld.enterName", "World Name"),
    ("folder_prefix", "selectWorld.resultFolder", "Will be saved in:"),
    ("seed_label", "selectWorld.enterSeed", "Seed for the World Generator"),
    ("seed_info", "selectWorld.seedInfo", "Leave blank for a random seed"),
)
WORLD_CREATE_ANCHORS = ("title", "name_label", "folder_label", "seed_label", "seed_info")

CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
HEX8 = re.compile(r"[0-9a-f]{8}")
PRINTABLE = re.compile(r"[ -~]{1,200}")

MAX_BYTES = 32 * 1024 * 1024
JVM_TIMEOUT = 60
COMPILE_TIMEOUT = 240
JAVAP_TIMEOUT = 30

VERIFIER_COMMAND = "python3 tools/oracle/client_ui_audit.py --jar " + JAR_SOURCE
CAPTURE_COMMAND = VERIFIER_COMMAND + " --write"
ORACLE_COMMAND = ("java -cp <compiled-classes>:" + JAR_SOURCE
                  + " ClientUiOracle " + JAR_SOURCE)
JAVAP_NAMES = {"Minecraft": "net.minecraft.client.Minecraft"}


class ClientUiError(ValueError):
    """Strict protocol or provenance violation."""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


# --------------------------------------------------------------- JAR/classes

def class_entry(name):
    return "net/minecraft/client/Minecraft.class" if name == "Minecraft" else name + ".class"


def pinned_jar(path):
    path = Path(path)
    if not path.is_file():
        raise ClientUiError("missing pinned client JAR")
    data = path.read_bytes()
    if len(data) != JAR_SIZE:
        raise ClientUiError("wrong client JAR size")
    if sha256(data) != JAR_SHA256:
        raise ClientUiError("wrong client JAR SHA-256")
    return path.resolve()


def class_hashes(jar):
    try:
        with zipfile.ZipFile(jar) as archive:
            return {name: sha256(archive.read(class_entry(name))) for name in CLASS_NAMES}
    except (KeyError, zipfile.BadZipFile) as error:
        raise ClientUiError("cannot verify pinned JAR class entries: %s" % error) from error


def verify_classes(jar):
    found = class_hashes(jar)
    if found != CLASS_HASHES:
        wrong = sorted(name for name in CLASS_HASHES if found.get(name) != CLASS_HASHES[name])
        raise ClientUiError("pinned class SHA-256 mismatch: " + ",".join(wrong))
    return found


def _constant_pool(data):
    if data[:4] != b"\xca\xfe\xba\xbe":
        raise ClientUiError("class file magic mismatch")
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
            raise ClientUiError("unsupported class constant pool tag %d" % tag)
        index += 1
    return pool, position


def source_file_attribute(data):
    """Extract the SourceFile attribute of one class file (u2 name index -> UTF-8)."""
    pool, position = _constant_pool(data)
    position += 6
    interfaces = struct.unpack(">H", data[position:position + 2])[0]
    position += 2 + 2 * interfaces
    for _ in range(2):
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
        return {name: source_file_attribute(archive.read(class_entry(name)))
                for name in CLASS_NAMES}


def frame_sites(jar):
    """Classes whose constant pool mentions java.awt.Frame (bytecode fact)."""
    found = []
    with zipfile.ZipFile(jar) as archive:
        for entry in archive.namelist():
            if not entry.endswith(".class"):
                continue
            pool, _ = _constant_pool(archive.read(entry))
            if b"java/awt/Frame" in pool.values():
                found.append(entry[:-len(".class")].replace("net/minecraft/client/", ""))
    return sorted(found)


def oracle_sources():
    sources = [ORACLE] + sorted(STUBS.rglob("*.java"))
    for path in sources:
        if not path.is_file():
            raise ClientUiError("missing oracle source: " + str(path))
    return sources


def oracle_source_hashes():
    records = {}
    for path in oracle_sources():
        relative = path.relative_to(ROOT / "tools/oracle/src").as_posix()
        records[relative] = sha256(path.read_bytes())
    return records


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
        raise ClientUiError("javap unavailable")
    wanted = sorted(classes or {name for name, _ in EVIDENCE.values()} |
                    {entry[0] for entry in METHOD_DESCRIPTORS.values()} |
                    {entry[0] for entry in NEGATIVE_EVIDENCE.values()})
    outputs = {}
    for class_name in wanted:
        result = subprocess.run(
            [javap, "-classpath", str(jar), "-p", "-s", "-c", JAVAP_NAMES.get(class_name, class_name)],
            capture_output=True, text=True, timeout=JAVAP_TIMEOUT, check=False)
        if result.returncode:
            raise ClientUiError("javap rejected native class %s: %s"
                                % (class_name, result.stderr.strip()[:1000]))
        outputs[class_name] = result.stdout
    return outputs


def method_window(text, declaration):
    """Lines of one javap method, from its declaration to the next member."""
    lines = text.splitlines()
    start = None
    for index, line in enumerate(lines):
        if line.strip() == declaration:
            start = index
            break
    if start is None:
        raise ClientUiError("javap method declaration not found: " + declaration)
    end = len(lines)
    for index in range(start + 1, len(lines)):
        stripped = lines[index].strip()
        if re.match(r"(public|private|protected|static)\b.*;\s*$", stripped) and \
                not stripped.startswith("descriptor"):
            if "(" in stripped or ";" in stripped:
                end = index
                break
    return "\n".join(lines[start:end])


def verify_bytecode(jar):
    outputs = javap_outputs(jar)
    normalized = {name: normalise_javap(text) for name, text in outputs.items()}
    for label, (class_name, snippet) in EVIDENCE.items():
        needle = " ".join(snippet.split())
        if needle not in normalized[class_name]:
            raise ClientUiError("native bytecode evidence not found: " + label)
    for label, (class_name, name, descriptor) in METHOD_DESCRIPTORS.items():
        if (name, descriptor) not in parsed_methods(outputs[class_name], class_name):
            raise ClientUiError("native method descriptor missing: %s %s%s"
                                % (label, name, descriptor))
    for label, (class_name, declaration, forbidden) in NEGATIVE_EVIDENCE.items():
        window = normalise_javap(method_window(outputs[class_name], declaration))
        for needle in forbidden:
            if needle in window:
                raise ClientUiError("negative evidence violated: %s mentions %s"
                                    % (label, needle))
    return outputs


# ------------------------------------------------------------- row helpers

def _lines(data, label):
    if not data or len(data) > MAX_BYTES:
        raise ClientUiError(label + " must be nonempty and <=32MiB")
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError as error:
        raise ClientUiError(label + " must be ASCII") from error
    if not text.endswith("\n"):
        raise ClientUiError(label + " requires final LF")
    if "\r" in text:
        raise ClientUiError(label + " must use LF endings")
    return text[:-1].split("\n")


def _columns(row, count, context):
    parts = row.split("\t")
    if len(parts) != count:
        raise ClientUiError(context + ": wrong column count")
    return parts


def _int(text, context, lo, hi):
    if not CANONICAL_INT.fullmatch(text):
        raise ClientUiError(context + ": noncanonical integer %r" % text[:40])
    value = int(text)
    if not lo <= value <= hi:
        raise ClientUiError(context + ": integer outside domain")
    return value


def _choice(text, allowed, context):
    if text not in allowed:
        raise ClientUiError(context + ": unexpected value %r" % text[:40])
    return text


def _printable(text, context, allow_empty=False):
    if allow_empty and text == "":
        return text
    if not PRINTABLE.fullmatch(text):
        raise ClientUiError(context + ": malformed text field")
    return text


def _hex8(text, context):
    if not HEX8.fullmatch(text):
        raise ClientUiError(context + ": malformed float bits")
    return text


def _first_difference(actual, expected, label):
    for number, (got, want) in enumerate(zip(actual, expected), 1):
        if got != want:
            raise ClientUiError("%s row %d differs: %r != %r" % (label, number, got, want))
    raise ClientUiError("%s row count differs: %d != %d"
                        % (label, len(actual), len(expected)))


# ---------------------------------------------------------- expected layout

def widget(screen, viewport, index, kind, ident, x, y, width, height,
           setting="-", ordinal="-", value="-", label="", label_source="native"):
    return (screen, viewport, str(index), kind, str(ident), str(x), str(y),
            str(width), str(height), setting, ordinal, value, label, label_source)


def options_widgets(size):
    width, height = size
    rows = []
    for index, name in enumerate(OPTIONS_ORDER):
        ordinal, slider = HT_BY_NAME[name][0], HT_BY_NAME[name][2]
        rows.append(widget(
            "options", "%dx%d" % size, index, "slider" if slider else "button",
            ordinal, width // 2 - 155 + (index % 2) * 160,
            height // 6 + 24 * (index >> 1), 150, 20, name, str(ordinal),
            OPTIONS_SLIDER_BITS.get(name, "-"), DEFAULT_LABEL[name]))
    for index, ident, y, label in (
            (5, 101, height // 6 + 108, "Video Settings..."),
            (6, 100, height // 6 + 132, "Controls..."),
            (7, 200, height // 6 + 168, "Done")):
        rows.append(widget("options", "%dx%d" % size, index, "plain", ident,
                           width // 2 - 100, y, 200, 20, label=label))
    return rows


def video_widgets(size):
    width, height = size
    rows = []
    for index, name in enumerate(VIDEO_ORDER):
        ordinal, slider = HT_BY_NAME[name][0], HT_BY_NAME[name][2]
        rows.append(widget(
            "video", "%dx%d" % size, index, "slider" if slider else "button",
            ordinal, width // 2 - 155 + (index % 2) * 160,
            height // 6 + 24 * (index >> 1), 150, 20, name, str(ordinal),
            OPTIONS_SLIDER_BITS.get(name, "-"), DEFAULT_LABEL[name]))
    rows.append(widget("video", "%dx%d" % size, 8, "plain", 200,
                       width // 2 - 100, height // 6 + 168, 200, 20, label="Done"))
    return rows


def controls_widgets(size):
    width, height = size
    rows = []
    for index, code in enumerate(KEY_CODES):
        rows.append(widget(
            "controls", "%dx%d" % size, index, "button", index,
            width // 2 - 155 + (index % 2) * 160,
            height // 6 + 24 * (index >> 1), 70, 20,
            label="KEY%d" % code, label_source="stub_lwjgl"))
    rows.append(widget("controls", "%dx%d" % size, 10, "plain", 200,
                       width // 2 - 100, height // 6 + 168, 200, 20, label="Done"))
    return rows


def pause_widgets(size):
    width, height = size
    rows = []
    for index, ident, x, y, button_width, label in (
            (0, 1, width // 2 - 100, height // 4 + 104, 200, "Save and quit to title"),
            (1, 4, width // 2 - 100, height // 4 + 8, 200, "Back to game"),
            (2, 0, width // 2 - 100, height // 4 + 80, 200, "Options..."),
            (3, 5, width // 2 - 100, height // 4 + 32, 98, "Achievements"),
            (4, 6, width // 2 + 2, height // 4 + 32, 98, "Statistics")):
        rows.append(widget("pause", "%dx%d" % size, index, "plain", ident,
                           x, y, button_width, 20, label=label))
    return rows


def world_create_widgets(size):
    width, height = size
    return [
        widget("world_create", "%dx%d" % size, 0, "plain", 0,
               width // 2 - 100, height // 4 + 108, 200, 20, label="Create New World"),
        widget("world_create", "%dx%d" % size, 1, "plain", 1,
               width // 2 - 100, height // 4 + 132, 200, 20, label="Cancel"),
    ]


def expected_layout_rows():
    rows = []
    for size in VIEWPORTS:
        viewport = "%dx%d" % size
        rows.extend(options_widgets(size))
        rows.append(("options_title", viewport, "Options", str(size[0] // 2), "20",
                     "bytecode_anchor"))
        rows.extend(video_widgets(size))
        rows.append(("video_title", viewport, "Video Settings", str(size[0] // 2), "20",
                     "bytecode_anchor"))
        rows.extend(controls_widgets(size))
        rows.append(("controls_title", viewport, "Controls", str(size[0] // 2), "20",
                     "bytecode_anchor"))
        rows.extend(pause_widgets(size))
        rows.append(("pause_label", viewport, "1", "Disconnect"))
        rows.extend(world_create_widgets(size))
        rows.append(("world_create_field", viewport, "name",
                     str(size[0] // 2 - 100), "60", "200", "20", "32", "New World", "native"))
        rows.append(("world_create_field", viewport, "seed",
                     str(size[0] // 2 - 100), "116", "200", "20", "0", "", "native"))
        for role, key, text in WORLD_CREATE_TEXTS:
            rows.append(("world_create_text", viewport, role, key, text))
        rows.append(("world_create_text", viewport, "folder_value", "-", "New World"))
        for role in WORLD_CREATE_ANCHORS:
            x = str(size[0] // 2) if role == "title" else str(size[0] // 2 - 100)
            y = {"title": str(size[1] // 4 - 40), "name_label": "47", "folder_label": "85",
                 "seed_label": "104", "seed_info": "140"}[role]
            rows.append(("world_create_anchor", viewport, role, x, y))
    return rows


# ----------------------------------------------------- strict layout parsing

WIDGET_SCREENS = ("options", "video", "controls", "pause", "world_create")
TITLE_SCREENS = ("options_title", "video_title", "controls_title")


def parse_layout(data):
    rows = _lines(data, "layout TSV")
    if rows[0] != LAYOUT_HEADER:
        raise ClientUiError("layout header magic/version/JAR mismatch")
    parsed = []
    for number, row in enumerate(rows[1:], 2):
        context = "layout row %d" % number
        parts = row.split("\t")
        token = parts[0]
        if token in WIDGET_SCREENS:
            _columns(row, 14, context)
            screen, viewport, index, kind, ident, x, y, width, height, setting, \
                ordinal, value, label, label_source = parts
            if screen != token:
                raise ClientUiError(context + ": screen token mismatch")
            _choice(viewport, VIEWPORT_NAMES, context)
            _int(index, context, 0, 100)
            _choice(kind, ("slider", "button", "plain"), context)
            _int(ident, context, -1000, 1000)
            _int(x, context, 0, 100000)
            _int(y, context, 0, 100000)
            _int(width, context, 1, 10000)
            _int(height, context, 1, 10000)
            if setting != "-":
                if setting not in HT_BY_NAME:
                    raise ClientUiError(context + ": unknown setting")
                if _int(ordinal, context, 0, 12) != HT_BY_NAME[setting][0]:
                    raise ClientUiError(context + ": setting ordinal mismatch")
            elif ordinal != "-":
                raise ClientUiError(context + ": ordinal without setting")
            if value != "-":
                _hex8(value, context)
            if kind == "slider":
                if setting == "-" or not HT_BY_NAME[setting][2]:
                    raise ClientUiError(context + ": slider without slider setting")
                if value == "-":
                    raise ClientUiError(context + ": slider without value")
            elif kind == "button":
                if setting != "-" and value != "-":
                    raise ClientUiError(context + ": button with slider value")
            else:
                if setting != "-" or value != "-":
                    raise ClientUiError(context + ": plain widget with setting/value")
            _printable(label, context, allow_empty=True)
            if label_source not in ("native", "stub_lwjgl"):
                raise ClientUiError(context + ": unknown label source")
            if (label_source == "stub_lwjgl") != (token == "controls" and kind == "button"):
                raise ClientUiError(context + ": label source not allowed here")
            parsed.append(tuple(parts))
        elif token in TITLE_SCREENS:
            _columns(row, 6, context)
            _, viewport, text, x, y, source = parts
            _choice(viewport, VIEWPORT_NAMES, context)
            _printable(text, context)
            _int(x, context, 0, 100000)
            _int(y, context, 0, 100000)
            if source != "bytecode_anchor":
                raise ClientUiError(context + ": title source must be bytecode_anchor")
            parsed.append(tuple(parts))
        elif token == "pause_label":
            _columns(row, 4, context)
            _, viewport, integrated, label = parts
            _choice(viewport, VIEWPORT_NAMES, context)
            _choice(integrated, ("0", "1"), context)
            _printable(label, context)
            parsed.append(tuple(parts))
        elif token == "world_create_field":
            _columns(row, 10, context)
            _, viewport, role, x, y, width, height, maximum, text, source = parts
            _choice(viewport, VIEWPORT_NAMES, context)
            _choice(role, ("name", "seed"), context)
            _int(x, context, 0, 100000)
            _int(y, context, 0, 100000)
            _int(width, context, 1, 10000)
            _int(height, context, 1, 10000)
            _int(maximum, context, 0, 1000)
            _printable(text, context, allow_empty=True)
            if source != "native":
                raise ClientUiError(context + ": field source must be native")
            parsed.append(tuple(parts))
        elif token == "world_create_text":
            _columns(row, 5, context)
            _, viewport, role, key, text = parts
            _choice(viewport, VIEWPORT_NAMES, context)
            _choice(role, ("title", "name_label", "folder_prefix", "folder_value",
                           "seed_label", "seed_info"), context)
            if key != "-" and key not in {row[1] for row in WORLD_CREATE_TEXTS}:
                raise ClientUiError(context + ": unknown translation key")
            _printable(text, context, allow_empty=True)
            parsed.append(tuple(parts))
        elif token == "world_create_anchor":
            _columns(row, 5, context)
            _, viewport, role, x, y = parts
            _choice(viewport, VIEWPORT_NAMES, context)
            _choice(role, WORLD_CREATE_ANCHORS, context)
            _int(x, context, -100000, 100000)
            _int(y, context, -100000, 100000)
            parsed.append(tuple(parts))
        else:
            raise ClientUiError(context + ": unknown row token %r" % token[:40])
    expected = expected_layout_rows()
    if parsed != expected:
        _first_difference(parsed, expected, "layout")
    return parsed


# --------------------------------------------------- strict settings parsing

SETTINGS_TOKENS = ("ht", "label", "options_default", "options_skipped", "options_input",
                   "options_field", "options_save", "options_roundtrip")


def parse_settings(data):
    rows = _lines(data, "settings TSV")
    if rows[0] != SETTINGS_HEADER:
        raise ClientUiError("settings header magic/version/JAR mismatch")
    parsed = []
    for number, row in enumerate(rows[1:], 2):
        context = "settings row %d" % number
        parts = row.split("\t")
        token = parts[0]
        if token == "ht":
            _columns(row, 6, context)
            _, ordinal, name, slider, toggle, key = parts
            _int(ordinal, context, 0, 12)
            _choice(name, tuple(HT_BY_NAME), context)
            _choice(slider, ("0", "1"), context)
            _choice(toggle, ("0", "1"), context)
            _printable(key, context)
        elif token == "label":
            _columns(row, 5, context)
            _, name, variant, raw, label = parts
            _choice(name, tuple(HT_BY_NAME), context)
            _printable(variant, context)
            if raw != "-":
                if not re.fullmatch(r"(bits:[0-9a-f]{8}|int:-?[0-9]+)", raw):
                    raise ClientUiError(context + ": malformed raw value")
            _printable(label, context)
        elif token in ("options_default", "options_input", "options_save"):
            _columns(row, 3, context)
            _, index, line = parts
            _int(index, context, 0, 1000)
            _printable(line, context, allow_empty=True)
        elif token == "options_skipped":
            _columns(row, 2, context)
            _printable(parts[1], context)
        elif token in ("options_field", "options_roundtrip"):
            count = 4 if token == "options_field" else 5
            _columns(row, count, context)
            _, name, kind, value = parts[:4]
            _printable(name, context)
            _choice(kind, ("float", "bool", "int", "string"), context)
            if kind == "float":
                _hex8(value, context)
            else:
                _printable(value, context, allow_empty=True)
            if token == "options_roundtrip":
                _choice(parts[4], ("0", "1"), context)
        else:
            raise ClientUiError(context + ": unknown row token %r" % token[:40])
        parsed.append(tuple(parts))
    expected = expected_settings_rows()
    if parsed != expected:
        _first_difference(parsed, expected, "settings")
    return parsed


def expected_settings_rows():
    rows = [("ht",) + tuple(str(value) if isinstance(value, int) else value
                           for value in record) for record in HT_TABLE]
    rows.extend(("label",) + record for record in LABEL_ROWS)
    rows.extend(("options_default", str(index), line)
                for index, line in enumerate(OPTIONS_DEFAULT_LINES))
    rows.extend(("options_skipped", message) for message in OPTIONS_SKIPPED)
    rows.extend(("options_input", str(index), line)
                for index, line in enumerate(OPTIONS_INPUT_LINES))
    rows.extend(("options_field",) + record for record in OPTIONS_FIELDS)
    rows.extend(("options_save", str(index), line)
                for index, line in enumerate(OPTIONS_SAVE_LINES))
    rows.extend(("options_roundtrip",) + record for record in OPTIONS_ROUNDTRIP)
    return rows


# -------------------------------------------- strict world-creation parsing

WORLD_TOKENS = ("fp_char", "fp_combined", "fp_blank", "folder_collision", "seed",
                "level_dat_file", "level_dat_root", "level_dat", "level_dat_readback",
                "window")
TYPE_NAMES = {1: "byte", 3: "int", 4: "long", 8: "string"}


def parse_world_create(data):
    rows = _lines(data, "world_create TSV")
    if rows[0] != WORLD_HEADER:
        raise ClientUiError("world_create header magic/version/JAR mismatch")
    parsed = []
    for number, row in enumerate(rows[1:], 2):
        context = "world_create row %d" % number
        parts = row.split("\t")
        token = parts[0]
        if token == "fp_char":
            _columns(row, 5, context)
            _, index, code, display, result = parts
            _int(index, context, 0, 14)
            _int(code, context, 0, 65535)
            _printable(display, context)
            _printable(result, context)
        elif token == "fp_combined":
            _columns(row, 3, context)
            _int(parts[1], context, 0, 1000)
            _printable(parts[2], context)
        elif token == "fp_blank":
            _columns(row, 3, context)
            _printable(parts[1], context, allow_empty=True)
            _printable(parts[2], context)
        elif token == "folder_collision":
            _columns(row, 4, context)
            _printable(parts[1], context)
            _printable(parts[2], context)
            _printable(parts[3], context)
        elif token == "seed":
            _columns(row, 3, context)
            _printable(parts[1], context)
            _choice(parts[2], tuple(value for _, value in SEED_ROWS) + ("random",), context)
        elif token == "level_dat_file":
            _columns(row, 4, context)
            _printable(parts[1], context)
            _choice(parts[2], ("dir", "file", "content", "exists", "magic"), context)
            _printable(parts[3], context, allow_empty=True)
        elif token == "level_dat_root":
            _columns(row, 2, context)
            _printable(parts[1], context)
        elif token == "level_dat":
            _columns(row, 5, context)
            _, name, type_id, type_name, value = parts
            _printable(name, context)
            _int(type_id, context, 0, 12)
            _choice(type_name, tuple(TYPE_NAMES.values()), context)
            if type_name != TYPE_NAMES[int(type_id)]:
                raise ClientUiError(context + ": type id/name mismatch")
            if type_id in (1, 3, 4) and value != "now":
                _int(value, context, -2 ** 63, 2 ** 63 - 1)
            _printable(value, context, allow_empty=True)
        elif token == "level_dat_readback":
            _columns(row, 3, context)
            _printable(parts[1], context)
            _printable(parts[2], context, allow_empty=True)
        elif token == "window":
            _columns(row, 3, context)
            _printable(parts[1], context)
            _printable(parts[2], context)
        else:
            raise ClientUiError(context + ": unknown row token %r" % token[:40])
        parsed.append(tuple(parts))
    expected = expected_world_create_rows()
    if parsed != expected:
        _first_difference(parsed, expected, "world_create")
    return parsed


def expected_world_create_rows():
    rows = [("fp_char", str(index), str(code), display, "a_b")
            for index, code, display in FP_ROWS]
    rows.append(("fp_combined",) + FP_COMBINED)
    rows.append(("fp_blank",) + FP_BLANK)
    rows.extend(("folder_collision",) + record for record in FOLDER_COLLISION)
    rows.extend(("seed",) + record for record in SEED_ROWS)
    rows.extend(("level_dat_file",) + record for record in LEVEL_DAT_FILE_ROWS)
    rows.append(("level_dat_root", "Data"))
    rows.extend(("level_dat", name, str(type_id), type_name, value)
                for name, type_id, type_name, value in LEVEL_DAT_FIELDS)
    rows.extend(("level_dat_readback",) + record for record in LEVEL_DAT_READBACK)
    rows.extend(("window",) + record for record in WINDOW_ROWS)
    return rows


# ------------------------------------------------------------- output split

def split_output(data):
    markers = [LAYOUT_HEADER.encode("ascii"), SETTINGS_HEADER.encode("ascii"),
               WORLD_HEADER.encode("ascii")]
    positions = [data.find(marker) for marker in markers]
    if positions[0] != 0:
        raise ClientUiError("output must start with the layout header")
    for index in range(1, 3):
        if positions[index] < 0:
            raise ClientUiError("output is missing a document header")
        if data.find(markers[index], positions[index] + 1) >= 0:
            raise ClientUiError("output contains a duplicate document header")
    if not positions[0] < positions[1] < positions[2]:
        raise ClientUiError("document headers are out of order")
    return data[:positions[1]], data[positions[1]:positions[2]], data[positions[2]:]


def parse_output(data):
    layout, settings, world = split_output(data)
    return layout, settings, world, parse_layout(layout), parse_settings(settings), \
        parse_world_create(world)


# ---------------------------------------------------------------- manifest

def behavior_records():
    return {
        "options_screen": {
            "settings": [name for name in OPTIONS_ORDER],
            "setting_ids": [HT_BY_NAME[name][0] for name in OPTIONS_ORDER],
            "widget_geometry": "x=w/2-155+(k%2)*160, y=h/6+24*(k>>1), 150x20",
            "button_ids": {"video": 101, "controls": 100, "done": 200},
            "done_geometry": "200x20 at (w/2-100, h/6+168)",
            "title": "Options",
            "title_anchor": "(w/2, 20)",
            "click_setting": "ab id<100: kv.a(ht,1) then label=kv.c(ht)",
            "click_video": "101: kv.b() then open nj",
            "click_controls": "100: kv.b() then open up",
            "click_done": "200: kv.b() then reopen parent",
        },
        "world_create_screen": {
            "create_id": 0,
            "cancel_id": 1,
            "name_field": {"x": "w/2-100", "y": 60, "width": 200, "height": 20, "max_length": 32},
            "seed_field": {"x": "w/2-100", "y": 116, "width": 200, "height": 20, "max_length": 0},
            "title": "Create New World",
            "title_anchor": "(w/2, h/4-40)",
            "name_label": "(w/2-100, 47)",
            "folder_label": "(w/2-100, 85)",
            "seed_label": "(w/2-100, 104)",
            "seed_info": "(w/2-100, 140)",
        },
        "window": {
            "frame_construction_sites": 1,
            "frame_class": "Minecraft",
            "frame_method": "a(String,String,String)",
            "frame_holder": "kq.a",
            "canvas_preferred_size": "854x480",
            "display_parent": "Minecraft.a() calls Display.setParent then Display.create",
            "enter_world": "Minecraft.a(fd) contains no Frame/Display construction",
        },
        "folder_sanitizer": {
            "characters": "".join(chr(code) for _, code, _ in FP_ROWS),
            "replacement": "_",
            "blank": "World",
            "collision": "append '-' while nl.b(name) != null",
        },
        "seed_resolution": {
            "empty": "new Random().nextLong()",
            "parse": "Long.parseLong(text)",
            "zero": "keeps the random seed",
            "non_number": "(long) text.hashCode()",
        },
        "mouse_sensitivity": {
            "method": "px.b(F)",
            "formula": "f=0.6*s+0.2; scale=f*f*f*8.0; dx=MouseDX*scale; dy=MouseDY*scale",
            "scale_bits": {"0.0": "3d83126f", "0.5": "3f800000", "1.0": "4083126f"},
            "invert": "kv.d flips the dy sign; kv.E swaps the look axes",
        },
        "level_dat": {
            "root": "Data",
            "version": 19132,
            "version_writer": "mx.a(ei,List) -> ei.d(19132)",
            "last_played": "written from System.currentTimeMillis(), masked as 'now'",
        },
    }


def build_manifest(stdout):
    layout, settings, world, layout_rows, settings_rows, world_rows = parse_output(stdout)
    return {
        "schema_version": 1,
        "suite": "client_ui",
        "task": "CLIENT-UI-001-C01",
        "jar_sha256": JAR_SHA256,
        "jar_size": JAR_SIZE,
        "jar_source": JAR_SOURCE,
        "source_file": SOURCE_FILE,
        "class_sha256": dict(CLASS_HASHES),
        "class_roles": dict(CLASS_ROLES),
        "method_descriptors": {label: {"class": entry[0], "name": entry[1],
                                       "descriptor": entry[2]}
                               for label, entry in METHOD_DESCRIPTORS.items()},
        "bytecode_evidence": {label: {"class": entry[0], "snippet": entry[1]}
                              for label, entry in EVIDENCE.items()},
        "negative_evidence": {label: {"class": entry[0], "method": entry[1],
                                      "forbidden": list(entry[2])}
                              for label, entry in NEGATIVE_EVIDENCE.items()},
        "row_sources": {
            "options_widgets": "native",
            "options_title": "text native, anchor bytecode",
            "video_widgets": "native",
            "video_title": "text native, anchor bytecode",
            "controls_widgets": "layout native, key label stub_lwjgl",
            "controls_title": "text native, anchor bytecode",
            "pause_widgets": "native",
            "pause_label": "native",
            "world_create_widgets": "native",
            "world_create_field": "native",
            "world_create_text": "native",
            "world_create_anchor": "bytecode",
            "settings_ht": "native",
            "settings_label": "native",
            "options_txt": "native",
            "folder": "native fp.b + native fj.k/fj.a loop",
            "seed": "native fj.a(ke) branch classification",
            "level_dat": "native mx/fm write + as read-back",
            "window": "bytecode",
        },
        "viewports": [list(size) for size in VIEWPORTS],
        "behavior": behavior_records(),
        "layout": {
            "rows": len(layout_rows),
            "options_order": list(OPTIONS_ORDER),
            "video_order": list(VIDEO_ORDER),
            "key_codes": list(KEY_CODES),
        },
        "settings": {
            "ht_rows": len(HT_TABLE),
            "label_rows": len(LABEL_ROWS),
            "options_default_lines": len(OPTIONS_DEFAULT_LINES),
            "options_input_lines": len(OPTIONS_INPUT_LINES),
            "options_field_rows": len(OPTIONS_FIELDS),
            "options_save_lines": len(OPTIONS_SAVE_LINES),
        },
        "world_create": {
            "fp_chars": len(FP_ROWS),
            "seed_rows": len(SEED_ROWS),
            "level_dat_fields": len(LEVEL_DAT_FIELDS),
        },
        "runtime_oracle": {
            "command": ORACLE_COMMAND,
            "runs": 2,
            "outputs_identical": True,
            "timeout_seconds": JVM_TIMEOUT,
            "documents": {
                "layout": {"rows": len(layout_rows), "sha256": sha256(layout)},
                "settings": {"rows": len(settings_rows), "sha256": sha256(settings)},
                "world_create": {"rows": len(world_rows), "sha256": sha256(world)},
            },
            "output_sha256": sha256(stdout),
        },
        "oracle_sources": oracle_source_hashes(),
        "verifier_command": VERIFIER_COMMAND,
        "capture_command": CAPTURE_COMMAND,
    }


def manifest_bytes(manifest):
    return (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("ascii")


# -------------------------------------------------------------- provenance

def provenance_text(manifest):
    rows = manifest["runtime_oracle"]["documents"]
    lines = [
        "# Client UI native fixtures (CLIENT-UI-001-C01)",
        "",
        "Native capture of the original Beta 1.7.3 client options, world-creation",
        "and window classes, driven by `tools/oracle/src/ClientUiOracle.java`.",
        "",
        "Pinned client JAR SHA-256: `%s` (size %d)."
        % (manifest["jar_sha256"], manifest["jar_size"]),
        "No server JAR, user world or save is read or written; only disposable",
        "directories under the system temp directory are used.",
        "",
        "## What is executed",
        "",
        "- `co`, `nj`, `up` and `oz` are real screen objects whose `b()` initGui",
        "  runs over a real `kv`; every widget id, x/y, width/height and label is",
        "  read back from the real `ke`/`ab`/`vz` instances.",
        "- `fj` runs over an `Unsafe`-allocated `Minecraft` whose only overrides",
        "  are `l()`, `c()`, `a(da)`, `a(String,String,long)` and the abstract",
        "  `a(mh)`. The real `ro` name/seed fields, the real `fj.k()` folder",
        "  sanitizer and the real `fj.a(nl,String)` collision loop execute.",
        "- `ht` is the real enum and every label is `kv.c(ht)` on a real `kv`.",
        "- `kv` parses and serializes a synthetic options.txt through its real",
        "  `a()`/`b()` (the private file field points at a disposable file).",
        "- `hi` -> `mx` -> `fm` create a real world folder and write a real gzip",
        "  `level.dat`; `as` reads it back and `fm.c()` builds a real `ei`.",
        "",
        "## Window fact (bytecode-derived, not execution)",
        "",
        "The only `new java.awt.Frame` in the pinned JAR is in",
        "`Minecraft.a(String,String,String)`; `kq` only stores that one Frame and",
        "swaps its content. `Minecraft.a()` calls `Display.setParent` then",
        "`Display.create`, and `Minecraft.a(fd)` (enter world) contains no",
        "Frame/Display construction.",
        "",
        "## Documents",
        "",
        "```text",
    ]
    for name in ("layout", "settings", "world_create"):
        lines.append("%-13s %4d rows  sha256 %s"
                     % (name + ".tsv", rows[name]["rows"], rows[name]["sha256"]))
    lines += [
        "```",
        "",
        "`layout.tsv`: options/video/controls/pause/world-create widget geometry at",
        "viewports %s, plus title/label anchors."
        % ", ".join("%dx%d" % tuple(size) for size in manifest["viewports"]),
        "",
        "`settings.tsv`: the 13-value `ht` table, 27 native `kv.c(ht)` labels, the",
        "default options.txt, and a synthetic parse/serialize/round-trip corpus.",
        "",
        "`world_create.tsv`: the 15 `fp.b` characters, sanitizer and collision",
        "cases, seed-resolution classes, and the `level.dat` Data field set.",
        "",
        "## Fixture format",
        "",
        "All documents are ASCII TSV with LF endings and a final LF.  The first",
        "line is `#<DOCUMENT> 1 <pinned JAR SHA-256>`.  Every row starts with its",
        "section token; column counts are fixed per token.  Canonical integers have",
        "no leading zeros (`0` is zero, `-` means absent); `value_bits`/`raw` float",
        "cells are the big-endian IEEE-754 f32 of `Float.floatToIntBits` as eight",
        "lowercase hex digits.",
        "",
        "layout.tsv:",
        "",
        "```text",
        "options|video|controls|pause|world_create",
        "    screen viewport index kind id x y width height setting ordinal value_bits label label_source",
        "options_title|video_title|controls_title  screen viewport text x y bytecode_anchor",
        "pause_label                              pause_label viewport integrated label",
        "world_create_field                       world_create_field viewport role x y width height max_length text source",
        "world_create_text                        world_create_text viewport role key text",
        "world_create_anchor                      world_create_anchor viewport role x y",
        "```",
        "",
        "settings.tsv:",
        "",
        "```text",
        "ht                 ordinal name slider toggle label_key",
        "label              ht variant raw label",
        "options_default    index line",
        "options_skipped    message",
        "options_input      index line",
        "options_field      name kind value",
        "options_save       index line",
        "options_roundtrip  name kind value equal",
        "```",
        "",
        "world_create.tsv:",
        "",
        "```text",
        "fp_char            index codepoint display sanitized",
        "fp_combined        length result",
        "fp_blank           input result",
        "folder_collision   existing leaf result",
        "seed               input resolved",
        "level_dat_file     name kind detail",
        "level_dat_root     field",
        "level_dat          field type_id type_name value",
        "level_dat_readback field value",
        "window             fact value",
        "```",
        "",
        "`kind` is `slider`, `button` or `plain`; `label_source` is `native` or",
        "`stub_lwjgl`.  Rows are ordered exactly as listed above for each viewport,",
        "then viewport by viewport in the manifest's `viewports` order.",
        "",
        "## Provenance hashes",
        "",
        "```text",
        "oracle output  %s" % manifest["runtime_oracle"]["output_sha256"],
    ]
    for name, record in manifest["oracle_sources"].items():
        lines.append("%-14s %s" % (name.split("/")[-1], record))
    lines += [
        "```",
        "",
        "## Not claimed",
        "",
        "- No pixel parity: nothing is drawn and no font texture is used.",
        "- LWJGL is absent from the pinned JAR: the controls-screen key names use a",
        "  local no-op `Keyboard` stub and those label cells are `stub_lwjgl`.",
        "- `co`/`fj` title and label anchors are bytecode constants; their texts are",
        "  native `nh` lookups. `ht` ids are ordinals, so DIFFICULTY is id 9 (the",
        "  draft card's parenthesized 4 is the loop index, not the widget id).",
        "- The pause screen is captured with an integrated-server flag of 0",
        "  (label `Save and quit to title`) and one extra row with 1 (`Disconnect`).",
        "- `level.dat` `LastPlayed` is wall-clock time and is masked as `now`; every",
        "  other pinned value is deterministic. The `Player` compound is absent",
        "  because the save list is empty.",
        "- Only the pinned client JAR is used.",
        "",
    ]
    return "\n".join(lines)


# -------------------------------------------------------------- fixtures

def check_fixtures(manifest, stdout):
    layout, settings, world, _, _, _ = parse_output(stdout)
    for name, document in (("layout.tsv", layout), ("settings.tsv", settings),
                           ("world_create.tsv", world)):
        path = FIXTURE / name
        if not path.is_file():
            raise ClientUiError("missing fixture " + str(path))
        if path.read_bytes() != document:
            raise ClientUiError(name + " differs from the live capture")
    audit_path = FIXTURE / "audit.json"
    provenance_path = FIXTURE / "provenance.md"
    if not audit_path.is_file() or not provenance_path.is_file():
        raise ClientUiError("missing audit.json or provenance.md")
    stored = json.loads(audit_path.read_text("ascii"))
    if set(stored) != set(manifest):
        raise ClientUiError("audit.json field set differs")
    for key in manifest:
        if stored[key] != manifest[key]:
            raise ClientUiError("audit.json differs at " + key)
    if provenance_path.read_bytes() != provenance_text(manifest).encode("ascii"):
        raise ClientUiError("provenance.md differs from the manifest")
    return manifest


# ---------------------------------------------------------------- live run

def _compile(jar, classes):
    javac = shutil.which("javac")
    if javac is None:
        raise ClientUiError("javac unavailable")
    sources = oracle_sources()
    result = subprocess.run(
        [javac, "-encoding", "UTF-8", "-cp", str(jar), "-d", str(classes)]
        + [str(path) for path in sources],
        capture_output=True, check=False, timeout=COMPILE_TIMEOUT)
    if result.returncode:
        raise ClientUiError("javac failed: " + result.stderr.decode("utf-8", "replace")[:4000])


def _run_jvm(jar, classes, timeout=JVM_TIMEOUT):
    java = shutil.which("java")
    if java is None:
        raise ClientUiError("java unavailable")
    command = [java, "-XX:-UsePerfData", "-Xmx256m", "-cp",
               os.pathsep.join((str(classes), str(jar))), "ClientUiOracle", str(jar)]
    return subprocess.run(command, capture_output=True, check=False, timeout=timeout)


def _require_clean(result, label):
    if result.returncode != 0:
        raise ClientUiError(label + " failed: "
                            + result.stderr.decode("utf-8", "replace")[:3000])
    if result.stderr:
        raise ClientUiError(label + " wrote to stderr: "
                            + result.stderr.decode("utf-8", "replace")[:1000])
    if not result.stdout:
        raise ClientUiError(label + " produced no output")


def live_capture(jar, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar)
    verify_classes(jar)
    with tempfile.TemporaryDirectory(prefix="client-ui-audit-") as directory:
        classes = Path(directory) / "classes"
        classes.mkdir()
        _compile(jar, classes)
        first = _run_jvm(jar, classes, timeout)
        second = _run_jvm(jar, classes, timeout)
        if first.stdout != second.stdout:
            raise ClientUiError("two JVM runs produced different stdout")
        if first.stderr != second.stderr:
            raise ClientUiError("two JVM runs produced different stderr")
        _require_clean(first, "client UI oracle")
        _require_clean(second, "client UI oracle")
        return first.stdout


def check_live(jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise ClientUiError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    if frame_sites(jar) != ["Minecraft", "kq"]:
        raise ClientUiError("unexpected java.awt.Frame reference sites")
    verify_bytecode(jar)
    stdout = live_capture(jar, timeout)
    manifest = build_manifest(stdout)
    check_fixtures(manifest, stdout)
    return manifest


def write_fixtures(jar=None, timeout=JVM_TIMEOUT):
    jar = pinned_jar(jar or DEFAULT_JAR)
    if source_files(jar) != {name: SOURCE_FILE for name in CLASS_NAMES}:
        raise ClientUiError("pinned classes do not all carry SourceFile=%r" % SOURCE_FILE)
    if frame_sites(jar) != ["Minecraft", "kq"]:
        raise ClientUiError("unexpected java.awt.Frame reference sites")
    verify_bytecode(jar)
    # live_capture returns only after two byte-identical JVM runs.
    stdout = live_capture(jar, timeout)
    manifest = build_manifest(stdout)
    layout, settings, world, _, _, _ = parse_output(stdout)
    FIXTURE.mkdir(parents=True, exist_ok=True)
    (FIXTURE / "layout.tsv").write_bytes(layout)
    (FIXTURE / "settings.tsv").write_bytes(settings)
    (FIXTURE / "world_create.tsv").write_bytes(world)
    (FIXTURE / "audit.json").write_bytes(manifest_bytes(manifest))
    (FIXTURE / "provenance.md").write_bytes(provenance_text(manifest).encode("ascii"))
    check_fixtures(manifest, stdout)
    return manifest


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", default=str(DEFAULT_JAR), help="pinned Beta 1.7.3 client JAR")
    parser.add_argument("--write", action="store_true",
                        help="capture fixtures once after two identical JVM runs")
    parser.add_argument("--timeout", type=float, default=JVM_TIMEOUT,
                        help="per-JVM timeout in seconds")
    args = parser.parse_args(argv)
    try:
        manifest = (write_fixtures if args.write else check_live)(jar=args.jar,
                                                                  timeout=args.timeout)
        documents = manifest["runtime_oracle"]["documents"]
        print("PASS: %d classes, %d layout rows, %d settings rows, %d world-create rows; "
              "two identical JVM runs"
              % (len(CLASS_HASHES), documents["layout"]["rows"],
                 documents["settings"]["rows"], documents["world_create"]["rows"]))
        for name in ("layout", "settings", "world_create"):
            print("%-13s %s" % (name + ".tsv", documents[name]["sha256"]))
        print("audit.json    " + sha256(manifest_bytes(manifest)))
        return 0
    except (ClientUiError, OSError, ValueError, subprocess.TimeoutExpired,
            zipfile.BadZipFile, json.JSONDecodeError) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
