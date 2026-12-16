# Video Settings and Controls native fixtures (PRESENT-012-C01)

Bytecode audit of the original Beta 1.7.3 client `nj` (GuiVideoSettings)
and `up` (GuiControls) classes.  Unlike the client_ui corpus, no Java
oracle is compiled or executed: `javap` disassembly of the pinned JAR is
the oracle, and every table below is re-derived from it by
`tools/oracle/video_controls_audit.py`.

Pinned client JAR SHA-256: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (size 1465375).
No server JAR, user world or save is read or written.

## What is established

- `nj.l` order, `ht` flags and `kv.c(ht)` label sources.
- Two-column `ab` widget grid, Done 200, title anchors and the
  re-init after every action.
- `up` binding grid over `kv.w`, description text anchors and the
  select/assign key flow.
- The 15 scalar and 10 key lines written by `kv.b()`.
- Every translation string the two screens display, read from the
  pinned `lang/en_US.lang`.

## Documents

```text
layout.tsv     66 rows  sha256 2e4c7f4a740505e6b8e8e69c6eb99358b8f876f0984e95858f6f72256ea54523
settings.tsv   59 rows  sha256 61bba7c6e1514b005832943cb74262fc653104a79611db53c81c9c18a7771c5b
```

## Fixture format

ASCII TSV with LF endings and a final LF; the first line is
`#<DOCUMENT> 1 <pinned JAR SHA-256>`.  Rows are recomputed from the
javap derivation and compared exactly.

layout.tsv:

```text
video     viewport index kind id x y width height setting ht_field label
controls  viewport index kind id x y width height binding key_name description text_x text_y
plain     viewport screen id x y width height label
title     viewport screen text x y
```

settings.tsv:

```text
ht               ordinal name slider toggle label_key
video_default    name options_key value label
video_cycle      name before after before_label after_label
key_binding      index qb_field name default_code key_name description
options_default  index line
```

## Not claimed

- No pixel parity: the widget texture hash is pinned but nothing is drawn.
- LWJGL is absent from the pinned JAR, so `Keyboard.getKeyName` cannot be
  executed; the ten default key names are a local mapping and other
  codes render as `KEY<code>` in the viewer.
- The click branches are pinned as bytecode windows, not executed.
- `nj`/`up` have no Reset widget in b1.7.3; Reset Keys is a viewer
  extension outside this native corpus.
- Only the pinned client JAR is used.
