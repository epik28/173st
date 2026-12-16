# Chat P4b provenance (PRESENT-007-C01)

Reference: `../.local/minecraft/client-b1.7.3.jar`, read-only, SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`, size
1465375 bytes. No server JAR, world or save is read or written.

## Class pins

All hashes are re-verified from the JAR on every run; the `source` column only
records where the constant was first pinned.

| class | entry | role |
| --- | --- | --- |
| uq | uq.class | GuiIngame: chat history list, wrap, fade and draw loop |
| sw | sw.class | ChatLine: text `a` and age `b` |
| gc | gc.class | GuiChat: message field, update counter, key/draw/click |
| da | da.class | GuiScreen: width `c`, height `d`, font `g` |
| ub | ub.class | Gui: `a(IIIII)` solid rectangle |
| sj | sj.class | FontRenderer: width, glyphs, colour codes and shadow |
| fp | fp.class | allowed-character string `fp.a` |
| Minecraft | net/minecraft/client/Minecraft.class | screen `r`, GuiIngame `v`, chat key |
| dc | dc.class | `a(String)` send-chat entry (empty in this client) |
| kv | kv.class | settings; `t` is the chat key binding |
| qb | qb.class | KeyBinding name + key code |

`uq extends ub`, `gc extends da` and `da extends ub` are checked from javap.
Every class carries the `SourceFile` attribute.

## Resources

| resource | size | SHA-256 |
| --- | --- | --- |
| font/default.png | 3667 | 6ded9b9e06a61beaa61bf8542c46b5d690d45fdaf42e6539afcbc02e4c7a6408 |
| font.txt | 252 | cf0eed8e0915ce2f794a521b90eabec0cad62df39b18bbd2a986f475e1c7a8c2 |

`font/default.png` is a 128x128 RGBA8 glyph atlas. `font.txt` is the source of
`fp.a`; it is a game resource and is not copied into the repository. The audit
checks its structure only: 144 characters, 143 unique (the apostrophe appears
twice), printable ASCII except the backtick, and the native cell identity
`indexOf(c) + 32 == c` for every ASCII character. The extended Latin-1
characters follow and are not reproduced in Git.

## Bytecode facts (javap -p -s -c, JDK 17)

### History (`uq`)

- `uq.a(String)` measures with `sj.a(String)`. While the width is greater than
  **320**, it scans the largest prefix `substring(0, j+1)` that still fits,
  recursively adds the prefix, then continues with `substring(j)`. Every
  segment is inserted at list index **0** (`List.add(0, new sw(...))`) and the
  list is trimmed from the **end** while its size exceeds **50**.
- `uq.a()` (per game tick) adds one to `sw.b` of every line; `uq.b()` clears
  the list.
- The overlay draw loop is inline in `uq.a(FZII)V`:
  - max lines **10**, or **20** and `force = true` when
    `Minecraft.r instanceof gc`;
  - `glTranslatef(0, height - 48, 0)`; line `i` is drawn at `y = -9*i`;
  - a line is skipped when `sw.b >= 200` unless the chat screen is open;
  - the fade is pure `double` math: `d = (double)age / 200.0d; d = 1.0d - d;
    d *= 10.0d; if (d < 0) d = 0; if (d > 1) d = 1; d *= d;
    alpha = (int)(255.0d * d)`; when the screen is open `alpha = 255`;
  - a line with `alpha > 0` draws the background rectangle
    `a(2, y-1, 2+320, y+8, (alpha/2)<<24)` and then
    `sj.a(text, 2, y, 16777215 + (alpha<<24))` (draw-with-shadow).

### Input (`gc`)

- `gc.a` is the message string, `gc.i` the update counter incremented by
  `gc.a()` (one per tick while the screen is open).
- `gc.a(char, int)`:
  - key **1** (Escape): close screen.
  - key **28** (Enter): `trim()`; if non-empty and
    `!Minecraft.b(trim)` then `Minecraft.h.a(trim)`; always close.
  - key **14** (Backspace): remove the last UTF-16 code unit
    (`substring(0, length()-1)`).
  - then, if the character is in `fp.a` and `length() < 100`, append it.
- `gc.a(int, int, float)`: solid rect `(2, h-14)-(w-2, h-2)` colour
  `0x80000000`, then `ub.b(sj, ">" + message + blink, 4, h-12, 0xE0E0E0)`
  where `blink = (i/6)%2 == 0 ? "_" : ""`.
- `gc.a(int, int, int)` (mouse click) pastes `Minecraft.v.a` when it is not
  null. `uq.a` is initialised to null in the `uq` constructor and never
  written anywhere in the pinned JAR, so that native branch is unreachable
  here.
- `Minecraft.b(String)` always returns false (`if (s.startsWith("/"))` has an
  empty body) and `dc.a(String)` is an empty method in the client JAR, so
  commands are not executed. Opening chat: `kv.t = new qb("key.chat", 20)`
  (T) and `Minecraft` creates `new gc()` when in game and the key matches.

### Font (`sj`, `fp`)

- `sj.a(String)` walks UTF-16 code units: `§` skips the next unit; other units
  add `b[fp.a.indexOf(c) + 32]` when present in `fp.a`.
- The constructor scans each 8x8 cell from the right; `b[char] = i + 2`, with
  space fixed to 4 and a fully transparent cell advancing by 1.
- Colour code `k` computes `base = (k>>3 & 1)*85`,
  `r = (k>>2 & 1)*170 + base`, `g = (k>>1 & 1)*170 + base`,
  `b = (k & 1)*170 + base`, `if (k == 6) r += 85`; shadow entries `k >= 16`
  divide each channel by 4.
- Draw shadow: `color = (color & 0xFF000000) | ((color & 0x00FCFCFC) >> 2)`.
  `§` codes are drawn through display lists that call `glColor3f`, so a colour
  code resets alpha to opaque.

## What is proven vs derived

- Proven from the pinned JAR: JAR/class/resource hashes, method descriptors,
  exact instruction order of the chat draw loop, the wrap method, the input
  key handler, the input draw method and the font width method, plus every
  instruction window pinned in `audit.json`.
- Derived tables (`fade.tsv`, `history_layout.tsv`, `input.tsv`,
  `colors.tsv`, `font.tsv`, `wrap.tsv`): bytecode-derived and recomputed from
  those facts with Java double/int order and the pinned font atlas. They are
  **not** a native numeric capture: the chat paths need GL11 and the render
  engine and have no GL-free entry point.

## Limitations

- No pixel parity: glyph rasterisation, blending and the actual GL draw are
  not reproduced.
- Extended Latin-1 glyph cells (font.txt order) are not modelled by the Rust
  viewer; ASCII is exact except that the backtick is not drawable, matching
  `fp.a`.
- Only the pinned client JAR; platform Linux/amd64, JDK 17.

## Verifier

`python3 tools/oracle/chat_p4b_audit.py --jar ../.local/minecraft/client-b1.7.3.jar`
