# PRESENT-011 — чат на RGBA-пайплайне: per-line fade и фон поля ввода

## Цель и границы

PRESENT-007 реализовал чат численно (211 fade / 20 layout / 13 blink / 16 color /
256 font / 14 wrap строк) и рисует текст через старый `hud_cube` pipeline (RGB).
PRESENT-009 добавил аддитивный P4d RGBA-пайплайн (32-байтная вершина, нативный
blend). Нужно провести чат через него, чтобы per-line fade alpha и фоновые
прямоугольники поля ввода стали реальным кадром, а не только моделью.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- текст истории и строки ввода через P4d RGBA-вершины с точной per-line
  alpha из уже принятых C01-таблиц;
- фоновые прямоугольники (история/поле ввода), ровно те, что подтверждены
  байткодом C01, с точными цветами и порядком;
- сохранение существующей численной модели и её raw-bits тестов без изменений;
- новый тест: вершины GPU-пути побитово равны модели.

Вне границ: новый native audit (таблицы уже закреплены), pixel parity,
команды, прокрутка, шрифты.

## A01 (Rust executor)

Владеет: `crates/beta-viewer/src/chat.rs`,
`crates/beta-viewer/src/frame.rs` (минимальная замена draw-пути),
`crates/beta-viewer/src/hud_overlay.rs` (только аддитивные хелперы, если нужны),
тесты, `docs/handoffs/agy.md`.

Требования:
1. Не менять принятые фикстуры и порядок строк из PRESENT-007.
2. Alpha — целочисленный путь натива; не вводить глобальное повышение яркости.
3. Пустой ввод, длинная строка и не-ASCII не паникуют.
4. `cargo test -p beta-viewer --all-targets`, clippy `-D warnings`, fmt,
   `git diff --check`; `python3 -m unittest tests.python.test_chat_p4b_audit -v`
   остаётся зелёным.

## C02 — приёмка (координатор)

```bash
python3 -m unittest tests.python.test_chat_p4b_audit -v
cargo test --locked --offline -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
git diff --check
```

## Ограничения

Численная проверка вершин, не пиксельная. GPU-кадр может быть недоступен в
окружении агента; тогда это честно фиксируется.
