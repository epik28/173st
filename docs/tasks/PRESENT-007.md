# PRESENT-007 — чат HUD (P4b): история, затухание и ввод

## Цель и границы

Следующий срез серии PRESENT после PRESENT-006: чат-оверлей HUD и строка ввода.
Факты P4b уже закреплены в `docs/tasks/PRESENT-001.md`; эта карточка их
реализует, подтверждая байткодом закреплённого JAR.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- отрисовка истории чата (bounded ring buffer, до 50 строк), перенос строк по
  нативной ширине 320, цвета `§0..§f` только для подтверждённых кодов, тень
  текста и порядок как в `uq` (GuiIngame);
- затухание: точные константы таймера из байткода (полная видимость 200 тиков,
  затем затухание), alpha как целое `int` до деления, без глобального
  повышения яркости;
- открытие по `T`, поле ввода (курсор, backspace, стрелки, home/end, paste),
  Enter отправляет и закрывает, Escape закрывает без отправки;
- отправленная строка добавляется в локальный лог как сообщение игрока;
  команды НЕ исполняются (нет серверной команды в этой сборке) — это явно
  документируется;
- ввод блокирует игровые клавиши, пока чат открыт (нативный приоритет).

Вне границ: команды, multiplayer-чат, достижения, F3 debug (P4c), pixel parity,
прокрутка истории, если её нет в b1.7.3.

## C01/A01 (один исполнитель: audit + Rust)

Владеет: `tools/oracle/chat_p4b_audit.py` (или существующий oracle-стиль),
`tests/fixtures/chat_p4b/*`, `tests/python/test_chat_p4b_audit.py`,
новый `crates/beta-viewer/src/chat.rs`, аддитивные правки
`crates/beta-viewer/src/hud_overlay.rs`, `crates/beta-viewer/src/input.rs`,
минимальная проводка в `crates/beta-viewer/src/main.rs`/`frame.rs`, тесты,
`docs/handoffs/agy.md`.

Требования:
1. C01: bytecode-derived таблицы (позиции строк, alpha по времени, ширина
   переноса, цвета) с точным f32/f64/int порядком; guard-тесты с мутациями.
2. A01: сравнение raw bits с таблицами; невалидные состояния атомарно
   отклоняются; кольцевой буфер ограничен; отсутствие паники на пустом вводе,
   длинной строке и не-ASCII (UTF-16 semantics как в JAR).
3. Не ослаблять и не менять принятые фикстуры HUD/menu/inventory.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/chat_p4b_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_chat_p4b_audit -v
cargo test --locked --offline -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
git diff --check
```

## Ограничения

Чат проверяется численно (state и vertex/text bits), не пиксельно. Шрифт
берётся из существующего принятого пути viewer. Сетевой чат и команды не
моделируются.
