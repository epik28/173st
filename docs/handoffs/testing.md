# Инструкция отделу тестирования — 173st (Beta 1.7.3 на Rust)

Документ передаётся после полного билда. Он описывает, что уже сделано, что именно
проверить и какие ограничения не разрешено выдавать за успех. Источник истины —
закреплённый клиент Beta 1.7.3 (`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`),
очередь `docs/tasks/queue.json` и карточки в `docs/tasks/`. Ответы по-русски.

## 1. Состояние билда (последняя интеграция 2026-12-13)

- Интеграционная ревизия: `main` и `codex/verification` на `8074a77`.
- `cargo build --workspace --all-targets --locked --offline` → **PASS**.
- `python3 tools/check.py` → **PASS**: 454 Python-тестов (opt-in skip отмечаются
  отдельно), `cargo fmt`, `cargo check`, `cargo clippy -D warnings`, all-target и
  doc tests.
- `git diff --check` → PASS.

`tools/check.py` НЕ заменяет strict parity: группы запускаются отдельно.
Ранее подтверждённые группы с нулевым `mismatch_count`: `rng`, `rng-extended`,
`chunk`, `nbt`, `math`, `java`, `geometry`, `color`, `light`, `movement`,
`fluid`, `block`, `items`, `water-tick`, `water-schedule`, `fluids-tick`,
`crafting`, `worldgen`, `entities`, `entities-render`, `furnace`, `durability`,
`ticks-queue`/`ticks-random` (native-сторона). Группы `region`, `view`,
`world` и `save` в окружении без локального манифеста исходного мира дают
**`error`** с причиной `source size/hash mismatch` / `local source manifest is
missing` — это защитный хеш локального мира или отсутствующий ignored-файл,
а не дефект кода. Повторять после обновления локального baseline пользователя;
выдавать за `pass` запрещено.

Оценка готовности после принятой интеграции — **≈55%**; часть принятых пакетов
(SAVE/TICKS/POPULATE/SUBT) ещё не переоценена, поэтому фактическая цифра может
быть чуть выше после следующей переоценки.

## 2. Что сделано к моменту передачи

- Полный рабочий срез клиента: чтение Beta NBT/McRegion, меню и выбор сохранения,
  рендер 5×5 чанков, управление, ограниченные взаимодействия с блоками, инвентарь,
  крафт, часть выживания, свет и вода.
- **Новое в этой интеграции:** CRAFTS-001 — все 151 нативный рецепт с корректным
  порядком и wildcard; FLUIDS-001 — bounded физика воды и лавы в core и viewer
  (20 Hz, delay 5/30, due-порядок, атомарность, dirty chunks); WORLDGEN-001 —
  30 чанков базовой генерации байт-в-байт (core); ENTITIES-001 — 64 решения
  мобов (core). Viewer-интеграции у worldgen и мобов пока нет.
- Оценка готовности после принятой интеграции — ≈55%.
- `LIGHT-UPDATE-002-C01`: нативный replay 23 правок, 0 расхождений block/sky-light и
  ID на всех 294912 клетках каждого шага; отдельно зафиксированное расхождение
  metadata bit8 листвы (native lifecycle не реализован).
- Добавлены проверки sampled drawing light (5750 клеток), полноты dirty-чанков,
  нативный post-edit мир, записанный оригинальным `qj`/NBT, и восстановление
  `Player.Rotation` из сохранения.
- Сняты парные кадры оригинала и Rust на disposable-копиях с общей позой. **Они не
  выровнены по ракурсу** и не являются pixel-parity.

## 2a. Логи для отладки

Viewer пишет структурированные строки `[+<мс> <УРОВЕНЬ> <target>] <сообщение>`
в stderr; время — с момента запуска процесса. Управление:

```sh
BETA_LOG=off|error|warn|info|debug|trace     # по умолчанию info
BETA_LOG_FILE=/path/to/viewer.log             # дополнительная копия в файл
```

Целевые трассы включаются отдельно и теперь тоже идут через логгер:
`BETA_TRACE_EDIT_TIMING=1` (уровень `debug`, target `viewer.edit`) и
`BETA_TRACE_LIGHT_EDITS=1` (уровень `trace`, target `viewer.light`).
Пример: `BETA_LOG=trace BETA_TRACE_LIGHT_EDITS=1 ... cargo run --locked --offline -p beta-viewer`.

Основные targets: `viewer.main` (старт/выход/фатальные ошибки), `viewer.saved`
(предупреждения по сохранению), `viewer.scene` (чанки и вершины), `viewer.start`
(позиция и поворот игрока), `viewer.fluid` (транскрипты и ошибки тиков),
`viewer.edit`, `viewer.light`, `viewer.grass`, `viewer.init`.

## 3. Что проверить (порядок)

1. **Билд:** повторить команды раздела 1 в чистом worktree. Любой fail — блокер.
2. **Python-тесты:** `python3 tools/check.py`. Обратить внимание на opt-in skips —
   это 18 тестов, требующих live-оракул; пропуск не равен прохождению.
3. **Strict parity** (каждая группа отдельно, все должны быть `pass`):
   `rng`, `rng-extended`, `chunk`, `nbt`, `region`, `world`, `view`, `math`, `java`,
   `geometry`, `color`, `light`, `movement`, `fluid`, `block`, `items`,
   `water-tick`, `water-schedule`. Полный список: `python3 tools/parity/run.py list`.
   Для `block` действия остаются `not_implemented` — это ожидаемо и не success.
4. **GUI smoke:** `env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 854x480x24'
   python3 tools/viewer_smoke.py --binary target/debug/beta-viewer --enter-world`.
   Ожидается не-чёрный кадр и корректный переход меню → мир.
5. **Read-only инвариант:** исходный мир пользователя и Prism-инстанс не должны
   меняться. Все прогоны — только на disposable-копиях в игнорируемом `artifacts/`.

## 4. Ограничения, которые нельзя выдавать за пройденное

- Нет полной генерации мира/потоковой загрузки, полного сохранения изменений,
  всех блоков/сущностей, полного поведения жидкостей и погоды, звука и сети.
- Нет pixel-паритета; пользовательский дефект чёрной тени не воспроизведён и не
  исключён. Нет захвата GPU-буферов, вершинного света и image height-map.
- `block --strict` проверяет только ray targeting; native action parity не заявляется.
- Отдельные live-группы требуют настроенного `config/local.toml` и доступных JAR;
  отсутствие обязательных prerequisites — `skip`/`error`, но не `pass`.

## 5. Формат отчёта тестировщика

Сначала результат, затем: команда, код выхода, SHA коммита, что именно доказано,
что осталось открытым. Статусы строго разделять: `pass`, `fail`, `skip`, `error`,
`not_implemented`. Никаких «почти прошло» и повышений процента готовности за тесты.
