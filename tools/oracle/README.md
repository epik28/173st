# Java-эталоны

CRAFTS-001: `src/RecipeRegistryOracle.java` перечисляет все рецепты через
отражение оригинального `hk.a().b()` (проверка `hk.b`, порядка `ky.a(dt,dt)`),
`is.b/c/d/e` и `tt.a/b`; подробности в
`tests/fixtures/crafting_registry/provenance.md`. Проверка:
`python3 tools/oracle/crafting_registry_check.py` (два байтово одинаковых
нативных прогона; `--write` только для одноразовой фиксации). Фиксированные
файлы — `native.tsv` (151 строка, 120 `is` / 31 `tt`), `limits.tsv`
(лимиты `iz.c()` / `iz.j()` для всех 143 ID), `audit.json` и `provenance.md`.
Контракт TSV зафиксирован до начала A01/A02 и требует согласования с C01.

Область Codex. Первая реализация — `src/RandomOracle.java` по
[RNG-001](../../docs/tasks/RNG-001.md). Адаптер читает TSV из stdin и вызывает
`java.util.Random.nextInt()`. Проверка: `python3 tools/oracle/verify.py`.

Java-эталон вызывает настоящие Java API или подготовленный код оригинальной Beta.
Исходники адаптера хранятся здесь; JAR, `.class` и результаты сборки — в локальных
игнорируемых каталогах. Требования к происхождению эталона — в
[методике проверок](../../docs/parity-testing.md).

The bounded 2×2 torch recipe inputs, outputs, and ItemStack limit are captured
by `src/BasicCraftingExtensionOracle.java`; results are in
`tests/fixtures/basic_crafting/torch_native.tsv` and `torch_stack_limit.tsv`.

RNG-002: `src/RandomExtendedOracle.java`, входы `tests/fixtures/rng/extended.tsv`.
`python3 tools/oracle/extended_corpus.py` проверяет корпус, компиляцию,
детерминированность, границы/ошибки и отдельную синтетическую rejection-мутацию.
`--write` явно воспроизводит входной fixture, не сохраняет ожидаемые ответы.

CHUNK-001: `src/ChunkOracle.java` reflection-вызов оригинального класса `wi`.
`python3 tools/oracle/chunk_corpus.py` проверяет корпус и настоящий JAR из
`paths.client_jar`; `--write` воспроизводит входы. Имена и хеши опубликованы в
`tests/fixtures/chunk/provenance.md`; JAR и disassembly остаются вне Git.

HUD-001: `python3 tools/oracle/hud_audit.py` verifies the pinned Beta 1.7.3
client JAR, exact hashes and PNG dimensions for `gui/gui.png` and
`gui/icons.png`, then checks the `uq.a(FZII)V` native HUD method and stored
bytecode excerpts against `tests/fixtures/hud/audit.json`. The fixture records
JAR/class provenance and hotbar, selected slot, crosshair, and full-health heart
layout. Original assets and disassembly are not copied into Git. `GuiIngame` is
the MCP name; the pinned JAR itself contains obfuscated class `uq` and no usable
Java source file.

WATER-SIM-001 captures the original `om`/`nx` liquid block updates through
`tools/oracle/water_tick_corpus.py`. Its nine C01 cases remain frozen separately
from the source-formation extension in `tests/fixtures/water_tick_sources/`.
With the pinned client JAR configured, `--live --write` recaptures the original
C01 fixture and `--source-live --write` captures the extension with two
independent runs; `--sources` audits the committed extension without starting
Java.

The separate `water-tick-seeding-1` extension records flowing-water placement
and still-water neighbor callback scheduling through
`tools/oracle/water_schedule_corpus.py`; `--live --write` compares two fresh JVM
captures before writing `tests/fixtures/water_tick_schedule/`.

WORLDGEN-001: `src/WorldGenOracle.java` (Java 8) drives the real `xv/yf/fv/lm`
classes from the pinned client JAR through reflection, with an Unsafe-allocated
`fd` subclass and a `cl` stub; no noise formula is ported and no save is read.
`python3 tools/oracle/worldgen_corpus.py --write` captured 30 bounded cases in
`tests/fixtures/worldgen/`; the default mode rechecks them offline and `--live`
repeats the native capture. Format, capture order and hashes are documented in
`tests/fixtures/worldgen/provenance.md`.

SAVE-001: `src/SaveOracle.java` (Java 8) drives the real `mx/fm`, `ld/to/qj`
and `gs` save/reload paths on marked disposable copies, and
`src/SaveVerify.java` re-reads a written copy through the native read paths and
continues the session. `python3 tools/oracle/save_corpus.py --live --write`
compares two independent native runs and pins
`tests/fixtures/save/{native.tsv,audit.json}`; without `--live` it only checks
the committed pins. The user's world is never passed to a native save class:
`artifacts/user-world-postplay.sha256` is verified before and after every run.
Protocol, class hashes and limitations are documented in
`tests/fixtures/save/provenance.md`; the strict group
`python3 tools/parity/run.py save --strict` is `not_implemented` until
`crates/beta-viewer/examples/save_probe.rs` exists.
