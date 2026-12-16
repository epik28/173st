# PRESENT-010 — dispenser GUI (`gq`) и открытие из redstone

## Цель и границы

PRESENT-005 закрепил, что у диспенсера есть свой контейнерный экран (`gq`),
9-слотовое хранилище `dispenser_items` в redstone-runtime и текстура
`/gui/trap.png`, но экран отсутствует: redstone-click path не открывает GUI,
адаптера и атласа нет. Эта карточка закрывает этот срез.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- C01: native audit `gq` (и `cd`-контейнера диспенсера): точная геометрия
  панели, слоты 3×3 + player inventory/hotbar, заголовок, `/gui/trap.png`,
  поведение открытия/закрытия и возврата cursor stack;
- A01: реализация `dispenser_screen.rs` по принятому container-паттерну,
  загрузка `/gui/trap.png` в items-атлас, маршрутизация открытия из
  dispenser-use/redstone-click, перемещение стеков между инвентарём игрока и
  9 слотами диспенсера в памяти, закрытие возвращает cursor stack;
- только in-memory: сохранение мира и исходное сохранение не меняются.

Вне границ: dropper/hopper/double chest, персистентность контейнеров,
сетевые окна, достижения, pixel parity, выбрасывание предметов диспенсером.

## C01 (Codex / oracle)

Владеет: `tools/oracle/dispenser_gui_audit.py`, `tests/fixtures/dispenser_gui/*`,
`tests/python/test_dispenser_gui_audit.py`, handoff/status.

Требования: bytecode evidence класса `gq`/`cd`, точные координаты слотов,
ресурсные хеши, guard-тесты с мутациями; существующие `inventory_ui`/`chest`
фикстуры не меняются.

## A01 (Rust executor)

Владеет: `crates/beta-viewer/src/dispenser_screen.rs` (новый),
`crates/beta-viewer/src/redstone_runtime.rs` (минимально),
`crates/beta-viewer/src/main.rs` (минимальная маршрутизация), `atlas.rs`/
`items`-атлас (аддитивно), тесты, `docs/handoffs/agy.md`.

Требования: layout и поведение по C01 без ослаблений; invalid slot/stack
атомарно отклоняются; закрытие всегда возвращает cursor stack в инвентарь или
явно отклоняется, если места нет; существующие экраны (inventory, chest,
crafting, furnace) не регрессируют; `main.rs` правится минимально, потому что
это общий hotspot.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/dispenser_gui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_dispenser_gui_audit -v
cargo test --locked --offline -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
python3 tools/check.py
git diff --check
```

## Ограничения

Численная проверка layout/состояний, не пиксельная. Контейнеры остаются
in-memory; взаимодействие с реальным сохранением мира не заявляется.
