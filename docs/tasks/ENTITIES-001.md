# ENTITIES-001 — ограниченный слой мобов и сущностей Beta 1.7.3

## Цель и границы

Добавить первый native-проверенный слой сущностей: реестр типов, тик сущности,
AI-решения Creature/Mob, pathfinding, спавнер, дропа и урон/смерть.
Эталон — закреплённый клиент `client-b1.7.3.jar`
(SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`).
Server JAR отсутствует; его появление не требуется для C01.

Первый scope намеренно узок:
- типы: `Zombie` (`uz`, id 54), `Creeper` (`gb`, id 50), `Pig` (`wh`, id 90),
  `Sheep` (`dl`, id 91). Остальные 20 типов из `jc` фиксируются реестром,
  но не реализуются; Ghast/Slime/Wolf/Spider/Squid/PigZombie исключены.
- AI: `ii.E()` (wander, 10 кандидатов), `gz.g_()` / `gz.o()` (цель и атака),
  `ii.a(dh)`. Modern Goal/GoalSelector в Beta 1.7.3 не существует и не
  добавляется.
- Pathfinding: `fw.a(sn,sn,float)` и `fw.a(sn,int,int,int,float)` → `dh`/`d`
  на синтетической сетке 16×4×16 с инъецированной проходимостью.
- Спавн: `jc.a(String,fd)` + `cy.n_()` (delay `200 + r.nextInt(600)`,
  до 4 попыток, лимит 6 в зоне 8×4×8, проверка `ls.d()`). Природный спавн
  чанк-провайдером и генераторы типа `er` вне scope.
- Дропы: `ls.q()`, `j()`, `ls.b(int,int)`, путь смерти `ls.b(sn)` со счётчиком
  `bs.nextInt(3)`.
- Урон: `ls.a(sn,int)` с cooldown `by > E/2`, полями `Y,Z,au,aa,ab,av`,
  вызовом `b(int)` и `b(sn)` при смерти.

## Что НЕ переоткрывается

Следующее уже принято и служит только зависимостью; менять контракты,
фикстуры и oracle-адаптеры этих пакетов запрещено:

- ITEMS-001 (item stack/main inventory, `items_probe`, `items --strict`) и
  HOTBAR-ITEMS-001;
- HEALTH-001 (только чтение `Player.Health` из копии `level.dat` и отрисовка
  сердец; никакой симуляции здоровья в этом пакете не добавлять);
- принятые falling-oracle (`FallingEntityOracle`, `FallingCollisionOracle`,
  `FallingMotionWorldOracle`, `FallingMultiOracle`) и модули
  `falling_entity_tick.rs` / `sand_fall.rs` — использовать как есть;
- MOVE-001 (`motion.rs`), MOUSE/WATER-MOVE, ITEMS-drop, fire/drowning/food/
  peaceful/armor/fall_damage модели, CHEST-NBT/session/transfer.

ENTITIES-001 не исправляет и не расширяет эти контракты. Разрешённые новые API
в `beta_core` должны быть аддитивными.

## C01 — независимый native oracle (Codex)

Владеет: `tools/oracle/src/EntityMobOracle.java` и helper-классами,
`tools/oracle/entities_corpus.py`, `tests/fixtures/entities/*`,
`tools/parity/entities_run.py`, `tools/parity/entities_review.py`,
`tools/parity/run.py` (добавить группу `entities`),
`tests/python/test_entities_corpus.py`, своим status/handoff.

Обязательно:
1. Проверить SHA JAR до и после запуска; зафиксировать хеши `.class`
   `sn, ls, gs, ii, bg, gz, jc, fw, dh, d, hl, ju, cy, fd, eq, iz, nu`
   и точные javap-сигнатуры вызываемых методов в provenance-файле фикстуры.
2. Вызывать реальные методы, не копировать формулы:
   `jc.a(String,fd)`, `ls.a(sn,int)`, `ls.b(sn)`, `ls.q()`,
   `ii.E()`, `gz.o()`, `fw.a(...)`, `cy.n_()`. Экземпляры создавать через
   `Unsafe.allocateInstance` подклассов с переопределёнными сайд-эффектами;
   синтетический `fd` подкласс даёт детерминированные block/material/collision
   ответы и события, без GUI/LWJGL и без доступа к пользовательскому миру.
3. Фиксированный RNG и порядок: `sn.bs` и `fd.r` = `new Random(seed)` через
   reflection; `Math.random()`-ветви переопределяются либо их вызовы
   перечисляются в audit; кейсы идут вложенными циклами
   `(mobName, seed, tick, input)` в лексикографическом порядке; порядок
   entity в списке и порядок event-строк фиксированы.
4. TSV-протокол: строковый ID кейса, целочисленные состояния,
   `Double.doubleToRawLongBits` в 16-hex, булевы как `true/false`, events
   через запятую. Два последовательных JVM-запуска обязаны дать байтово
   идентичный stdout; расхождение — `fail`, отсутствие JAR/probe — `error`
   или `not_implemented`, но никогда `pass`.
5. Синтетические мутации тестируют смену ID/порядка/бита/события;
   живой вывод и синтетика хранятся раздельно.

До готового C01 A01 не начинается.

## A01 — Rust-реализация (исполнитель Rust)

Владеет только новыми файлами:
`crates/beta-core/src/{entity,mob,path,spawn,mob_drop}.rs` (либо один
`entities.rs` с подмодулями), добавление `pub mod` в
`crates/beta-core/src/lib.rs`, `crates/beta-core/examples/entities_probe.rs`,
своим handoff/status. Не трогать `tools/`, fixtures, queue, viewer.

Требования:
- аддитивные чистые decision-модели: entity state/tick, mob type registry,
  AI decision, path decision, spawner decision, drop/damage decision;
- невалидные входы отклоняются атомарно; raw float-биты сохраняются там,
  где их требует фикстура; порядок entity и event-ов детерминирован;
- probe читает тот же TSV, что и Java, и не эмулирует Java-результат;
- новые зависимости и изменения Cargo.lock — только по согласованию с
  координатором;
- unit-тесты не считаются доказательством интеграции/рендер-паритета.

## C02 — приёмка (координатор)

Точные команды:

```bash
python3 tools/oracle/entities_corpus.py --live --write   # два независимых JVM-запуска
python3 tools/oracle/entities_corpus.py                  # аудит сохранённого fixture
python3 tools/parity/run.py entities --strict
python3 tools/parity/verify_report.py artifacts/parity/entities/run-*/report.json --protocol
python3 tools/check.py
cargo build --workspace --all-targets --locked --offline
```

Проверить точный SHA исполнителя из очереди, diff, чистоту worktree,
неизменность JAR и исходного мира; сверить audit native-вызовов и хеши
классов. Статусы `pass/fail/skip/error/not_implemented` разделять.
При расхождении — `blocked` с конкретным input/expected/actual и SHA,
не ослаблять фикстуру. После успеха обновить progress/estimate, принять
пакет в `main` и синхронизировать idle worktrees.

## Явные ограничения

- Нет полного игрового цикла, живого спавна в мире и рендера мобов;
  viewer-интеграция — отдельный пакет ENTITIES-002 после приёмки C02.
- Нет natural spawning чанк-провайдером, генераторов-данжей, лодок,
  вагонеток, картин, стрел, TNT, Slime/Ghast/Wolf/Spider/Squid/PigZombie.
- Нет размножения (breeding), логики из более поздних версий, нет
  owner/leash/variants, нет AI-системы GoalSelector.
- Мобовое горение, вода/лава и звук/частицы остаются вне contract;
  используй уже принятые player-модели как есть, не расширяя их.
- Процент готовности меняется только после реально принятой интеграции
  игровой возможности, не за счёт oracle/тестов/документации.
