# WORLDGEN-EXT-001 — типы мира large biomes и flat

## Цель и границы

WORLDGEN-001 воспроизводит только `WorldType::Normal` (`yf`). Нужны ещё нативно проверенные `LargeBiomes` (`ay` provider) и `Flat` (если поддерживается меню создания), с тем же форматом фикстур.

Эталон: `client-b1.7.3.jar` SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах: `xa.a(1)` (large biomes) и flat-провайдер (определить точный класс по javap; в предыдущей разведке flat упоминался как `qn`/`wd`, уточнить), генерация чанка, биомы/климат для large biomes, слои flat.
Вне границ: superflat настройки игрока, структуры, populate, Незер (сделан отдельно).

## C01 (Codex)
Владеет: `tools/oracle/src/WorldGenOracle.java` (аддитивные режимы `large`/`flat`), `tests/fixtures/worldgen_ext/*`, `tools/oracle/worldgen_corpus.py` (аддитивный), `tools/parity/worldgen_run.py` (аддитивный), `tests/python/test_worldgen_ext_corpus.py`, handoff/status.
Требования: те же seeds/chunks, что WORLDGEN-001; полные block/metadata/height/biome/climate/raw density; два идентичных JVM-прогона; старые фикстуры и группа `worldgen` не меняются.

## A01 (Rust executor)
Владеет: `crates/beta-core/src/worldgen.rs` (аддитивно `WorldType::LargeBiomes`, `Flat`), `crates/beta-core/examples/worldgen_probe.rs` (аддитивные режимы), `crates/beta-core/tests/`, handoff/status.
Требование: побайтовое совпадение с C01; `Normal` и `Hell` не регрессируют.

## C02 (координатор)
`worldgen-ext --strict`, `worldgen --strict`, `nether --strict`, `cargo test -p beta-core`, `python3 tools/check.py`.

## Ограничения
Только базовый террейн без populate и структур. Flat ограничивается слоями, которые клиент генерирует по умолчанию.
