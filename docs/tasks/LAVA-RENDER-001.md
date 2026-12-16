# LAVA-RENDER-001 — геометрия лавы Beta 1.7.3

## Цель и границы

FLUID-001 закрепил геометрию воды (ID 8/9). Лава (10/11) не поддержана, хотя её
тики уже нативно проверены FLUIDS-001. Нужна нативная геометрия лавы и её
подключение к fluid-мешу viewer.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах: `cv.b(uu,III)` для ID 10/11 при различных уровнях (meta 0..15),
соседях и границах блоков; сырые вершины Tessellator. Вне границ: анимация
текстуры (уже реализована PRESENT-001), свет, звук, физика.

## C01 — нативный oracle (Codex)

Владеет: `tools/oracle/src/LavaOracle.java`, `tests/fixtures/lava_render/*`,
`tests/python/test_lava_render_corpus.py`, handoff/status.
Модель — принятый FluidOracle: синтетический мир, реальный `cv.b`, захват `nw.g`.
Те же сцены, что для воды (44 сцены), плюс лава в Незере (dimension -1).
Два идентичных JVM-прогона; JAR/class hashes; строгий парсер с мутациями.

## A01 — Rust (Rust executor)

Владеет: `crates/beta-view/src/fluid.rs` (аддитивно ID 10/11),
`crates/beta-viewer/src/fluids-a01`… нет: `crates/beta-viewer/src/mesh_cache.rs`
(если нужно подключение), тесты, handoff/status.
Требование: побитовая сверка вершин с C01; неподдержанное состояние — явная
ошибка. Не менять принятые water-фикстуры и FLUID-001-контракт.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/lava_render_corpus.py
python3 -m unittest tests.python.test_lava_render_corpus -v
cargo test --locked --offline -p beta-view -p beta-viewer --all-targets
python3 tools/parity/run.py fluid --strict
python3 tools/check.py
```

## Ограничения

Только геометрия (позиции/UV/цвет), без pixel parity; lava movement/drop вне scope.
