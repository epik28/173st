# PRESENT-006 — HUD-оверлеи: портал, оттенок урона, имя предмета

## Цель и границы

Следующий срез серии PRESENT после PRESENT-004 (виньетка/pumpkin blur):
нативные полноэкранные и near-screen оверлеи HUD, факты о которых уже
закреплены в `docs/tasks/PRESENT-001.md` (P4d).

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах (ровно P4d):
- портал (`uq.b(FII)V`, offsets 1293..1429): текстура террейна блока `bf` (90),
  `f' = f<1 ? f*f*f*0.8+0.2 : f`, обычный alpha blend, `dc.B/dc.C`;
- оттенок урона/сна (1032..1132): `dc.P() > 0`, `alpha = 220*clamp(...)`, цвет
  `(alpha<<24)|1052704`, полноэкранный rect;
- всплывающее имя предмета (`uq.a(IIIF)V`, 1430..1521): по слоту hotbar,
  `RenderItem` рисует стек и имя с анимацией масштаба.
Вне границ: чат (P4b), F3 debug (P4c), достижения, звук, pixel parity.

## C01/A01 (Codex / Rust executor)

Владеет C01: `tools/oracle/hud_p4d_audit.py`, `tests/fixtures/hud_p4d/*`,
`tests/python/test_hud_p4d_audit.py`, handoff/status. Захват: bytecode evidence
для трёх методов (порядок инструкций, константы, blend, UV), ресурсы, и
bytecode-derived таблицы (portal alpha по f, damage alpha по health, item-name
позиция/масштаб по времени) с точным f32/f64 порядком. Никакой JVM-исполняемой
точки входа у приватных методов нет — это bytecode-derived, а не native run,
и так и записывается.

A01 владеет: `crates/beta-viewer/src/hud_overlay.rs` (аддитивно: portal/damage/
item-name state и vertices), `crates/beta-viewer/src/frame.rs` (минимальная
проводка отрисовки в нативном порядке), тесты, handoff/status. `main.rs` не
трогать (владелец другой пакет). Требования: сравнение raw bits с C01-таблицами,
невалидные значения атомарно отклоняются, отсутствие глобального повышения
яркости.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/hud_p4d_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
python3 -m unittest tests.python.test_hud_p4d_audit -v
cargo test --locked --offline -p beta-viewer --all-targets
python3 tools/check.py
git diff --check
```

## Ограничения

Оверлеи проверяются численно (state и vertex bits), не пиксельно. Нет модели
игрока, шрифта, чата и F3. Нативные таблицы bytecode-derived, не исполнение JVM.
