#!/usr/bin/env python3
"""PRESENT-006-C01 HUD P4d overlay audit: portal, sleep tint, item-name popup.

The reference is the pinned Beta 1.7.3 client JAR. This checker verifies the
JAR and class hashes, requires the exact javap evidence and instruction order
for the three P4d private methods in uq, parses the derived TSV fixtures
strictly and recomputes them from the pinned bytecode facts.

There is no GL-free entry point for these private methods: uq.b(FII)V and
uq.a(IIIF)V call GL11/RenderItem, and the sleep tint inside uq.a(FZII)V calls
GL11 through ub.a(IIIII)V. The tables are therefore bytecode-derived, not a
native numeric capture; audit.json states that explicitly.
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
FIXTURE = ROOT / "tests/fixtures/hud_p4d"
DEFAULT_JAR = ROOT.parent / ".local/minecraft/client-b1.7.3.jar"
JAR_SOURCE = "../.local/minecraft/client-b1.7.3.jar"

JAR_SHA256 = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c"
JAR_SIZE = 1465375

HASH_SOURCE_HUD_OVERLAY = "reused from tests/fixtures/hud_overlay/audit.json (PRESENT-004-C01)"
HASH_SOURCE_PRESENT_006 = "computed from the pinned client JAR for PRESENT-006-C01"

CLASS_ENTRIES = {
    "uq": "uq.class",
    "ub": "ub.class",
    "Minecraft": "net/minecraft/client/Minecraft.class",
    "sj": "sj.class",
    "bb": "bb.class",
    "uu": "uu.class",
    "dc": "dc.class",
    "gs": "gs.class",
}
CLASS_HASHES = {
    "uq": "b4b61c370315e1ed95b42a24a01112afd7c2d44e387e48adc5e801edd4578f12",
    "ub": "b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670",
    "Minecraft": "db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3",
    "sj": "c1bec862504ca9b390810ac6eb4e3401032614bf24560757ffb11533ddb66ad3",
    "bb": "696e7e8a848ebdbc92979be779b42ab87c39b91fd9ec6b6f7a239a8dc4a792b6",
    "uu": "caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845",
    "dc": "87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493",
    "gs": "52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202",
}
CLASS_HASH_SOURCES = {
    "uq": HASH_SOURCE_HUD_OVERLAY,
    "ub": HASH_SOURCE_HUD_OVERLAY,
    "Minecraft": HASH_SOURCE_HUD_OVERLAY,
    "uu": HASH_SOURCE_HUD_OVERLAY,
    "sj": HASH_SOURCE_PRESENT_006,
    "bb": HASH_SOURCE_PRESENT_006,
    "dc": HASH_SOURCE_PRESENT_006,
    "gs": HASH_SOURCE_PRESENT_006,
}
CLASS_SUPERS = {"uq": "ub", "dc": "gs"}
# Supporting classes pinned for evidence that reaches outside the eight P4d
# classes: the terrain tile index lives on ak (Block), and the item-name
# animation reads the hotbar ItemStack array and its animation counter.
SUPPORTING_CLASSES = {
    "ak": {
        "entry": "ak.class",
        "sha256": "8e393149f4893f19e06508be0a54761538b267f1c4ec5364b02589175b42df62",
        "role": "Block class of uu.bf; ak.bm is the terrain tile index",
        "hash_source": "computed from the pinned client JAR for PRESENT-006-C01",
    },
    "ix": {
        "entry": "ix.class",
        "sha256": "03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009",
        "role": "Inventory; ix.a is the hotbar ItemStack array",
        "hash_source": HASH_SOURCE_HUD_OVERLAY,
    },
    "iz": {
        "entry": "iz.class",
        "sha256": "3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6",
        "role": "ItemStack; iz.b is the popup animation counter",
        "hash_source": HASH_SOURCE_HUD_OVERLAY,
    },
}
SOURCE_FILE = "SourceFile"
JAVAP_TIMEOUT = 20

# Exact javap -p -s -c snippets. The pinned bytecode is authoritative.
EVIDENCE = {
    "uq": {
        "class_header": "public class uq extends ub {",
        "render_method": "  public void a(float, boolean, int, int);\n    descriptor: (FZII)V",
        "portal_method": "  private void b(float, int, int);\n    descriptor: (FII)V",
        "item_name_method": "  private void a(int, int, int, float);\n    descriptor: (IIIF)V",
        "portal_call_site": '     150: aload_0\n     151: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n     154: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;\n     157: getfield      #93                 // Field dc.C:F\n     160: aload_0\n     161: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n     164: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;\n     167: getfield      #92                 // Field dc.B:F\n     170: aload_0\n     171: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n     174: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;\n     177: getfield      #93                 // Field dc.C:F\n     180: fsub\n     181: fload_1\n     182: fmul\n     183: fadd\n     184: fstore        10\n     186: fload         10\n     188: fconst_0\n     189: fcmpl\n     190: ifle          203\n     193: aload_0\n     194: fload         10\n     196: iload         6\n     198: iload         7\n     200: invokespecial #205                // Method b:(FII)V',
        "item_name_call_site": '     974: iload         15\n     976: bipush        9\n     978: if_icmpge     1024\n     981: iload         6\n     983: iconst_2\n     984: idiv\n     985: bipush        90\n     987: isub\n     988: iload         15\n     990: bipush        20\n     992: imul\n     993: iadd\n     994: iconst_2\n     995: iadd\n     996: istore        16\n     998: iload         7\n    1000: bipush        16\n    1002: isub\n    1003: iconst_3\n    1004: isub\n    1005: istore        17\n    1007: aload_0\n    1008: iload         15\n    1010: iload         16\n    1012: iload         17\n    1014: fload_1\n    1015: invokespecial #202                // Method a:(IIIF)V\n    1018: iinc          15, 1\n    1021: goto          974',
        "sleep_tint_window": '    1032: aload_0\n    1033: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n    1036: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;\n    1039: invokevirtual #141                // Method dc.P:()I\n    1042: ifle          1135\n    1045: sipush        2929\n    1048: invokestatic  #182                // Method org/lwjgl/opengl/GL11.glDisable:(I)V\n    1051: sipush        3008\n    1054: invokestatic  #182                // Method org/lwjgl/opengl/GL11.glDisable:(I)V\n    1057: aload_0\n    1058: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n    1061: getfield      #115                // Field net/minecraft/client/Minecraft.h:Ldc;\n    1064: invokevirtual #141                // Method dc.P:()I\n    1067: istore        15\n    1069: iload         15\n    1071: i2f\n    1072: ldc           #18                 // float 100.0f\n    1074: fdiv\n    1075: fstore        16\n    1077: fload         16\n    1079: fconst_1\n    1080: fcmpl\n    1081: ifle          1097\n    1084: fconst_1\n    1085: iload         15\n    1087: bipush        100\n    1089: isub\n    1090: i2f\n    1091: ldc           #13                 // float 10.0f\n    1093: fdiv\n    1094: fsub\n    1095: fstore        16\n    1097: ldc           #20                 // float 220.0f\n    1099: fload         16\n    1101: fmul\n    1102: f2i\n    1103: bipush        24\n    1105: ishl\n    1106: ldc           #3                  // int 1052704\n    1108: ior\n    1109: istore        17\n    1111: aload_0\n    1112: iconst_0\n    1113: iconst_0\n    1114: iload         6\n    1116: iload         7\n    1118: iload         17\n    1120: invokevirtual #203                // Method a:(IIIII)V\n    1123: sipush        3008\n    1126: invokestatic  #183                // Method org/lwjgl/opengl/GL11.glEnable:(I)V\n    1129: sipush        2929\n    1132: invokestatic  #183                // Method org/lwjgl/opengl/GL11.glEnable:(I)V',
        "portal_alpha": '       0: fload_1\n       1: fconst_1\n       2: fcmpg\n       3: ifge          22\n       6: fload_1\n       7: fload_1\n       8: fmul\n       9: fstore_1\n      10: fload_1\n      11: fload_1\n      12: fmul\n      13: fstore_1\n      14: fload_1\n      15: ldc           #10                 // float 0.8f\n      17: fmul\n      18: ldc           #7                  // float 0.2f\n      20: fadd\n      21: fstore_1',
        "portal_blend": '      38: sipush        770\n      41: sipush        771\n      44: invokestatic  #179                // Method org/lwjgl/opengl/GL11.glBlendFunc:(II)V',
        "portal_color": '      47: fconst_1\n      48: fconst_1\n      49: fconst_1\n      50: fload_1\n      51: invokestatic  #180                // Method org/lwjgl/opengl/GL11.glColor4f:(FFFF)V',
        "portal_texture": '      54: sipush        3553\n      57: aload_0\n      58: getfield      #129                // Field g:Lnet/minecraft/client/Minecraft;\n      61: getfield      #116                // Field net/minecraft/client/Minecraft.p:Lji;\n      64: ldc           #30                 // String /terrain.png\n      66: invokevirtual #166                // Method ji.b:(Ljava/lang/String;)I\n      69: invokestatic  #178                // Method org/lwjgl/opengl/GL11.glBindTexture:(II)V',
        "portal_uv": '      72: getstatic     #136                // Field uu.bf:Lak;\n      75: getfield      #91                 // Field ak.bm:I\n      78: bipush        16\n      80: irem\n      81: i2f\n      82: ldc           #14                 // float 16.0f\n      84: fdiv\n      85: fstore        4\n      87: getstatic     #136                // Field uu.bf:Lak;\n      90: getfield      #91                 // Field ak.bm:I\n      93: bipush        16\n      95: idiv\n      96: i2f\n      97: ldc           #14                 // float 16.0f\n      99: fdiv\n     100: fstore        5\n     102: getstatic     #136                // Field uu.bf:Lak;\n     105: getfield      #91                 // Field ak.bm:I\n     108: bipush        16\n     110: irem\n     111: iconst_1\n     112: iadd\n     113: i2f\n     114: ldc           #14                 // float 16.0f\n     116: fdiv\n     117: fstore        6\n     119: getstatic     #136                // Field uu.bf:Lak;\n     122: getfield      #91                 // Field ak.bm:I\n     125: bipush        16\n     127: idiv\n     128: iconst_1\n     129: iadd\n     130: i2f\n     131: ldc           #14                 // float 16.0f\n     133: fdiv\n     134: fstore        7',
        "portal_quad": '     146: aload         8\n     148: dconst_0\n     149: iload_3\n     150: i2d\n     151: ldc2_w        #77                 // double -90.0d\n     154: fload         4\n     156: f2d\n     157: fload         7\n     159: f2d\n     160: invokevirtual #175                // Method nw.a:(DDDDD)V\n     163: aload         8\n     165: iload_2\n     166: i2d\n     167: iload_3\n     168: i2d\n     169: ldc2_w        #77                 // double -90.0d\n     172: fload         6\n     174: f2d\n     175: fload         7\n     177: f2d\n     178: invokevirtual #175                // Method nw.a:(DDDDD)V\n     181: aload         8\n     183: iload_2\n     184: i2d\n     185: dconst_0\n     186: ldc2_w        #77                 // double -90.0d\n     189: fload         6\n     191: f2d\n     192: fload         5\n     194: f2d\n     195: invokevirtual #175                // Method nw.a:(DDDDD)V\n     198: aload         8\n     200: dconst_0\n     201: dconst_0\n     202: ldc2_w        #77                 // double -90.0d\n     205: fload         4\n     207: f2d\n     208: fload         5\n     210: f2d\n     211: invokevirtual #175                // Method nw.a:(DDDDD)V',
        "portal_restore": '     219: iconst_1\n     220: invokestatic  #181                // Method org/lwjgl/opengl/GL11.glDepthMask:(Z)V\n     223: sipush        2929\n     226: invokestatic  #183                // Method org/lwjgl/opengl/GL11.glEnable:(I)V\n     229: sipush        3008\n     232: invokestatic  #183                // Method org/lwjgl/opengl/GL11.glEnable:(I)V\n     235: fconst_1\n     236: fconst_1\n     237: fconst_1\n     238: fconst_1\n     239: invokestatic  #180                // Method org/lwjgl/opengl/GL11.glColor4f:(FFFF)V',
        "item_name_scale": '      67: fconst_1\n      68: fload         7\n      70: fdiv\n      71: fload         7\n      73: fconst_1\n      74: fadd\n      75: fconst_2\n      76: fdiv\n      77: fconst_1\n      78: invokestatic  #187                // Method org/lwjgl/opengl/GL11.glScalef:(FFF)V',
    },
    "ub": {
        "rect_method": "  protected void a(int, int, int, int, int);\n    descriptor: (IIIII)V",
        "rect_blend": '     103: sipush        770\n     106: sipush        771\n     109: invokestatic  #16                 // Method org/lwjgl/opengl/GL11.glBlendFunc:(II)V',
    },
    "uu": {
        "portal_block_field": "  public static final ak bf;\n    descriptor: Lak;",
    },
    "ak": {
        "class_header": "public class ak extends jp {",
    },
    "ix": {
        "hotbar_array": "  public iz[] a;\n    descriptor: [Liz;",
    },
    "iz": {
        "animation_field": "  public int b;\n    descriptor: I",
    },
    "dc": {
        "class_header": "public class dc extends gs {",
        "portal_time_carry": "      29: aload_0\n      30: aload_0\n      31: getfield      #48                 // Field B:F\n      34: putfield      #49                 // Field C:F",
        "portal_time_rise": "     119: aload_0\n     120: dup\n     121: getfield      #48                 // Field B:F\n     124: ldc           #2                  // float 0.0125f\n     126: fadd\n     127: putfield      #48                 // Field B:F",
        "portal_time_cap": "     130: aload_0\n     131: getfield      #48                 // Field B:F\n     134: fconst_1\n     135: fcmpl\n     136: iflt          193\n     139: aload_0\n     140: fconst_1\n     141: putfield      #48                 // Field B:F",
        "portal_time_decay": "     201: aload_0\n     202: getfield      #48                 // Field B:F\n     205: fconst_0\n     206: fcmpl\n     207: ifle          221\n     210: aload_0\n     211: dup\n     212: getfield      #48                 // Field B:F\n     215: ldc           #3                  // float 0.05f\n     217: fsub\n     218: putfield      #48                 // Field B:F",
    },
    "gs": {
        "sleep_timer_field": "  private int a;\n    descriptor: I",
        "sleep_timer_getter": "  public int P();\n    descriptor: ()I\n    Code:\n       0: aload_0\n       1: getfield      #121                // Field a:I\n       4: ireturn",
        "sleep_timer_nbt_read": "      40: aload_0\n      41: aload_1\n      42: ldc           #28                 // String SleepTimer\n      44: invokevirtual #308                // Method nu.d:(Ljava/lang/String;)S\n      47: putfield      #121                // Field a:I",
        "sleep_timer_nbt_write": "      45: aload_1\n      46: ldc           #28                 // String SleepTimer\n      48: aload_0\n      49: getfield      #121                // Field a:I\n      52: i2s\n      53: invokevirtual #305                // Method nu.a:(Ljava/lang/String;S)V",
        "portal_time_fields": "  public float B;\n    descriptor: F\n\n  public float C;\n    descriptor: F",
    },
    "Minecraft": {
        "player_field": "  public dc h;\n    descriptor: Ldc;",
        "terrain_loader_field": "  public ji p;\n    descriptor: Lji;",
    "font_field": "  public sj q;\n    descriptor: Lsj;",
    },
    "bb": {
        "render_into_gui": "  public void a(sj, ji, iz, int, int);\n    descriptor: (Lsj;Lji;Liz;II)V",
        "render_overlay": "  public void b(sj, ji, iz, int, int);\n    descriptor: (Lsj;Lji;Liz;II)V",
    },
    "sj": {
        "string_width": "  public int a(java.lang.String);\n    descriptor: (Ljava/lang/String;)I",
        "draw_string": "  public void b(java.lang.String, int, int, int);\n    descriptor: (Ljava/lang/String;III)V",
    },
}

RENDER_HEADER = "  public void a(float, boolean, int, int);"
PORTAL_HEADER = "  private void b(float, int, int);"
ITEM_NAME_HEADER = "  private void a(int, int, int, float);"

# Exact instruction order (offset plus normalized javap text), extracted from
# the same javap -p -s -c windows the EVIDENCE snippets come from. Any
# missing, extra or reordered instruction fails the check.
INSTRUCTION_WINDOWS = (
    ("portal", "uq", PORTAL_HEADER, 0, 242),
    ("item_name", "uq", ITEM_NAME_HEADER, 0, 155),
    ("sleep_alpha", "uq", RENDER_HEADER, 1069, 1109),
)
PORTAL_ORDER = """\
0: fload_1
1: fconst_1
2: fcmpg
3: ifge 22
6: fload_1
7: fload_1
8: fmul
9: fstore_1
10: fload_1
11: fload_1
12: fmul
13: fstore_1
14: fload_1
15: ldc #10 // float 0.8f
17: fmul
18: ldc #7 // float 0.2f
20: fadd
21: fstore_1
22: sipush 3008
25: invokestatic #182 // Method org/lwjgl/opengl/GL11.glDisable:(I)V
28: sipush 2929
31: invokestatic #182 // Method org/lwjgl/opengl/GL11.glDisable:(I)V
34: iconst_0
35: invokestatic #181 // Method org/lwjgl/opengl/GL11.glDepthMask:(Z)V
38: sipush 770
41: sipush 771
44: invokestatic #179 // Method org/lwjgl/opengl/GL11.glBlendFunc:(II)V
47: fconst_1
48: fconst_1
49: fconst_1
50: fload_1
51: invokestatic #180 // Method org/lwjgl/opengl/GL11.glColor4f:(FFFF)V
54: sipush 3553
57: aload_0
58: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
61: getfield #116 // Field net/minecraft/client/Minecraft.p:Lji;
64: ldc #30 // String /terrain.png
66: invokevirtual #166 // Method ji.b:(Ljava/lang/String;)I
69: invokestatic #178 // Method org/lwjgl/opengl/GL11.glBindTexture:(II)V
72: getstatic #136 // Field uu.bf:Lak;
75: getfield #91 // Field ak.bm:I
78: bipush 16
80: irem
81: i2f
82: ldc #14 // float 16.0f
84: fdiv
85: fstore 4
87: getstatic #136 // Field uu.bf:Lak;
90: getfield #91 // Field ak.bm:I
93: bipush 16
95: idiv
96: i2f
97: ldc #14 // float 16.0f
99: fdiv
100: fstore 5
102: getstatic #136 // Field uu.bf:Lak;
105: getfield #91 // Field ak.bm:I
108: bipush 16
110: irem
111: iconst_1
112: iadd
113: i2f
114: ldc #14 // float 16.0f
116: fdiv
117: fstore 6
119: getstatic #136 // Field uu.bf:Lak;
122: getfield #91 // Field ak.bm:I
125: bipush 16
127: idiv
128: iconst_1
129: iadd
130: i2f
131: ldc #14 // float 16.0f
133: fdiv
134: fstore 7
136: getstatic #121 // Field nw.a:Lnw;
139: astore 8
141: aload 8
143: invokevirtual #176 // Method nw.b:()V
146: aload 8
148: dconst_0
149: iload_3
150: i2d
151: ldc2_w #77 // double -90.0d
154: fload 4
156: f2d
157: fload 7
159: f2d
160: invokevirtual #175 // Method nw.a:(DDDDD)V
163: aload 8
165: iload_2
166: i2d
167: iload_3
168: i2d
169: ldc2_w #77 // double -90.0d
172: fload 6
174: f2d
175: fload 7
177: f2d
178: invokevirtual #175 // Method nw.a:(DDDDD)V
181: aload 8
183: iload_2
184: i2d
185: dconst_0
186: ldc2_w #77 // double -90.0d
189: fload 6
191: f2d
192: fload 5
194: f2d
195: invokevirtual #175 // Method nw.a:(DDDDD)V
198: aload 8
200: dconst_0
201: dconst_0
202: ldc2_w #77 // double -90.0d
205: fload 4
207: f2d
208: fload 5
210: f2d
211: invokevirtual #175 // Method nw.a:(DDDDD)V
214: aload 8
216: invokevirtual #174 // Method nw.a:()V
219: iconst_1
220: invokestatic #181 // Method org/lwjgl/opengl/GL11.glDepthMask:(Z)V
223: sipush 2929
226: invokestatic #183 // Method org/lwjgl/opengl/GL11.glEnable:(I)V
229: sipush 3008
232: invokestatic #183 // Method org/lwjgl/opengl/GL11.glEnable:(I)V
235: fconst_1
236: fconst_1
237: fconst_1
238: fconst_1
239: invokestatic #180 // Method org/lwjgl/opengl/GL11.glColor4f:(FFFF)V
242: return"""
ITEM_NAME_ORDER = """\
0: aload_0
1: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
4: getfield #115 // Field net/minecraft/client/Minecraft.h:Ldc;
7: getfield #102 // Field dc.c:Lix;
10: getfield #103 // Field ix.a:[Liz;
13: iload_1
14: aaload
15: astore 5
17: aload 5
19: ifnonnull 23
22: return
23: aload 5
25: getfield #105 // Field iz.b:I
28: i2f
29: fload 4
31: fsub
32: fstore 6
34: fload 6
36: fconst_0
37: fcmpl
38: ifle 97
41: invokestatic #185 // Method org/lwjgl/opengl/GL11.glPushMatrix:()V
44: fconst_1
45: fload 6
47: ldc #12 // float 5.0f
49: fdiv
50: fadd
51: fstore 7
53: iload_2
54: bipush 8
56: iadd
57: i2f
58: iload_3
59: bipush 12
61: iadd
62: i2f
63: fconst_0
64: invokestatic #188 // Method org/lwjgl/opengl/GL11.glTranslatef:(FFF)V
67: fconst_1
68: fload 7
70: fdiv
71: fload 7
73: fconst_1
74: fadd
75: fconst_2
76: fdiv
77: fconst_1
78: invokestatic #187 // Method org/lwjgl/opengl/GL11.glScalef:(FFF)V
81: iload_2
82: bipush 8
84: iadd
85: ineg
86: i2f
87: iload_3
88: bipush 12
90: iadd
91: ineg
92: i2f
93: fconst_0
94: invokestatic #188 // Method org/lwjgl/opengl/GL11.glTranslatef:(FFF)V
97: getstatic #126 // Field d:Lbb;
100: aload_0
101: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
104: getfield #117 // Field net/minecraft/client/Minecraft.q:Lsj;
107: aload_0
108: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
111: getfield #116 // Field net/minecraft/client/Minecraft.p:Lji;
114: aload 5
116: iload_2
117: iload_3
118: invokevirtual #139 // Method bb.a:(Lsj;Lji;Liz;II)V
121: fload 6
123: fconst_0
124: fcmpl
125: ifle 131
128: invokestatic #184 // Method org/lwjgl/opengl/GL11.glPopMatrix:()V
131: getstatic #126 // Field d:Lbb;
134: aload_0
135: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
138: getfield #117 // Field net/minecraft/client/Minecraft.q:Lsj;
141: aload_0
142: getfield #129 // Field g:Lnet/minecraft/client/Minecraft;
145: getfield #116 // Field net/minecraft/client/Minecraft.p:Lji;
148: aload 5
150: iload_2
151: iload_3
152: invokevirtual #140 // Method bb.b:(Lsj;Lji;Liz;II)V
155: return"""
SLEEP_ALPHA_ORDER = """\
1069: iload 15
1071: i2f
1072: ldc #18 // float 100.0f
1074: fdiv
1075: fstore 16
1077: fload 16
1079: fconst_1
1080: fcmpl
1081: ifle 1097
1084: fconst_1
1085: iload 15
1087: bipush 100
1089: isub
1090: i2f
1091: ldc #13 // float 10.0f
1093: fdiv
1094: fsub
1095: fstore 16
1097: ldc #20 // float 220.0f
1099: fload 16
1101: fmul
1102: f2i
1103: bipush 24
1105: ishl
1106: ldc #3 // int 1052704
1108: ior
1109: istore 17"""
INSTRUCTION_ORDERS = {
    "portal": PORTAL_ORDER,
    "item_name": ITEM_NAME_ORDER,
    "sleep_alpha": SLEEP_ALPHA_ORDER,
}

PORTAL_F_INPUTS = (
    (0.0, "0"),
    (0.25, "0.25"),
    (0.5, "0.5"),
    (0.75, "0.75"),
    (1.0, "1"),
    (2.0, "2"),
)
# nw.a takes the quad z as double: ldc2_w -90.0d.
QUAD_Z = -90.0
# dc.P() returns gs.a, the sleep timer. While sleeping it rises to 100 and is
# capped there; after waking it keeps rising to 110 and resets to 0
# (gs.w_() bytecode), so 0..110 is the reachable range.
SLEEP_TIMER_GRID = tuple(range(0, 111))
# uq.a(IIIF)V is called once per hotbar slot with the partial tick; the
# popup animation is (float)iz.b - partial. The set below covers the native
# animation counter (set to 40 on a hotbar switch) down to zero.
ITEM_NAME_TIMES = (0, 10, 20, 30, 40)
ITEM_NAME_PARTIAL = 0.0
ITEM_NAME_VIEWPORT = (320, 240)
ITEM_NAME_SLOT = 0
ITEM_NAME_X = ITEM_NAME_VIEWPORT[0] // 2 - 90 + 20 * ITEM_NAME_SLOT + 2
ITEM_NAME_Y = ITEM_NAME_VIEWPORT[1] - 16 - 3

F32_ZERO = 0.0
F32_ONE = 1.0
F32_TWO = 2.0
F32_FIVE = 5.0
F32_TEN = 10.0
F32_SIXTEEN = 16.0
F32_HUNDRED = 100.0
F32_PORTAL_MUL = 0.8
F32_PORTAL_ADD = 0.2
F32_SLEEP_MUL = 220.0
SLEEP_COLOR_BASE = 1052704

PORTAL_MAGIC = "#HUD_P4D_PORTAL"
PORTAL_PROVENANCE = (
    "#provenance bytecode-derived from uq.b(FII)V offsets 0..21: "
    "if(f<1){f=f*f;f=f*f;f=f*0.8f+0.2f}; NOT a native execution"
)
PORTAL_ROW_HEADER = "#row f f_bits alpha_bits z_bits"

DAMAGE_MAGIC = "#HUD_P4D_DAMAGE"
DAMAGE_DRIVER = (
    "#driver dc.P() -> gs.P() -> gs.a (SleepTimer), not health/prev-health"
)
DAMAGE_PROVENANCE = (
    "#provenance bytecode-derived from uq.a(FZII)V offsets 1032..1132: "
    "f=(float)t/100.0f; if(f>1)f=1.0f-(float)(t-100)/10.0f; "
    "alpha=(int)(220.0f*f); color=(alpha<<24)|1052704; NOT a native execution"
)
DAMAGE_ROW_HEADER = "#row sleep_timer f_bits alpha color_bits"

ITEM_NAME_MAGIC = "#HUD_P4D_ITEM_NAME"
ITEM_NAME_GEOMETRY = (
    "#geometry logical (w,h) slot s: x=w/2-90+20*s+2; y=h-19; "
    "anchor=(x+8,y+12); pinned w=320 h=240 s=0 -> x=72 y=221"
)
ITEM_NAME_PROVENANCE = (
    "#provenance bytecode-derived from uq.a(IIIF)V offsets 0..155 with "
    "partial=0.0f; NOT a native execution"
)
ITEM_NAME_ROW_HEADER = (
    "#row time partial_bits anim_bits pushed factor_bits scale_x_bits "
    "scale_y_bits anchor_x_bits anchor_y_bits"
)

CANONICAL_INT = re.compile(r"0|-?[1-9][0-9]*")
HEX8 = re.compile(r"[0-9a-f]{8}")
HEX16 = re.compile(r"[0-9a-f]{16}")

SCENARIOS = (
    "classes",
    "bytecode_evidence",
    "instruction_order",
    "portal_table",
    "damage_table",
    "item_name_table",
)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def f32(value):
    """Round a double to the nearest binary32, like a JVM f32 operation."""
    return struct.unpack(">f", struct.pack(">f", value))[0]


def f32_bits(value):
    return struct.pack(">f", value).hex()


def f64_bits(value):
    return struct.pack(">d", value).hex()


def bits_f32(text):
    return struct.unpack(">f", bytes.fromhex(text))[0]


def canonical_int(text):
    if not CANONICAL_INT.fullmatch(text):
        raise ValueError(f"non-canonical integer {text!r}")
    return int(text)


def portal_alpha(value):
    """uq.b(FII)V offsets 0..21, every step rounded to f32."""
    value = f32(value)
    # fcmpg/ifge: NaN is not < 1 and skips the transform, like Rust's `<`.
    if value < F32_ONE:
        value = f32(value * value)
        value = f32(value * value)
        value = f32(f32(value * f32(F32_PORTAL_MUL)) + f32(F32_PORTAL_ADD))
    return value


def sleep_tint(timer):
    """uq.a(FZII)V offsets 1069..1109, f32 then Java f2i truncation."""
    factor = f32(f32(float(timer)) / f32(F32_HUNDRED))
    # fcmpl/ifle: NaN is not > 1 and skips the adjustment, like Rust's `>`.
    if factor > F32_ONE:
        factor = f32(
            f32(F32_ONE) - f32(f32(float(timer - 100)) / f32(F32_TEN))
        )
    alpha = int(f32(f32(F32_SLEEP_MUL) * factor))
    color = ((alpha << 24) | SLEEP_COLOR_BASE) & 0xFFFFFFFF
    return factor, alpha, color


def item_name_values(time):
    """uq.a(IIIF)V with partial=0: animation, scale and pinned anchor."""
    partial = f32(ITEM_NAME_PARTIAL)
    anim = f32(f32(float(time)) - partial)
    pushed = anim > F32_ZERO
    if pushed:
        factor = f32(f32(F32_ONE) + f32(anim / f32(F32_FIVE)))
        scale_x = f32(f32(F32_ONE) / factor)
        scale_y = f32(f32(factor + f32(F32_ONE)) / f32(F32_TWO))
    else:
        factor = scale_x = scale_y = None
    anchor_x = f32(float(ITEM_NAME_X + 8))
    anchor_y = f32(float(ITEM_NAME_Y + 12))
    return anim, pushed, factor, scale_x, scale_y, anchor_x, anchor_y


def portal_rows():
    return [
        (text, f32_bits(f32(value)), f32_bits(portal_alpha(value)), f64_bits(QUAD_Z))
        for value, text in PORTAL_F_INPUTS
    ]


def damage_rows():
    rows = []
    for timer in SLEEP_TIMER_GRID:
        factor, alpha, color = sleep_tint(timer)
        rows.append((timer, f32_bits(factor), alpha, f"{color:08x}"))
    return rows


def item_name_rows():
    rows = []
    partial_bits = f32_bits(f32(ITEM_NAME_PARTIAL))
    for time in ITEM_NAME_TIMES:
        anim, pushed, factor, scale_x, scale_y, anchor_x, anchor_y = item_name_values(time)
        rows.append(
            (
                time,
                partial_bits,
                f32_bits(anim),
                1 if pushed else 0,
                f32_bits(factor) if pushed else "-",
                f32_bits(scale_x) if pushed else "-",
                f32_bits(scale_y) if pushed else "-",
                f32_bits(anchor_x),
                f32_bits(anchor_y),
            )
        )
    return rows


def portal_header():
    return (f"{PORTAL_MAGIC} 1 {JAR_SHA256}", PORTAL_PROVENANCE, PORTAL_ROW_HEADER)


def damage_header():
    return (
        f"{DAMAGE_MAGIC} 1 {JAR_SHA256}",
        DAMAGE_DRIVER,
        DAMAGE_PROVENANCE,
        DAMAGE_ROW_HEADER,
    )


def item_name_header():
    return (
        f"{ITEM_NAME_MAGIC} 1 {JAR_SHA256}",
        ITEM_NAME_GEOMETRY,
        ITEM_NAME_PROVENANCE,
        ITEM_NAME_ROW_HEADER,
    )


def rows_to_tsv(header, rows):
    lines = list(header)
    lines.extend("\t".join(str(value) for value in row) for row in rows)
    return "\n".join(lines) + "\n"


def portal_tsv():
    return rows_to_tsv(portal_header(), portal_rows())


def damage_tsv():
    return rows_to_tsv(damage_header(), damage_rows())


def item_name_tsv():
    return rows_to_tsv(item_name_header(), item_name_rows())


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


def parse_portal(text):
    expected = portal_rows()
    rows = split_document("portal.tsv", text, portal_header(), expected)
    pinned = {text: f32_bits(f32(value)) for value, text in PORTAL_F_INPUTS}
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 4:
            raise ValueError(f"portal.tsv row {number} has {len(fields)} columns, expected 4")
        f_text, f_value, alpha, z = fields
        if f_text not in pinned:
            raise ValueError(f"portal.tsv row {number} has unknown f {f_text!r}")
        for label, value, pattern in (
            ("f", f_value, HEX8),
            ("alpha", alpha, HEX8),
            ("z", z, HEX16),
        ):
            if not pattern.fullmatch(value):
                raise ValueError(
                    f"portal.tsv row {number} {label} is not canonical lower hex: {value!r}"
                )
        if f_value != pinned[f_text]:
            raise ValueError(f"portal.tsv row {number} f bits differ from {f_text}")
        parsed.append((f_text, f_value, alpha, z))
    compare_ordered("portal.tsv", parsed, expected, key=lambda row: row[0])
    return parsed


def parse_damage(text):
    expected = damage_rows()
    rows = split_document("damage.tsv", text, damage_header(), expected)
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 4:
            raise ValueError(f"damage.tsv row {number} has {len(fields)} columns, expected 4")
        timer = canonical_int(fields[0])
        if not HEX8.fullmatch(fields[1]):
            raise ValueError(
                f"damage.tsv row {number} f is not 8 lowercase hex digits: {fields[1]!r}"
            )
        alpha = canonical_int(fields[2])
        if not HEX8.fullmatch(fields[3]):
            raise ValueError(
                f"damage.tsv row {number} color is not 8 lowercase hex digits: {fields[3]!r}"
            )
        parsed.append((timer, fields[1], alpha, fields[3]))
    compare_ordered("damage.tsv", parsed, expected, key=lambda row: row[0])
    return parsed


def parse_item_name(text):
    expected = item_name_rows()
    rows = split_document("item_name.tsv", text, item_name_header(), expected)
    parsed = []
    for number, fields in enumerate(rows, start=1):
        if len(fields) != 9:
            raise ValueError(f"item_name.tsv row {number} has {len(fields)} columns, expected 9")
        time = canonical_int(fields[0])
        partial, anim = fields[1], fields[2]
        for label, value in (("partial", partial), ("anim", anim)):
            if not HEX8.fullmatch(value):
                raise ValueError(
                    f"item_name.tsv row {number} {label} is not 8 lowercase hex digits: {value!r}"
                )
        if fields[3] not in ("0", "1"):
            raise ValueError(f"item_name.tsv row {number} pushed is not 0/1: {fields[3]!r}")
        pushed = fields[3] == "1"
        scale = fields[4:7]
        if pushed:
            for label, value in zip(("factor", "scale_x", "scale_y"), scale):
                if not HEX8.fullmatch(value):
                    raise ValueError(
                        f"item_name.tsv row {number} {label} is not 8 lowercase hex digits: {value!r}"
                    )
        elif any(value != "-" for value in scale):
            raise ValueError(
                f"item_name.tsv row {number} has a scale while pushed=0: {scale!r}"
            )
        for label, value in (("anchor_x", fields[7]), ("anchor_y", fields[8])):
            if not HEX8.fullmatch(value):
                raise ValueError(
                    f"item_name.tsv row {number} {label} is not 8 lowercase hex digits: {value!r}"
                )
        parsed.append(
            (time, partial, anim, int(fields[3]), *scale, fields[7], fields[8])
        )
    compare_ordered("item_name.tsv", parsed, expected, key=lambda row: row[0])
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


def expected_audit():
    return {
        "schema_version": 1,
        "suite": "hud_p4d",
        "task": "PRESENT-006-C01",
        "reference": {
            "jar": JAR_SOURCE,
            "jar_sha256": JAR_SHA256,
            "jar_size": JAR_SIZE,
            "jar_source": "PrismLauncher local cache; verified against local Prism metadata",
            "classes": {name: class_record(name) for name in CLASS_ENTRIES},
            "supporting_classes": {
                name: {
                    "entry": record["entry"],
                    "sha256": record["sha256"],
                    "source_file": SOURCE_FILE,
                    "role": record["role"],
                    "hash_source": record["hash_source"],
                }
                for name, record in SUPPORTING_CLASSES.items()
            },
        },
        "overlays": {
            "portal": {
                "method": "b",
                "descriptor": "(FII)V",
                "alpha_rule": (
                    "f<1 ? ((f*f)*(f*f))*0.8f+0.2f : f, every step rounded to f32"
                ),
                "color": "1,1,1,f",
                "blend": [770, 771],
                "depth_test": False,
                "depth_mask": False,
                "texture": "/terrain.png",
                "uv": (
                    "u0=(bf.bm%16)/16.0f; v0=(bf.bm/16)/16.0f; "
                    "u1=(bf.bm%16+1)/16.0f; v1=(bf.bm/16+1)/16.0f"
                ),
                "uv_source": "uu.bf (ak) terrain tile index ak.bm",
                "quad_corners": [
                    "(0,height)",
                    "(width,height)",
                    "(width,0)",
                    "(0,0)",
                ],
                "quad_z": QUAD_Z,
            },
            "sleep_tint": {
                "gate": "dc.P() > 0",
                "driver": "dc.P() -> gs.P() -> gs.a (SleepTimer)",
                "card_label": (
                    "the draft calls this a damage/health tint; the pinned bytecode "
                    "reads the sleep timer, and no health/prev-health field is used"
                ),
                "factor": "f=(float)t/100.0f; if(f>1)f=1.0f-(float)(t-100)/10.0f",
                "alpha": "(int)(220.0f*f), Java f2i truncation",
                "color": "(alpha<<24)|1052704 (RGB 0x101020)",
                "rect": "ub.a(0, 0, width, height, color), blend (770,771)",
            },
            "item_name": {
                "method": "a",
                "descriptor": "(IIIF)V",
                "slot": "ix.a[i], skipped when null",
                "animation": "anim=(float)iz.b-partial",
                "position": (
                    "x=width/2-90+20*slot+2; y=height-19; "
                    "translate=(x+8,y+12); translate back after scaling"
                ),
                "scale": (
                    "if(anim>0){factor=1.0f+anim/5.0f; "
                    "scale=(1.0f/factor,(factor+1.0f)/2.0f,1.0f)}"
                ),
                "draw": "bb.a(sj,ji,iz,x,y) then bb.b(sj,ji,iz,x,y)",
            },
        },
        "bytecode_evidence": EVIDENCE,
        "instruction_order": {
            label: INSTRUCTION_ORDERS[label] for label, _, _, _, _ in INSTRUCTION_WINDOWS
        },
        "capture": {
            "native_execution": False,
            "reason": (
                "the three P4d private methods are not GL-free: the portal and "
                "item-name methods call GL11/RenderItem and the sleep tint calls "
                "GL11 through ub.a(IIIII)V; the tables are bytecode-derived, not "
                "a native numeric capture"
            ),
        },
        "scenarios": list(SCENARIOS),
        "row_counts": {
            "portal": len(PORTAL_F_INPUTS),
            "damage": len(SLEEP_TIMER_GRID),
            "item_name": len(ITEM_NAME_TIMES),
        },
        "verifier": (
            "python3 tools/oracle/hud_p4d_audit.py "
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
        raise ValueError("unsupported HUD P4d audit fixture schema")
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
    for name, record in SUPPORTING_CLASSES.items():
        try:
            data = archive.read(record["entry"])
        except KeyError as error:
            raise ValueError(f"pinned client JAR is missing {record['entry']}") from error
        digest = sha256(data)
        if digest != record["sha256"]:
            raise ValueError(f"{record['entry']} hash differs: {digest}")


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
        for name in (*CLASS_ENTRIES, *SUPPORTING_CLASSES)
    }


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
    portal = parse_portal((fixture_dir / "portal.tsv").read_text(encoding="ascii"))
    damage = parse_damage((fixture_dir / "damage.tsv").read_text(encoding="ascii"))
    item_name = parse_item_name(
        (fixture_dir / "item_name.tsv").read_text(encoding="ascii")
    )
    audit = check_audit(fixture_dir / "audit.json")
    provenance = fixture_dir / "provenance.md"
    if not provenance.is_file():
        raise ValueError("hud_p4d provenance.md is missing")
    text = provenance.read_text(encoding="utf-8")
    if JAR_SHA256 not in text:
        raise ValueError("hud_p4d provenance.md does not pin the client JAR SHA-256")
    if "bytecode-derived" not in text:
        raise ValueError("hud_p4d provenance.md does not state the tables are bytecode-derived")
    return {
        "jar_sha256": JAR_SHA256,
        "portal_rows": len(portal),
        "damage_rows": len(damage),
        "item_name_rows": len(item_name),
        "audit": audit,
    }


def write_fixtures(fixture_dir):
    fixture_dir = Path(fixture_dir)
    fixture_dir.mkdir(parents=True, exist_ok=True)
    (fixture_dir / "portal.tsv").write_text(portal_tsv(), encoding="ascii")
    (fixture_dir / "damage.tsv").write_text(damage_tsv(), encoding="ascii")
    (fixture_dir / "item_name.tsv").write_text(item_name_tsv(), encoding="ascii")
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
            write_fixtures(args.fixture_dir)
        result = verify(jar, args.fixture_dir)
    except (OSError, ValueError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    print(
        "PASS: pinned client JAR, "
        f"{len(CLASS_ENTRIES)} P4d + {len(SUPPORTING_CLASSES)} supporting class hashes, "
        "uq/ub/uu/ak/ix/iz/gs/dc/Minecraft/bb/sj bytecode evidence and instruction order, "
        f"{result['portal_rows']} portal rows, {result['damage_rows']} sleep-tint rows "
        f"and {result['item_name_rows']} item-name rows (bytecode-derived, not native)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
