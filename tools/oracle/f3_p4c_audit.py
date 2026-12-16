#!/usr/bin/env python3
"""PRESENT-008-C01 F3 debug overlay (P4c) audit.

The reference is the pinned Beta 1.7.3 client JAR. This checker verifies the
JAR, class and font-resource hashes, requires the exact javap evidence and
instruction order for the debug-screen block in ``uq.a(FZII)V`` (offsets
1135..1645), parses the derived TSV fixtures strictly and recomputes them from
the pinned bytecode facts.

The debug screen has no GL-free entry point: every line goes through
``sj.a`` (font display lists) and the memory lines call
``java.lang.Runtime``. The tables are therefore bytecode-derived, not a native
numeric capture; ``audit.json`` states that explicitly. The only executable
reference used here is the pinned JDK for ``javap`` and for
``Double.toString``/``Integer.toString`` number formatting.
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
import tempfile
import zipfile
import zlib


ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fixtures/f3_p4c"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

HASH_SOURCE_HUD_P4D = "reused from tests/fixtures/hud_p4d/audit.json (PRESENT-006-C01)"
HASH_SOURCE_PRESENT_008 = "computed from the pinned client JAR for PRESENT-008-C01"

CLASS_ENTRIES = {
    "uq": "uq.class",
    "ub": "ub.class",
    "sj": "sj.class",
    "fp": "fp.class",
    "Minecraft": "net/minecraft/client/Minecraft.class",
    "kv": "kv.class",
    "n": "n.class",
    "fd": "fd.class",
    "dn": "dn.class",
    "cl": "cl.class",
    "kx": "kx.class",
    "in": "in.class",
    "sn": "sn.class",
    "dc": "dc.class",
    "qq": "qq.class",
}
CLASS_HASHES = {
    "uq": "b4b61c370315e1ed95b42a24a01112afd7c2d44e387e48adc5e801edd4578f12",
    "ub": "b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670",
    "sj": "c1bec862504ca9b390810ac6eb4e3401032614bf24560757ffb11533ddb66ad3",
    "fp": "3749b3ed11fd0ab6fd46c68645a897d6132350aa87346c745c220ce42f696e77",
    "Minecraft": "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3",
    "kv": "fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102",
    "n": "d3f85a1136da30d4590b16f7bd5db44d0db3e73f6d42e1f0b018426542da0c16",
    "fd": "b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100",
    "dn": "a4992db8f7765066458ef19fd471933a0ac5af61257bd1dbe08f67a5be69b57d",
    "cl": "084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343",
    "kx": "14940267ce471ac818469f02ba01630af969718a44e162c41b2b23c4b0afc087",
    "in": "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63",
    "sn": "b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be",
    "dc": "87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493",
    "qq": "10c63e03905247af1fdc0fd6522e0069948a7735e87a2f8a5d0db65d3cbf03f1",
}
CLASS_HASH_SOURCES = {
    "uq": HASH_SOURCE_HUD_P4D,
    "ub": HASH_SOURCE_HUD_P4D,
    "sj": HASH_SOURCE_HUD_P4D,
    "Minecraft": HASH_SOURCE_HUD_P4D,
    "dc": HASH_SOURCE_HUD_P4D,
    "kv": HASH_SOURCE_PRESENT_008,
    "n": HASH_SOURCE_PRESENT_008,
    "fd": HASH_SOURCE_PRESENT_008,
    "dn": HASH_SOURCE_PRESENT_008,
    "cl": HASH_SOURCE_PRESENT_008,
    "kx": HASH_SOURCE_PRESENT_008,
    "in": HASH_SOURCE_PRESENT_008,
    "sn": HASH_SOURCE_PRESENT_008,
    "qq": HASH_SOURCE_PRESENT_008,
    "fp": HASH_SOURCE_PRESENT_008,
}
CLASS_SUPERS = {"uq": "ub", "dc": "gs", "gs": "ls", "ls": "sn"}

RESOURCES = {
    "font/default.png": {
        "sha256": "6ded9b9e06a61beaa61bf8542c46b5d690d45fdaf42e6539afcbc02e4c7a6408",
        "size": 3667,
        "dimensions": [128, 128],
        "role": "native font atlas: sj glyph cells and char widths",
    },
    "font.txt": {
        "sha256": "cf0eed8e0915ce2f794a521b90eabec0cad62df39b18bbd2a986f475e1c7a8c2",
        "size": 252,
        "role": "fp.a: allowed characters indexed by the font display lists",
    },
}
SOURCE_FILE = "SourceFile"
JAVAP_TIMEOUT = 20

# Exact javap -p -s -c snippets. The pinned bytecode is authoritative.
EVIDENCE = {
    "uq": {
        "class_header": "public class uq extends ub {",
        "render_method": "  public void a(float, boolean, int, int);\n    descriptor: (FZII)V",
        "debug_gate": """\
    1135: aload_0
    1136: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;
    1139: getfield      #120                // Field net/minecraft/client/Minecraft.z:Lkv;
    1142: getfield      #108                // Field kv.B:Z
    1145: ifeq          1648""",
        "debug_offset": """\
    1148: invokestatic  #185                // Method org/lwjgl/opengl/GL11.glPushMatrix:()V
    1151: getstatic     #110                // Field net/minecraft/client/Minecraft.H:J
    1154: lconst_0
    1155: lcmp
    1156: ifle          1166
    1159: fconst_0
    1160: ldc           #16                 // float 32.0f
    1162: fconst_0
    1163: invokestatic  #188                // Method org/lwjgl/opengl/GL11.glTranslatef:(FFF)V""",
        "version_line": """\
    1175: ldc           #35                 // String Minecraft Beta 1.7.3 (
    1177: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1180: aload_0
    1181: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;
    1184: getfield      #111                // Field net/minecraft/client/Minecraft.K:Ljava/lang/String;
    1187: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1190: ldc           #27                 // String )
    1192: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1195: invokevirtual #161                // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
    1198: iconst_2
    1199: iconst_2
    1200: ldc           #5                  // int 16777215
    1202: invokevirtual #194                // Method sj.a:(Ljava/lang/String;III)V""",
        "memory_used": """\
    1304: new           #53                 // class java/lang/StringBuilder
    1307: dup
    1308: invokespecial #156                // Method java/lang/StringBuilder."<init>":()V
    1311: ldc           #37                 // String Used memory:
    1313: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1316: lload         21
    1318: ldc2_w        #73                 // long 100l
    1321: lmul
    1322: lload         15
    1324: ldiv
    1325: invokevirtual #159                // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
    1328: ldc           #24                 // String % (
    1330: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1333: lload         21
    1335: ldc2_w        #75                 // long 1024l
    1338: ldiv
    1339: ldc2_w        #75                 // long 1024l
    1342: ldiv
    1343: invokevirtual #159                // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
    1346: ldc           #34                 // String MB) of
    1348: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1351: lload         15
    1353: ldc2_w        #75                 // long 1024l
    1356: ldiv
    1357: ldc2_w        #75                 // long 1024l
    1360: ldiv
    1361: invokevirtual #159                // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
    1364: ldc           #32                 // String MB
    1366: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1369: invokevirtual #161                // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
    1372: astore        23
    1374: aload_0
    1375: aload         8
    1377: aload         23
    1379: iload         6
    1381: aload         8
    1383: aload         23
    1385: invokevirtual #193                // Method sj.a:(Ljava/lang/String;)I
    1388: isub
    1389: iconst_2
    1390: isub
    1391: iconst_2
    1392: ldc           #4                  // int 14737632
    1394: invokevirtual #207                // Method b:(Lsj;Ljava/lang/String;III)V""",
        "memory_alloc": """\
    1397: new           #53                 // class java/lang/StringBuilder
    1400: dup
    1401: invokespecial #156                // Method java/lang/StringBuilder."<init>":()V
    1404: ldc           #31                 // String Allocated memory:
    1406: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1409: lload         17
    1411: ldc2_w        #73                 // long 100l
    1414: lmul
    1415: lload         15
    1417: ldiv
    1418: invokevirtual #159                // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
    1421: ldc           #24                 // String % (
    1423: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1426: lload         17
    1428: ldc2_w        #75                 // long 1024l
    1431: ldiv
    1432: ldc2_w        #75                 // long 1024l
    1435: ldiv
    1436: invokevirtual #159                // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
    1439: ldc           #33                 // String MB)
    1441: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1444: invokevirtual #161                // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
    1447: astore        23
    1449: aload_0
    1450: aload         8
    1452: aload         23
    1454: iload         6
    1456: aload         8
    1458: aload         23
    1460: invokevirtual #193                // Method sj.a:(Ljava/lang/String;)I
    1463: isub
    1464: iconst_2
    1465: isub
    1466: bipush        12
    1468: ldc           #4                  // int 14737632
    1470: invokevirtual #207                // Method b:(Lsj;Ljava/lang/String;III)V""",
        "facing": """\
    1600: ldc           #38                 // String f:
    1602: invokevirtual #160                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
    1605: aload_0
    1606: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;
    1609: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;
    1612: getfield      #99                 // Field dc.aS:F
    1615: ldc           #11                 // float 4.0f
    1617: fmul
    1618: ldc           #22                 // float 360.0f
    1620: fdiv
    1621: f2d
    1622: ldc2_w        #81                 // double 0.5d
    1625: dadd
    1626: invokestatic  #145                // Method in.b:(D)I
    1629: iconst_3
    1630: iand
    1631: invokevirtual #158                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
    1634: invokevirtual #161                // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
    1637: iconst_2
    1638: bipush        88
    1640: ldc           #4                  // int 14737632
    1642: invokevirtual #207                // Method b:(Lsj;Ljava/lang/String;III)V""",
        "restore": """\
    1645: invokestatic  #184                // Method org/lwjgl/opengl/GL11.glPopMatrix:()V""",
    },
    "ub": {
        "shadow_text": """\
  public void b(sj, java.lang.String, int, int, int);
    descriptor: (Lsj;Ljava/lang/String;III)V
    Code:
       0: aload_1
       1: aload_2
       2: iload_3
       3: iload         4
       5: iload         5
       7: invokevirtual #22                 // Method sj.a:(Ljava/lang/String;III)V
      10: return""",
    },
    "sj": {
        "shadow_wrapper": """\
  public void a(java.lang.String, int, int, int);
    descriptor: (Ljava/lang/String;III)V
    Code:
       0: aload_0
       1: aload_1
       2: iload_2
       3: iconst_1
       4: iadd
       5: iload_3
       6: iconst_1
       7: iadd
       8: iload         4
      10: iconst_1
      11: invokevirtual #72                 // Method a:(Ljava/lang/String;IIIZ)V
      14: aload_0
      15: aload_1
      16: iload_2
      17: iload_3
      18: iload         4
      20: invokevirtual #73                 // Method b:(Ljava/lang/String;III)V
      23: return""",
        "shadow_color": """\
       5: iload         5
       7: ifeq          33
      10: iload         4
      12: ldc           #1                  // int -16777216
      14: iand
      15: istore        6
      17: iload         4
      19: ldc           #2                  // int 16579836
      21: iand
      22: iconst_2
      23: ishr
      24: istore        4
      26: iload         4
      28: iload         6
      30: iadd
      31: istore        4""",
        "glyph_size": "     312: ldc           #3                  // float 7.99f",
        "glyph_advance": """\
     467: aload_0
     468: getfield      #29                 // Field b:[I
     471: iload         9
     473: iaload
     474: i2f
     475: fconst_0
     476: fconst_0
     477: invokestatic  #68                 // Method org/lwjgl/opengl/GL11.glTranslatef:(FFF)V""",
        "string_width": """\
  public int a(java.lang.String);
    descriptor: (Ljava/lang/String;)I
    Code:
       0: aload_1
       1: ifnonnull     6
       4: iconst_0
       5: ireturn
       6: iconst_0
       7: istore_2
       8: iconst_0
       9: istore_3
      10: iload_3
      11: aload_1
      12: invokevirtual #42                 // Method java/lang/String.length:()I
      15: if_icmpge     72
      18: aload_1
      19: iload_3
      20: invokevirtual #40                 // Method java/lang/String.charAt:(I)C
      23: sipush        167
      26: if_icmpne     35
      29: iinc          3, 1
      32: goto          66
      35: getstatic     #25                 // Field fp.a:Ljava/lang/String;
      38: aload_1
      39: iload_3
      40: invokevirtual #40                 // Method java/lang/String.charAt:(I)C
      43: invokevirtual #41                 // Method java/lang/String.indexOf:(I)I
      46: istore        4
      48: iload         4
      50: iflt          66
      53: iload_2
      54: aload_0
      55: getfield      #29                 // Field b:[I
      58: iload         4
      60: bipush        32
      62: iadd
      63: iaload
      64: iadd
      65: istore_2
      66: iinc          3, 1
      69: goto          10
      72: iload_2
      73: ireturn""",
    },
    "fp": {
        "allowed_field": "  public static final java.lang.String a;\n    descriptor: Ljava/lang/String;",
        "font_txt": '      14: ldc           #3                  // String /font.txt',
    },
    "Minecraft": {
        "version_field": "  public java.lang.String K;\n    descriptor: Ljava/lang/String;",
        "offset_field": "  public static long H;\n    descriptor: J",
        "player_field": "  public dc h;\n    descriptor: Ldc;",
        "settings_field": "  public kv z;\n    descriptor: Lkv;",
        "renderer_field": "  public n g;\n    descriptor: Ln;",
        "world_field": "  public fd f;\n    descriptor: Lfd;",
        "profiler_field": "  public dn j;\n    descriptor: Ldn;",
        "method_o": """\
  public java.lang.String o();
    descriptor: ()Ljava/lang/String;
    Code:
       0: aload_0
       1: getfield      #305                // Field g:Ln;
       4: invokevirtual #516                // Method n.b:()Ljava/lang/String;
       7: areturn""",
        "method_p": """\
  public java.lang.String p();
    descriptor: ()Ljava/lang/String;
    Code:
       0: aload_0
       1: getfield      #305                // Field g:Ln;
       4: invokevirtual #517                // Method n.c:()Ljava/lang/String;
       7: areturn""",
        "method_q": """\
  public java.lang.String q();
    descriptor: ()Ljava/lang/String;
    Code:
       0: aload_0
       1: getfield      #304                // Field f:Lfd;
       4: invokevirtual #409                // Method fd.i:()Ljava/lang/String;
       7: areturn""",
        "method_r": """\
  public java.lang.String r();
    descriptor: ()Ljava/lang/String;
    Code:
       0: new           #132                // class java/lang/StringBuilder
       3: dup
       4: invokespecial #471                // Method java/lang/StringBuilder."<init>":()V
       7: ldc           #46                 // String P:
       9: invokevirtual #476                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      12: aload_0
      13: getfield      #308                // Field j:Ldn;
      16: invokevirtual #390                // Method dn.b:()Ljava/lang/String;
      19: invokevirtual #476                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      22: ldc           #21                 // String . T:
      24: invokevirtual #476                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      27: aload_0
      28: getfield      #304                // Field f:Lfd;
      31: invokevirtual #408                // Method fd.h:()Ljava/lang/String;
      34: invokevirtual #476                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      37: invokevirtual #477                // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
      40: areturn""",
        "fps_update": """\
     560: invokestatic  #478                // Method java/lang/System.currentTimeMillis:()J
     563: lload_1
     564: ldc2_w        #203                // long 1000l
     567: ladd
     568: lcmp
     569: iflt          621
     572: aload_0
     573: new           #132                // class java/lang/StringBuilder
     576: dup
     577: invokespecial #471                // Method java/lang/StringBuilder."<init>":()V
     580: iload_3
     581: invokevirtual #473                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
     584: ldc           #17                 // String  fps,
     586: invokevirtual #476                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
     589: getstatic     #233                // Field dk.b:I
     592: invokevirtual #473                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
     595: ldc           #16                 // String  chunk updates
     597: invokevirtual #476                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
     600: invokevirtual #477                // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
     603: putfield      #275                // Field K:Ljava/lang/String;
     606: iconst_0
     607: putstatic     #233                // Field dk.b:I
     610: lload_1
     611: ldc2_w        #203                // long 1000l
     614: ladd
     615: lstore_1
     616: iconst_0
     617: istore_3""",
    },
    "kv": {
        "debug_field": "  public boolean B;\n    descriptor: Z",
    },
    "n": {
        "method_b": "  public java.lang.String b();\n    descriptor: ()Ljava/lang/String;",
        "method_c": "  public java.lang.String c();\n    descriptor: ()Ljava/lang/String;",
        "counters_b": """\
       0: new           #104                // class java/lang/StringBuilder
       3: dup
       4: invokespecial #358                // Method java/lang/StringBuilder."<init>":()V
       7: ldc           #60                 // String C:
       9: invokevirtual #360                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      12: aload_0
      13: getfield      #239                // Field P:I
      16: invokevirtual #359                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      19: ldc           #54                 // String /
      21: invokevirtual #360                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      24: aload_0
      25: getfield      #236                // Field M:I
      28: invokevirtual #359                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      31: ldc           #53                 // String . F:
      33: invokevirtual #360                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      36: aload_0
      37: getfield      #237                // Field N:I
      40: invokevirtual #359                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      43: ldc           #51                 // String , O:
      45: invokevirtual #360                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      48: aload_0
      49: getfield      #238                // Field O:I
      52: invokevirtual #359                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      55: ldc           #49                 // String , E:
      57: invokevirtual #360                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      60: aload_0
      61: getfield      #240                // Field Q:I
      64: invokevirtual #359                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      67: invokevirtual #361                // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
      70: areturn""",
        "counters_c": """\
       0: new           #104                // class java/lang/StringBuilder
       3: dup
       4: invokespecial #358                // Method java/lang/StringBuilder."<init>":()V
       7: ldc           #61                 // String E:
       9: invokevirtual #360                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      12: aload_0
      13: getfield      #234                // Field K:I
      16: invokevirtual #359                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      19: ldc           #54                 // String /
      21: invokevirtual #360                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      24: aload_0
      25: getfield      #233                // Field J:I
      28: invokevirtual #359                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      31: ldc           #52                 // String . B:
      33: invokevirtual #360                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      36: aload_0
      37: getfield      #235                // Field L:I
      40: invokevirtual #359                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      43: ldc           #50                 // String , I:
      45: invokevirtual #360                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      48: aload_0
      49: getfield      #233                // Field J:I
      52: aload_0
      53: getfield      #235                // Field L:I
      56: isub
      57: aload_0
      58: getfield      #234                // Field K:I
      61: isub
      62: invokevirtual #359                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      65: invokevirtual #361                // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
      68: areturn""",
    },
    "fd": {
        "method_h": """\
  public java.lang.String h();
    descriptor: ()Ljava/lang/String;
    Code:
       0: new           #56                 // class java/lang/StringBuilder
       3: dup
       4: invokespecial #363                // Method java/lang/StringBuilder."<init>":()V
       7: ldc           #29                 // String All:
       9: invokevirtual #365                // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      12: aload_0
      13: getfield      #149                // Field b:Ljava/util/List;
      16: invokeinterface #471,  1          // InterfaceMethod java/util/List.size:()I
      21: invokevirtual #364                // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      24: invokevirtual #366                // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
      27: areturn""",
        "method_i": """\
  public java.lang.String i();
    descriptor: ()Ljava/lang/String;
    Code:
       0: aload_0
       1: getfield      #169                // Field v:Lcl;
       4: invokeinterface #457,  1          // InterfaceMethod cl.c:()Ljava/lang/String;
       9: areturn""",
    },
    "dn": {
        "method_b": "  public java.lang.String b();\n    descriptor: ()Ljava/lang/String;",
    },
    "cl": {
        "method_c": "  public abstract java.lang.String c();",
    },
    "kx": {
        "method_c": """\
  public java.lang.String c();
    descriptor: ()Ljava/lang/String;
    Code:
       0: new           #8                  // class java/lang/StringBuilder
       3: dup
       4: invokespecial #30                 // Method java/lang/StringBuilder."<init>":()V
       7: ldc           #1                  // String ChunkCache:
       9: invokevirtual #32                 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
      12: aload_0
      13: getfield      #18                 // Field f:[Llm;
      16: arraylength
      17: invokevirtual #31                 // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
      20: invokevirtual #33                 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
      23: areturn""",
    },
    "in": {
        "floor_double": """\
  public static int b(double);
    descriptor: (D)I
    Code:
       0: dload_0
       1: d2i
       2: istore_2
       3: dload_0
       4: iload_2
       5: i2d
       6: dcmpg
       7: ifge          16
      10: iload_2
      11: iconst_1
      12: isub
      13: goto          17
      16: iload_2
      17: ireturn""",
    },
    "sn": {
        "pos_x": "  public double aM;\n    descriptor: D",
        "pos_y": "  public double aN;\n    descriptor: D",
        "pos_z": "  public double aO;\n    descriptor: D",
        "yaw": "  public float aS;\n    descriptor: F",
    },
    "qq": {
        "field_d": "  private int d;\n    descriptor: I",
        "field_e": "  private int e;\n    descriptor: I",
        "scale_loop": """\
      35: aload_0
      36: getfield      #8                  // Field c:I
      39: iload         4
      41: if_icmpge     91
      44: aload_0
      45: getfield      #9                  // Field d:I
      48: aload_0
      49: getfield      #8                  // Field c:I
      52: iconst_1
      53: iadd
      54: idiv
      55: sipush        320
      58: if_icmplt     91
      61: aload_0
      62: getfield      #10                 // Field e:I
      65: aload_0
      66: getfield      #8                  // Field c:I
      69: iconst_1
      70: iadd
      71: idiv
      72: sipush        240
      75: if_icmplt     91
      78: aload_0
      79: dup
      80: getfield      #8                  // Field c:I
      83: iconst_1
      84: iadd
      85: putfield      #8                  // Field c:I
      88: goto          35""",
        "ceil": """\
      91: aload_0
      92: aload_0
      93: getfield      #9                  // Field d:I
      96: i2d
      97: aload_0
      98: getfield      #8                  // Field c:I
     101: i2d
     102: ddiv
     103: putfield      #6                  // Field a:D
     106: aload_0
     107: aload_0
     108: getfield      #10                 // Field e:I
     111: i2d
     112: aload_0
     113: getfield      #8                  // Field c:I
     116: i2d
     117: ddiv
     118: putfield      #7                  // Field b:D
     121: aload_0
     122: aload_0
     123: getfield      #6                  // Field a:D
     126: invokestatic  #11                 // Method java/lang/Math.ceil:(D)D
     129: d2i
     130: putfield      #9                  // Field d:I
     133: aload_0
     134: aload_0
     135: getfield      #7                  // Field b:D
     138: invokestatic  #11                 // Method java/lang/Math.ceil:(D)D
     141: d2i
     142: putfield      #10                 // Field e:I""",
    },
}

DEBUG_HEADER = "  public void a(float, boolean, int, int);"

DEBUG_ORDER = """\
1135: aload_0
1136: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1139: getfield #120 // Field net/minecraft/client/Minecraft.z:Lkv;
1142: getfield #108 // Field kv.B:Z
1145: ifeq 1648
1148: invokestatic #185 // Method org/lwjgl/opengl/GL11.glPushMatrix:()V
1151: getstatic #110 // Field net/minecraft/client/Minecraft.H:J
1154: lconst_0
1155: lcmp
1156: ifle 1166
1159: fconst_0
1160: ldc #16 // float 32.0f
1162: fconst_0
1163: invokestatic #188 // Method org/lwjgl/opengl/GL11.glTranslatef:(FFF)V
1166: aload 8
1168: new #53 // class java/lang/StringBuilder
1171: dup
1172: invokespecial #156 // Method java/lang/StringBuilder."<init>":()V
1175: ldc #35 // String Minecraft Beta 1.7.3 (
1177: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1180: aload_0
1181: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1184: getfield #111 // Field net/minecraft/client/Minecraft.K:Ljava/lang/String;
1187: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1190: ldc #27 // String )
1192: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1195: invokevirtual #161 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
1198: iconst_2
1199: iconst_2
1200: ldc #5 // int 16777215
1202: invokevirtual #194 // Method sj.a:(Ljava/lang/String;III)V
1205: aload 8
1207: aload_0
1208: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1211: invokevirtual #167 // Method net/minecraft/client/Minecraft.o:()Ljava/lang/String;
1214: iconst_2
1215: bipush 12
1217: ldc #5 // int 16777215
1219: invokevirtual #194 // Method sj.a:(Ljava/lang/String;III)V
1222: aload 8
1224: aload_0
1225: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1228: invokevirtual #168 // Method net/minecraft/client/Minecraft.p:()Ljava/lang/String;
1231: iconst_2
1232: bipush 22
1234: ldc #5 // int 16777215
1236: invokevirtual #194 // Method sj.a:(Ljava/lang/String;III)V
1239: aload 8
1241: aload_0
1242: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1245: invokevirtual #170 // Method net/minecraft/client/Minecraft.r:()Ljava/lang/String;
1248: iconst_2
1249: bipush 32
1251: ldc #5 // int 16777215
1253: invokevirtual #194 // Method sj.a:(Ljava/lang/String;III)V
1256: aload 8
1258: aload_0
1259: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1262: invokevirtual #169 // Method net/minecraft/client/Minecraft.q:()Ljava/lang/String;
1265: iconst_2
1266: bipush 42
1268: ldc #5 // int 16777215
1270: invokevirtual #194 // Method sj.a:(Ljava/lang/String;III)V
1273: invokestatic #150 // Method java/lang/Runtime.getRuntime:()Ljava/lang/Runtime;
1276: invokevirtual #151 // Method java/lang/Runtime.maxMemory:()J
1279: lstore 15
1281: invokestatic #150 // Method java/lang/Runtime.getRuntime:()Ljava/lang/Runtime;
1284: invokevirtual #152 // Method java/lang/Runtime.totalMemory:()J
1287: lstore 17
1289: invokestatic #150 // Method java/lang/Runtime.getRuntime:()Ljava/lang/Runtime;
1292: invokevirtual #149 // Method java/lang/Runtime.freeMemory:()J
1295: lstore 19
1297: lload 17
1299: lload 19
1301: lsub
1302: lstore 21
1304: new #53 // class java/lang/StringBuilder
1307: dup
1308: invokespecial #156 // Method java/lang/StringBuilder."<init>":()V
1311: ldc #37 // String Used memory:
1313: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1316: lload 21
1318: ldc2_w #73 // long 100l
1321: lmul
1322: lload 15
1324: ldiv
1325: invokevirtual #159 // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
1328: ldc #24 // String % (
1330: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1333: lload 21
1335: ldc2_w #75 // long 1024l
1338: ldiv
1339: ldc2_w #75 // long 1024l
1342: ldiv
1343: invokevirtual #159 // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
1346: ldc #34 // String MB) of
1348: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1351: lload 15
1353: ldc2_w #75 // long 1024l
1356: ldiv
1357: ldc2_w #75 // long 1024l
1360: ldiv
1361: invokevirtual #159 // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
1364: ldc #32 // String MB
1366: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1369: invokevirtual #161 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
1372: astore 23
1374: aload_0
1375: aload 8
1377: aload 23
1379: iload 6
1381: aload 8
1383: aload 23
1385: invokevirtual #193 // Method sj.a:(Ljava/lang/String;)I
1388: isub
1389: iconst_2
1390: isub
1391: iconst_2
1392: ldc #4 // int 14737632
1394: invokevirtual #207 // Method b:(Lsj;Ljava/lang/String;III)V
1397: new #53 // class java/lang/StringBuilder
1400: dup
1401: invokespecial #156 // Method java/lang/StringBuilder."<init>":()V
1404: ldc #31 // String Allocated memory:
1406: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1409: lload 17
1411: ldc2_w #73 // long 100l
1414: lmul
1415: lload 15
1417: ldiv
1418: invokevirtual #159 // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
1421: ldc #24 // String % (
1423: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1426: lload 17
1428: ldc2_w #75 // long 1024l
1431: ldiv
1432: ldc2_w #75 // long 1024l
1435: ldiv
1436: invokevirtual #159 // Method java/lang/StringBuilder.append:(J)Ljava/lang/StringBuilder;
1439: ldc #33 // String MB)
1441: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1444: invokevirtual #161 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
1447: astore 23
1449: aload_0
1450: aload 8
1452: aload 23
1454: iload 6
1456: aload 8
1458: aload 23
1460: invokevirtual #193 // Method sj.a:(Ljava/lang/String;)I
1463: isub
1464: iconst_2
1465: isub
1466: bipush 12
1468: ldc #4 // int 14737632
1470: invokevirtual #207 // Method b:(Lsj;Ljava/lang/String;III)V
1473: aload_0
1474: aload 8
1476: new #53 // class java/lang/StringBuilder
1479: dup
1480: invokespecial #156 // Method java/lang/StringBuilder."<init>":()V
1483: ldc #39 // String x:
1485: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1488: aload_0
1489: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1492: getfield #115 // Field net/minecraft/client/Minecraft.h:Ldc;
1495: getfield #96 // Field dc.aM:D
1498: invokevirtual #157 // Method java/lang/StringBuilder.append:(D)Ljava/lang/StringBuilder;
1501: invokevirtual #161 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
1504: iconst_2
1505: bipush 64
1507: ldc #4 // int 14737632
1509: invokevirtual #207 // Method b:(Lsj;Ljava/lang/String;III)V
1512: aload_0
1513: aload 8
1515: new #53 // class java/lang/StringBuilder
1518: dup
1519: invokespecial #156 // Method java/lang/StringBuilder."<init>":()V
1522: ldc #40 // String y:
1524: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1527: aload_0
1528: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1531: getfield #115 // Field net/minecraft/client/Minecraft.h:Ldc;
1534: getfield #97 // Field dc.aN:D
1537: invokevirtual #157 // Method java/lang/StringBuilder.append:(D)Ljava/lang/StringBuilder;
1540: invokevirtual #161 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
1543: iconst_2
1544: bipush 72
1546: ldc #4 // int 14737632
1548: invokevirtual #207 // Method b:(Lsj;Ljava/lang/String;III)V
1551: aload_0
1552: aload 8
1554: new #53 // class java/lang/StringBuilder
1557: dup
1558: invokespecial #156 // Method java/lang/StringBuilder."<init>":()V
1561: ldc #41 // String z:
1563: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1566: aload_0
1567: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1570: getfield #115 // Field net/minecraft/client/Minecraft.h:Ldc;
1573: getfield #98 // Field dc.aO:D
1576: invokevirtual #157 // Method java/lang/StringBuilder.append:(D)Ljava/lang/StringBuilder;
1579: invokevirtual #161 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
1582: iconst_2
1583: bipush 80
1585: ldc #4 // int 14737632
1587: invokevirtual #207 // Method b:(Lsj;Ljava/lang/String;III)V
1590: aload_0
1591: aload 8
1593: new #53 // class java/lang/StringBuilder
1596: dup
1597: invokespecial #156 // Method java/lang/StringBuilder."<init>":()V
1600: ldc #38 // String f:
1602: invokevirtual #160 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
1605: aload_0
1606: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1609: getfield #115 // Field net/minecraft/client/Minecraft.h:Ldc;
1612: getfield #99 // Field dc.aS:F
1615: ldc #11 // float 4.0f
1617: fmul
1618: ldc #22 // float 360.0f
1620: fdiv
1621: f2d
1622: ldc2_w #81 // double 0.5d
1625: dadd
1626: invokestatic #145 // Method in.b:(D)I
1629: iconst_3
1630: iand
1631: invokevirtual #158 // Method java/lang/StringBuilder.append:(I)Ljava/lang/StringBuilder;
1634: invokevirtual #161 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
1637: iconst_2
1638: bipush 88
1640: ldc #4 // int 14737632
1642: invokevirtual #207 // Method b:(Lsj;Ljava/lang/String;III)V
1645: invokestatic #184 // Method org/lwjgl/opengl/GL11.glPopMatrix:()V"""

# The eleven native lines in draw order: order, column, y, x, color, shadow,
# text template. `right:2` means `width - stringWidth(text) - 2`.
LINES = (
    (0, "left", 2, "2", 16777215, 1, "Minecraft Beta 1.7.3 ({K})"),
    (1, "left", 12, "2", 16777215, 1, "{o}"),
    (2, "left", 22, "2", 16777215, 1, "{p}"),
    (3, "left", 32, "2", 16777215, 1, "{r}"),
    (4, "left", 42, "2", 16777215, 1, "{q}"),
    (
        5,
        "right",
        2,
        "right:2",
        14737632,
        1,
        "Used memory:{used_pct}% ({used_mb}MB) of{max_mb}MB",
    ),
    (
        6,
        "right",
        12,
        "right:2",
        14737632,
        1,
        "Allocated memory:{alloc_pct}% ({alloc_mb}MB)",
    ),
    (7, "left", 64, "2", 14737632, 1, "x:{pos_x}"),
    (8, "left", 72, "2", 14737632, 1, "y:{pos_y}"),
    (9, "left", 80, "2", 14737632, 1, "z:{pos_z}"),
    (10, "left", 88, "2", 14737632, 1, "f:{facing}"),
)

# Every placeholder of LINES: name, owner, exact expression, Java type.
VALUES = (
    ("K", "Minecraft", "K", "String"),
    ("o", "Minecraft", "o()", "String"),
    ("p", "Minecraft", "p()", "String"),
    ("r", "Minecraft", "r()", "String"),
    ("q", "Minecraft", "q()", "String"),
    (
        "used_pct",
        "Runtime.getRuntime()",
        "(totalMemory()-freeMemory())*100L/maxMemory()",
        "long",
    ),
    (
        "used_mb",
        "Runtime.getRuntime()",
        "(totalMemory()-freeMemory())/1024L/1024L",
        "long",
    ),
    ("max_mb", "Runtime.getRuntime()", "maxMemory()/1024L/1024L", "long"),
    ("alloc_pct", "Runtime.getRuntime()", "totalMemory()*100L/maxMemory()", "long"),
    ("alloc_mb", "Runtime.getRuntime()", "totalMemory()/1024L/1024L", "long"),
    ("pos_x", "sn", "aM", "double"),
    ("pos_y", "sn", "aN", "double"),
    ("pos_z", "sn", "aO", "double"),
    ("facing", "sn", "in.b((double)(aS*4.0F/360.0F)+0.5D)&3", "int"),
)

# Yaw values in raw f32 bits, covering quadrants, negatives, zero, NaN,
# infinities, a subnormal and both sides of a quadrant boundary.
FACING_YAW_BITS = (
    "00000000",
    "80000000",
    "00000001",
    "3f800000",
    "42b40000",
    "42b3ffff",
    "42b40001",
    "43340000",
    "43960000",
    "c2b40000",
    "c3340000",
    "43b40000",
    "43b3ffff",
    "447a0000",
    "4b000000",
    "7fc00000",
    "7f800000",
    "ff800000",
)

# Raw bit patterns for every format the debug screen appends. No f32 is ever
# appended to text in this screen: yaw only feeds the int facing expression.
FORMAT_CASES = (
    ("f64", "0000000000000000"),
    ("f64", "8000000000000000"),
    ("f64", "3ff0000000000000"),
    ("f64", "bff0000000000000"),
    ("f64", "3fb999999999999a"),
    ("f64", "3fd5555555555555"),
    ("f64", "3f50624dd2f1a9fc"),
    ("f64", "3f5068d2f1a9fc0a"),
    ("f64", "416312d000000000"),
    ("f64", "416312cfe0000000"),
    ("f64", "4480f0cf064dd592"),
    ("f64", "3e45798ee2308c3a"),
    ("f64", "7fefffffffffffff"),
    ("f64", "0010000000000000"),
    ("f64", "00000000000007e8"),
    ("f64", "7ff8000000000000"),
    ("f64", "7ff0000000000000"),
    ("f64", "fff0000000000000"),
    ("f64", "419d6f34547e6b74"),
    ("f64", "4059000000000000"),
    ("f64", "4050000000000000"),
    ("f64", "4090000000000000"),
    ("f64", "c028c9fba57f4a4d"),
    ("f64", "4004000000000000"),
    ("f64", "7e37e43c8800759c"),
    ("f64", "41b52d02c7e14af6"),
    ("i32", "00000000"),
    ("i32", "00000001"),
    ("i32", "ffffffff"),
    ("i32", "7fffffff"),
    ("i32", "80000000"),
    ("i32", "00000064"),
    ("i32", "ffffff9c"),
    ("i64", "0000000000000000"),
    ("i64", "0000000000000001"),
    ("i64", "ffffffffffffffff"),
    ("i64", "7fffffffffffffff"),
    ("i64", "8000000000000000"),
    ("i64", "0000000000000400"),
    ("i64", "0000011f71fb04cb"),
)

# Values of Minecraft.H that change the y origin: the pinned JAR only ever
# initializes H to 0 in Minecraft.<clinit>, but the branch is modeled.
DEBUG_OFFSETS = (0, 1, 32, -1)

MEMORY_MARKER = "#F3_P4C_LINES 1 "
VALUES_MARKER = "#F3_P4C_VALUES 1 "
FACING_MARKER = "#F3_P4C_FACING 1 "
FORMATS_MARKER = "#F3_P4C_FORMATS 1 "
FONT_MARKER = "#F3_P4C_FONT 1 "

LINES_HEADER = (
    f"{MEMORY_MARKER}{JAR_SHA256}",
    "#column x: literal, or right:<margin> meaning width-stringWidth(text)-margin",
    "#row order column y x color shadow text",
)
VALUES_HEADER = (
    f"{VALUES_MARKER}{JAR_SHA256}",
    "#row name owner expression java_type",
)
FACING_HEADER = (
    f"{FACING_MARKER}{JAR_SHA256}",
    "#formula facing=in.b((double)(yaw*4.0F/360.0F)+0.5D)&3; f32 mul/div, then f64 add/floor",
    "#row yaw_bits facing",
)
FORMATS_HEADER = (
    f"{FORMATS_MARKER}{JAR_SHA256}",
    "#source Java 17 StringBuilder.append / String.valueOf; no f32 is appended by the debug screen",
    "#row kind bits text",
)
FONT_HEADER = (
    f"{FONT_MARKER}{JAR_SHA256}",
    "#widths native sj: space=4; rightmost opaque column+2; fully transparent=1",
    "#row code width allowed",
)

CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
HEX8 = re.compile(r"[0-9a-f]{8}")
HEX16 = re.compile(r"[0-9a-f]{16}")
PLACEHOLDER = re.compile(r"\{([a-z_]+)\}")

SCENARIOS = (
    "classes",
    "resources",
    "bytecode_evidence",
    "instruction_order",
    "lines_table",
    "values_table",
    "facing_table",
    "formats_table",
    "font_table",
)

JAVA_PROBE = """\
public class F3FormatProbe {
    public static void main(String[] args) throws Exception {
        java.io.BufferedReader r = new java.io.BufferedReader(new java.io.InputStreamReader(System.in));
        String line;
        while ((line = r.readLine()) != null) {
            String[] p = line.split("\\t");
            String out;
            switch (p[0]) {
                case "f32": out = Float.toString(Float.intBitsToFloat((int) Long.parseLong(p[1], 16))); break;
                case "f64": out = Double.toString(Double.longBitsToDouble(Long.parseUnsignedLong(p[1], 16))); break;
                case "i32": out = Integer.toString((int) Long.parseLong(p[1], 16)); break;
                case "i64": out = Long.toString(Long.parseUnsignedLong(p[1], 16)); break;
                default: throw new IllegalArgumentException(p[0]);
            }
            System.out.println(out);
        }
    }
}
"""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def canonical_int(text):
    if not CANONICAL_INT.fullmatch(text):
        raise ValueError(f"non-canonical integer {text!r}")
    return int(text)


def f32(value):
    """Round a double to the nearest binary32, like a JVM f32 operation."""
    return struct.unpack(">f", struct.pack(">f", value))[0]


def f32_bits(value):
    return struct.pack(">f", value).hex()


def java_int(value):
    """Java int semantics: wrap to 32 bits."""
    value &= 0xFFFFFFFF
    return value - 0x100000000 if value >= 0x80000000 else value


def java_floor_double(value):
    """in.b(D)I: d2i saturates, dcmpg is false only for NaN (which yields 1), i-1 wraps."""
    if value != value:
        truncated = 0
    elif value >= 2147483647.0:
        truncated = 0x7FFFFFFF
    elif value <= -2147483648.0:
        truncated = -0x80000000
    else:
        truncated = int(value)
    if value < truncated:
        truncated = java_int(truncated - 1)
    return truncated


def facing(yaw):
    """uq.a(FZII)V offsets 1612..1629: f32 mul, f32 div, f64 add, floor, &3."""
    scaled = f32(f32(yaw) * f32(4.0))
    scaled = f32(scaled / f32(360.0))
    return java_floor_double(float(scaled) + 0.5) & 3


def memory_fields(maximum, total, free):
    """The five appended longs; Java long division truncates toward zero."""
    used = total - free
    return (
        used * 100 // maximum,
        used // 1024 // 1024,
        maximum // 1024 // 1024,
        total * 100 // maximum,
        total // 1024 // 1024,
    )


def png_rgba(data, name):
    """Minimal stdlib PNG reader for 8-bit RGBA (color type 6, no interlace)."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{name} is not a PNG")
    offset = 8
    width = height = None
    idat = bytearray()
    while offset + 8 <= len(data):
        length = struct.unpack(">I", data[offset:offset + 4])[0]
        kind = data[offset + 4:offset + 8]
        payload = data[offset + 8:offset + 8 + length]
        if len(payload) != length:
            raise ValueError(f"{name} is truncated")
        if kind == b"IHDR":
            width, height, depth, color, compression, filt, interlace = struct.unpack(
                ">IIBBBBB", payload
            )
            if (depth, color, compression, filt, interlace) != (8, 6, 0, 0, 0):
                raise ValueError(f"{name} unsupported PNG mode")
        elif kind == b"IDAT":
            idat.extend(payload)
        elif kind == b"IEND":
            break
        offset += 12 + length
    if width is None:
        raise ValueError(f"{name} has no IHDR")
    raw = zlib.decompress(bytes(idat))
    stride = width * 4
    expected = (stride + 1) * height
    if len(raw) != expected:
        raise ValueError(f"{name} has {len(raw)} bytes, expected {expected}")
    pixels = bytearray(width * height * 4)
    previous = bytearray(stride)
    position = 0
    for row in range(height):
        filter_type = raw[position]
        position += 1
        current = bytearray(raw[position:position + stride])
        position += stride
        for index in range(stride):
            left = current[index - 4] if index >= 4 else 0
            up = previous[index]
            up_left = previous[index - 4] if index >= 4 else 0
            if filter_type == 0:
                pass
            elif filter_type == 1:
                current[index] = (current[index] + left) & 0xFF
            elif filter_type == 2:
                current[index] = (current[index] + up) & 0xFF
            elif filter_type == 3:
                current[index] = (current[index] + (left + up) // 2) & 0xFF
            elif filter_type == 4:
                estimate = left + up - up_left
                pa, pb, pc = abs(estimate - left), abs(estimate - up), abs(estimate - up_left)
                predictor = left if pa <= pb and pa <= pc else up if pb <= pc else up_left
                current[index] = (current[index] + predictor) & 0xFF
            else:
                raise ValueError(f"{name} has unknown filter {filter_type}")
        pixels[row * stride:(row + 1) * stride] = current
        previous = current
    return width, height, pixels


def font_widths(pixels, width):
    """Native sj constructor: per 8x8 cell, rightmost column with alpha, +2."""
    widths = []
    for code in range(256):
        if code == 32:
            widths.append(4)
            continue
        x0 = (code % 16) * 8
        y0 = (code // 16) * 8
        right = None
        for x in range(7, -1, -1):
            if any(pixels[((y0 + y) * width + x0 + x) * 4 + 3] for y in range(8)):
                right = x
                break
        widths.append(1 if right is None else right + 2)
    return tuple(widths)


def allowed_characters(font_txt):
    return "".join(
        line for line in font_txt.splitlines() if not line.startswith("#")
    )


def string_width(text, widths, allowed):
    total = 0
    skip = False
    for character in text:
        if skip:
            skip = False
            continue
        if ord(character) == 167:
            skip = True
            continue
        index = allowed.find(character)
        if index >= 0:
            total += widths[index + 32]
    return total


def lines_rows():
    return LINES


def values_rows():
    return VALUES


def facing_rows():
    rows = []
    for bits in FACING_YAW_BITS:
        yaw = struct.unpack(">f", bytes.fromhex(bits))[0]
        rows.append((bits, facing(yaw)))
    return rows


def formats_rows():
    return FORMAT_CASES


def font_rows(jar_path):
    with zipfile.ZipFile(jar_path) as archive:
        try:
            png = archive.read("font/default.png")
            font_txt = archive.read("font.txt")
        except KeyError as error:
            raise ValueError(f"pinned client JAR is missing {error}") from error
    if sha256(png) != RESOURCES["font/default.png"]["sha256"]:
        raise ValueError("font/default.png hash differs")
    if sha256(font_txt) != RESOURCES["font.txt"]["sha256"]:
        raise ValueError("font.txt hash differs")
    width, height, pixels = png_rgba(png, "font/default.png")
    if (width, height) != (128, 128):
        raise ValueError(f"font/default.png is {width}x{height}, expected 128x128")
    widths = font_widths(pixels, width)
    allowed = allowed_characters(font_txt.decode("utf-8"))
    return [
        (code, widths[code], 1 if chr(code) in allowed else 0) for code in range(256)
    ]


def rows_to_tsv(header, rows):
    lines = list(header)
    lines.extend("\t".join(str(value) for value in row) for row in rows)
    return "\n".join(lines) + "\n"


def lines_tsv():
    return rows_to_tsv(LINES_HEADER, lines_rows())


def values_tsv():
    return rows_to_tsv(VALUES_HEADER, values_rows())


def facing_tsv():
    return rows_to_tsv(FACING_HEADER, facing_rows())


def font_tsv(jar_path):
    return rows_to_tsv(FONT_HEADER, font_rows(jar_path))


def run_format_probe(cases, timeout=60):
    """Run the pinned JDK on every pinned bit pattern and return its strings."""
    javac = shutil.which("javac")
    java = shutil.which("java")
    if not javac or not java:
        raise ValueError("javac and java are required to verify Java number formatting")
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / "F3FormatProbe.java"
        source.write_text(JAVA_PROBE, encoding="ascii")
        compiled = subprocess.run(
            [javac, "-d", directory, str(source)],
            check=False,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        if compiled.returncode != 0:
            raise ValueError(f"javac failed: {compiled.stderr.strip()}")
        stdin = "".join(f"{kind}\t{bits}\n" for kind, bits in cases)
        run = subprocess.run(
            [java, "-cp", directory, "F3FormatProbe"],
            input=stdin,
            check=False,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        if run.returncode != 0:
            raise ValueError(f"java format probe failed: {run.stderr.strip()}")
        outputs = run.stdout.splitlines()
    if len(outputs) != len(cases):
        raise ValueError(
            f"java format probe returned {len(outputs)} rows, expected {len(cases)}"
        )
    return tuple(outputs)


def formats_tsv(jar_path=None):
    cases = formats_rows()
    texts = run_format_probe(cases)
    return rows_to_tsv(
        FORMATS_HEADER, [(kind, bits, text) for (kind, bits), text in zip(cases, texts)]
    )


def split_document(name, text, header, expected):
    lines = text.splitlines()
    if len(lines) != len(header) + len(expected):
        raise ValueError(
            f"{name} has {len(lines)} lines, expected {len(header) + len(expected)}"
        )
    for index, want in enumerate(header):
        if lines[index] != want:
            raise ValueError(f"{name} header line {index + 1} differs: {lines[index]!r}")
    return [line.split("\t") for line in lines[len(header):]]


def compare_ordered(name, parsed, expected, key):
    keys = [key(row) for row in parsed]
    seen = set()
    for value in keys:
        if value in seen:
            raise ValueError(f"{name} has a duplicate row for {value}")
        seen.add(value)
    for index, (got, want) in enumerate(zip(parsed, expected)):
        if got != want:
            raise ValueError(f"{name} row {index} differs: {got} != {want}")
    if len(parsed) != len(expected):
        raise ValueError(f"{name} has {len(parsed)} rows, expected {len(expected)}")


def parse_lines(text):
    expected = lines_rows()
    rows = split_document("lines.tsv", text, LINES_HEADER, expected)
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 7:
            raise ValueError(f"lines.tsv row {number} has {len(fields)} columns, expected 7")
        order = canonical_int(fields[0])
        if fields[1] not in ("left", "right"):
            raise ValueError(f"lines.tsv row {number} has unknown column {fields[1]!r}")
        y = canonical_int(fields[2])
        if not (fields[3] == "2" or re.fullmatch(r"right:([1-9][0-9]*)", fields[3])):
            raise ValueError(f"lines.tsv row {number} has unknown x {fields[3]!r}")
        color = canonical_int(fields[4])
        if fields[5] not in ("0", "1"):
            raise ValueError(f"lines.tsv row {number} shadow is not 0/1: {fields[5]!r}")
        if (fields[1] == "right") != fields[3].startswith("right:"):
            raise ValueError(f"lines.tsv row {number} column and x disagree")
        for name in PLACEHOLDER.findall(fields[6]):
            if name not in {value[0] for value in VALUES}:
                raise ValueError(f"lines.tsv row {number} has unknown placeholder {name}")
        parsed.append(
            (order, fields[1], y, fields[3], color, int(fields[5]), fields[6])
        )
    compare_ordered("lines.tsv", parsed, expected, key=lambda row: row[0])
    return parsed


def parse_values(text):
    expected = values_rows()
    rows = split_document("values.tsv", text, VALUES_HEADER, expected)
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 4:
            raise ValueError(f"values.tsv row {number} has {len(fields)} columns, expected 4")
        parsed.append(tuple(fields))
    compare_ordered("values.tsv", parsed, expected, key=lambda row: row[0])
    return parsed


def parse_facing(text):
    expected = facing_rows()
    rows = split_document("facing.tsv", text, FACING_HEADER, expected)
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 2:
            raise ValueError(f"facing.tsv row {number} has {len(fields)} columns, expected 2")
        if not HEX8.fullmatch(fields[0]):
            raise ValueError(
                f"facing.tsv row {number} yaw_bits is not 8 lowercase hex digits: {fields[0]!r}"
            )
        parsed.append((fields[0], canonical_int(fields[1])))
    compare_ordered("facing.tsv", parsed, expected, key=lambda row: row[0])
    return parsed


def parse_formats(text):
    expected = formats_rows()
    rows = split_document("formats.tsv", text, FORMATS_HEADER, expected)
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 3:
            raise ValueError(f"formats.tsv row {number} has {len(fields)} columns, expected 3")
        kind, bits, value = fields
        if kind not in ("f32", "f64", "i32", "i64"):
            raise ValueError(f"formats.tsv row {number} has unknown kind {kind!r}")
        pattern = HEX8 if kind in ("f32", "i32") else HEX16
        if not pattern.fullmatch(bits):
            raise ValueError(
                f"formats.tsv row {number} bits are not canonical lower hex: {bits!r}"
            )
        if not value:
            raise ValueError(f"formats.tsv row {number} has an empty text")
        parsed.append((kind, bits))
    compare_ordered("formats.tsv", parsed, expected, key=lambda row: (row[0], row[1]))
    return parsed


def parse_font(text):
    lines = text.splitlines()
    if len(lines) != 3 + 256:
        raise ValueError(f"font.tsv has {len(lines)} lines, expected 259")
    for index, want in enumerate(FONT_HEADER):
        if lines[index] != want:
            raise ValueError(f"font.tsv header line {index + 1} differs: {lines[index]!r}")
    rows = []
    for number, line in enumerate(lines[3:], start=0):
        fields = line.split("\t")
        if len(fields) != 3:
            raise ValueError(f"font.tsv row {number} has {len(fields)} columns, expected 3")
        code = canonical_int(fields[0])
        if code != number:
            raise ValueError(f"font.tsv row {number} has code {code}")
        width = canonical_int(fields[1])
        if not 0 <= width <= 9:
            raise ValueError(f"font.tsv row {number} width {width} out of range")
        if fields[2] not in ("0", "1"):
            raise ValueError(f"font.tsv row {number} allowed is not 0/1")
        rows.append((code, width, int(fields[2])))
    return rows


def class_record(name):
    record = {
        "entry": CLASS_ENTRIES[name],
        "sha256": CLASS_HASHES[name],
        "source_file": SOURCE_FILE,
        "hash_source": CLASS_HASH_SOURCES[name],
    }
    if name in CLASS_SUPERS:
        record["super"] = CLASS_SUPERS[name]
    return record


def expected_audit():
    return {
        "schema_version": 1,
        "suite": "f3_p4c",
        "task": "PRESENT-008-C01",
        "reference": {
            "jar": JAR_SOURCE,
            "jar_sha256": JAR_SHA256,
            "jar_size": JAR_SIZE,
            "classes": {name: class_record(name) for name in CLASS_ENTRIES},
            "resources": {
                name: {
                    "sha256": record["sha256"],
                    "size": record["size"],
                    "role": record["role"],
                }
                for name, record in RESOURCES.items()
            },
        },
        "debug_screen": {
            "class": "uq",
            "method": "a",
            "descriptor": "(FZII)V",
            "window": [1135, 1648],
            "gate": "kv.B (Field B:Z); toggled by F3 only while no screen is open",
            "matrix": "glPushMatrix before the block, glPopMatrix at 1645",
            "offset": (
                "if (Minecraft.H > 0) glTranslatef(0, 32, 0); H is public static long "
                "and the pinned JAR only writes 0 in Minecraft.<clinit>"
            ),
            "lines": len(LINES),
            "left_x": 2,
            "right_x": "width - sj.a(text) - 2 (logical qq.a() width)",
            "y_positions": [row[2] for row in LINES],
            "colors": {"white": 16777215, "grey": 14737632},
            "shadow": (
                "all eleven lines go through the shadow variant: shadow at (x+1,y+1), "
                "then the text at (x,y); shadow color = "
                "(color & 0xFF000000) | ((color & 0x00FCFCFC) >> 2)"
            ),
            "version_line": '"Minecraft Beta 1.7.3 (" + Minecraft.K + ")"',
            "fps_string": (
                "Minecraft.run(): once per 1000 ms K = fps + \" fps, \" + dk.b + "
                "\" chunk updates\"; then dk.b = 0 and the 1000 ms base advances"
            ),
            "memory": (
                "max/total/free = Runtime.maxMemory()/totalMemory()/freeMemory(); "
                "used = total - free; appended longs: used*100/max, used/1024/1024, "
                "max/1024/1024, total*100/max, total/1024/1024"
            ),
            "chunk_provider": (
                "Minecraft.q() = fd.i() -> cl.c(); singleplayer kx.c() = "
                '"ChunkCache:" + chunk array length'
            ),
            "facing": (
                "in.b((double)(yaw*4.0F/360.0F)+0.5D) & 3; f32 mul and div, "
                "then f64 add and floor, then &3"
            ),
            "absent_values": [
                "biome: no debug line in b1.7.3",
                "block light / sky light: no debug line in b1.7.3",
                "local light: no debug line in b1.7.3",
                "world time: no debug line in b1.7.3",
                "player chunk coordinates: no debug line; the only chunk text is the provider string",
            ],
        },
        "capture": {
            "native_execution": False,
            "reason": (
                "the debug block is not GL-free: every line goes through sj.a font "
                "display lists, and the memory lines call java.lang.Runtime; the tables "
                "are bytecode-derived, not a native numeric capture"
            ),
        },
        "scenarios": list(SCENARIOS),
        "row_counts": {
            "lines": len(LINES),
            "values": len(VALUES),
            "facing": len(FACING_YAW_BITS),
            "formats": len(FORMAT_CASES),
            "font": 256,
        },
        "verifier": (
            "python3 tools/oracle/f3_p4c_audit.py "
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
        raise ValueError("unsupported F3 P4c audit fixture schema")
    return value


def check_audit(path):
    value = load_audit(path)
    difference = first_difference(expected_audit(), value, "audit")
    if difference:
        raise ValueError(f"audit fixture differs from the pinned manifest at {difference}")
    return value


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
    for name, record in RESOURCES.items():
        try:
            data = archive.read(name)
        except KeyError as error:
            raise ValueError(f"pinned client JAR is missing {name}") from error
        if len(data) != record["size"] or sha256(data) != record["sha256"]:
            raise ValueError(f"{name} hash/size differs")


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
    return {name: disassemble(jar_path, name) for name in EVIDENCE}


def verify_bytecode(disassemblies):
    for class_name, snippets in EVIDENCE.items():
        text = disassemblies[class_name]
        if f'Compiled from "{SOURCE_FILE}"' not in text:
            raise ValueError(f"{class_name} is missing the SourceFile attribute")
        for label, snippet in snippets.items():
            if snippet not in text:
                raise ValueError(
                    f"{class_name} bytecode evidence not found for {label}"
                )


def method_instructions(text, header, first, last):
    lines = text.splitlines()
    try:
        start = lines.index(header)
    except ValueError as error:
        raise ValueError(f"method header not found: {header!r}") from error
    rows = []
    for line in lines[start + 1:]:
        if line.startswith("  ") and not line.startswith("   ") and line.strip():
            break
        match = re.match(r"\s+(\d+): ", line)
        if match:
            offset = int(match.group(1))
            if first <= offset <= last:
                rows.append(" ".join(line.split()))
    return rows


def verify_instruction_order(disassemblies):
    actual = method_instructions(disassemblies["uq"], DEBUG_HEADER, 1135, 1645)
    expected = DEBUG_ORDER.splitlines()
    for index, (got, want) in enumerate(zip(actual, expected)):
        if got != want:
            raise ValueError(
                f"instruction order for debug differs at position {index}: "
                f"{got!r} != {want!r}"
            )
    if len(actual) != len(expected):
        raise ValueError(
            f"instruction order for debug has {len(actual)} instructions, "
            f"expected {len(expected)}"
        )


def verify(jar_path, fixture_dir=FIXTURE):
    jar_path = Path(jar_path)
    fixture_dir = Path(fixture_dir)
    verify_jar(jar_path)
    try:
        with zipfile.ZipFile(jar_path) as archive:
            verify_archive(archive)
    except zipfile.BadZipFile as error:
        raise ValueError(f"pinned client JAR is not a readable archive: {error}") from error
    disassemblies = disassemble_all(jar_path)
    verify_bytecode(disassemblies)
    verify_instruction_order(disassemblies)
    lines = parse_lines((fixture_dir / "lines.tsv").read_text(encoding="ascii"))
    values = parse_values((fixture_dir / "values.tsv").read_text(encoding="ascii"))
    facing_rows_parsed = parse_facing(
        (fixture_dir / "facing.tsv").read_text(encoding="ascii")
    )
    formats = parse_formats(
        (fixture_dir / "formats.tsv").read_text(encoding="ascii")
    )
    expected_formats = formats_tsv()
    if (fixture_dir / "formats.tsv").read_text(encoding="ascii") != expected_formats:
        raise ValueError("formats.tsv differs from the pinned JDK output")
    font = parse_font((fixture_dir / "font.tsv").read_text(encoding="ascii"))
    expected_font = font_rows(jar_path)
    for index, (got, want) in enumerate(zip(font, expected_font)):
        if got != want:
            raise ValueError(f"font.tsv row {index} differs: {got} != {want}")
    audit = check_audit(fixture_dir / "audit.json")
    provenance = fixture_dir / "provenance.md"
    if not provenance.is_file():
        raise ValueError("f3_p4c provenance.md is missing")
    text = provenance.read_text(encoding="utf-8")
    if JAR_SHA256 not in text:
        raise ValueError("f3_p4c provenance.md does not pin the client JAR SHA-256")
    if "bytecode-derived" not in text:
        raise ValueError(
            "f3_p4c provenance.md does not state the tables are bytecode-derived"
        )
    return {
        "jar_sha256": JAR_SHA256,
        "lines": len(lines),
        "values": len(values),
        "facing": len(facing_rows_parsed),
        "formats": len(formats),
        "font": len(font),
        "audit": audit,
    }


def write_fixtures(jar_path, fixture_dir):
    fixture_dir = Path(fixture_dir)
    fixture_dir.mkdir(parents=True, exist_ok=True)
    (fixture_dir / "lines.tsv").write_text(lines_tsv(), encoding="ascii")
    (fixture_dir / "values.tsv").write_text(values_tsv(), encoding="ascii")
    (fixture_dir / "facing.tsv").write_text(facing_tsv(), encoding="ascii")
    (fixture_dir / "formats.tsv").write_text(formats_tsv(), encoding="ascii")
    (fixture_dir / "font.tsv").write_text(font_tsv(jar_path), encoding="ascii")
    (fixture_dir / "audit.json").write_text(
        json.dumps(expected_audit(), indent=2) + "\n", encoding="utf-8"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, default=None, help="pinned Beta 1.7.3 client JAR")
    parser.add_argument("--fixture-dir", type=Path, default=FIXTURE)
    parser.add_argument(
        "--write", action="store_true", help="rewrite the derived fixture documents"
    )
    args = parser.parse_args()
    jar = args.jar or DEFAULT_JAR
    try:
        if args.write:
            verify_jar(jar)
            write_fixtures(jar, args.fixture_dir)
        result = verify(jar, args.fixture_dir)
    except (OSError, ValueError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    print(
        "PASS: pinned client JAR, "
        f"{len(CLASS_ENTRIES)} class hashes, {len(RESOURCES)} font resources, "
        "uq debug bytecode evidence and instruction order, "
        f"{result['lines']} lines, {result['values']} values, "
        f"{result['facing']} facing rows, {result['formats']} Java format rows, "
        f"{result['font']} font width rows (bytecode-derived, not native)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
