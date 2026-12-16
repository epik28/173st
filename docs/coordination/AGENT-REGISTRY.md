# Реестр и правила координации агентов

Координатор — роль `codex` в worktree `codex/`, ветка `codex/verification`.
Все задачи выдаются через машиночитаемую очередь `docs/tasks/queue.json` и
карточки `docs/tasks/*.md`. Настоящий документ — схема управления, а не карточка.

## Бюджет и иерархия

- Максимум **100 живых агентов** одновременно на проект. Считаются все агенты,
  включая дочерние. Координатор ведёт счёт и не выдаёт 101-го.
- Агент первого уровня получает: карточку, отдельный worktree и ветку, список
  разрешённых файлов, точные команды проверок, criterion приёмки и лимит потомков.
- Дочерние агенты могут делегировать дальше только в пределах своего лимита и
  общего пула. Каждый дочерний агент получает непересекающуюся область файлов.
- Ни один агент не редактирует чужой worktree, чужой status/handoff, общую очередь
  или общие fixtures без явного разрешения координатора.

## Формат постановки задачи агенту (обязательный)

Чтобы агент не тратил время на разведку, его промпт обязан содержать:

1. **Точный маршрут**: worktree/ветка, карточка и 3–6 конкретных файлов для
   чтения в нужном порядке. Широкий поиск по репозиторию запрещён, кроме
   явно названных мест.
2. **Границы владения**: список файлов, которые можно менять, и список общих
   hotspot'ов, которые трогать нельзя или можно только минимально.
3. **Готовые факты**: уже принятые SHA фикстур, классы, номера строк, API и
   команды. Агент не переоткрывает то, что уже доказано.
4. **Готовые команды проверок** и ожидаемые статусы; агент не изобретает свой
   набор проверок и не запускает полный `tools/check.py`, если это не указано.
5. **Формат сдачи**: коммит в своей ветке, handoff с SHA/командами/ограничениями,
   отчёт по-русски. Неизвестное фиксируется как ограничение, а не исследуется
   бесконечно.

Карточка должна быть самодостаточной: если для работы нужен новый факт, он
входит в карточку заранее, а не ищется агентом по всему репозиторию.

## worktree и ветки

- Каждый исполнитель работает в отдельном worktree с веткой `agents/<task-id>`.
- Общие Git-объекты лежат в `.repo.git/`; удалять или перемещать его запрещено.
- `main` обновляет только координатор после приёмки конкретного SHA.
- Перед выдачей карточки координатор проверяет, что worktree чистый и сессия
  свободна либо явно принадлежит этой задаче.

## Жизненный цикл задачи

1. Координатор формулирует наблюдаемое расхождение и минимальный воспроизводимый
   случай. Для C01-карточек сначала фиксируется native-эталон, затем Rust.
2. Создаётся контракт: входы/выходы, точные проверки, владение файлами, ограничения.
3. Исполнитель делает коммит в своей ветке и сообщает SHA + фактические результаты.
4. Координатор читает diff этого SHA, прогоняет проверки и либо принимает, либо
   возвращает конкретный repro через `blocked` и handoff.
5. Приёмка → интеграция в `main` → обновление общего прогресса. Только после этого
   может измениться процент готовности.

## Главное правило — сохранение поведения оригинала

- Эталон — закреплённый клиент Beta 1.7.3 (`af1fa04b…`). Oracle вызывает настоящие
  native-методы, а не копирует их формулу.
- Нельзя ослаблять fixtures, сравнение или подменять ожидаемые результаты под Rust.
  Любой failing case сохраняется как evidence.
- Статусы различаются строго: `pass`, `fail`, `skip`, `error`, `not_implemented`.
  Отсутствие JAR/probe/GUI — не успех.
- Оптимизации допустимы только при сохранении наблюдаемого состояния и вида.
- Не добавлять механики из более поздних версий Minecraft без явного запроса.

## Активные назначения

| Агент | Задача | Worktree / ветка | Область |
| --- | --- | --- | --- |
| coordinator | полный билд, очередь, приёмка, handoff тестировщикам | `codex/` · `codex/verification` | общие контракты, статусы, `main` |
| executor | CRAFTS-001-C01 — нативный oracle рецептов (**принят** как `8a499b9`) | `crafts-c01-oracle/` · `agents/crafts-c01-oracle` | `tools/oracle/src/RecipeRegistryOracle.java`, `tools/oracle/crafting_registry_check.py`, `tests/fixtures/crafting_registry/*`, `tests/python/test_crafting_registry.py` |
| executor | CRAFTS-001-A01 — все 151 рецепт в Rust (**принят** как `d205702`) | `crafts-a01/` · `agents/crafts-a01` | `crates/beta-core/src/crafting.rs`, `items.rs`, viewer crafting screens, `examples/crafting_registry_probe.rs` |
| executor | CRAFTS-001-C02 — строгий parity крафтов (**принят**: `crafting --strict` PASS, 369 тестов) | `crafts-c02/` · `agents/crafts-c02` | `tools/parity/crafting_run.py`, `crafting_review.py`, `tools/parity/run.py`, `tests/python/test_crafting_runner.py` |
| executor | FLUIDS-001-A02 — fluid runtime в viewer | `fluids-a02/` · `agents/fluids-a02` | `crates/beta-viewer/src/fluid_runtime.rs`, minimal `main.rs`, viewer tests |
| executor | WORLDGEN-001-A01 — шум и террейн в Rust (**принят**: 30/30 кейсов, `worldgen --strict` PASS) | `worldgen-a01/` · `agents/worldgen-a01` | `crates/beta-core/src/noise.rs`, `worldgen.rs`, `examples/worldgen_probe.rs` |
| executor | FLUIDS-001-A01 — тики жидкостей в Rust (**принят**: `fluids-tick --strict` PASS, 45 сцен / 47 шагов) | `fluids-a01/` · `agents/fluids-a01` | `crates/beta-core/src/fluids.rs`, `examples/fluids_tick_probe.rs` |
| executor | FLUIDS-001-C01 — нативный oracle тиков жидкостей (**принят** как `d176967`) | `fluids-c01/` · `agents/fluids-c01` | `tools/oracle/src/FluidsTickOracle.java`, `tools/oracle/fluids_tick_corpus.py`, `tests/fixtures/fluids_tick/*`, `tools/parity/fluids_tick_*`, `tools/parity/run.py` |
| executor | WORLDGEN-001-C01 — нативный oracle террейна (**принят** как `80b6899`) | `worldgen-c01/` · `agents/worldgen-c01` | `tools/oracle/src/WorldGenOracle.java`, `tools/oracle/worldgen_corpus.py`, `tests/fixtures/worldgen/*`, `tools/parity/worldgen_*`, `tools/parity/run.py` |
| executor | ENTITIES-001-C01 — нативный oracle мобов (**принят** как `f06e240`) | `entities-c01/` · `agents/entities-c01` | `tools/oracle/src/EntityMobOracle.java`, `tools/oracle/entities_corpus.py`, `tests/fixtures/entities/*`, `tools/parity/entities_*`, `tools/parity/run.py` |
| executor | ENTITIES-001-A01 — decision-модели мобов в Rust (**принят**: 64/64 кейсов, `entities --strict` PASS) | `entities-a01/` · `agents/entities-a01` | `crates/beta-core/src/entities.rs` (registry/entity/mob/path/spawn/mob_drop), `examples/entities_probe.rs` |

## Перезапуск 2026-12-13

После исчерпания лимита бесплатного использования субагенты перезапущены координатором:
POPULATE-001-C01 (исполнитель, `populate-c01/`), SURVIVAL-001-C01 (исполнитель,
`survival-c01/`) и разведка SAVE-001, TICKS-001, ENTITIES-002, MENU-PARITY-001,
LIGHT-UPDATE-002. Все шесть разведок закрыты принятыми карточками:
SURVIVAL-001 (`27187b0`), ENTITIES-002 (`ad40170`), MENU-PARITY-001 (`1ec1c04`),
SAVE-001 (`f4e8a1e`), LIGHT-UPDATE-002-C01-EXT и TICKS-001 (`500666b`).
Приняты C01-пакеты: POPULATE-C01 (`b15b962`, 35 кейсов), ENTITIES-002-C01
(`c9062f7`, 704 строки) и SURVIVAL-C01 (`4449d28`, печь 17 кейсов и прочность
2591 строка); основная ветка проходит 401 тест.
Сейчас работают исполнители: POPULATE-A01 (`populate-a01/`),
ENTITIES-RENDER-A01 (`entities-render-a01/`), SURVIVAL-A01 (`survival-a01/`),
SURVIVAL-A02 (`survival-a02/`), MENU-PARITY-C01 M1–M5 (`menu-parity-close/`),
SAVE-C01 (`save-c01/`), TICKS-C01 (`ticks-c01/`). Все работают в фоне;
координатор ждёт отчётов и не дублирует их работу.

## Политика моделей субагентов (указание пользователя 2026-12-13)

Порядок предпочтения; при исчерпании лимита текущей модели работа перезапускается
на следующей:

| # | Модель | Variant (максимум reasoning) |
| --- | --- | --- |
| 1 | `opencode/deepseek-v4.1-flash-free` | `max` |
| 2 | `opencode/muse-ember-1.1-free` | `max` |
| 3 | `opencode/flint-v1.1-free` | нет вариантов |
| 4 | `opencode/mimo-v2.6-flash-free` | нет вариантов |
| 5 | `opencode/hy4-flash-free` | `high` (максимум доступный) |

Правила:
- Параметр `model` передаётся явно как `providerID/modelID#variant`.
- Если агент завершился ошибкой лимита или недоступности, его работа
  перезапускается на следующей модели из списка с тем же заданием и в том же
  worktree.
- Ротация циклическая: после 5-й модели снова идёт 1-я (5 → 1 → 2 → …).
  Перед повтором модели, недавно вернувшей лимит, предпочтительна следующая
  по кругу, но правило пользователя разрешает и полный оборот.
- Уже запущенные агенты сохраняют свою модель до завершения или до ошибки
  лимита: смена модели на лету не поддерживается.
- Отдельной настройки «скорости» у субагента нет: скорость и качество
  определяются выбранной моделью и её variant.

## Завершённые пакеты (приняты в codex/verification)

- SURVIVAL-001: C01, A01, A02, C02, A03, A04 приняты; `furnace`, `durability` и
  `death-respawn` strict проходят с `mismatch_count=0`.
- TICKS-001: C01 и A01 приняты; `ticks-queue` и `ticks-random` strict проходят.
- SAVE-001: C01 и A01 приняты (канонические строки совпали с native; A01 объединён
  после коллизии `lib.rs` с TICKS-A01).

## Незавершённые пакеты на 2026-12-13 (сохранено, не принято)

| Пакет | Ветка | Последний SHA | Состояние |
| --- | --- | --- | --- |
| POPULATE-001-A01 | `agents/populate-a01` | `bab756c` | PARTIAL после 10 раундов: features/rng/callers/base/markers 35/35, cells 5/35, neighbors 0/35. Батчевый relight дал лишь ~1.4x, а population нужен более чем 5x-выигрыш; fluid update-пути, остаточный `ih`-сдвиг, `ws`/`pw`, access accounting не закрыты. Окончательно запаркован до появления дешёвого инкрементального light API |
| NET-001-C01 | `agents/net-c01` | WIP | частичный `NetworkCodecOracle.java` (547 строк), прерван, не проверен |
| LIGHT-UPDATE-002 | `agents/light-update-002` | `7aafbe9` | сохранён handoff прерванной сессии |

Ни один из этих пакетов не считается выполненным: приёмка требует strict-совпадения с замороженной фикстурой.

## WIP на конец сессии 2026-12-16

Остановлено по времени, сохранено WIP-коммитами (не проверено, не принято):
`agents/modularize-a01c` (`68c9a59`, частичный разрез оставшихся `impl App`),
`agents/m2-atlas` (`bcf5d98`), `agents/m2-gpu` (`db55a0b`).
Модель-цепочка: все пять моделей были исчерпаны, работа шла на SubQ Savant 1.4.

## Известная особенность свежих worktree

`config/local.toml` и игнорируемые `artifacts/` не копируются Git. В новом worktree
`tools/check.py` может падать на тестах, требующих этих локальных файлов. Координатор
копирует конфиг при создании worktree; приёмку проводит в `codex/`, где артефакты
присутствуют. Если тест падает только из-за отсутствия локальных artifacts, это не
дефект коммита агента, но такой тест нужно сделать пропускаемым отдельной задачей.

Разрешение на делегирование и лимит 100 живых агентов даны пользователем.
Дочерние агенты получают непересекающиеся области файлов и лимит потомков.

## Текущие разведывательные агенты (read-only)

| Область | Что мапит |
| --- | --- |
| Крафты | рецепты, нативный recipe oracle, пропуски |
| Генерация мира | biome/noise/chunk provider, нативные классы, пропуски |
| Физика жидкостей | вода/лава, tick-очередь, источники, пропуски |
| Мобы/сущности | AI, спавн, pathfinding, дропа, нативные классы |

Разведка не меняет репозиторий. По её результатам координатор создаёт карточки
и распределяет independent work packages между исполнителями.

## Проверки

- Базовый билд: `cargo build --workspace --all-targets --locked --offline`.
- Общая проверка: `python3 tools/check.py` (Python + fmt/check/clippy/all-target/doc).
- Строгие parity-группы запускаются отдельно: `python3 tools/parity/run.py <group> --strict`.
- Инструкция для отдела тестирования: `docs/handoffs/testing.md`.
