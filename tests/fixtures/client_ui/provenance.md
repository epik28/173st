# Client UI native fixtures (CLIENT-UI-001-C01)

Native capture of the original Beta 1.7.3 client options, world-creation
and window classes, driven by `tools/oracle/src/ClientUiOracle.java`.

Pinned client JAR SHA-256: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (size 1465375).
No server JAR, user world or save is read or written; only disposable
directories under the system temp directory are used.

## What is executed

- `co`, `nj`, `up` and `oz` are real screen objects whose `b()` initGui
  runs over a real `kv`; every widget id, x/y, width/height and label is
  read back from the real `ke`/`ab`/`vz` instances.
- `fj` runs over an `Unsafe`-allocated `Minecraft` whose only overrides
  are `l()`, `c()`, `a(da)`, `a(String,String,long)` and the abstract
  `a(mh)`. The real `ro` name/seed fields, the real `fj.k()` folder
  sanitizer and the real `fj.a(nl,String)` collision loop execute.
- `ht` is the real enum and every label is `kv.c(ht)` on a real `kv`.
- `kv` parses and serializes a synthetic options.txt through its real
  `a()`/`b()` (the private file field points at a disposable file).
- `hi` -> `mx` -> `fm` create a real world folder and write a real gzip
  `level.dat`; `as` reads it back and `fm.c()` builds a real `ei`.

## Window fact (bytecode-derived, not execution)

The only `new java.awt.Frame` in the pinned JAR is in
`Minecraft.a(String,String,String)`; `kq` only stores that one Frame and
swaps its content. `Minecraft.a()` calls `Display.setParent` then
`Display.create`, and `Minecraft.a(fd)` (enter world) contains no
Frame/Display construction.

## Documents

```text
layout.tsv     156 rows  sha256 9e6de6db1bb36779382d36ef4e9379f3f84cdd3160ab352a9bbe7384a5eb57ad
settings.tsv   173 rows  sha256 884ed228af5ba29e4c65794428b72c9f53c9ba8f5fd95a5c52bc80457f2e1f1a
world_create.tsv   67 rows  sha256 3e68e70b2d236484744d910cb315144ddf002ade0a9e3f7cf3ad8983f845a075
```

`layout.tsv`: options/video/controls/pause/world-create widget geometry at
viewports 320x240, 854x480, 1024x768, plus title/label anchors.

`settings.tsv`: the 13-value `ht` table, 27 native `kv.c(ht)` labels, the
default options.txt, and a synthetic parse/serialize/round-trip corpus.

`world_create.tsv`: the 15 `fp.b` characters, sanitizer and collision
cases, seed-resolution classes, and the `level.dat` Data field set.

## Fixture format

All documents are ASCII TSV with LF endings and a final LF.  The first
line is `#<DOCUMENT> 1 <pinned JAR SHA-256>`.  Every row starts with its
section token; column counts are fixed per token.  Canonical integers have
no leading zeros (`0` is zero, `-` means absent); `value_bits`/`raw` float
cells are the big-endian IEEE-754 f32 of `Float.floatToIntBits` as eight
lowercase hex digits.

layout.tsv:

```text
options|video|controls|pause|world_create
    screen viewport index kind id x y width height setting ordinal value_bits label label_source
options_title|video_title|controls_title  screen viewport text x y bytecode_anchor
pause_label                              pause_label viewport integrated label
world_create_field                       world_create_field viewport role x y width height max_length text source
world_create_text                        world_create_text viewport role key text
world_create_anchor                      world_create_anchor viewport role x y
```

settings.tsv:

```text
ht                 ordinal name slider toggle label_key
label              ht variant raw label
options_default    index line
options_skipped    message
options_input      index line
options_field      name kind value
options_save       index line
options_roundtrip  name kind value equal
```

world_create.tsv:

```text
fp_char            index codepoint display sanitized
fp_combined        length result
fp_blank           input result
folder_collision   existing leaf result
seed               input resolved
level_dat_file     name kind detail
level_dat_root     field
level_dat          field type_id type_name value
level_dat_readback field value
window             fact value
```

`kind` is `slider`, `button` or `plain`; `label_source` is `native` or
`stub_lwjgl`.  Rows are ordered exactly as listed above for each viewport,
then viewport by viewport in the manifest's `viewports` order.

## Provenance hashes

```text
oracle output  abf03b50e12128ce7591be07e98e112f2d0af5c07f72f1a1aebd7fea6fbe4a56
ClientUiOracle.java 0f77437fbccb96be1137b4454295280d9672f48f0f8fbacb87d01e5467a078d5
LWJGLException.java cce94ebd4d32eb889a9150e0faf4bdbd1a0964ffe7b494a4f1e4a52629e4023a
Controllers.java 2dcbd0d86b086327a5c4f83ffe287229d7fb726e8c019ee5464ca491956bbec7
Keyboard.java  d6e4ae5994fb9c6a981058fcf26bf4035e846c17fe48b6629d5423e4f79fd1a8
Mouse.java     031da74c2a343a9677b2e3dd56db75b0b2905bb1cd061bc3536a99b37418f57e
Display.java   871db85627bbd37547e0c07a906516299a76e31b32a791861fd257df8cd1f802
DisplayMode.java fd25f2be4655ceb65720a15edd5969485fa47bd88b84bdf38887ec6cccf14841
GL.java        40c3aaa033d71727a7a6e72b9f0382beb00f9f085f5712a0ae92b50f85f88adb
GLU.java       614bc2d440f06887645237fcc4802319e3db634b8d5cdbbb529c91d0fb4e77d8
```

## Not claimed

- No pixel parity: nothing is drawn and no font texture is used.
- LWJGL is absent from the pinned JAR: the controls-screen key names use a
  local no-op `Keyboard` stub and those label cells are `stub_lwjgl`.
- `co`/`fj` title and label anchors are bytecode constants; their texts are
  native `nh` lookups. `ht` ids are ordinals, so DIFFICULTY is id 9 (the
  draft card's parenthesized 4 is the loop index, not the widget id).
- The pause screen is captured with an integrated-server flag of 0
  (label `Save and quit to title`) and one extra row with 1 (`Disconnect`).
- `level.dat` `LastPlayed` is wall-clock time and is masked as `now`; every
  other pinned value is deterministic. The `Player` compound is absent
  because the save list is empty.
- Only the pinned client JAR is used.
