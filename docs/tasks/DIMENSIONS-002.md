# DIMENSIONS-002 — погода/время и портал в viewer

## Цель и границы

Подключить принятые модели измерений к живому циклу viewer: тик мирового времени
и погоды, влияние на небо/яркость, отрисовка блока портала (90) и контакт игрока с
порталом (накопление и звуки как события без перехода между мирами).

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- `beta_core::weather::WeatherState` уже нативно проверен; здесь только его
  подключение к 20 Hz циклу viewer из `WorldMetadata` (raining/thundering и
  таймеры), без изменения `weather.rs` и его фикстур.
- Мировое время: инкремент `world_time` за игровой тик и использование
  `celestial_angle`/`sky_subtraction` из принятого `light.rs` для скалярного
  затемнения неба. Точный рендер неба не заявляется.
- Отрисовка блока портала: translucent-проход по нативным границам `ak.a(xp,III)`
  (тонкая плита 0.125..0.875 по оси), текстура `/terrain.png` из JAR, UV по
  нативному рендеру `cv.b` (снять оракулом или использовать уже принятую
  terrain-разметку; если UV не доказан — ограничиться плоским цветом и честно
  это записать).
- Контакт с порталом: накопление `timeInPortal` (`+0.0125` за тик, спад `-0.05`,
  кламп 0), звуки `portal.trigger`/`portal.travel` как события в лог, без смены
  измерения.

Вне границ: переход между измерениями, генерация Незера, сохранение DIM-1,
портал в меню, multiplayer.

## C01 — нативный оракул (Codex)

Владеет: `tools/oracle/src/PortalRenderOracle.java` (или расширение
существующего `FluidOracle`-стиля), `tests/fixtures/dimensions_portal/*`,
`tests/python/test_dimensions_portal_corpus.py`, своим status/handoff.
Захват: для блока 90 при фиксированной сцене (одиночный портал по X и по Z,
ряд из нескольких порталов) снять нативные `ak.a(xp,III)` bounds и UV/цвет
вершин через `cv`-рендер (как FLUID-001 делает для воды) либо, если рендер
недоступен без GL, зафиксировать bounds и текстуру/индексы по байткоду с явной
пометкой. Два независимых JVM-прогона байт-идентичны.

## A01 — Rust viewer (Rust executor)

Владеет: `crates/beta-viewer/src/weather_runtime.rs` (новый),
`crates/beta-viewer/src/portal_runtime.rs` (новый),
`crates/beta-viewer/src/main.rs`, `crates/beta-view/src/portal.rs` (новая
геометрия), `crates/beta-view/src/lib.rs` (аддитивно), тесты в них, handoff/status.
Требования: погода и время тикают в цикле; `sky_subtraction` используется для
затемнения; портал рисуется в отдельном translucent-проходе после воды; контакт
считает `timeInPortal`, звуки логируются; ошибки атомарны; только disposable
in-memory состояние, без записи в сохранение.

## C02 — приёмка (Codex)

`cargo test -p beta-viewer --all-targets`, `cargo test -p beta-view`,
`python3 tools/check.py`, `cargo clippy -p beta-viewer --all-targets -- -D warnings`,
Xvfb smoke (не pixel parity). Проверить точный SHA исполнителя, diff, чистоту
worktree, неизменность JAR и исходного мира.

## Ограничения

Не заявляется: переход измерений, рендер неба/облаков/дождя пиксельно, свет
портала (block light 11) как динамическое обновление, сохранение состояния,
multiplayer и серверный JAR. Погода проверяется как состояние и скалярное
затемнение, а не как визуальные частицы дождя.
