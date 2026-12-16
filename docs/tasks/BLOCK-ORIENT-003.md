# BLOCK-ORIENT-003 — нативная metadata при установке special-блоков

## Цель и границы

BLOCK-001/002 закрыли ray targeting, placement face и light refresh для полных
блоков. При установке special-блоков (лестницы, плиты, факелы, лестница-стена,
двери, рельсы, растения, сундук и т.п.) metadata должна вычисляться по нативным
правилам: сторона клика, yaw/pitch игрока, сосед. Сейчас эти правила не
закреплены корпусом.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- C01: для каждого special-ID из принятого `block_registry` (metadata-домен
  доказан REDSTONE/RENDER-корпусами) снять native-результат установки при
  разных side/yaw/pitch/соседях: итоговые ID+metadata, accepted/rejected,
  inventory delta, before/after.
- A01: реализовать ровно снятые правила, атомарно обновлять блок, metadata,
  dirty-меш и реестр; invalid metadata отклоняется без частичных изменений.

Вне границ: дропы/звуки/расход предмета в survival, блоки вне реестра,
redstone-динамика, свет (кроме случаев, где C01 докажет изменение height-map).

## C01 (oracle)

Владеет: `tools/oracle/block_orient_corpus.py`, `tests/fixtures/block_orient/*`,
`tests/python/test_block_orient_corpus.py`, `docs/handoffs/codex.md`.

Требования: только disposable-миры; полный список кейсов (ID × side × yaw ×
pitch × сосед), два идентичных JVM-прогона, guard-тесты с мутациями; принятые
`block`/`block_placement` фикстуры не меняются.

## A01 (Rust executor)

Владеет: `crates/beta-viewer/src/placement_runtime.rs`,
`crates/beta-viewer/src/edit_support.rs`, при необходимости
`crates/beta-core/src/block/edit.rs` (аддитивно), тесты,
`docs/handoffs/agy.md`.

Требования: побитовое совпадение metadata с C01; reject-кейсы отклоняются
атомарно; mesh/registry обновляются для затронутого блока; нет паники на
незагруженном соседе; существующие placement-тесты не ослабляются.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/block_orient_corpus.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_block_orient_corpus -v
cargo test --locked --offline -p beta-core -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-core -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
python3 tools/check.py
git diff --check
```

## Ограничения

Только metadata установки и локальное обновление сцены. Поведение блока после
установки (тики, дропы, взаимодействие) не заявляется.
