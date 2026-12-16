# REDSTONE-RENDER-002 — wire-маски, culling и проводка redstone-моделей

## Цель и границы

REDSTONE-RENDER-001-A01 дал native-captured геометрию redstone-блоков, а
BLOCK-REGISTRY-003 подключил только chest 54 и moving piston 36. Wire 55 (нужен
neighbour-context соединений), lever 69, button 77, repeater 93/94, pistons
29/33 и head 34 остались явными `Unsupported` с причинами. Нужно расширить
доказанные состояния и подключить их в реестр.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- wire 55: нативная маска соединений по соседям (все достижимые маски),
  геометрия и culling против соседей;
- lever 69, button 77, repeater 93/94, pistons 29/33/34/36 и head 34 —
  только состояния, которые можно закрепить native-корпусом;
- neighbour-dependent culling стандартного куба для redstone-моделей;
- проводка доказанных состояний в `block_registry` с metadata-доменами;
- `Unsupported` остаётся только там, где корпус не доказал состояние.

Вне границ: redstone-динамика/симуляция, питание, обновления, звук, item-иконки,
pixel parity.

## C01 (Codex / oracle)

Владеет: `tools/oracle/src/RedstoneRenderOracle.java` (аддитивные сцены),
`tests/fixtures/redstone_render_002/*`, `tools/oracle/redstone_render_corpus.py`
(аддитивный), `tests/python/test_redstone_render_002_corpus.py`, handoff/status.

Требования: сцены с соседями (провод-провод, провод-блок, левер/кнопка на
стене/полу/потолке, repeater/piston направления), полные vertex-записи, два
идентичных JVM-прогона, не менять корпус `redstone_render`.

## A01 (Rust executor)

Владеет: `crates/beta-view/src/redstone.rs` (аддитивно),
`crates/beta-view/src/view/block_registry.rs` (metadata-домены и маршруты),
`crates/beta-view/src/view/scene.rs` (только контекст соседей для redstone),
тесты, `docs/handoffs/agy.md`.

Требования: побитовое совпадение с C01-корпусом; маска соединений вычисляется
из соседей в детерминированном порядке; culling проверен на граничных сценах;
реестр не теряет уже принятые маршруты (chest 54, piston 36); invalid metadata
атомарно `Unsupported`; нет паники на неполном окружении (незагруженный сосед
трактуется как воздух, это документируется).

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/redstone_render_corpus.py --v2
python3 -m unittest tests.python.test_redstone_render_002_corpus -v
cargo test --locked --offline -p beta-view -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-view -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
python3 tools/check.py
git diff --check
```

## Ограничения

Только геометрия и атрибуты вершин, без GPU/pixel parity и без динамики
redstone. Coverage заявляется ровно по закреплённым сценам C01.
