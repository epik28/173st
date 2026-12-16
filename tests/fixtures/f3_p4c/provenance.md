# F3 debug overlay (P4c) provenance (PRESENT-008-C01)

Reference: `../.local/minecraft/client-b1.7.3.jar`, read-only, SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`, size
1465375 bytes. No server JAR, world or save is read or written. Nothing is
copied out of the JAR into Git: this directory contains hashes and numeric
traces only.

## Class pins

All hashes are re-verified from the JAR on every run; the `hash_source` field
in `audit.json` only records where the constant was first pinned.

| class | entry | SHA-256 |
| --- | --- | --- |
| uq | uq.class | b4b61c370315e1ed95b42a24a01112afd7c2d44e387e48adc5e801edd4578f12 |
| ub | ub.class | b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670 |
| sj | sj.class | c1bec862504ca9b390810ac6eb4e3401032614bf24560757ffb11533ddb66ad3 |
| fp | fp.class | 3749b3ed11fd0ab6fd46c68645a897d6132350aa87346c745c220ce42f696e77 |
| Minecraft | net/minecraft/client/Minecraft.class | db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3 |
| kv | kv.class | fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102 |
| n | n.class | d3f85a1136da30d4590b16f7bd5db44d0db3e73f6d42e1f0b018426542da0c16 |
| fd | fd.class | b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100 |
| dn | dn.class | a4992db8f7765066458ef19fd471933a0ac5af61257bd1dbe08f67a5be69b57d |
| cl | cl.class | 084b914b3257692d1da614b825aab9c0535a02e3feab6991d948a90cb5fae343 |
| kx | kx.class | 14940267ce471ac818469f02ba01630af969718a44e162c41b2b23c4b0afc087 |
| in | in.class | 8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63 |
| sn | sn.class | b53107a5bdd5ff92637582aaed4fd49366443a11cba96cef0a6ad719e197b7be |
| dc | dc.class | 87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493 |
| qq | qq.class | 10c63e03905247af1fdc0fd6522e0069948a7735e87a2f8a5d0db65d3cbf03f1 |

Every class carries the `SourceFile` attribute. The superclass chain pinned by
javap is `uq extends ub`, `dc extends gs extends ls extends sn`; the position
and yaw fields `aM aN aO aS` are declared on `sn` (Entity), not on `dc`.

## Resources

| entry | size | SHA-256 | role |
| --- | --- | --- | --- |
| font/default.png | 3667 | 6ded9b9e06a61beaa61bf8542c46b5d690d45fdaf42e6539afcbc02e4c7a6408 | 128x128 RGBA font atlas: glyph cells and per-char widths |
| font.txt | 252 | cf0eed8e0915ce2f794a521b90eabec0cad62df39b18bbd2a986f475e1c7a8c2 | `fp.a`: allowed characters |

## Bytecode facts (javap -p -s -c, JDK 17)

`uq.a(FZII)V`, debug block offsets 1135..1648 (`ifeq 1648` target), exact
instruction order pinned in `f3_p4c_audit.py`:

- Gate `kv.B:Z` (the `B` field of GameSettings); `glPushMatrix` before the
  block and `glPopMatrix` at 1645.
- `if (Minecraft.H > 0) glTranslatef(0, 32, 0)`. `Minecraft.H` is
  `public static long`; the pinned JAR only writes 0 in `Minecraft.<clinit>`
  and reads it here, so the branch is dead in this JAR but modeled.
- Five left lines at x=2, y=2,12,22,32,42, color `16777215` (0xFFFFFF):
  1. `"Minecraft Beta 1.7.3 (" + Minecraft.K + ")"`
  2. `Minecraft.o()` = `"C:"+P+"/"+M+". F: "+N+", O: "+O+", E: "+Q`
  3. `Minecraft.p()` = `"E:"+K+"/"+J+". B: "+L+", I: "+((J-L)-K)`
  4. `Minecraft.r()` = `"P: "+dn.b()+". T: "+fd.h()`
  5. `Minecraft.q()` = `fd.i()` -> `cl.c()`
- Two right-aligned lines at y=2,12, color `14737632` (0xE0E0E0), x =
  `qq.a() - sj.a(text) - 2`:
  - `"Used memory:"+used*100/max+"% ("+used/1024/1024+"MB) of"+max/1024/1024+"MB"`
  - `"Allocated memory:"+total*100/max+"% ("+total/1024/1024+"MB)"`
  with `max=Runtime.maxMemory()`, `total=Runtime.totalMemory()`,
  `free=Runtime.freeMemory()`, `used=total-free`, all `long`.
- Four left lines at x=2, y=64,72,80,88, color 0xE0E0E0: `"x:"+aM`,
  `"y:"+aN`, `"z:"+aO` (doubles) and
  `"f:"+(in.b((double)(aS*4.0F/360.0F)+0.5D)&3)`.
- Every line goes through the shadow variant: `sj.a(String,int,int,int)`
  draws the shadow at `(x+1,y+1)` with
  `shadow=(color&0xFF000000)|((color&0x00FCFCFC)>>2)`, then the text at
  `(x,y)`. The memory and position lines reach it through
  `ub.b(sj,String,int,int,int)`.
- Glyph geometry: each cell is the 8x8 font tile; the quad is
  `(0,0)..(7.99f,7.99f)` with cell UVs over 128, and each display list ends
  with `glTranslatef(charWidth,0,0)`.

`Minecraft.K` is refreshed in `Minecraft.run()` once per 1000 ms:
`K = fps + " fps, " + dk.b + " chunk updates"`, then `dk.b = 0` and the
1000 ms base advances. `Minecraft.o()`/`p()` are renderer counters from `n`,
`r()` adds the profiler section count and `"All:"+loadedEntityList.size()`,
`q()` is the chunk provider string; in singleplayer `kx.c()` is
`"ChunkCache:"+chunkArray.length`.

`qq` constructor: `scale=1; while scale<limit and w/(scale+1)>=320 and
h/(scale+1)>=240: scale++`, then `qq.a = ceil((double)w/scale)` and
`qq.b = ceil((double)h/scale)`; the right-aligned x uses that logical width.

## Tables

- `lines.tsv`: the 11 lines in draw order with column, y, x, color, shadow
  flag and the exact concatenation template.
- `values.tsv`: every placeholder of the templates with its owner, exact
  bytecode expression and Java type.
- `facing.tsv`: raw f32 yaw bits replayed through the native order (f32 mul
  by 4.0f, f32 div by 360.0f, widen to f64, add 0.5d, `in.b` floor with Java
  `d2i` saturation and int wrap, `&3`).
- `formats.tsv`: raw bit patterns for every Java value type the screen
  appends (`double`, `int`, `long`) with the string produced by the pinned
  JDK 17 `StringBuilder.append`. No f32 is ever appended to text by this
  screen: yaw only feeds the integer facing expression.
- `font.tsv`: the 256 native char widths from `font/default.png` (space=4,
  rightmost opaque column+2, fully transparent=1) and whether the character
  is in `fp.a`.

## What is proven vs derived

- Proven from the pinned JAR: JAR, class and font-resource hashes, the method
  descriptors and exact instruction order of the whole debug block, the line
  texts/templates, positions, colors, shadow rule, right alignment, facing
  expression, memory arithmetic and the `K` update.
- bytecode-derived tables: `lines.tsv`, `values.tsv`, `facing.tsv`,
  `formats.tsv`, `font.tsv`. They are **not** a native numeric capture: the
  block calls `sj.a` font display lists and `java.lang.Runtime` and has no
  GL-free entry point. The only executable reference is the pinned JDK used
  by `javap` and by the number-format probe.

## Corrections to the draft card

- The P4c facts are in `docs/tasks/PRESENT-004.md`, not
  `docs/tasks/PRESENT-001.md` as `PRESENT-008.md` says.
- The debug block ends at 1648 (`ifeq` target); the pop at 1645 is the last
  instruction of the block.
- All lines are shadowed, including the five white ones drawn with `sj.a`
  directly; the draft's "shadow variants" is not limited to some lines.

## Values that do not exist in b1.7.3

There is no debug line for biome, block/sky light, local light, world time or
player chunk coordinates in this pinned screen. They are not invented: the
only chunk text is the provider string (`q()`), and the only player values are
`x: y: z: f:`.

## Not claimed

No native overlay execution and no pixel parity. Font texture content,
blending order in linear/sRGB output and the exact GL state are not compared
pixel by pixel.
