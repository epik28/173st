#!/usr/bin/env python3
"""PRESENT-007-C01 chat (P4b) audit: history overlay and input line.

The reference is the pinned Beta 1.7.3 client JAR. This checker verifies the
JAR, class and resource hashes, requires the exact javap evidence and
instruction order for the chat paths in `uq` (GuiIngame), `gc` (GuiChat),
`sw` (ChatLine), `sj` (FontRenderer) and their helpers, parses the derived TSV
fixtures strictly and recomputes every row from the pinned bytecode/resource
facts.

There is no GL-free entry point for the chat overlay or the chat screen: both
call GL11/Tessellator and the render engine. The tables are therefore
bytecode- and pinned-resource-derived, not a native numeric capture;
audit.json states that explicitly.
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
import zlib


ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fixtures/chat_p4b"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

HASH_SOURCE_REUSED = "reused from tests/fixtures/hud_overlay/audit.json (PRESENT-004-C01)"
HASH_SOURCE_PRESENT_007 = "computed from the pinned client JAR for PRESENT-007-C01"

CLASS_ENTRIES = {
    "uq": "uq.class",
    "sw": "sw.class",
    "gc": "gc.class",
    "da": "da.class",
    "ub": "ub.class",
    "sj": "sj.class",
    "fp": "fp.class",
    "Minecraft": "net/minecraft/client/Minecraft.class",
    "dc": "dc.class",
    "kv": "kv.class",
    "qb": "qb.class",
}
CLASS_HASHES = {
    "uq": "b4b61c370315e1ed95b42a24a01112afd7c2d44e387e48adc5e801edd4578f12",
    "sw": "d1bb3334dacb8b64498b70eb48ed03b4d755b6c0119de957f6da125f475cd5fd",
    "gc": "35d5e39395ad3da748c32df4a14c90705bebcb105ca9541b4bfad9258ed508b6",
    "da": "55349b76fb6119d1ea841fb3488b19b387a32abae0b2ce94b5e11706cc4b6890",
    "ub": "b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670",
    "sj": "c1bec862504ca9b390810ac6eb4e3401032614bf24560757ffb11533ddb66ad3",
    "fp": "3749b3ed11fd0ab6fd46c68645a897d6132350aa87346c745c220ce42f696e77",
    "Minecraft": "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3",
    "dc": "87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493",
    "kv": "fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102",
    "qb": "4c1524aeb93b82f91517c5ed5a3dcce02c1b110a9d65b3db7089cfc8a37cd7aa",
}
CLASS_HASH_SOURCES = {
    "uq": HASH_SOURCE_REUSED,
    "sw": HASH_SOURCE_PRESENT_007,
    "gc": HASH_SOURCE_PRESENT_007,
    "da": HASH_SOURCE_PRESENT_007,
    "ub": HASH_SOURCE_REUSED,
    "sj": HASH_SOURCE_REUSED,
    "fp": HASH_SOURCE_PRESENT_007,
    "Minecraft": HASH_SOURCE_REUSED,
    "dc": HASH_SOURCE_PRESENT_007,
    "kv": HASH_SOURCE_PRESENT_007,
    "qb": HASH_SOURCE_PRESENT_007,
}
CLASS_SUPERS = {"uq": "ub", "gc": "da", "da": "ub"}

RESOURCES = {
    "font/default.png": {
        "size": 3667,
        "sha256": "6ded9b9e06a61beaa61bf8542c46b5d690d45fdaf42e6539afcbc02e4c7a6408",
        "role": "font glyph atlas; 128x128 RGBA8, cell (char%16, char/16) of 8x8",
    },
    "font.txt": {
        "size": 252,
        "sha256": "cf0eed8e0915ce2f794a521b90eabec0cad62df39b18bbd2a986f475e1c7a8c2",
        "role": "allowed characters of fp.a: lines not starting with '#' joined in order",
    },
}
SOURCE_FILE = "SourceFile"
JAVAP_TIMEOUT = 20

# ---------------------------------------------------------------------------
# javap -p -s -c evidence (raw snippets) and exact instruction order.
# ---------------------------------------------------------------------------
EVIDENCE = {
    'uq': {
        'class_header': 'public class uq extends ub {',
        'chat_list_field': '  private java.util.List e;',
        'clipboard_field': '  public java.lang.String a;',
        'render_method': '  public void a(float, boolean, int, int);\n    descriptor: (FZII)V',
        'wrap_method': '  public void a(java.lang.String);\n    descriptor: (Ljava/lang/String;)V',
        'tick_method': '  public void a();\n    descriptor: ()V',
        'clear_method': '  public void b();\n    descriptor: ()V',
        'wrap_width': '       0: aload_0\n       1: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n       4: getfield      #117                // Field net/minecraft/client/Minecraft.q:Lsj;\n       7: aload_1\n       8: invokevirtual #193                // Method sj.a:(Ljava/lang/String;)I\n      11: sipush        320\n      14: if_icmple     76',
        'wrap_scan': '      17: iconst_1\n      18: istore_2\n      19: iload_2\n      20: aload_1\n      21: invokevirtual #153                // Method java/lang/String.length:()I\n      24: if_icmpge     57\n      27: aload_0\n      28: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n      31: getfield      #117                // Field net/minecraft/client/Minecraft.q:Lsj;\n      34: aload_1\n      35: iconst_0\n      36: iload_2\n      37: iconst_1\n      38: iadd\n      39: invokevirtual #155                // Method java/lang/String.substring:(II)Ljava/lang/String;\n      42: invokevirtual #193                // Method sj.a:(Ljava/lang/String;)I\n      45: sipush        320\n      48: if_icmpgt     57\n      51: iinc          2, 1\n      54: goto          19',
        'wrap_split': '      57: aload_0\n      58: aload_1\n      59: iconst_0\n      60: iload_2\n      61: invokevirtual #155                // Method java/lang/String.substring:(II)Ljava/lang/String;\n      64: invokevirtual #204                // Method a:(Ljava/lang/String;)V\n      67: aload_1\n      68: iload_2\n      69: invokevirtual #154                // Method java/lang/String.substring:(I)Ljava/lang/String;\n      72: astore_1\n      73: goto          0',
        'wrap_insert': '      76: aload_0\n      77: getfield      #127                // Field e:Ljava/util/List;\n      80: iconst_0\n      81: new           #68                 // class sw\n      84: dup\n      85: aload_1\n      86: invokespecial #196                // Method sw."<init>":(Ljava/lang/String;)V\n      89: invokeinterface #208,  3          // InterfaceMethod java/util/List.add:(ILjava/lang/Object;)V',
        'wrap_cap': '      94: aload_0\n      95: getfield      #127                // Field e:Ljava/util/List;\n      98: invokeinterface #212,  1          // InterfaceMethod java/util/List.size:()I\n     103: bipush        50\n     105: if_icmple     132\n     108: aload_0\n     109: getfield      #127                // Field e:Ljava/util/List;\n     112: aload_0\n     113: getfield      #127                // Field e:Ljava/util/List;\n     116: invokeinterface #212,  1          // InterfaceMethod java/util/List.size:()I\n     121: iconst_1\n     122: isub\n     123: invokeinterface #211,  2          // InterfaceMethod java/util/List.remove:(I)Ljava/lang/Object;\n     128: pop\n     129: goto          94',
        'tick_age': '      27: iconst_0\n      28: istore_1\n      29: iload_1\n      30: aload_0\n      31: getfield      #127                // Field e:Ljava/util/List;\n      34: invokeinterface #212,  1          // InterfaceMethod java/util/List.size:()I\n      39: if_icmpge     70\n      42: aload_0\n      43: getfield      #127                // Field e:Ljava/util/List;\n      46: iload_1\n      47: invokeinterface #210,  2          // InterfaceMethod java/util/List.get:(I)Ljava/lang/Object;\n      52: checkcast     #68                 // class sw\n      55: dup\n      56: getfield      #123                // Field sw.b:I\n      59: iconst_1\n      60: iadd\n      61: putfield      #123                // Field sw.b:I\n      64: iinc          1, 1\n      67: goto          29',
        'clear_list': '       0: aload_0\n       1: getfield      #127                // Field e:Ljava/util/List;\n       4: invokeinterface #209,  1          // InterfaceMethod java/util/List.clear:()V\n       9: return',
        'draw_lines_gate': '    1794: bipush        10\n    1796: istore        15\n    1798: iconst_0\n    1799: istore        16\n    1801: aload_0\n    1802: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n    1805: getfield      #118                // Field net/minecraft/client/Minecraft.r:Lda;\n    1808: instanceof    #45                 // class gc\n    1811: ifeq          1821\n    1814: bipush        20\n    1816: istore        15\n    1818: iconst_1\n    1819: istore        16',
        'draw_translate': '    1845: fconst_0\n    1846: iload         7\n    1848: bipush        48\n    1850: isub\n    1851: i2f\n    1852: fconst_0\n    1853: invokestatic  #188                // Method org/lwjgl/opengl/GL11.glTranslatef:(FFF)V',
        'draw_skip': '    1880: aload_0\n    1881: getfield      #127                // Field e:Ljava/util/List;\n    1884: iload         17\n    1886: invokeinterface #210,  2          // InterfaceMethod java/util/List.get:(I)Ljava/lang/Object;\n    1891: checkcast     #68                 // class sw\n    1894: getfield      #123                // Field sw.b:I\n    1897: sipush        200\n    1900: if_icmplt     1908\n    1903: iload         16\n    1905: ifeq          2080',
        'draw_fade': '    1908: aload_0\n    1909: getfield      #127                // Field e:Ljava/util/List;\n    1912: iload         17\n    1914: invokeinterface #210,  2          // InterfaceMethod java/util/List.get:(I)Ljava/lang/Object;\n    1919: checkcast     #68                 // class sw\n    1922: getfield      #123                // Field sw.b:I\n    1925: i2d\n    1926: ldc2_w        #85                 // double 200.0d\n    1929: ddiv\n    1930: dstore        18\n    1932: dconst_1\n    1933: dload         18\n    1935: dsub\n    1936: dstore        18\n    1938: dload         18\n    1940: ldc2_w        #83                 // double 10.0d\n    1943: dmul\n    1944: dstore        18\n    1946: dload         18\n    1948: dconst_0\n    1949: dcmpg\n    1950: ifge          1956\n    1953: dconst_0\n    1954: dstore        18\n    1956: dload         18\n    1958: dconst_1\n    1959: dcmpl\n    1960: ifle          1966\n    1963: dconst_1\n    1964: dstore        18\n    1966: dload         18\n    1968: dload         18\n    1970: dmul\n    1971: dstore        18\n    1973: ldc2_w        #87                 // double 255.0d\n    1976: dload         18\n    1978: dmul\n    1979: d2i\n    1980: istore        20',
        'draw_force_alpha': '    1982: iload         16\n    1984: ifeq          1992\n    1987: sipush        255\n    1990: istore        20',
        'draw_rect': '    2027: aload_0\n    2028: iload         21\n    2030: iload         22\n    2032: iconst_1\n    2033: isub\n    2034: iload         21\n    2036: sipush        320\n    2039: iadd\n    2040: iload         22\n    2042: bipush        8\n    2044: iadd\n    2045: iload         20\n    2047: iconst_2\n    2048: idiv\n    2049: bipush        24\n    2051: ishl\n    2052: invokevirtual #203                // Method a:(IIIII)V',
        'draw_text': '    2055: sipush        3042\n    2058: invokestatic  #183                // Method org/lwjgl/opengl/GL11.glEnable:(I)V\n    2061: aload         8\n    2063: aload         23\n    2065: iload         21\n    2067: iload         22\n    2069: ldc           #5                  // int 16777215\n    2071: iload         20\n    2073: bipush        24\n    2075: ishl\n    2076: iadd\n    2077: invokevirtual #194                // Method sj.a:(Ljava/lang/String;III)V',
    },
    'sw': {
        'class_header': 'public class sw {',
        'text_field': '  public java.lang.String a;',
        'age_field': '  public int b;',
        'constructor': '  public sw(java.lang.String);\n    descriptor: (Ljava/lang/String;)V',
        'constructor_code': '       0: aload_0\n       1: invokespecial #5                  // Method java/lang/Object."<init>":()V\n       4: aload_0\n       5: aload_1\n       6: putfield      #3                  // Field a:Ljava/lang/String;\n       9: aload_0\n      10: iconst_0\n      11: putfield      #4                  // Field b:I\n      14: return',
    },
    'gc': {
        'class_header': 'public class gc extends da {',
        'message_field': '  protected java.lang.String a;',
        'counter_field': '  private int i;',
        'key_method': '  protected void a(char, int);\n    descriptor: (CI)V',
        'draw_method': '  public void a(int, int, float);\n    descriptor: (IIF)V',
        'click_method': '  protected void a(int, int, int);\n    descriptor: (III)V',
        'escape': '       0: iload_2\n       1: iconst_1\n       2: if_icmpne     14\n       5: aload_0\n       6: getfield      #18                 // Field b:Lnet/minecraft/client/Minecraft;\n       9: aconst_null\n      10: invokevirtual #42                 // Method net/minecraft/client/Minecraft.a:(Lda;)V\n      13: return',
        'enter': '      14: iload_2\n      15: bipush        28\n      17: if_icmpne     77\n      20: aload_0\n      21: getfield      #17                 // Field a:Ljava/lang/String;\n      24: invokevirtual #37                 // Method java/lang/String.trim:()Ljava/lang/String;\n      27: astore_3\n      28: aload_3\n      29: invokevirtual #35                 // Method java/lang/String.length:()I\n      32: ifle          68\n      35: aload_0\n      36: getfield      #17                 // Field a:Ljava/lang/String;\n      39: invokevirtual #37                 // Method java/lang/String.trim:()Ljava/lang/String;\n      42: astore        4\n      44: aload_0\n      45: getfield      #18                 // Field b:Lnet/minecraft/client/Minecraft;\n      48: aload         4\n      50: invokevirtual #43                 // Method net/minecraft/client/Minecraft.b:(Ljava/lang/String;)Z\n      53: ifne          68\n      56: aload_0\n      57: getfield      #18                 // Field b:Lnet/minecraft/client/Minecraft;\n      60: getfield      #24                 // Field net/minecraft/client/Minecraft.h:Ldc;\n      63: aload         4\n      65: invokevirtual #30                 // Method dc.a:(Ljava/lang/String;)V\n      68: aload_0\n      69: getfield      #18                 // Field b:Lnet/minecraft/client/Minecraft;\n      72: aconst_null\n      73: invokevirtual #42                 // Method net/minecraft/client/Minecraft.a:(Lda;)V\n      76: return\n      77: iload_2\n      78: bipush        14\n      80: if_icmpne     114',
        'backspace': '      77: iload_2\n      78: bipush        14\n      80: if_icmpne     114\n      83: aload_0\n      84: getfield      #17                 // Field a:Ljava/lang/String;\n      87: invokevirtual #35                 // Method java/lang/String.length:()I\n      90: ifle          114\n      93: aload_0\n      94: aload_0\n      95: getfield      #17                 // Field a:Ljava/lang/String;\n      98: iconst_0\n      99: aload_0\n     100: getfield      #17                 // Field a:Ljava/lang/String;\n     103: invokevirtual #35                 // Method java/lang/String.length:()I\n     106: iconst_1\n     107: isub\n     108: invokevirtual #36                 // Method java/lang/String.substring:(II)Ljava/lang/String;\n     111: putfield      #17                 // Field a:Ljava/lang/String;',
        'append': '     114: getstatic     #23                 // Field j:Ljava/lang/String;\n     117: iload_1\n     118: invokevirtual #34                 // Method java/lang/String.indexOf:(I)I\n     121: iflt          161\n     124: aload_0\n     125: getfield      #17                 // Field a:Ljava/lang/String;\n     128: invokevirtual #35                 // Method java/lang/String.length:()I\n     131: bipush        100\n     133: if_icmpge     161\n     136: new           #12                 // class java/lang/StringBuilder\n     139: dup\n     140: invokespecial #38                 // Method java/lang/StringBuilder."<init>":()V\n     143: aload_0\n     144: dup_x1\n     145: getfield      #17                 // Field a:Ljava/lang/String;\n     148: invokevirtual #40                 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;\n     151: iload_1\n     152: invokevirtual #39                 // Method java/lang/StringBuilder.append:(C)Ljava/lang/StringBuilder;\n     155: invokevirtual #41                 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;\n     158: putfield      #17                 // Field a:Ljava/lang/String;\n     161: return',
        'draw_rect': '       0: aload_0\n       1: iconst_2\n       2: aload_0\n       3: getfield      #20                 // Field d:I\n       6: bipush        14\n       8: isub\n       9: aload_0\n      10: getfield      #19                 // Field c:I\n      13: iconst_2\n      14: isub\n      15: aload_0\n      16: getfield      #20                 // Field d:I\n      19: iconst_2\n      20: isub\n      21: ldc           #1                  // int -2147483648\n      23: invokevirtual #31                 // Method a:(IIIII)V',
        'draw_blink': '      26: aload_0\n      27: aload_0\n      28: getfield      #21                 // Field g:Lsj;\n      31: new           #12                 // class java/lang/StringBuilder\n      34: dup\n      35: invokespecial #38                 // Method java/lang/StringBuilder."<init>":()V\n      38: ldc           #5                  // String >\n      40: invokevirtual #40                 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;\n      43: aload_0\n      44: getfield      #17                 // Field a:Ljava/lang/String;\n      47: invokevirtual #40                 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;\n      50: aload_0\n      51: getfield      #22                 // Field i:I\n      54: bipush        6\n      56: idiv\n      57: iconst_2\n      58: irem\n      59: ifne          67\n      62: ldc           #6                  // String _\n      64: goto          69\n      67: ldc           #3                  // String\n      69: invokevirtual #40                 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;',
        'draw_text': '      72: invokevirtual #41                 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;\n      75: iconst_4\n      76: aload_0\n      77: getfield      #20                 // Field d:I\n      80: bipush        12\n      82: isub\n      83: ldc           #2                  // int 14737632\n      85: invokevirtual #32                 // Method b:(Lsj;Ljava/lang/String;III)V',
        'paste_clipboard': '       4: aload_0\n       5: getfield      #18                 // Field b:Lnet/minecraft/client/Minecraft;\n       8: getfield      #25                 // Field net/minecraft/client/Minecraft.v:Luq;\n      11: getfield      #26                 // Field uq.a:Ljava/lang/String;\n      14: ifnull        132\n      17: aload_0\n      18: getfield      #17                 // Field a:Ljava/lang/String;\n      21: invokevirtual #35                 // Method java/lang/String.length:()I\n      24: ifle          65\n      27: aload_0\n      28: getfield      #17                 // Field a:Ljava/lang/String;\n      31: ldc           #4                  // String\n      33: invokevirtual #33                 // Method java/lang/String.endsWith:(Ljava/lang/String;)Z\n      36: ifne          65\n      39: new           #12                 // class java/lang/StringBuilder\n      42: dup\n      43: invokespecial #38                 // Method java/lang/StringBuilder."<init>":()V\n      46: aload_0\n      47: dup_x1\n      48: getfield      #17                 // Field a:Ljava/lang/String;\n      51: invokevirtual #40                 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;\n      54: ldc           #4                  // String\n      56: invokevirtual #40                 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;\n      59: invokevirtual #41                 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;\n      62: putfield      #17                 // Field a:Ljava/lang/String;\n      65: new           #12                 // class java/lang/StringBuilder\n      68: dup\n      69: invokespecial #38                 // Method java/lang/StringBuilder."<init>":()V\n      72: aload_0\n      73: dup_x1\n      74: getfield      #17                 // Field a:Ljava/lang/String;\n      77: invokevirtual #40                 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;\n      80: aload_0\n      81: getfield      #18                 // Field b:Lnet/minecraft/client/Minecraft;\n      84: getfield      #25                 // Field net/minecraft/client/Minecraft.v:Luq;\n      87: getfield      #26                 // Field uq.a:Ljava/lang/String;\n      90: invokevirtual #40                 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;\n      93: invokevirtual #41                 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;\n      96: putfield      #17                 // Field a:Ljava/lang/String;\n      99: bipush        100\n     101: istore        4\n     103: aload_0\n     104: getfield      #17                 // Field a:Ljava/lang/String;\n     107: invokevirtual #35                 // Method java/lang/String.length:()I\n     110: iload         4\n     112: if_icmple     129\n     115: aload_0\n     116: aload_0\n     117: getfield      #17                 // Field a:Ljava/lang/String;\n     120: iconst_0\n     121: iload         4\n     123: invokevirtual #36                 // Method java/lang/String.substring:(II)Ljava/lang/String;\n     126: putfield      #17                 // Field a:Ljava/lang/String;\n     129: goto          139\n     132: aload_0',
    },
    'da': {
        'class_header': 'public class da extends ub {',
        'width_field': '  public int c;',
        'height_field': '  public int d;',
        'font_field': '  protected sj g;',
    },
    'ub': {
        'class_header': 'public class ub {',
        'rect_method': '  protected void a(int, int, int, int, int);\n    descriptor: (IIIII)V',
        'rect_blend': '      91: sipush        3042\n      94: invokestatic  #19                 // Method org/lwjgl/opengl/GL11.glEnable:(I)V\n      97: sipush        3553\n     100: invokestatic  #18                 // Method org/lwjgl/opengl/GL11.glDisable:(I)V\n     103: sipush        770\n     106: sipush        771\n     109: invokestatic  #16                 // Method org/lwjgl/opengl/GL11.glBlendFunc:(II)V\n     112: fload         7\n     114: fload         8\n     116: fload         9\n     118: fload         6\n     120: invokestatic  #17                 // Method org/lwjgl/opengl/GL11.glColor4f:(FFFF)V',
        'rect_quad': '     128: aload         10\n     130: iload_1\n     131: i2d\n     132: iload         4\n     134: i2d\n     135: dconst_0\n     136: invokevirtual #12                 // Method nw.a:(DDD)V\n     139: aload         10\n     141: iload_3\n     142: i2d\n     143: iload         4\n     145: i2d\n     146: dconst_0\n     147: invokevirtual #12                 // Method nw.a:(DDD)V\n     150: aload         10\n     152: iload_3\n     153: i2d\n     154: iload_2\n     155: i2d\n     156: dconst_0\n     157: invokevirtual #12                 // Method nw.a:(DDD)V\n     160: aload         10\n     162: iload_1\n     163: i2d\n     164: iload_2\n     165: i2d\n     166: dconst_0\n     167: invokevirtual #12                 // Method nw.a:(DDD)V\n     170: aload         10\n     172: invokevirtual #11                 // Method nw.a:()V\n     175: sipush        3553',
    },
    'sj': {
        'class_header': 'public class sj {',
        'width_table_field': '  private int[] b;',
        'width_method': '  public int a(java.lang.String);\n    descriptor: (Ljava/lang/String;)I',
        'draw_method': '  public void a(java.lang.String, int, int, int);\n    descriptor: (Ljava/lang/String;III)V',
        'draw_shadow_method': '  public void a(java.lang.String, int, int, int, boolean);\n    descriptor: (Ljava/lang/String;IIIZ)V',
        'width_skip': '       0: aload_1\n       1: ifnonnull     6\n       4: iconst_0\n       5: ireturn\n       6: iconst_0\n       7: istore_2\n       8: iconst_0\n       9: istore_3\n      10: iload_3\n      11: aload_1\n      12: invokevirtual #42                 // Method java/lang/String.length:()I\n      15: if_icmpge     72\n      18: aload_1\n      19: iload_3\n      20: invokevirtual #40                 // Method java/lang/String.charAt:(I)C\n      23: sipush        167\n      26: if_icmpne     35\n      29: iinc          3, 1\n      32: goto          66',
        'width_add': '      35: getstatic     #25                 // Field fp.a:Ljava/lang/String;\n      38: aload_1\n      39: iload_3\n      40: invokevirtual #40                 // Method java/lang/String.charAt:(I)C\n      43: invokevirtual #41                 // Method java/lang/String.indexOf:(I)I\n      46: istore        4\n      48: iload         4\n      50: iflt          66\n      53: iload_2\n      54: aload_0\n      55: getfield      #29                 // Field b:[I\n      58: iload         4\n      60: bipush        32\n      62: iadd\n      63: iaload\n      64: iadd\n      65: istore_2',
        'shadow_constants': '       5: iload         5\n       7: ifeq          33\n      10: iload         4\n      12: ldc           #1                  // int -16777216\n      14: iand\n      15: istore        6\n      17: iload         4\n      19: ldc           #2                  // int 16579836\n      21: iand\n      22: iconst_2\n      23: ishr\n      24: istore        4\n      26: iload         4\n      28: iload         6\n      30: iadd\n      31: istore        4\n      33: sipush        3553',
        'color_code_apply': '     152: aload_1\n     153: invokevirtual #42                 // Method java/lang/String.length:()I\n     156: iload         6\n     158: iconst_1\n     159: iadd\n     160: if_icmple     279\n     163: aload_1\n     164: iload         6\n     166: invokevirtual #40                 // Method java/lang/String.charAt:(I)C\n     169: sipush        167\n     172: if_icmpne     279\n     175: ldc           #8                  // String 0123456789abcdef\n     177: aload_1\n     178: invokevirtual #46                 // Method java/lang/String.toLowerCase:()Ljava/lang/String;\n     181: iload         6\n     183: iconst_1\n     184: iadd\n     185: invokevirtual #40                 // Method java/lang/String.charAt:(I)C\n     188: invokevirtual #41                 // Method java/lang/String.indexOf:(I)I\n     191: istore        7\n     193: iload         7\n     195: iflt          205\n     198: iload         7\n     200: bipush        15\n     202: if_icmple     209\n     205: bipush        15\n     207: istore        7\n     209: aload_0\n     210: getfield      #31                 // Field d:Ljava/nio/IntBuffer;\n     213: aload_0\n     214: getfield      #30                 // Field c:I\n     217: sipush        256\n     220: iadd\n     221: iload         7\n     223: iadd\n     224: iload         5\n     226: ifeq          234\n     229: bipush        16\n     231: goto          235\n     234: iconst_0\n     235: iadd\n     236: invokevirtual #53                 // Method java/nio/IntBuffer.put:(I)Ljava/nio/IntBuffer;\n     239: pop\n     240: aload_0\n     241: getfield      #31                 // Field d:Ljava/nio/IntBuffer;\n     244: invokevirtual #54                 // Method java/nio/IntBuffer.remaining:()I\n     247: ifne          273\n     250: aload_0\n     251: getfield      #31                 // Field d:Ljava/nio/IntBuffer;\n     254: invokevirtual #52                 // Method java/nio/IntBuffer.flip:()Ljava/nio/Buffer;\n     257: pop\n     258: aload_0\n     259: getfield      #31                 // Field d:Ljava/nio/IntBuffer;\n     262: invokestatic  #61                 // Method org/lwjgl/opengl/GL11.glCallLists:(Ljava/nio/IntBuffer;)V\n     265: aload_0\n     266: getfield      #31                 // Field d:Ljava/nio/IntBuffer;\n     269: invokevirtual #51                 // Method java/nio/IntBuffer.clear:()Ljava/nio/Buffer;\n     272: pop\n     273: iinc          6, 2\n     276: goto          152',
        'color_base': '     489: iconst_0\n     490: istore        9\n     492: iload         9\n     494: bipush        32\n     496: if_icmpge     722\n     499: iload         9\n     501: iconst_3\n     502: ishr\n     503: iconst_1\n     504: iand\n     505: bipush        85\n     507: imul\n     508: istore        10\n     510: iload         9',
        'color_formula': '     510: iload         9\n     512: iconst_2\n     513: ishr\n     514: iconst_1\n     515: iand\n     516: sipush        170\n     519: imul\n     520: iload         10\n     522: iadd\n     523: istore        11\n     525: iload         9\n     527: iconst_1\n     528: ishr\n     529: iconst_1\n     530: iand\n     531: sipush        170\n     534: imul\n     535: iload         10\n     537: iadd\n     538: istore        12\n     540: iload         9\n     542: iconst_0\n     543: ishr\n     544: iconst_1\n     545: iand\n     546: sipush        170\n     549: imul\n     550: iload         10\n     552: iadd\n     553: istore        13',
        'color_shift': '     555: iload         9\n     557: bipush        6\n     559: if_icmpne     565\n     562: iinc          11, 85\n     565: iload         9\n     567: bipush        16\n     569: if_icmplt     576\n     572: iconst_1\n     573: goto          577\n     576: iconst_0\n     577: istore        14',
        'color_shadow': '     652: iload         14\n     654: ifeq          675\n     657: iload         11\n     659: iconst_4\n     660: idiv\n     661: istore        11\n     663: iload         12\n     665: iconst_4\n     666: idiv\n     667: istore        12\n     669: iload         13\n     671: iconst_4\n     672: idiv\n     673: istore        13',
    },
    'fp': {
        'class_header': 'public class fp {',
        'allowed_field': '  public static final java.lang.String a;',
    },
    'Minecraft': {
        'class_header': 'public abstract class net.minecraft.client.Minecraft implements java.lang.Runnable {',
        'screen_field': '  public da r;',
        'gui_field': '  public uq v;',
        'display_screen': '  public void a(da);\n    descriptor: (Lda;)V',
        'chat_command': '  public boolean b(java.lang.String);\n    descriptor: (Ljava/lang/String;)Z',
        'chat_command_code': '       0: aload_1\n       1: ldc           #22                 // String /\n       3: invokevirtual #467                // Method java/lang/String.startsWith:(Ljava/lang/String;)Z\n       6: ifeq          9\n       9: iconst_0\n      10: ireturn',
        'chat_open': '     822: invokestatic  #585                // Method org/lwjgl/input/Keyboard.getEventKey:()I\n     825: aload_0\n     826: getfield      #324                // Field z:Lkv;\n     829: getfield      #261                // Field kv.t:Lqb;\n     832: getfield      #336                // Field qb.b:I\n     835: if_icmpne     849\n     838: aload_0\n     839: new           #99                 // class gc\n     842: dup\n     843: invokespecial #419                // Method gc."<init>":()V\n     846: invokevirtual #529                // Method a:(Lda;)V\n     849: iconst_0',
    },
    'dc': {
        'class_header': 'public class dc extends gs {',
        'send_chat': '  public void a(java.lang.String);\n    descriptor: (Ljava/lang/String;)V',
        'send_chat_code': '       0: return',
    },
    'kv': {
        'class_header': 'public class kv {',
        'chat_key_field': '  public qb t;',
        'chat_key_binding': '     171: aload_0\n     172: new           #99                 // class qb\n     175: dup\n     176: ldc           #32                 // String key.chat\n     178: bipush        20\n     180: invokespecial #199                // Method qb."<init>":(Ljava/lang/String;I)V\n     183: putfield      #149                // Field t:Lqb;',
    },
    'qb': {
        'class_header': 'public class qb {',
        'key_field': '  public int b;',
    },
}

INSTRUCTION_WINDOWS = [
    ('chat_draw', 'uq', '  public void a(float, boolean, int, int);', 1794, 2101),
    ('chat_wrap', 'uq', '  public void a(java.lang.String);', 0, 132),
    ('chat_input_key', 'gc', '  protected void a(char, int);', 0, 161),
    ('chat_input_draw', 'gc', '  public void a(int, int, float);', 0, 95),
    ('font_width', 'sj', '  public int a(java.lang.String);', 0, 73),
]

INSTRUCTION_ORDERS = {
    'chat_draw': """\
1794: bipush 10
1796: istore 15
1798: iconst_0
1799: istore 16
1801: aload_0
1802: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
1805: getfield #118 // Field net/minecraft/client/Minecraft.r:Lda;
1808: instanceof #45 // class gc
1811: ifeq 1821
1814: bipush 20
1816: istore 15
1818: iconst_1
1819: istore 16
1821: sipush 3042
1824: invokestatic #183 // Method org/lwjgl/opengl/GL11.glEnable:(I)V
1827: sipush 770
1830: sipush 771
1833: invokestatic #179 // Method org/lwjgl/opengl/GL11.glBlendFunc:(II)V
1836: sipush 3008
1839: invokestatic #182 // Method org/lwjgl/opengl/GL11.glDisable:(I)V
1842: invokestatic #185 // Method org/lwjgl/opengl/GL11.glPushMatrix:()V
1845: fconst_0
1846: iload 7
1848: bipush 48
1850: isub
1851: i2f
1852: fconst_0
1853: invokestatic #188 // Method org/lwjgl/opengl/GL11.glTranslatef:(FFF)V
1856: iconst_0
1857: istore 17
1859: iload 17
1861: aload_0
1862: getfield #127 // Field e:Ljava/util/List;
1865: invokeinterface #212, 1 // InterfaceMethod java/util/List.size:()I
1870: if_icmpge 2086
1873: iload 17
1875: iload 15
1877: if_icmpge 2086
1880: aload_0
1881: getfield #127 // Field e:Ljava/util/List;
1884: iload 17
1886: invokeinterface #210, 2 // InterfaceMethod java/util/List.get:(I)Ljava/lang/Object;
1891: checkcast #68 // class sw
1894: getfield #123 // Field sw.b:I
1897: sipush 200
1900: if_icmplt 1908
1903: iload 16
1905: ifeq 2080
1908: aload_0
1909: getfield #127 // Field e:Ljava/util/List;
1912: iload 17
1914: invokeinterface #210, 2 // InterfaceMethod java/util/List.get:(I)Ljava/lang/Object;
1919: checkcast #68 // class sw
1922: getfield #123 // Field sw.b:I
1925: i2d
1926: ldc2_w #85 // double 200.0d
1929: ddiv
1930: dstore 18
1932: dconst_1
1933: dload 18
1935: dsub
1936: dstore 18
1938: dload 18
1940: ldc2_w #83 // double 10.0d
1943: dmul
1944: dstore 18
1946: dload 18
1948: dconst_0
1949: dcmpg
1950: ifge 1956
1953: dconst_0
1954: dstore 18
1956: dload 18
1958: dconst_1
1959: dcmpl
1960: ifle 1966
1963: dconst_1
1964: dstore 18
1966: dload 18
1968: dload 18
1970: dmul
1971: dstore 18
1973: ldc2_w #87 // double 255.0d
1976: dload 18
1978: dmul
1979: d2i
1980: istore 20
1982: iload 16
1984: ifeq 1992
1987: sipush 255
1990: istore 20
1992: iload 20
1994: ifle 2080
1997: iconst_2
1998: istore 21
2000: iload 17
2002: ineg
2003: bipush 9
2005: imul
2006: istore 22
2008: aload_0
2009: getfield #127 // Field e:Ljava/util/List;
2012: iload 17
2014: invokeinterface #210, 2 // InterfaceMethod java/util/List.get:(I)Ljava/lang/Object;
2019: checkcast #68 // class sw
2022: getfield #122 // Field sw.a:Ljava/lang/String;
2025: astore 23
2027: aload_0
2028: iload 21
2030: iload 22
2032: iconst_1
2033: isub
2034: iload 21
2036: sipush 320
2039: iadd
2040: iload 22
2042: bipush 8
2044: iadd
2045: iload 20
2047: iconst_2
2048: idiv
2049: bipush 24
2051: ishl
2052: invokevirtual #203 // Method a:(IIIII)V
2055: sipush 3042
2058: invokestatic #183 // Method org/lwjgl/opengl/GL11.glEnable:(I)V
2061: aload 8
2063: aload 23
2065: iload 21
2067: iload 22
2069: ldc #5 // int 16777215
2071: iload 20
2073: bipush 24
2075: ishl
2076: iadd
2077: invokevirtual #194 // Method sj.a:(Ljava/lang/String;III)V
2080: iinc 17, 1
2083: goto 1859
2086: invokestatic #184 // Method org/lwjgl/opengl/GL11.glPopMatrix:()V
2089: sipush 3008
2092: invokestatic #183 // Method org/lwjgl/opengl/GL11.glEnable:(I)V
2095: sipush 3042
2098: invokestatic #182 // Method org/lwjgl/opengl/GL11.glDisable:(I)V
2101: return""",
    'chat_wrap': """\
0: aload_0
1: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
4: getfield #117 // Field net/minecraft/client/Minecraft.q:Lsj;
7: aload_1
8: invokevirtual #193 // Method sj.a:(Ljava/lang/String;)I
11: sipush 320
14: if_icmple 76
17: iconst_1
18: istore_2
19: iload_2
20: aload_1
21: invokevirtual #153 // Method java/lang/String.length:()I
24: if_icmpge 57
27: aload_0
28: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
31: getfield #117 // Field net/minecraft/client/Minecraft.q:Lsj;
34: aload_1
35: iconst_0
36: iload_2
37: iconst_1
38: iadd
39: invokevirtual #155 // Method java/lang/String.substring:(II)Ljava/lang/String;
42: invokevirtual #193 // Method sj.a:(Ljava/lang/String;)I
45: sipush 320
48: if_icmpgt 57
51: iinc 2, 1
54: goto 19
57: aload_0
58: aload_1
59: iconst_0
60: iload_2
61: invokevirtual #155 // Method java/lang/String.substring:(II)Ljava/lang/String;
64: invokevirtual #204 // Method a:(Ljava/lang/String;)V
67: aload_1
68: iload_2
69: invokevirtual #154 // Method java/lang/String.substring:(I)Ljava/lang/String;
72: astore_1
73: goto 0
76: aload_0
77: getfield #127 // Field e:Ljava/util/List;
80: iconst_0
81: new #68 // class sw
84: dup
85: aload_1
86: invokespecial #196 // Method sw."<init>":(Ljava/lang/String;)V
89: invokeinterface #208, 3 // InterfaceMethod java/util/List.add:(ILjava/lang/Object;)V
94: aload_0
95: getfield #127 // Field e:Ljava/util/List;
98: invokeinterface #212, 1 // InterfaceMethod java/util/List.size:()I
103: bipush 50
105: if_icmple 132
108: aload_0
109: getfield #127 // Field e:Ljava/util/List;
112: aload_0
113: getfield #127 // Field e:Ljava/util/List;
116: invokeinterface #212, 1 // InterfaceMethod java/util/List.size:()I
121: iconst_1
122: isub
123: invokeinterface #211, 2 // InterfaceMethod java/util/List.remove:(I)Ljava/lang/Object;
128: pop
129: goto 94
132: return""",
    'chat_input_key': """\
0: iload_2
1: iconst_1
2: if_icmpne 14
5: aload_0
6: getfield #18 // Field b:Lnet/minecraft/client/Minecraft;
9: aconst_null
10: invokevirtual #42 // Method net/minecraft/client/Minecraft.a:(Lda;)V
13: return
14: iload_2
15: bipush 28
17: if_icmpne 77
20: aload_0
21: getfield #17 // Field a:Ljava/lang/String;
24: invokevirtual #37 // Method java/lang/String.trim:()Ljava/lang/String;
27: astore_3
28: aload_3
29: invokevirtual #35 // Method java/lang/String.length:()I
32: ifle 68
35: aload_0
36: getfield #17 // Field a:Ljava/lang/String;
39: invokevirtual #37 // Method java/lang/String.trim:()Ljava/lang/String;
42: astore 4
44: aload_0
45: getfield #18 // Field b:Lnet/minecraft/client/Minecraft;
48: aload 4
50: invokevirtual #43 // Method net/minecraft/client/Minecraft.b:(Ljava/lang/String;)Z
53: ifne 68
56: aload_0
57: getfield #18 // Field b:Lnet/minecraft/client/Minecraft;
60: getfield #24 // Field net/minecraft/client/Minecraft.h:Ldc;
63: aload 4
65: invokevirtual #30 // Method dc.a:(Ljava/lang/String;)V
68: aload_0
69: getfield #18 // Field b:Lnet/minecraft/client/Minecraft;
72: aconst_null
73: invokevirtual #42 // Method net/minecraft/client/Minecraft.a:(Lda;)V
76: return
77: iload_2
78: bipush 14
80: if_icmpne 114
83: aload_0
84: getfield #17 // Field a:Ljava/lang/String;
87: invokevirtual #35 // Method java/lang/String.length:()I
90: ifle 114
93: aload_0
94: aload_0
95: getfield #17 // Field a:Ljava/lang/String;
98: iconst_0
99: aload_0
100: getfield #17 // Field a:Ljava/lang/String;
103: invokevirtual #35 // Method java/lang/String.length:()I
106: iconst_1
107: isub
108: invokevirtual #36 // Method java/lang/String.substring:(II)Ljava/lang/String;
111: putfield #17 // Field a:Ljava/lang/String;
114: getstatic #23 // Field j:Ljava/lang/String;
117: iload_1
118: invokevirtual #34 // Method java/lang/String.indexOf:(I)I
121: iflt 161
124: aload_0
125: getfield #17 // Field a:Ljava/lang/String;
128: invokevirtual #35 // Method java/lang/String.length:()I
131: bipush 100
133: if_icmpge 161
136: new #12 // class java/lang/StringBuilder
139: dup
140: invokespecial #38 // Method java/lang/StringBuilder."<init>":()V
143: aload_0
144: dup_x1
145: getfield #17 // Field a:Ljava/lang/String;
148: invokevirtual #40 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
151: iload_1
152: invokevirtual #39 // Method java/lang/StringBuilder.append:(C)Ljava/lang/StringBuilder;
155: invokevirtual #41 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
158: putfield #17 // Field a:Ljava/lang/String;
161: return""",
    'chat_input_draw': """\
0: aload_0
1: iconst_2
2: aload_0
3: getfield #20 // Field d:I
6: bipush 14
8: isub
9: aload_0
10: getfield #19 // Field c:I
13: iconst_2
14: isub
15: aload_0
16: getfield #20 // Field d:I
19: iconst_2
20: isub
21: ldc #1 // int -2147483648
23: invokevirtual #31 // Method a:(IIIII)V
26: aload_0
27: aload_0
28: getfield #21 // Field g:Lsj;
31: new #12 // class java/lang/StringBuilder
34: dup
35: invokespecial #38 // Method java/lang/StringBuilder."<init>":()V
38: ldc #5 // String >
40: invokevirtual #40 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
43: aload_0
44: getfield #17 // Field a:Ljava/lang/String;
47: invokevirtual #40 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
50: aload_0
51: getfield #22 // Field i:I
54: bipush 6
56: idiv
57: iconst_2
58: irem
59: ifne 67
62: ldc #6 // String _
64: goto 69
67: ldc #3 // String
69: invokevirtual #40 // Method java/lang/StringBuilder.append:(Ljava/lang/String;)Ljava/lang/StringBuilder;
72: invokevirtual #41 // Method java/lang/StringBuilder.toString:()Ljava/lang/String;
75: iconst_4
76: aload_0
77: getfield #20 // Field d:I
80: bipush 12
82: isub
83: ldc #2 // int 14737632
85: invokevirtual #32 // Method b:(Lsj;Ljava/lang/String;III)V
88: aload_0
89: iload_1
90: iload_2
91: fload_3
92: invokespecial #28 // Method da.a:(IIF)V
95: return""",
    'font_width': """\
0: aload_1
1: ifnonnull 6
4: iconst_0
5: ireturn
6: iconst_0
7: istore_2
8: iconst_0
9: istore_3
10: iload_3
11: aload_1
12: invokevirtual #42 // Method java/lang/String.length:()I
15: if_icmpge 72
18: aload_1
19: iload_3
20: invokevirtual #40 // Method java/lang/String.charAt:(I)C
23: sipush 167
26: if_icmpne 35
29: iinc 3, 1
32: goto 66
35: getstatic #25 // Field fp.a:Ljava/lang/String;
38: aload_1
39: iload_3
40: invokevirtual #40 // Method java/lang/String.charAt:(I)C
43: invokevirtual #41 // Method java/lang/String.indexOf:(I)I
46: istore 4
48: iload 4
50: iflt 66
53: iload_2
54: aload_0
55: getfield #29 // Field b:[I
58: iload 4
60: bipush 32
62: iadd
63: iaload
64: iadd
65: istore_2
66: iinc 3, 1
69: goto 10
72: iload_2
73: ireturn""",
}

# ---------------------------------------------------------------------------
# Derived tables.
# ---------------------------------------------------------------------------
WRAP_WIDTH = 320
MAX_HISTORY = 50
MAX_VISIBLE_CLOSED = 10
MAX_VISIBLE_OPEN = 20
LINE_HEIGHT = 9
CHAT_BOTTOM_OFFSET = 48
MAX_MESSAGE_LENGTH = 100
KEY_ESCAPE = 1
KEY_ENTER = 28
KEY_BACKSPACE = 14
BLINK_PERIOD = 6
INPUT_COLOR = 14737632
INPUT_BACKGROUND = 0x80000000
TEXT_COLOR = 16777215
FONT_ATLAS_DIMENSION = 128
PINNED_VIEWPORT = (320, 240)

FADE_AGES = tuple(range(0, 211))
HISTORY_LINES = tuple(range(20))
BLINK_COUNTERS = tuple(range(13))
COLOR_CODES = tuple(range(16))

WRAP_CASES = (
    "",
    "hello",
    "a" * 100,
    "W" * 60,
    "\u00a7c" + "x" * 80,
    "abc \u00a74def",
    "The quick brown fox jumps over the lazy dog 0123456789",
    "a" * 52 + "\u00a7b" + "z" * 30,
    "it's a test",
    "`quoted` text",
)

FADE_MAGIC = "#CHAT_P4B_FADE"
FADE_PROVENANCE = (
    "#provenance bytecode-derived from uq.a(FZII)V offsets 1908..1990: "
    "d=(double)age/200.0d; d=1.0d-d; d=d*10.0d; if(d<0)d=0; if(d>1)d=1; "
    "d=d*d; alpha=(int)(255.0d*d); if(gc is open)alpha=255; "
    "drawn_closed=(age<200); NOT a native execution"
)
FADE_ROW_HEADER = "#row age drawn_closed alpha text_color shadow_color background_color"

HISTORY_MAGIC = "#CHAT_P4B_HISTORY_LAYOUT"
HISTORY_GEOMETRY = (
    "#geometry pinned logical viewport 320x240 (gui scale 1); "
    "uq.a(FZII)V offsets 1845..1853 translate(0,height-48,0); line i: y=-9*i; "
    "max lines 10 closed / 20 while gc is open"
)
HISTORY_ROW_HEADER = (
    "#row index y text_x text_y shadow_x shadow_y "
    "rect_x1 rect_y1 rect_x2 rect_y2 max_lines_closed max_lines_open"
)

INPUT_MAGIC = "#CHAT_P4B_INPUT"
INPUT_GEOMETRY = (
    "#geometry pinned logical viewport 320x240; gc.a(IIF)V offsets 0..85: "
    "rect=(2,h-14)-(w-2,h-2) color 0x80000000; "
    "text='>'+message+blink at (4,h-12) color 0xE0E0E0; "
    "blink=(i/6)%2==0 ? '_' : ''"
)
INPUT_ROW_HEADER = "#row counter blink"

COLORS_MAGIC = "#CHAT_P4B_COLORS"
COLORS_PROVENANCE = (
    "#provenance bytecode-derived from sj constructor offsets 489..577 and "
    "shadow division 652..673: base=(code>>3&1)*85; r=(code>>2&1)*170+base; "
    "g=(code>>1&1)*170+base; b=(code&1)*170+base; if(code==6)r+=85; "
    "shadow=channel>>2; NOT a native execution"
)
COLORS_ROW_HEADER = "#row code char r g b color shadow_color"

FONT_MAGIC = "#CHAT_P4B_FONT"
FONT_PROVENANCE = (
    "#provenance font/default.png scanned by the native sj constructor rule "
    "(offsets 94..235): rightmost column i with a non-transparent pixel, "
    "width=i+2, space=4, fully transparent=1"
)
FONT_ROW_HEADER = "#row cell width"

WRAP_MAGIC = "#CHAT_P4B_WRAP"
WRAP_PROVENANCE = (
    "#provenance uq.a(String) offsets 0..132 replayed on UTF-16 code units "
    "with sj.a(String) widths from font.tsv and fp.a (font.txt); segments are "
    "in final list order (index 0 = newest = bottom line); NOT a native execution"
)
WRAP_ROW_HEADER = "#row case message_utf16 index segment_utf16 width"

CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
HEX8 = re.compile(r"[0-9a-f]{8}")
HEX16 = re.compile(r"[0-9a-f]{16}")
UTF16_HEX = re.compile(r"(?:[0-9a-f]{4})*")

SCENARIOS = (
    "classes",
    "resources",
    "bytecode_evidence",
    "instruction_order",
    "fade_table",
    "history_layout",
    "input_blink",
    "color_codes",
    "font_widths",
    "wrap_table",
)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def canonical_int(text):
    if not CANONICAL_INT.fullmatch(text):
        raise ValueError(f"non-canonical integer {text!r}")
    return int(text)


def utf16_units(text):
    data = text.encode("utf-16-be", "surrogatepass")
    return tuple(data[i] << 8 | data[i + 1] for i in range(0, len(data), 2))


def units_hex(units):
    return "".join(f"{unit:04x}" for unit in units)


def hex_units(text):
    if not UTF16_HEX.fullmatch(text):
        raise ValueError(f"not a UTF-16 unit hex string: {text!r}")
    return tuple(int(text[i:i + 4], 16) for i in range(0, len(text), 4))


def java_trim(units):
    start = 0
    end = len(units)
    while start < end and units[start] <= 0x20:
        start += 1
    while end > start and units[end - 1] <= 0x20:
        end -= 1
    return units[start:end]


def png_rgba8(data):
    """Minimal PNG reader for the pinned font atlas (8-bit RGBA, no interlace)."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("font/default.png is not a PNG")
    position = 8
    idat = b""
    width = height = None
    while position < len(data):
        length = struct.unpack(">I", data[position:position + 4])[0]
        kind = data[position + 4:position + 8]
        payload = data[position + 8:position + 8 + length]
        if kind == b"IHDR":
            width, height, depth, color, compression, filter_, interlace = (
                struct.unpack(">IIBBBBB", payload)
            )
            if (depth, color, compression, filter_, interlace) != (8, 6, 0, 0, 0):
                raise ValueError("font/default.png must be 8-bit RGBA, non-interlaced")
        elif kind == b"IDAT":
            idat += payload
        elif kind == b"IEND":
            break
        position += 12 + length
    if width is None or height is None:
        raise ValueError("font/default.png has no IHDR")
    raw = zlib.decompress(idat)
    stride = width * 4
    rows = []
    previous = bytearray(stride)
    cursor = 0
    for _ in range(height):
        filter_type = raw[cursor]
        cursor += 1
        line = bytearray(raw[cursor:cursor + stride])
        cursor += stride
        if filter_type == 1:
            for i in range(4, stride):
                line[i] = (line[i] + line[i - 4]) & 0xFF
        elif filter_type == 2:
            for i in range(stride):
                line[i] = (line[i] + previous[i]) & 0xFF
        elif filter_type == 3:
            for i in range(stride):
                left = line[i - 4] if i >= 4 else 0
                line[i] = (line[i] + ((left + previous[i]) >> 1)) & 0xFF
        elif filter_type == 4:
            for i in range(stride):
                left = line[i - 4] if i >= 4 else 0
                up = previous[i]
                up_left = previous[i - 4] if i >= 4 else 0
                estimate = left + up - up_left
                pa = abs(estimate - left)
                pb = abs(estimate - up)
                pc = abs(estimate - up_left)
                predictor = left if pa <= pb and pa <= pc else (up if pb <= pc else up_left)
                line[i] = (line[i] + predictor) & 0xFF
        elif filter_type != 0:
            raise ValueError(f"unsupported PNG filter {filter_type}")
        rows.append(line)
        previous = line
    return width, height, rows


def font_widths(png):
    """Native sj constructor scan: 256 cells of 8x8, width = rightmost column + 2."""
    width, height, rows = png_rgba8(png)
    if (width, height) != (FONT_ATLAS_DIMENSION, FONT_ATLAS_DIMENSION):
        raise ValueError(f"font atlas is {width}x{height}, expected 128x128")
    widths = []
    for cell in range(256):
        column = cell % 16
        row = cell // 16
        x = 7
        while x >= 0:
            opaque = any(
                rows[row * 8 + y][(column * 8 + x) * 4 + 3] > 0 for y in range(8)
            )
            if opaque:
                break
            x -= 1
        if cell == 32:
            x = 2
        widths.append(x + 2)
    return tuple(widths)


def allowed_chars(font_txt):
    """fp.a: joined font.txt lines that do not start with '#'.

    The file is a game resource and is not copied into the repository. Only
    its structure is checked here: 144 unique characters, every printable
    ASCII character except the backtick, with the native cell identity
    `indexOf(c) + 32 == c`; the apostrophe is the documented exception and
    occupies the backtick cell 96.
    """
    try:
        text = font_txt.decode("utf-8")
    except UnicodeError as error:
        raise ValueError(f"font.txt is not UTF-8: {error}") from error
    allowed = "".join(line for line in text.splitlines() if not line.startswith("#"))
    if len(allowed) != 144 or len(set(allowed)) != 143:
        raise ValueError(
            f"font.txt has {len(allowed)} characters ({len(set(allowed))} unique), "
            "expected 144 (143 unique)"
        )
    if allowed.count("'") != 2 or "`" in allowed:
        raise ValueError("font.txt must repeat the apostrophe and exclude the backtick")
    ascii_chars = {chr(code) for code in range(32, 127)} - {"`"}
    if not ascii_chars <= set(allowed):
        raise ValueError("font.txt is missing printable ASCII characters")
    for character in ascii_chars:
        if allowed.index(character) + 32 != ord(character):
            raise ValueError(f"font.txt breaks the native cell identity for {character!r}")
    return allowed


def font_width(units, widths, allowed):
    """sj.a(String): skip a '§' pair, add b[k+32] for characters in fp.a."""
    total = 0
    index = 0
    while index < len(units):
        unit = units[index]
        if unit == 0xA7:
            index += 1
        else:
            key = allowed.find(chr(unit))
            if key >= 0:
                total += widths[key + 32]
        index += 1
    return total


def wrap_units(units, widths, allowed):
    """uq.a(String): recursive 320-px split, every segment inserted at index 0."""
    out = []

    def add(text):
        if font_width(text, widths, allowed) > WRAP_WIDTH:
            cut = 1
            while cut < len(text) and font_width(text[:cut + 1], widths, allowed) <= WRAP_WIDTH:
                cut += 1
            add(text[:cut])
            add(text[cut:])
        else:
            out.insert(0, text)

    add(tuple(units))
    return out


def fade_alpha(age, screen_open=False):
    """uq.a(FZII)V offsets 1908..1990, every step in f64, Java d2i truncation."""
    value = float(age) / 200.0
    value = 1.0 - value
    value = value * 10.0
    if not value >= 0.0:  # dcmpg: NaN is not >= 0
        value = 0.0
    if value > 1.0:  # dcmpl
        value = 1.0
    value = value * value
    alpha = int(255.0 * value)
    if screen_open:
        alpha = 255
    return alpha


def text_color(alpha):
    return (TEXT_COLOR + (alpha << 24)) & 0xFFFFFFFF


def shadow_color(color):
    return ((color & 0xFF000000) | ((color & 0x00FCFCFC) >> 2)) & 0xFFFFFFFF


def background_color(alpha):
    return ((alpha // 2) << 24) & 0xFFFFFFFF


def color_code(code):
    base = ((code >> 3) & 1) * 85
    red = ((code >> 2) & 1) * 170 + base
    green = ((code >> 1) & 1) * 170 + base
    blue = (code & 1) * 170 + base
    if code == 6:
        red += 85
    color = (0xFF << 24) | (red << 16) | (green << 8) | blue
    shadow = (0xFF << 24) | ((red >> 2) << 16) | ((green >> 2) << 8) | (blue >> 2)
    return red, green, blue, color, shadow


def blink(counter):
    return (counter // BLINK_PERIOD) % 2 == 0


def fade_rows():
    return [
        (
            age,
            1 if age < 200 else 0,
            fade_alpha(age),
            f"{text_color(fade_alpha(age)):08x}",
            f"{shadow_color(text_color(fade_alpha(age))):08x}",
            f"{background_color(fade_alpha(age)):08x}",
        )
        for age in FADE_AGES
    ]


def history_rows():
    rows = []
    base = PINNED_VIEWPORT[1] - CHAT_BOTTOM_OFFSET
    for index in HISTORY_LINES:
        y = base - LINE_HEIGHT * index
        rows.append(
            (
                index,
                y,
                2,
                y,
                3,
                y + 1,
                2,
                y - 1,
                2 + WRAP_WIDTH,
                y + 8,
                MAX_VISIBLE_CLOSED,
                MAX_VISIBLE_OPEN,
            )
        )
    return rows


def input_rows():
    return [(counter, 1 if blink(counter) else 0) for counter in BLINK_COUNTERS]


def color_rows():
    rows = []
    for code in COLOR_CODES:
        red, green, blue, color, shadow = color_code(code)
        rows.append(
            (code, "0123456789abcdef"[code], red, green, blue, f"{color:08x}", f"{shadow:08x}")
        )
    return rows


def wrap_rows(widths, allowed):
    rows = []
    for case, message in enumerate(WRAP_CASES):
        units = utf16_units(message)
        for index, segment in enumerate(wrap_units(units, widths, allowed)):
            rows.append(
                (case, units_hex(units), index, units_hex(segment), font_width(segment, widths, allowed))
            )
    return rows


def rows_to_tsv(header, rows):
    lines = list(header)
    lines.extend("\t".join(str(value) for value in row) for row in rows)
    return "\n".join(lines) + "\n"


def fade_tsv():
    return rows_to_tsv(
        (f"{FADE_MAGIC} 1 {JAR_SHA256}", FADE_PROVENANCE, FADE_ROW_HEADER), fade_rows()
    )


def history_tsv():
    return rows_to_tsv(
        (f"{HISTORY_MAGIC} 1 {JAR_SHA256}", HISTORY_GEOMETRY, HISTORY_ROW_HEADER),
        history_rows(),
    )


def input_tsv():
    return rows_to_tsv(
        (f"{INPUT_MAGIC} 1 {JAR_SHA256}", INPUT_GEOMETRY, INPUT_ROW_HEADER), input_rows()
    )


def colors_tsv():
    return rows_to_tsv(
        (f"{COLORS_MAGIC} 1 {JAR_SHA256}", COLORS_PROVENANCE, COLORS_ROW_HEADER),
        color_rows(),
    )


def font_tsv(widths):
    return rows_to_tsv(
        (f"{FONT_MAGIC} 1 {JAR_SHA256}", FONT_PROVENANCE, FONT_ROW_HEADER),
        [(cell, width) for cell, width in enumerate(widths)],
    )


def wrap_tsv(widths, allowed):
    return rows_to_tsv(
        (f"{WRAP_MAGIC} 1 {JAR_SHA256}", WRAP_PROVENANCE, WRAP_ROW_HEADER),
        wrap_rows(widths, allowed),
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


def parse_fade(text):
    expected = fade_rows()
    rows = split_document("fade.tsv", text, (f"{FADE_MAGIC} 1 {JAR_SHA256}", FADE_PROVENANCE, FADE_ROW_HEADER), expected)
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 6:
            raise ValueError(f"fade.tsv row {number} has {len(fields)} columns, expected 6")
        age = canonical_int(fields[0])
        if fields[1] not in ("0", "1"):
            raise ValueError(f"fade.tsv row {number} drawn_closed is not 0/1: {fields[1]!r}")
        alpha = canonical_int(fields[2])
        for label, value in zip(("text", "shadow", "background"), fields[3:]):
            if not HEX8.fullmatch(value):
                raise ValueError(
                    f"fade.tsv row {number} {label} is not 8 lowercase hex digits: {value!r}"
                )
        parsed.append((age, int(fields[1]), alpha, fields[3], fields[4], fields[5]))
    compare_ordered("fade.tsv", parsed, expected, key=lambda row: row[0])
    return parsed


def parse_history(text):
    expected = history_rows()
    rows = split_document(
        "history_layout.tsv",
        text,
        (f"{HISTORY_MAGIC} 1 {JAR_SHA256}", HISTORY_GEOMETRY, HISTORY_ROW_HEADER),
        expected,
    )
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 12:
            raise ValueError(
                f"history_layout.tsv row {number} has {len(fields)} columns, expected 12"
            )
        parsed.append(tuple(canonical_int(value) for value in fields))
    compare_ordered("history_layout.tsv", parsed, expected, key=lambda row: row[0])
    return parsed


def parse_input(text):
    expected = input_rows()
    rows = split_document(
        "input.tsv",
        text,
        (f"{INPUT_MAGIC} 1 {JAR_SHA256}", INPUT_GEOMETRY, INPUT_ROW_HEADER),
        expected,
    )
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 2:
            raise ValueError(f"input.tsv row {number} has {len(fields)} columns, expected 2")
        counter = canonical_int(fields[0])
        if fields[1] not in ("0", "1"):
            raise ValueError(f"input.tsv row {number} blink is not 0/1: {fields[1]!r}")
        parsed.append((counter, int(fields[1])))
    compare_ordered("input.tsv", parsed, expected, key=lambda row: row[0])
    return parsed


def parse_colors(text):
    expected = color_rows()
    rows = split_document(
        "colors.tsv",
        text,
        (f"{COLORS_MAGIC} 1 {JAR_SHA256}", COLORS_PROVENANCE, COLORS_ROW_HEADER),
        expected,
    )
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 7:
            raise ValueError(f"colors.tsv row {number} has {len(fields)} columns, expected 7")
        code = canonical_int(fields[0])
        char, r, g, b = fields[1], *fields[2:5]
        if not 0 <= code < 16 or char != "0123456789abcdef"[code]:
            raise ValueError(f"colors.tsv row {number} has bad code/char: {code} {char!r}")
        for label, value in zip(("color", "shadow"), fields[5:]):
            if not HEX8.fullmatch(value):
                raise ValueError(
                    f"colors.tsv row {number} {label} is not 8 lowercase hex digits: {value!r}"
                )
        parsed.append((code, char, canonical_int(r), canonical_int(g), canonical_int(b), fields[5], fields[6]))
    compare_ordered("colors.tsv", parsed, expected, key=lambda row: row[0])
    return parsed


def parse_font(text):
    rows = text.splitlines()
    expected_count = 3 + 256
    if len(rows) != expected_count:
        raise ValueError(f"font.tsv has {len(rows)} lines, expected {expected_count}")
    header = (f"{FONT_MAGIC} 1 {JAR_SHA256}", FONT_PROVENANCE, FONT_ROW_HEADER)
    for index, want in enumerate(header):
        if rows[index] != want:
            raise ValueError(f"font.tsv header line {index + 1} differs: {rows[index]!r}")
    parsed = []
    for number, line in enumerate(rows[3:], start=1):
        fields = line.split("\t")
        if len(fields) != 2:
            raise ValueError(f"font.tsv row {number} has {len(fields)} columns, expected 2")
        cell = canonical_int(fields[0])
        if cell != number - 1:
            raise ValueError(f"font.tsv row {number} is out of order: {cell}")
        width = canonical_int(fields[1])
        if not 0 <= width <= 9:
            raise ValueError(f"font.tsv row {number} width out of range: {width}")
        parsed.append((cell, width))
    return parsed


def parse_wrap(text):
    rows = text.splitlines()
    header = (f"{WRAP_MAGIC} 1 {JAR_SHA256}", WRAP_PROVENANCE, WRAP_ROW_HEADER)
    if len(rows) < len(header):
        raise ValueError("wrap.tsv is truncated")
    for index, want in enumerate(header):
        if rows[index] != want:
            raise ValueError(f"wrap.tsv header line {index + 1} differs: {rows[index]!r}")
    parsed = []
    seen = set()
    for number, line in enumerate(rows[len(header):], start=1):
        fields = line.split("\t")
        if len(fields) != 5:
            raise ValueError(f"wrap.tsv row {number} has {len(fields)} columns, expected 5")
        case = canonical_int(fields[0])
        if not 0 <= case < len(WRAP_CASES):
            raise ValueError(f"wrap.tsv row {number} has unknown case {case}")
        message = hex_units(fields[1])
        if message != utf16_units(WRAP_CASES[case]):
            raise ValueError(f"wrap.tsv row {number} message differs from case {case}")
        index = canonical_int(fields[2])
        segment = hex_units(fields[3])
        width = canonical_int(fields[4])
        if (case, index) in seen:
            raise ValueError(f"wrap.tsv has a duplicate row for {(case, index)}")
        seen.add((case, index))
        parsed.append((case, fields[1], index, fields[3], width))
    return parsed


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


def expected_audit(widths=None, allowed=None):
    if widths is None:
        raise ValueError("expected_audit needs the pinned font widths")
    return {
        "schema_version": 1,
        "suite": "chat_p4b",
        "task": "PRESENT-007-C01",
        "reference": {
            "jar": JAR_SOURCE,
            "jar_sha256": JAR_SHA256,
            "jar_size": JAR_SIZE,
            "classes": {name: class_record(name) for name in CLASS_ENTRIES},
            "resources": {
                name: {
                    "size": record["size"],
                    "sha256": record["sha256"],
                    "role": record["role"],
                }
                for name, record in RESOURCES.items()
            },
        },
        "history": {
            "gui_class": "uq",
            "line_class": "sw",
            "text_field": "sw.a",
            "age_field": "sw.b",
            "list_field": "uq.e",
            "max_lines": MAX_HISTORY,
            "wrap_width": WRAP_WIDTH,
            "wrap_measure": "sj.a(String)",
            "insert_index": 0,
            "cap_removal": "last",
            "line_height": LINE_HEIGHT,
            "bottom_offset": CHAT_BOTTOM_OFFSET,
            "max_visible_closed": MAX_VISIBLE_CLOSED,
            "max_visible_open": MAX_VISIBLE_OPEN,
            "skip_rule": "sw.b >= 200 && !(Minecraft.r instanceof gc)",
            "fade": (
                "d=(double)age/200.0d; d=1.0d-d; d*=10.0d; clamp 0..1; d*=d; "
                "alpha=(int)(255.0d*d); if(open)alpha=255"
            ),
            "text_color": "16777215 + (alpha<<24)",
            "shadow_color": "((color & 0xFF000000) | ((color & 0x00FCFCFC) >> 2))",
            "background_color": "(alpha/2)<<24",
            "tick": "uq.a() adds 1 to sw.b of every line once per game tick",
            "age_overflow": (
                "sw.b is a Java int: overflow wraps negative and the fade ramp "
                "clamps to 1, so the line stays fully visible"
            ),
            "numeric_order": (
                "int line geometry and colours; the fade is f64 only; there is "
                "no f32 arithmetic in the chat overlay or input line"
            ),
        },
        "input": {
            "screen_class": "gc",
            "super": "da",
            "message_field": "gc.a",
            "counter_field": "gc.i",
            "max_length": MAX_MESSAGE_LENGTH,
            "key_escape": KEY_ESCAPE,
            "key_enter": KEY_ENTER,
            "key_backspace": KEY_BACKSPACE,
            "blink_period": BLINK_PERIOD,
            "blink": "(i/6)%2==0 ? '_' : ''",
            "text_color": INPUT_COLOR,
            "background_color": INPUT_BACKGROUND,
            "rect": "ub.a(2, h-14, w-2, h-2, 0x80000000)",
            "text": "ub.b(sj, '>'+message+blink, 4, h-12, 0xE0E0E0)",
            "submit": (
                "trim(); if non-empty: if(!Minecraft.b(trim)) Minecraft.h.a(trim); "
                "always close"
            ),
            "commands": (
                "Minecraft.b(String) always returns false and dc.a(String) is empty "
                "in the pinned client JAR, so commands are not executed"
            ),
            "paste_native": (
                "mouseClicked only: if(Minecraft.v.a != null) append ' ' + clipboard "
                "and truncate to 100; uq.a is only ever null (constructor), so the "
                "native paste branch is unreachable in this build"
            ),
            "open_key": (
                "kv.t = KeyBinding('key.chat', 20) (T); Minecraft opens new gc() "
                "when in-game and the key matches"
            ),
            "cursor": (
                "native gc has no cursor movement: keyTyped appends and backspace "
                "removes the last UTF-16 unit; the Rust viewer adds "
                "cursor/arrows/home/end as a documented extension"
            ),
        },
        "font": {
            "atlas": "font/default.png",
            "charset": "font.txt",
            "charset_length": len(allowed),
            "widths_sha256": sha256(bytes(widths)),
            "width_rule": (
                "rightmost column i of the 8x8 cell with a non-transparent pixel, "
                "width=i+2; space=4; fully transparent=1"
            ),
        },
        "bytecode_evidence": EVIDENCE,
        "instruction_order": {
            label: INSTRUCTION_ORDERS[label] for label, _, _, _, _ in INSTRUCTION_WINDOWS
        },
        "capture": {
            "native_execution": False,
            "reason": (
                "the chat overlay and the chat screen call GL11/Tessellator and the "
                "render engine and have no GL-free entry point; the tables are "
                "bytecode-derived and the font widths are scanned from the pinned "
                "font atlas, not a native numeric capture"
            ),
        },
        "scenarios": list(SCENARIOS),
        "row_counts": {
            "fade": len(FADE_AGES),
            "history_layout": len(HISTORY_LINES),
            "input": len(BLINK_COUNTERS),
            "colors": len(COLOR_CODES),
            "font": 256,
            "wrap": len(wrap_rows(widths, allowed)),
        },
        "verifier": (
            "python3 tools/oracle/chat_p4b_audit.py "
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
        raise ValueError("unsupported chat P4b audit fixture schema")
    return value


def check_audit(path, widths=None, allowed=None):
    value = load_audit(path)
    difference = first_difference(expected_audit(widths, allowed), value, "audit")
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
            raise ValueError(
                f"{name} hash/size differs: size={len(data)} sha256={sha256(data)}"
            )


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
    return {name: disassemble(jar_path, name) for name in CLASS_ENTRIES}


def verify_bytecode(disassemblies):
    for class_name, snippets in EVIDENCE.items():
        text = disassemblies[class_name]
        if f'Compiled from "{SOURCE_FILE}"' not in text:
            raise ValueError(f"{class_name} is missing the SourceFile attribute")
        for label, snippet in snippets.items():
            if snippet not in text:
                raise ValueError(f"{class_name} bytecode evidence not found for {label}")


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
    for label, class_name, header, first, last in INSTRUCTION_WINDOWS:
        actual = method_instructions(disassemblies[class_name], header, first, last)
        expected = INSTRUCTION_ORDERS[label].splitlines()
        for index, (got, want) in enumerate(zip(actual, expected)):
            if got != want:
                raise ValueError(
                    f"instruction order for {label} differs at position {index}: "
                    f"{got!r} != {want!r}"
                )
        if len(actual) != len(expected):
            raise ValueError(
                f"instruction order for {label} has {len(actual)} instructions, "
                f"expected {len(expected)}"
            )


def pinned_resources(jar_path):
    with zipfile.ZipFile(jar_path) as archive:
        png = archive.read("font/default.png")
        font_txt = archive.read("font.txt")
    return font_widths(png), allowed_chars(font_txt)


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
    widths, allowed = pinned_resources(jar_path)
    fade = parse_fade((fixture_dir / "fade.tsv").read_text(encoding="ascii"))
    history = parse_history((fixture_dir / "history_layout.tsv").read_text(encoding="ascii"))
    input_rows_ = parse_input((fixture_dir / "input.tsv").read_text(encoding="ascii"))
    colors = parse_colors((fixture_dir / "colors.tsv").read_text(encoding="ascii"))
    font = parse_font((fixture_dir / "font.tsv").read_text(encoding="ascii"))
    wrap = parse_wrap((fixture_dir / "wrap.tsv").read_text(encoding="ascii"))
    if tuple(width for _, width in font) != widths:
        raise ValueError("font.tsv widths differ from the pinned font atlas")
    expected_wrap = []
    for case, message in enumerate(WRAP_CASES):
        units = utf16_units(message)
        for index, segment in enumerate(wrap_units(units, widths, allowed)):
            expected_wrap.append(
                (case, units_hex(units), index, units_hex(segment), font_width(segment, widths, allowed))
            )
    if wrap != expected_wrap:
        raise ValueError("wrap.tsv rows differ from the native wrap replay")
    audit = check_audit(fixture_dir / "audit.json", widths, allowed)
    provenance = fixture_dir / "provenance.md"
    if not provenance.is_file():
        raise ValueError("chat_p4b provenance.md is missing")
    text = provenance.read_text(encoding="utf-8")
    if JAR_SHA256 not in text:
        raise ValueError("chat_p4b provenance.md does not pin the client JAR SHA-256")
    if "bytecode-derived" not in text:
        raise ValueError("chat_p4b provenance.md does not state the tables are bytecode-derived")
    return {
        "jar_sha256": JAR_SHA256,
        "fade_rows": len(fade),
        "history_rows": len(history),
        "input_rows": len(input_rows_),
        "color_rows": len(colors),
        "font_rows": len(font),
        "wrap_rows": len(wrap),
        "audit": audit,
    }


def write_fixtures(jar_path, fixture_dir):
    fixture_dir = Path(fixture_dir)
    fixture_dir.mkdir(parents=True, exist_ok=True)
    widths, allowed = pinned_resources(jar_path)
    (fixture_dir / "fade.tsv").write_text(fade_tsv(), encoding="ascii")
    (fixture_dir / "history_layout.tsv").write_text(history_tsv(), encoding="ascii")
    (fixture_dir / "input.tsv").write_text(input_tsv(), encoding="ascii")
    (fixture_dir / "colors.tsv").write_text(colors_tsv(), encoding="ascii")
    (fixture_dir / "font.tsv").write_text(font_tsv(widths), encoding="ascii")
    (fixture_dir / "wrap.tsv").write_text(wrap_tsv(widths, allowed), encoding="ascii")
    (fixture_dir / "audit.json").write_text(
        json.dumps(expected_audit(widths, allowed), indent=2) + "\n", encoding="utf-8"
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
        f"{len(CLASS_ENTRIES)} class + {len(RESOURCES)} resource hashes, "
        "uq/gc/sw/sj bytecode evidence and instruction order, "
        f"{result['fade_rows']} fade rows, {result['history_rows']} layout rows, "
        f"{result['input_rows']} blink rows, {result['color_rows']} color rows, "
        f"{result['font_rows']} font widths and {result['wrap_rows']} wrap rows "
        "(bytecode/resource-derived, not native)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
