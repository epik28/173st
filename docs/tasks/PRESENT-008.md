# PRESENT-008 — F3 debug overlay (P4c)

## Цель и границы

Следующий срез серии PRESENT после PRESENT-007: отладочный экран F3.
Факты P4c закреплены в `docs/tasks/PRESENT-001.md`; эта карточка их реализует,
подтверждая байткодом закреплённого JAR.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- toggle по F3; показ ровно тех строк, их порядка, колонок (лев./прав.) и
  форматирования, которые подтверждены в P4c байткодом (`uq`), без выдуманных
  строк;
- значения берутся из реального состояния: fps, координаты игрока xyz
  (нативная точность формата), чанк, facing, биом (через принятый климат),
  block/sky light под игроком, локальный свет, время, memory, если эти строки
  есть в b1.7.3;
- значения, которые нельзя получить из текущей модели, помечаются явно и
  документируются, а не подменяются константами;
- тень текста, цвета и позиции как в нативном `uq`.

Вне границ: profiler-граф, pie chart, загрузка чанков горячими клавишами F3+A/B,
hitbox-режимы, другие экраны.

## C01/A01 (один исполнитель: audit + Rust)

Владеет: `tools/oracle/f3_p4c_audit.py` (или существующий oracle-стиль),
`tests/fixtures/f3_p4c/*`, `tests/python/test_f3_p4c_audit.py`, новый
`crates/beta-viewer/src/debug_overlay.rs`, аддитивные правки
`crates/beta-viewer/src/hud_overlay.rs` и `input.rs`, минимальная проводка в
`main.rs`/`frame.rs`, тесты, `docs/handoffs/agy.md`.

Требования:
1. C01: bytecode-derived таблицы (список строк, порядок, форматы, позиции,
   цвета) с точным int/f32/f64 порядком; guard-тесты с мутациями.
2. A01: сравнение raw bits с таблицами; toggle и приоритет клавиш; состояние
   выключено по умолчанию; невалидное состояние атомарно отклоняется.
3. Не ослаблять принятые фикстуры HUD/menu/inventory.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/f3_p4c_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_f3_p4c_audit -v
cargo test --locked --offline -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
git diff --check
```

## Ограничения

Экран проверяется численно (state и text bits), не пиксельно. Строки, значения
которых зависят от ещё не реализованных подсистем, честно документируются.
