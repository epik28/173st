# PRESENT-012 — Video Settings и Controls sub-screens

## Цель и границы

В `client.rs:396-402` кнопки `Video` и `Controls` экрана опций — заглушки
(«Video Settings is not implemented» / «Controls is not implemented»), хотя
`options_screen.rs` уже раскладывает виджеты 101/100 по нативной геометрии.
Нужны сами подэкраны.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- C01: native audit подэкранов Video Settings и Controls из `co` (точные
  классы подтвердить javap): список опций, порядок, типы виджетов, координаты,
  подписи, поведение кнопок Done/Reset, какие значения пишутся в options.txt;
- A01: реализация обоих экранов, навигация Options → Video/Controls → Done →
  Options, отображение и изменение значений через существующий
  `GameSettings`/`Setting`;
- только те настройки, для которых уже есть runtime-поле, реально применяются;
  остальные честно сохраняются в options.txt и документируются как stored-only;
- Controls: нативный список привязок + reset to defaults; remap только если
  существующая структура input это поддерживает без переделки.

Вне границ: новые игровые подсистемы под настройки, pixel parity, звук.

## C01 (oracle)

Владеет: `tools/oracle/video_controls_audit.py`, `tests/fixtures/video_controls/*`,
`tests/python/test_video_controls_audit.py`, `docs/handoffs/codex.md`.

Требования: bytecode evidence классов и методов, точные координаты/порядок,
ресурсные хеши, guard-тесты с мутациями; существующий `client_ui` корпус не
меняется.

## A01 (Rust executor)

Владеет: `crates/beta-viewer/src/options_screen.rs`,
`crates/beta-viewer/src/settings.rs` (аддитивно), `crates/beta-viewer/src/client.rs`
(минимально), новые `video_settings_screen.rs`/`controls_screen.rs`, `menu/`
layout только аддитивно, тесты, `docs/handoffs/agy.md`.

Требования: layout и действия по C01 без ослаблений; значения валидируются,
невалидные атомарно отклоняются; options.txt пишется только подтверждёнными
полями; существующие экраны не регрессируют; `client.rs`/`main.rs` минимально.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/video_controls_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_video_controls_audit -v
cargo test --locked --offline -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
python3 tools/check.py
git diff --check
```

## Ограничения

Численная проверка layout/действий, не пиксельная. Stored-only настройки явно
перечисляются в handoff.
