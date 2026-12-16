# PRESENT-009 — HUD P4d follow-up: per-vertex alpha и проводка состояния

## Цель и границы

PRESENT-006-A01 реализовал и побитово проверил состояние HUD P4d (портал,
оттенок сна, popup имени предмета), но часть осталась непроведённой:
HUD-пайплайны без per-vertex alpha (портал рисуется только при alpha == 1.0),
`App` не хранит `SleepTimer` и источник popup, `dc.C` не сохраняется.
Эта карточка закрывает ровно эти пробелы.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- HUD-пайплайн с per-vertex RGBA alpha (32-байтная вершина `P4dVertex`
  загружается на GPU) без изменения принятых фиксированных пайплайнов;
- `App` хранит `SleepTimer`/`dc.C` и источник popup из реального состояния;
- оттенок сна и popup имени предмета рисуются в нативном порядке; портал
  интерполируется при `partial` и затухает плавно;
- все значения по-прежнему побитово сверяются с таблицами C01
  (`portal.tsv`, `damage.tsv`, `item_name.tsv`), без допусков.

Вне границ: pixel parity, модель игрока, шрифт, чат/F3, новые оверлеи.

## A01 (Rust executor)

Владеет: `crates/beta-viewer/src/hud_overlay.rs`, `init.rs`, `gpu.rs`,
`frame.rs` (минимально), `main.rs` (только поля `App` рядом с родственными и
их инициализация), тесты, `docs/handoffs/agy.md`.

Требования:
1. Не менять поведение существующих HUD-пайплайнов; новый пайплайн additive.
2. Raw-bits тесты на загрузку вершин, порядок draw и alpha-путь.
3. `cargo test -p beta-viewer --all-targets`, clippy `-D warnings`, fmt,
   `git diff --check`; audit/guard-тесты C01 остаются зелёными.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/hud_p4d_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_hud_p4d_audit -v
cargo test --locked --offline -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
git diff --check
```

## Ограничения

Численная проверка, не пиксельная. GPU-кадр в Xvfb может быть недоступен в
окружении агента; тогда это честно фиксируется в handoff.
