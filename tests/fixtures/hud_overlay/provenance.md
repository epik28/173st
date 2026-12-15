# PRESENT-004-C01 provenance

Reference: the pinned Beta 1.7.3 client JAR
`../.local/minecraft/client-b1.7.3.jar`, size 1465375 bytes, SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
No server JAR, world or save is read. Nothing is executed on a JVM for this
fixture: the two overlay methods call GL11 and the render engine, so there is
no GL-free entry point for a native numeric capture.

## Verified here

- Class SHA-256 for the P4a set `uq ub qq kv Minecraft px sn nw uu ix iz`
  (entry names in `audit.json`), each with the `SourceFile` attribute; the
  `uq` header is `public class uq extends ub`.
- Supporting class `ji` (texture loader) for the `%blur%` prefix branch and
  the `GL_LINEAR` filter selection.
- Resources `misc/vignette.png` and `misc/pumpkinblur.png`: SHA-256, byte
  length, PNG IHDR dimensions/bit depth/color type, zip method, compressed
  size and CRC-32.
- Exact `javap -p -s -c` instruction windows for the render method descriptor
  `(FZII)V`, the private `(II)V`/`(FII)V` methods, the resource string loads,
  the f32/f64 vignette order, both blend calls, all eight quad corners, both
  draw gates, the `qq` scale loop and logical size, and the `px` HUD call
  site.

## layout.tsv

The 48 rows are recomputed from the pinned `qq` constructor loop:
`c=1; while c<1000 and w/(c+1)>=320 and h/(c+1)>=240: c++` with integer
division (`kv.I==0` is the automatic setting 1000), then
`a=(double)w/c; b=(double)h/c; w=ceil(a); h=ceil(b)`. Six viewports times two
overlays times four Tessellator corners. The native corner order is
`(0,height,u0,v1)`, `(width,height,u1,v1)`, `(width,0,u1,v0)`, `(0,0,u0,v0)`
with `(u0,v0,u1,v1)=(0,0,1,1)` at `z=-90.0d`; `px,py` are the logical corner
times the scale. The quad is clipped to the viewport, so a corner can exceed
the viewport (for example 2562 at 2560 wide).

## vignette.tsv

The 21 rows are the bytecode arithmetic pin of `uq.a(FII)V`, not a native
execution. Per update: `target=1.0f-brightness`, f32 clamp to `[0,1]` with
`fcmpg`/`fcmpl` (NaN passes both), `diff=target-c` in f32,
`c=(f32)((double)c+(double)diff*0.01d)`. Brightness sequence:
`0.0 x8, 0.5 x4, 1.0 x4, 0.25 x4`; values are raw big-endian f32 bits.

The native constructor sets `uq.c=1.0f` (`3f800000`); the ramp pin starts at
`0.0f` (the A01 `Vignette::new()` state) so the sequence covers the full
range. Row 0 is the initial state, rows 1..20 are the 20 updates.

## Corrections to the draft card (bytecode is authoritative)

- The HUD call site at offset 506 is in `px.b(F)V` (descriptor `(F)V`), not
  `px.a(FJ)V` as the PRESENT-004 draft says.
- The vignette ramp initial value: see above; the draft example row 0 matches
  an initial `c=0.0f`, while the constructor initialises `1.0f`.

## Not claimed

No native numeric overlay capture and no pixel parity: texture content,
filtering, blend order and depth interactions are not compared. The
brightness input approximation (`sn.a(F)F` vs the viewer's block light
sample) belongs to A02. `uu.bb.bn` runtime value 86 is a parent-card fact not
re-derived here. Chat, debug, record, portal, damage-tint and item-name
overlays are out of scope.
