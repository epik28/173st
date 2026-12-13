# LIGHT-UPDATE-002-C01-EXT — выровненные парные кадры и выбор корневой причины

Статус: открыт. Владелец: codex. Зависит от: LIGHT-UPDATE-002-C01.
Родительская карточка: docs/tasks/LIGHT-UPDATE-002.md.
Приоритет: высокий (разблокирует A01/C02).

## Цель

Получить доказуемо одинаковую позу original/Rust, снять парные кадры и либо
локализовать чёрный артефакт с точной причиной, либо зафиксировать честное
«не воспроизведено» и передать A01 только подтверждённые расхождения света.

## База (не переделывать)

- 23 правки: full-cell light/ID parity, sampled drawing light 5750 клеток,
  dirty chunks 0 пропусков, native post-edit world читается Rust.
- Парные кадры уже есть, но не выровнены: Pos=[-8.5,66.62,-4.5],
  Rotation=[0,0], level.dat `bebd0470…9dbe`, viewport 854x480, gui 1.
- Конвенции yaw/pitch/FOV/высоты глаза сверены по байткоду `px.g`/`px.d` и
  совпадают с `Camera::forward`/main.rs: `glRotatef(yaw+180, 0,−1,0)` и
  `glRotatef(pitch, −1,0,0)` дают forward `(−sin yaw·cos pitch, −sin pitch,
  cos yaw·cos pitch)`; Rust с `camera.yaw = −yaw`, `camera.pitch = −pitch` даёт
  ту же формулу. FOV 70° с обеих сторон, высота глаза = `Pos.y`.
- Блокером является фактическая высота камеры после физики, а не конвенция:
  в `pose-pre-world/level.dat` записано `Pos.y=66.62`, `Motion.y=-0.0784`,
  `OnGround=1`, а `safe_spawn_near` вернул `[-9,64,-5]` (верх пола 64). Native
  клиент за несколько секунд падает на 1 блок до `Pos.y=65.62`; Rust камеру
  не симулирует и остаётся на 66.62. Эвристика по изображению (лучший перенос
  `dx≈−2 px, dy≈44 px`) согласуется с ошибкой в один блок, но не доказывает её.

## Работа

1. Поза и readback
   - Расширить `crates/beta-viewer/examples/light_replay_world_probe.rs` опцией
     `--surface X Z` (печатать верх колонки, id, eye y = top+1.62). Только
     диагностический пример, production-код не менять.
   - Расширить `tools/oracle/light_replay_pose_check.py` режимом `--standing`:
     `Pos=[safe_x+0.5, floor_top+1.62, safe_z+0.5]`, `Motion=[0,0,0]`,
     `OnGround=1`, `Rotation=[0,0]`; и режимом `--saved`, который не патчит
     Pos/Rotation (камера пользователя из level.dat: Pos
     (-2.0394,68.62,0.2291), Rotation (-449.3998,-64.3501)).
   - Расширить `tools/oracle/native_world_frame_capture.py` флагом
     `--debug-overlay`: после входа в мир послать XK_F3 (0xffc5), сохранить
     `world-debug.png`, вписать прочитанные x/y/z/yaw/pitch в pair-report.
     Опционально: Escape → Save and Quit и точное чтение записанного
     `level.dat` вместо ручного чтения overlay.

2. Парная съёмка
   - Добавить `--tag saved|standing` (или `--output-prefix`) в
     `tools/oracle/light_replay_frame_capture.py`, чтобы кадры разных поз не
     перезаписывали друг друга.
   - Снять original/Rust для pre и post на позе `saved`, затем на `standing`.

3. Метрика выравнивания (до сравнения света)
   - Расширить `tools/oracle/light_replay_pair_check.py`: world-only маска
     (исключить HUD снизу, руку справа-снизу, tutorial toast справа-сверху,
     crosshair), поиск только переноса ±16 px по edge-картам, запись best
     shift/NCC.
   - Приёмка: |dx|,|dy| <= 4 px и NCC >= 0.6 (порог фиксируется до прогона).
     Если не достигнуто — подобрать и задокументировать глобальный mapping
     yaw/pitch/FOV, а не подгонять маску под ответ.
   - После выравнивания построить diff-карту яркости и список Rust-only тёмных
     кластеров: luminance < 0.06 при площади >= 64 px, у которых
     соответствующий native регион не тёмный (> 0.12).

4. Выбор корневой причины
   - Если Rust-only кластер есть: определить его блок/грань по геометрии
     камеры, снять native/core/view light и вершину, применившую свет;
     классифицировать: значение света, синхронизация хранилищ, dirty/GPU,
     упаковка цвета или material/plant-in-block.
   - Если кластера нет ни на одной позе: записать «пользовательский кадр не
     воспроизведён; камера и build SHA отсутствуют», приложить все кадры и
     метрики, и предложить координатору закрыть C01 с этим ограничением,
     передав A01 подтверждённые расхождения: roof-hole, sparse,
     unloaded-column и queue semantics.

## Точные команды

```sh
# предусловие
python3 tools/oracle/light_replay_save_check.py

# верх колонки под позой
cargo run --locked --offline -p beta-viewer --example light_replay_world_probe -- \
  artifacts/light-replay/post-edit-world ../.local/minecraft/terrain.png --surface -9 -5

# сохранённая пользовательская поза
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_world_frame_capture.py \
  --world artifacts/viewer/world-select-1794414677062889324 \
  --output artifacts/light-replay/native-saved-pre --debug-overlay
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_world_frame_capture.py \
  --world artifacts/light-replay/post-edit-world \
  --output artifacts/light-replay/native-saved-post --debug-overlay
python3 tools/oracle/light_replay_frame_capture.py --tag saved \
  --pre-world artifacts/viewer/world-select-1794414677062889324 \
  --post-world artifacts/light-replay/post-edit-world

# пиновая поза «стоя на полу»
python3 tools/oracle/light_replay_pose_check.py --standing
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_world_frame_capture.py \
  --world artifacts/light-replay/pose-pre-world \
  --output artifacts/light-replay/native-pinned-pre --debug-overlay
env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_world_frame_capture.py \
  --world artifacts/light-replay/pose-post-world \
  --output artifacts/light-replay/native-pinned-post --debug-overlay
python3 tools/oracle/light_replay_frame_capture.py --tag pinned \
  --pre-world artifacts/light-replay/pose-pre-world \
  --post-world artifacts/light-replay/pose-post-world
python3 tools/oracle/light_replay_pair_check.py --tag saved
python3 tools/oracle/light_replay_pair_check.py --tag pinned

# регрессии
python3 -m unittest tests.python.test_light_replay_pose \
  tests.python.test_light_replay_frame \
  tests.python.test_light_replay_native_pair -v
python3 tools/check.py
```

## Владение файлами

- Codex: `tools/oracle/light_replay_pose_check.py`,
  `tools/oracle/native_world_frame_capture.py`,
  `tools/oracle/light_replay_frame_capture.py`,
  `tools/oracle/light_replay_pair_check.py`,
  `crates/beta-viewer/examples/light_replay_world_probe.rs` (только пример),
  `tests/python/test_light_replay_*.py`, `tests/fixtures/light_replay/*`,
  `docs/handoffs/codex.md`, `docs/tasks/status/codex.json`, эта карточка.
- Не трогать: `crates/beta-core/src/block.rs` и production-путь
  `crates/beta-viewer/src/main.rs` (это A01), чужие worktree/refs/status,
  оригинальный мир и JAR.

## Приёмка

- F3/level.dat readback: фактическая поза native отличается от пинованной не
  более чем на 0.02 блока по каждой оси и 0.1° по yaw/pitch.
- Pair report для `saved` и `pinned` содержит: позу readback, маски, best
  shift/NCC, пороги, все SHA кадров/мира/JAR.
- Или найден Rust-only тёмный кластер и для него указаны точная клетка/грань,
  native/core/view light и причина; или явно записано, что кластера нет.
- Новые unittest проходят; `tools/check.py` проходит; оригинальные мир/JAR не
  изменены; все артефакты только в ignored `artifacts/`.

## Ограничения

- Одна сцена и две позы; пользовательская камера момента артефакта неизвестна.
- HUD/рука/toast исключаются маской; pixel-perfect color parity не
  заявляется, только выравнивание и отсутствие Rust-only чёрных областей.
- GPU-публикация проверяется только через итоговый кадр, не через снимок
  буфера.

---

# Приложение: контракт LIGHT-UPDATE-002-A01

Владелец: Rust executor. Зависит от: LIGHT-UPDATE-002-C01 (после C01-EXT).
Карточка: `docs/tasks/LIGHT-UPDATE-002.md`.

## Обязательное поведение

- Очередь: LIFO (`fd.j` снимает с конца), до 499 регионов за вызов, повторные
  вызовы до пустой очереди; слияние с пятью последними регионами того же типа
  по правилу union-volume-growth <= 2 (Java int wrapping), как в
  `crates/beta-core/src/light_queue_model.rs`.
- При изменении блока ставить точечные регионы по 6 направлениям через
  `st.a`-семантику: только если ожидаемое значение отличается от текущего.
- Перед обработкой колонки проверять доступность 3x3 чанков; при отказе
  пропускать всю колонку, не затирая сохранённый свет.
- Sky и block light распространять в том же проходе с нативными правилами
  attenuation/opacity; direct-sky отдельно от block-light.
- `RelightResult.light_updates` содержит каждую изменённую клетку; view-store
  обновляется только из него; `unloaded_neighbors` не выбрасывать.
- Любая ошибка (QueueLimitExceeded, InvalidMaterial, Scene) оставляет
  BlockScene, view-store и GPU-набор без частичных изменений.

## Приёмка (все пункты обязательны)

```sh
python3 tools/oracle/light_queue_model_check.py
python3 tools/oracle/light_queue_trace_check.py
python3 tools/oracle/light_roof_hole_check.py        # 0 mismatches, обе фазы
python3 tools/oracle/light_sparse_check.py           # 0 mismatches
python3 tools/oracle/light_roof_integrated_check.py  # 0 mismatches, queue_match
python3 tools/oracle/light_replay_check.py           # 23 правки
python3 tools/oracle/light_replay_sample_check.py    # 5750 samples
python3 tools/oracle/light_replay_dirty_check.py     # 0 пропущенных чанков
cargo run --locked --offline -p beta-core --example light_snapshot_probe \
  < tests/fixtures/light_material/native_edits_settled_v1.tsv   # 0 light mismatches
cargo test --locked --offline -p beta-core
cargo test --locked --offline -p beta-viewer --all-targets
python3 tools/check.py
cargo run --locked --offline --release -p beta-core --example relight_bench
```

Плюс прежние LIGHT-001/LIGHT-UPDATE-001 фикстуры без ослабления.

## Производительность

Числа согласовать до оценки: p50 на 23 закреплённых правках и на roof-hole не
хуже согласованного потолка (предложение: p50 <= 4 ms, p99 <= 10 ms на
референсной машине при текущей базе ~0.64 ms), память ограничена
`MAX_RELIGHT_CELLS`. Полный rebuild допустим только как диагностика.

## Запрещено

Глобальное повышение яркости, sky=15, отключение затемнения, обнуление света
сцены, ослабление или удаление roof/sparse/replay фикстур, закрытие C02 по
одному сценарию.
