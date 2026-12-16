# HUD P4d overlay provenance (PRESENT-006-C01)

Reference: `../.local/minecraft/client-b1.7.3.jar`, read-only, SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`, size
1465375 bytes. No server JAR, world or save is read or written.

## Class pins

All hashes are re-verified from the JAR on every run; the `source` column only
records where the constant was first pinned.

| class | entry | SHA-256 | source |
| --- | --- | --- | --- |
| uq | uq.class | b4b61c370315e1ed95b42a24a01112afd7c2d44e387e48adc5e801edd4578f12 | hud_overlay/audit.json (PRESENT-004) |
| ub | ub.class | b06f1cd573e3564c3b6405828a6654218bb9807c694f5a45acaca70f59efb670 | hud_overlay/audit.json (PRESENT-004) |
| Minecraft | net/minecraft/client/Minecraft.class | db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3 | hud_overlay/audit.json (PRESENT-004) |
| uu | uu.class | caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845 | hud_overlay/audit.json (PRESENT-004) |
| sj | sj.class | c1bec862504ca9b390810ac6eb4e3401032614bf24560757ffb11533ddb66ad3 | computed for PRESENT-006 |
| bb | bb.class | 696e7e8a848ebdbc92979be779b42ab87c39b91fd9ec6b6f7a239a8dc4a792b6 | computed for PRESENT-006 |
| dc | dc.class | 87b04c4731fa66be8a3c6a969d2c5e434b91aa24ab81be0e45906cbc8ed29493 | computed for PRESENT-006 |
| gs | gs.class | 52e2d97748d9a306703e018822fece7d0ef9ca8ddf3448a1d0e568f2fbe29202 | computed for PRESENT-006 |
| ak (supporting) | ak.class | 8e393149f4893f19e06508be0a54761538b267f1c4ec5364b02589175b42df62 | computed for PRESENT-006 |
| ix (supporting) | ix.class | 03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009 | hud_overlay/audit.json (PRESENT-004) |
| iz (supporting) | iz.class | 3e8a07bf8c43729c8367bab454af876e698505620f230e012432c04e3828d6d6 | hud_overlay/audit.json (PRESENT-004) |

Every class carries the `SourceFile` attribute. `uq extends ub` and
`dc extends gs` are checked from javap. `ak` is the Block class of `uu.bf`
(`public static final ak bf;`) and `ak.bm` is the terrain tile index used by
the portal UV; `ix.a` is the hotbar ItemStack array and `iz.b` the popup
animation counter. `bm` is declared on the Block superclass `jp`, so the
pinned fact is the field reference `ak.bm:I` from `uq`'s constant pool.

## Bytecode facts (javap -p -s -c, JDK 17)

- `uq.b(FII)V` (portal): `f = f<1 ? f*f; f*f; f*0.8f+0.2f : f` with every
  operation rounded to f32 (`fmul` twice, then `fmul` 0.8f and `fadd` 0.2f);
  `glColor4f(1,1,1,f)`; blend `(770,771)`; depth test and depth mask off;
  texture `/terrain.png`; UV from `uu.bf.bm`: `u0=(bm%16)/16.0f`,
  `v0=(bm/16)/16.0f`, `u1=(bm%16+1)/16.0f`, `v1=(bm/16+1)/16.0f`; quad
  `(0,h) (w,h) (w,0) (0,0)` at `z=-90.0d`; state restored afterwards.
- Sleep tint in `uq.a(FZII)V` at offsets 1032..1132: gate `dc.P() > 0`;
  `t=dc.P()`; `f=(float)t/100.0f`; `if(f>1)f=1.0f-(float)(t-100)/10.0f`;
  `alpha=(int)(220.0f*f)`; `color=(alpha<<24)|1052704`;
  `ub.a(IIIII)` fills the full-screen rect with blend `(770,771)`.
- `uq.a(IIIF)V` (item name popup): `anim=(float)iz.b-partial`; when
  `anim>0` push matrix, `factor=1.0f+anim/5.0f`,
  `scale=(1.0f/factor,(factor+1.0f)/2.0f,1.0f)` around `(x+8,y+12)`;
  `bb.a(sj,ji,iz,x,y)`; pop; `bb.b(sj,ji,iz,x,y)`. Call site: hotbar loop
  `x=width/2-90+20*slot+2`, `y=height-16-3`, partial tick passed through.

## What is proven vs derived

- Proven from the pinned JAR: JAR and class hashes, method descriptors,
  exact instruction order of `uq.b(FII)V`, `uq.a(IIIF)V` and the sleep-tint
  window, constants, blend modes, UV source and state restore.
- bytecode-derived tables (`portal.tsv`, `damage.tsv`, `item_name.tsv`):
  recomputed from those facts with every f32 step rounded to binary32 and
  Java `f2i` truncation. They are **not** a native numeric capture: the three
  private methods need GL11 and the render engine and have no GL-free entry
  point.

## Driver note

`dc.P()` resolves to `gs.P()`, which returns `gs.a`. That field is the sleep
timer: it is read/written as NBT `SleepTimer`, capped at 100 while sleeping and
reset at 110 after waking (`gs.w_()`). The PRESENT-006 draft labels this a
damage/health tint; the pinned bytecode uses no health or previous-health
field, so the table is keyed by the sleep timer and the label discrepancy is
recorded in `audit.json`.

## Limitations

- No pixel parity: textures, blending results and font glyphs are not drawn.
- `uu.bf.bm` is a runtime block-registry value and is not asserted; only the
  UV formula and its bytecode source are pinned.
- Only `partial=0.0f` and the pinned logical viewport `320x240`, slot 0 are
  used for the item-name anchor; the scale values are independent of that
  geometry.
- Only the pinned client JAR; platform Linux/amd64, JDK 17.

## Verifier

`python3 tools/oracle/hud_p4d_audit.py --jar ../.local/minecraft/client-b1.7.3.jar`
