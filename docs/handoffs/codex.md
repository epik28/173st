# Отчёт Codex

## WORLD-REBASELINE-001-A01 — baseline локального мира обновлён; region-корпус и view-parity заблокированы пинами вне ownership (эта сессия)

- Задача: `WORLD-REBASELINE-001` (A01 executor) только. Worktree
  `/home/andrew/173st/world-rebaseline-a01`, ветка `agents/world-rebaseline-a01`;
  модель SubQ Savant 1.4 Free (opencode), без делегирования. Чужие
  worktree/refs/status не трогались, push не выполнялся. `save`/`save-full`
  не запускались: одноразового клона Prism-инстанса нет.
- **SHA коммита с фикстурами: `cb50ef464d9f193cbec7e11284dc57aa226e9a54`**
  (`WORLD-REBASELINE-001-A01: rebaseline local world manifests and view pin`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.

### Мир: прежний pin → текущий мир (SHA-256, размер, present)

```text
level.dat       411 B                    2711d16242afd13909575955d4a34502da01f6f666ee79341fe1c1ba96c8a960
                                     →  8c243f2e32d9147995e10e43adb0c4592e44871ee67aa691e1764bcb94ca8139
r.-1.-1.mcr     761856 B, present 172    b41220e2e389bf303984fa7211192debc7e1db3e49b89c168101a3ed748c435f
                → 851968 B, present 196  8671b7d88e2ddf74bfa6d11f315733ae4f01346fe1707dc18c331dab4073e714
r.-1.0.mcr      843776 B, present 196    e189d75077763fd00813f5929a14a9de85704b55ef8042afb8fd2fb2f5801004
                → 843776 B, present 196  ffbf3720e547aed1f121af927778573ab0a85580a57723bb39e2c93503c3bf3d
r.0.-1.mcr      1019904 B, present 184   59ce84edc6afcec1f962e0d88f519e359137c7245b688a58ab340414b12eb0ba
                → 1060864 B, present 196  953007924891856823cb51d89ecaa8f0f763cc975c8e0d5d09665c4170ca0ae7
r.0.0.mcr       782336 B, present 152    67f39f4c77538f178fa7acb155030908f84c079b70f27d44d85f4a20fe965b7a
                → 995328 B, present 196   f48c1f9016a841bd3b1b7bd9e086fa577305800757e63d1a2584d68ec8d208d9
```

- Present-итог: **704 → 784** (по 196 на каждый region-файл).
- Все пять файлов хешированы дважды: в начале сессии и после всех прогонов.
  Значения совпали; Prism-инстанс и мир байт-идентичны. Корпуса только
  снапшотят мир в `artifacts/` и сверяют хеши до/после.

### Изменённые файлы

- `tests/fixtures/region/sources.json` — size/SHA-256/present по текущему миру.
- `tests/fixtures/world/sources.json` — то же плюс `level.dat`.
- `tests/fixtures/world/audit.json`, `tests/fixtures/world/generated.json` —
  перегенерированы штатным `world_corpus.py --write` (source-пины текущего мира;
  покрытие осталось прежним, см. «Ограничения»).
- `tests/fixtures/view/audit.json`, `tests/fixtures/view/live.tsv` —
  перегенерированы штатным `view_corpus.py --write` (режим задокументирован в
  `--help`: «write the reviewed native result to the tracked fixture»);
  `scene.tsv`/`synthetic.tsv` не изменились.
- `docs/handoffs/codex.md` — этот отчёт.

### Команды и результаты

```text
python3 tools/oracle/region_corpus.py --write
  → ValueError: live occupied count differs from contract
    (tools/oracle/region_corpus.py:96; фактически present = 784 = 196×4,
     контракт жёстко 704)
python3 tools/oracle/world_corpus.py --write
  → PASS: 749 live rows, chunk_present=704, chunk_absent=44,
    ij_b_DataInput=705, qj_a_int_int=748, native_chunk_loads=0,
    reference_sha256=989f452a57cfd7faf965e3db8245d840c5837686e5f5cb6d4ab0b02f60464694
python3 tools/oracle/view_corpus.py --write
  → PASS: scene_chunks=25, unique_states=43, mapping_cases=47,
    unique_neighbor_pairs=1513, supported=20, unsupported=27,
    native_calls_tile=282, native_calls_visibility=1795, repeatable=true
python3 tools/parity/run.py region --strict --timeout 900
  → pass: all records match exactly
python3 tools/parity/run.py world --strict --timeout 900
  → pass: all records match exactly
python3 tools/parity/run.py view --strict --timeout 900
  → error: rust-run: exit 1
    rust-run.stderr: view_probe: invalid input: copied level.dat size/hash mismatch
python3 -m unittest tests.python.test_region_corpus tests.python.test_world_corpus -v
  → Ran 8 tests ... OK
python3 tools/check.py
  → exit 0: Workspace checks passed. Parity coverage must be checked separately.
git diff --check
  → PASS (exit 0)
```

### Блокеры (вне ownership карточки; не чинились)

1. `tools/oracle/region_corpus.py` жёстко требует 704 present-чанка
   (`if sum(v["present"] ...) != 704`, строки 95–96; затем повторно
   `audit["present"] != 704` и `"present": 704` в записываемом `audit.json`).
   Текущий мир даёт 784, поэтому `--write` падает до запуска native oracle.
2. `crates/beta-viewer/src/loader/mod.rs:29–55` жёстко пинит прежний мир
   (`FILES`: `level.dat` 411 B / `2711d162…` и четыре `.mcr`). `view_probe`
   отвергает текущий мир (`copied level.dat size/hash mismatch`), поэтому
   `view --strict` = error, хотя native reference уже побайтово совпадает с
   перегенерированной фикстурой
   (`reference_output_sha256 = expected_fixture_sha256 = 195559b69202bc16d69b32872a80c6e707afc89b807470ca658f4040f7a9e4ce`).
3. Из-за (1) `tests/fixtures/region/live.tsv` остался прежним, поэтому
   `world_corpus.py --write` обновил source-хеши в audit, но прогнал старые
   749 координат (704 present), а не все 784 текущих чанка. `sources.json`
   при этом уже содержит фактический present 196×4.

### Что доказано

- Мир прочитан read-only и не изменён: два замера SHA-256 всех пяти файлов
  совпали; `artifacts/`-снапшоты сверяют исходные и скопированные хеши.
- `region` и `world` parity проходят на текущем мире после обновления
  манифестов.
- `view` native-эталон для текущего мира перегенерирован и воспроизводим;
  оставшийся сбой — не расхождение фикстуры, а жёсткий source-pin в Rust-пробе.

### Ограничения

- `region`/`world` native-корпуса не перегенерированы в полном объёме;
  world-audit покрывает старые координаты.
- `view --strict` не проходит; причина вне ownership карточки.
- `save`/`save-full` не запускались (нет одноразового клона инстанса).
- Только локальный baseline пользователя; фикстуры native-derived.

### Следующий шаг

- Владельцу `tools/oracle/region_corpus.py`: вывести 704 (и связанные
  `749/748/705` в `world_corpus.py`) из текущего мира/манифеста, затем
  повторить `region_corpus.py --write` и `world_corpus.py --write`.
- Владельцу `crates/beta-viewer/src/loader/mod.rs`: обновить `FILES` под
  текущий мир (или брать пин из манифеста), затем `view --strict`.
- После этого повторить весь набор проверок и принять
  `cb50ef464d9f193cbec7e11284dc57aa226e9a54` вместе с этим handoff.

## WORLDGEN-EXT-001-C01 — native LargeBiomes oracle, pinned corpus и определение Flat (эта сессия)

- Задача: `WORLDGEN-EXT-001-C01` только (Rust A01 и C02 не выполнялись). Worktree
  `/home/andrew/173st/worldgen-ext-a01`, ветка `agents/worldgen-ext-a01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Чужие worktree/refs/status
  не трогались; `docs/tasks/status/codex.json` не менялся: записи
  WORLDGEN-EXT-001 в `docs/tasks/queue.json` этого worktree нет. Карточка
  `docs/tasks/WORLDGEN-EXT-001.md` в этом worktree отсутствует, поэтому она
  прочитана read-only из `/home/andrew/173st/codex/docs/tasks/WORLDGEN-EXT-001.md`.
- **SHA коммита с кодом/фикстурами/тестами: `33d8d8b41b758fc89539527e9ab77abbd8f62bae`**
  (`WORLDGEN-EXT-001-C01: native LargeBiomes oracle, pinned corpus and Flat determination`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью: карточка WORLDGEN-EXT-001, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`.
  `config/local.toml` присутствует. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (1465375 байт).

### Файлы

- `tools/oracle/src/WorldGenExtOracle.java` (новый) — аддитивный native oracle:
  режим `large` исполняет `xa.a(1)` → `ay`, `ay.b()` → `jd`, `xv`-климат,
  `jd.a` terrain/surface, `fv.a` через настоящий `sq`, `lm` + `lm.c()`; режим
  `flat` проверяет runtime-маппинг типов мира и печатает закреплённый факт
  отсутствия Flat (exit 3, без stdout). JAR SHA, CodeSource и class SHA-256
  всех 22 классов проверяются общим `WorldGenOracle.guard`.
- `tests/fixtures/worldgen_ext/{input.tsv,native.tsv,native.audit,flat.tsv,summary.json,provenance.md}` (новые).
- `tools/oracle/worldgen_corpus.py` — аддитивно: `--ext` suite, strict-парсеры
  ext-документов, `ext_write_fixtures`/`ext_check_fixtures`, guard-мутации;
  `parse_output` получил необязательный `field_hex=FIELD_HEX` (старое поведение
  по умолчанию не изменилось).
- `tools/parity/worldgen_run.py` — аддитивно: `--ext` и
  `run_worldgen_ext_suite` (точное сравнение, probe без ext-режима даёт
  `not_implemented`, никогда не `pass`).
- `tests/python/test_worldgen_ext_corpus.py` (новый) — 13 тестов: размеры/шапки,
  два JVM-прогона, audit/counts/array SHA, неизменность legacy-фикстуры и
  oracle, javap-доказательство Flat, мутации документов/audit/summary,
  runner-сравнение, live-класс под `BETA_LIVE_WORLDGEN_EXT=1`.
- этот handoff.

### Flat: точное определение по javap (не предположение)

```
javap -p -c -cp client-b1.7.3.jar xa
  → a(int): -1 → new wd; 0 → new rh; 1 → new ay; иначе aconst_null/areturn
javap -p -c -cp client-b1.7.3.jar wd   → b(): new qn
javap -p -c -cp client-b1.7.3.jar ay   → b(): new jd
javap -p -c -cp client-b1.7.3.jar xa   → b(): new yf
```

`qn` — `HellRandomLevelSource`; `wd`/`qn` это Nether (dimension -1), а не Flat.
Класса Flat-провайдера в JAR нет: единственные реализации `cl` с генерацией
террейна — `jd`, `yf`, `qn` (плюс обёртки); `xa.a(2)` отсутствует; в меню
создания мира нет выбора типа мира; в `en_US.lang` нет flat/large-biomes строк.
`flat.tsv` фиксирует эту таблицу и SHA-256 `qn`; `WorldGenExtOracle ... flat`
повторно проверяет маппинг в runtime и завершается с exit 3 и строкой
`WORLDGEN_EXT_FLAT ... supported=false ... flat_provider=none nether_provider=qn dimension=-1`.

### Команды и результаты

```text
python3 tools/oracle/worldgen_corpus.py --ext --write   # один раз
  → PASS: wrote/verified WORLDGEN-EXT-001 fixtures; cases=30;
    native_sha256=2653265e6d24d42df32d2cf4bbd4069d5eb850d249ebbc4f1cc59ff5be39df32
    (два независимых JVM-прогона побайтово равны до записи)
python3 tools/oracle/worldgen_corpus.py --ext
  → PASS: WORLDGEN-EXT-001 fixtures; cases=30; native_sha256=2653265e...
python3 tools/oracle/worldgen_corpus.py
  → PASS: WORLDGEN-001 fixtures; cases=30; native_sha256=a6a5826901f3223e... (старая группа не изменилась)
python3 -m unittest tests.python.test_worldgen_ext_corpus -v
  → Ran 13 tests ... OK (skipped=2: live требует BETA_LIVE_WORLDGEN_EXT=1)
BETA_LIVE_WORLDGEN_EXT=1 python3 -m unittest tests.python.test_worldgen_ext_corpus.LiveWorldgenExtTests -v
  → Ran 2 tests ... OK (fresh JVM capture равен committed fixture; flat exit 3)
python3 -m unittest tests.python.test_worldgen_corpus -v
  → Ran 9 tests ... OK (skipped=2)
python3 tools/parity/run.py worldgen --strict --timeout 300
  → pass: all native chunk fields match exactly; exit 0
python3 tools/parity/worldgen_run.py --ext --strict --timeout 300
  → not_implemented: Rust worldgen_probe rejected the WORLDGEN-EXT document;
    large-biomes mode is not implemented; exit 1 (честно, не pass)
git diff --check → PASS
```

Полный `python3 tools/check.py` по карточке намеренно не запускался.

### Счётчики и хеши (SHA-256)

```text
кейсы/строки native            30 / 180 (181 строка с шапкой)
block/metadata/height/biome  32768 / 16384 / 256 / 256
climate temp/rain/mix         256 / 256 / 256
raw density g/h/d/e/f         9 / 9 / 297 / 297 / 297 f64
native.tsv                    2653265e6d24d42df32d2cf4bbd4069d5eb850d249ebbc4f1cc59ff5be39df32
native_repeat_sha256          2653265e6d24d42df32d2cf4bbd4069d5eb850d249ebbc4f1cc59ff5be39df32
native.audit                  0c7a2fcc7d8a629d2f8ae12d6f0f95b162752e4156094144f4afcdaedc1975cc
input.tsv                     bf08fa4e9455aae446408f61c44f1a5b9799b52e9cf7f36668c11682580bc1b0
flat.tsv                      8d9b7b892a4141403ce312ead8e78fca8414214e8250a3bc83178c901f0cdee3
summary.json                  6252c4f4bff4425aa4d4619d3f5f3801abb3ec5d1fe0698b2dcf5e551efeaf64
provenance.md                 9e080a6f1c3b153ee0cc340953f7d76ac2bca7e14374d39df48fe5f81cd1c747
WorldGenExtOracle.java        614417bb28da0bf1fd058fff851a5707d00532b8c5a61058c69652a606e20fa0
worldgen_corpus.py            76c241b9b246b26088375bb00e2f2351a30e61c04dec38b3d765d16ec6ca8871
worldgen_run.py               e986b61d8191857434097375f09a9a1e29d7d52e7d61dbb6fde690d9c5422cf3
test source                   98791f1060d9c8c4c7c90eb87c43edeca794c62de672130ce91abf93a2ab6c37
client JAR                    af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
```

### Что доказано (native execution)

- Настоящие `xa.a(1)`, `ay.b()`, `xv` climate/biome, `jd.a` (оба прохода),
  `fv.a` и `lm.c()` исполнены из закреплённого JAR для 30 кейсов; блоки,
  metadata, height, биомы, климат и raw density получены из настоящих объектов,
  а не из переписанных формул.
- LargeBiomes native: `g/h` = 3x3, `d/e/f` = 3x33x3 (зафиксировано файлом, а
  не предположено); первые биомы чанка (0,0) seed 0 — Forest.
- Два независимых JVM-прогона побайтово равны (`native_repeat_sha256` равен
  `native_sha256`); повторный live-прогон совпал с committed fixture.
- Пин JAR/классов/CodeSource: все 22 класса из закреплённого JAR; bootstrap
  28 байт (`16 achievements\n151 recipes\n`).
- Старые WORLDGEN-001 fixtures не изменены: их summary/oracle-пины сходятся с
  `legacy_oracle_sha256` новой фикстуры, `worldgen --strict` проходит.

### Ограничения

- **Flat в Beta 1.7.3 отсутствует.** Нативного flat-провайдера и слоёв нет;
  `wd`/`qn` из прежней разведки оказались Nether. Поэтому flat-документ
  фиксирует отсутствие, а не слои. Если координатор ожидал flat-генерацию, её
  нельзя получить из закреплённого клиента без изобретённой формулы.
- **Отклонение от ownership:** расширение положено в новый
  `tools/oracle/src/WorldGenExtOracle.java`, а не в `WorldGenOracle.java`,
  потому что SHA последнего закреплён карточкой WORLDGEN-001, и требование
  «старые фикстуры и группа worldgen не меняются» иначе нарушается. Новый файл
  не трогает существующий oracle; `WorldGenOracle.java` байтово не изменён.
- Rust-сторона не расширена: `worldgen_probe` не поддерживает ext-документ,
  поэтому strict `worldgen-ext` честно `not_implemented` (exit 1).
- Группа `worldgen-ext` не зарегистрирована в `tools/parity/run.py`
  (ownership координатора); runner доступен как
  `python3 tools/parity/worldgen_run.py --ext`.
- В фикстуре хранится один native capture; второй прогон закреплён хешем в
  `summary.json` (`native_repeat_sha256`), оба были побайтово равны при записи.
- Только закреплённый client JAR, Linux/amd64, JDK 17; без populate, структур,
  руд, сущностей и сохранения.

### Следующий шаг

A01: аддитивно `WorldType::LargeBiomes` в `crates/beta-core/src/worldgen.rs` и
режим `worldgen_probe`, побайтово воспроизводящий `tests/fixtures/worldgen_ext/native.tsv`
(все 30 кейсов; `Normal` и `Hell` не регрессируют). Координатору: при
интеграции зарегистрировать `worldgen-ext` в `tools/parity/run.py` и принять
`33d8d8b41b758fc89539527e9ab77abbd8f62bae` вместе с этим handoff.

## REDSTONE-RENDER-001-C01 — native Tessellator oracle геометрии redstone-блоков (эта сессия)

- Задача: `REDSTONE-RENDER-001-C01` только (Rust A01/A02 и C02 не выполнялись).
  Worktree `/home/andrew/173st/redstone-render-c01`, ветка
  `agents/redstone-render-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/codex.json` не менялся: записи REDSTONE-RENDER-001 в
  `docs/tasks/queue.json` этого worktree нет.
- **SHA коммита с кодом/фикстурами/тестами: `c30fa16603afadfac54500931de709be5c9107b1`**
  (`REDSTONE-RENDER-001-C01: native Tessellator redstone render oracle and pinned corpus`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/REDSTONE-RENDER-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`.
  `config/local.toml` присутствует. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

### Файлы

- `tools/oracle/src/RedstoneRenderOracle.java` (новый) — прямой вызов
  настоящего `cv.b(uu,int,int,int)` для каждого состояния на синтетическом
  `xp`-proxy с семантикой настоящего `fd`: `a(III)` id, `a(IIII)` light,
  `c` brightness, `e` metadata, `f` material, `g` = `block.c()`,
  `h` = `material.h() && block.d()`, `b` tile entity = null, `a()` = null.
  Захватывается сырой `nw.g` (8 int words на вершину), `nw.o` сбрасывается
  перед каждым case. JAR SHA и CodeSource проверяются для всех 19 классов.
- `tests/fixtures/redstone_render/{native.tsv,audit.json,input.tsv}` (новые).
- `tests/python/test_redstone_render_corpus.py` (новый) — строгий ASCII/TSV
  parser, audit/`fixture_check`, live-захват двумя независимыми JVM с
  `--live/--write`, mutation guard'ы и unittest'ы.
- этот handoff.

### Что покрыто (188 cases, 4362 vertices, native.tsv 4562 строк)

- wire 55: meta 0..15 × `{isolated,north,east,south,west,cross-wire,cross-solid}`
  = 112;
- torch 75/76: meta 1..5 (4 стены + пол) = 10;
- lever 69: meta 1..6 = 6; button 77: meta 1..6 = 6;
- repeater 93/94: meta 0..3 = 8;
- piston 33/29: meta 0..5 и 8..13 (extended) = 24;
- head 34/36: meta 0..5 = 12; dispenser 23: meta 0..5 = 6; chest 54: meta 0..3 = 4.
## LAVA-RENDER-001-C01 — native oracle геометрии лавы, pinned corpus и guard-тесты (эта сессия)

- Задача: `LAVA-RENDER-001-C01` только. Worktree
  `/home/andrew/173st/lava-render-c01`, ветка `agents/lava-render-c01`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Чужие worktree/refs/status
  не трогались; `docs/tasks/status/codex.json` не менялся.
- **SHA коммита с кодом/фикстурами/тестами: `fc7fd7ae758ad9adf01d25f969eb72dcdc39e45b`**
  (`LAVA-RENDER-001-C01: native lava geometry oracle, pinned corpus and guard tests`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/LAVA-RENDER-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`.
  `config/local.toml` присутствует. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (1465375 байт).

### Файлы

- `tools/oracle/src/LavaOracle.java` (новый) — native oracle, модель принятого
  `FluidOracle`.
- `tools/oracle/lava_render_corpus.py` (новый) — strict parser, audit,
  `--live`/`--write`, mutation guards.
- `tests/fixtures/lava_render/{native.tsv,input.tsv,audit.json,provenance.md}`.
- `tests/python/test_lava_render_corpus.py` (новый) — 12 тестов.
- этот handoff.

`tools/parity/run.py` не менялся (группу регистрирует координатор). Rust не
менялся.

### Что сделано

- Oracle исполняет настоящий `cv.b(uu,int,int,int)` закреплённого клиента на
  синтетическом `xp`-proxy (in-memory блоки/material/light; native World/Chunk не
  создаются), сбрасывает только приватные счётчики `nw` между вызовами и
  захватывает сырые 8 int-слов на вершину из `nw.g`/`nw.o`. Перед исполнением
  проверяются SHA-256 JAR, `CodeSource` классов и SHA-256 классов
  `uu/cv/nw`; registry bootstrap (`uu.m[11]`) захватывается и хешируется.
- Матрица: те же 44 формы сцен, что у принятой воды, с ID 8/9 → 10/11
  (32 level-кейса meta 0..15 для обоих ID + 12 соседних конфигураций:
  cardinal source/flow/solid, diagonal, four-sources, lava-above, flow-column),
  плюс 4 Nether-сцены с записанным dimension -1: lava sea y=32, падающая лава,
  потолок y=126/127 и дно мира y=0. Nether-строки помечены тегами
  `nether_case`/`nether_vertex`, поэтому существующий Rust-тест
  `lava_native_fixture_all_vertices` (читает только `case`/`vertex`) получает
  побайтово те же 44 кейса, что и раньше.
- **Dimension -1**: `xp` не имеет dimension accessor, и `cv.b` его не читает
  (world-call audit содержит только `c/3,e/3,f/3,g/3`), поэтому dimension не
  может влиять на геометрию этого пути. Nether-строки фиксируют dimension явно
  и проверяют Nether-координаты/соседей, но не доказывают
  dimension-зависимого ветвления (его нет). Это ограничение, а не полный
  Nether parity.
- Corpus strict-парсер требует: ASCII/LF без CR/NUL и пустых строк, точный
  header и порядок class pins, пересчёт bootstrap base64/bytes/SHA, точную
  `SUITE` (включая `dimensions=0,-1`), точный setup, ровно 44 основных кейса в
  порядке с проверкой id/meta и привязки вершин, ровно 4 Nether-кейса с
  `dim=-1`, канонические десятичные счётчики, lowercase 8-hex слова,
  `#native_calls` и точный упорядоченный world-call audit. `audit.json`
  сверяется exact-equality (native/suite/oracle source/JAR/counts/per-case),
  `input.tsv` обязан быть байтово равен `SUITE + "\n"`. `--write` пишет только
  после двух побайтово одинаковых независимых JVM-прогонов.
- Тесты-мутации отклоняют: испорченное слово вершины, class pin, reorder/переименование
  кейса, усечённую вершину, dimension `0/1` у Nether, лишнюю строку, duplicate
  header field, uppercase hex, CRLF и мутацию `audit.json`.
## PRESENT-006-C01 — HUD P4d audit: портал, оттенок сна, имя предмета; fixtures и guard-тесты (эта сессия)

- Задача: `PRESENT-006-C01` только. Worktree `/home/andrew/173st/present006-c01`,
  ветка `agents/present006-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust не писался; чужие worktree/refs/status не трогались.
  `docs/tasks/status/codex.json` не менялся: записи PRESENT-006 в
  `docs/tasks/queue.json` этого worktree нет.
- **SHA коммита с кодом/фикстурами/тестами: `995eb444a4c10d5319bc44daee9289462bbd89b0`**
  (`PRESENT-006-C01: HUD P4d bytecode audit, derived tables and guard tests`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/PRESENT-006.md`, `docs/tasks/PRESENT-001.md`
  (P4d-факты), `AGENTS.md`, `docs/workflow.md`, `docs/handoffs/codex.md`.
  `config/local.toml` присутствует. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1465375 байт).

### Файлы

- `tools/oracle/hud_p4d_audit.py` (новый) — strict audit: JAR/class pins, javap
  evidence, instruction order, строгий разбор трёх TSV, пересчёт таблиц,
  `audit.json`/`provenance.md`, `--write`.
- `tests/fixtures/hud_p4d/{portal.tsv,damage.tsv,item_name.tsv,audit.json,provenance.md}`.
- `tests/python/test_hud_p4d_audit.py` (новый) — 36 mutation/guard-тестов.
- этот handoff.

### Что сделано

- Проверяются JAR SHA/размер и SHA-256 **8 P4d-классов** `uq ub Minecraft sj bb
  uu dc gs` плюс **3 supporting**: `ak` (Block-класс `uu.bf`, поле `bm` — индекс
  тайла), `ix` (массив hotbar-стеков `ix.a`), `iz` (счётчик анимации `iz.b`).
  Пины `uq/ub/Minecraft/uu/ix/iz` переиспользованы из
  `tests/fixtures/hud_overlay/audit.json` (PRESENT-004), новые
  `sj/bb/dc/gs/ak` посчитаны из закреплённого JAR; источник записан у каждого
  класса в `audit.json` и `provenance.md`. Все хеши всё равно пересчитываются
  из JAR на каждом прогоне.
- Точные окна `javap -p -s -c` (timeout 20 s): `uq.b(FII)V` (портал),
  `uq.a(IIIF)V` (имя предмета), sleep-tint внутри `uq.a(FZII)V` 1032..1132;
  константы `0.8f`, `0.2f` (порядок `f*f`, `f*f`, `*0.8f`, `+0.2f`), `220.0f`,
  `1052704`, blend `(770,771)` портала и `ub.a(IIIII)V` для сна, UV из
  `uu.bf.bm` (`%16/16.0f`, `/16/16.0f`, `+1`), quad `(0,h)(w,h)(w,0)(0,0)` с
  `z=-90.0d`, item-name `factor=1.0f+anim/5.0f`, scale
  `(1.0f/factor,(factor+1.0f)/2.0f,1.0f)`, anchor `(x+8,y+12)`, call-site
  `x=width/2-90+20*slot+2`, `y=height-16-3`. Descriptor'ы `sj.a(String)I`,
  `sj.b(String,III)V`, `bb.a/b(Lsj;Lji;Liz;II)V`, `ix.a:[Liz;`, `iz.b:I`,
  `uu.bf:Lak;`, `Minecraft.h/p/q`.
- Instruction order пинится точно: **133** инструкции `uq.b(FII)V`, **88**
  `uq.a(IIIF)V`, **27** sleep-alpha (offset + нормализованный javap-текст).
  Любая пропавшая, лишняя или переставленная инструкция/константа отклоняется.
- Таблицы (bytecode-derived, exact f32/f64, raw bits):
  - `portal.tsv` — **6 строк**: `f in {0,0.25,0.5,0.75,1,2}` → alpha bits;
    `0→3e4ccccd`, `0.25→3e500000`, `0.5→3e800000`, `0.75→3ee80000`,
    `1→3f800000`, `2→40000000`; `z_bits` = f64 `c056800000000000`.
  - `damage.tsv` — **111 строк**: sleep timer `0..110` → factor bits, alpha
    `(int)(220.0f*f)`, color `(alpha<<24)|1052704` (8-hex). Примеры:
    `100 → 3f800000/220/dc101020`, `105 → 3f000000/110/6e101020`,
    `110 → 00000000/0/00101020`.
  - `item_name.tsv` — **5 строк**: time `{0,10,20,30,40}`, partial `0.0f` →
    anim bits, pushed, factor/scale-x/scale-y bits (`-` при pushed=0), anchor
    bits при закреплённой геометрии 320x240/slot 0 (`42a00000`, `43690000`).
- Все промежуточные f32-операции округляются до binary32; таблицы независимо
  сверены одноразовой javac/java-программой в `/tmp` (в репозиторий не входит).

### Команды и результаты

```text
python3 tests/python/test_redstone_render_corpus.py --live --write   # один раз
  → PASS: 188 cases, 4362 vertices; два независимых JVM-прогона побайтово равны;
    native_sha256_runs = [de3ce33a…6ecc, de3ce33a…6ecc]
python3 tests/python/test_redstone_render_corpus.py
  → exit 0 (offline: strict parse + audit pins)
python3 -m unittest tests.python.test_redstone_render_corpus -v
  → Ran 11 tests … OK (skipped=1: live требует BETA_LIVE_REDSTONE_RENDER=1)
git diff --cached --check → PASS, exit 0
git diff --check → PASS, exit 0
python3 tools/oracle/lava_render_corpus.py --live --write   # один раз
  → PASS: два независимых JVM-прогона побайтово равны;
    cases=44 vertices=1242 nether_cases=4 nether_vertices=54;
    native_sha256=cf8fe02bc872ce8848456d63877e2527561a7b52d887f5470032c0656ee1f3d2
python3 tools/oracle/lava_render_corpus.py
  → PASS (offline: strict parse + audit + input matrix)
python3 -m unittest tests.python.test_lava_render_corpus -v
  → Ran 12 tests ... OK (skipped=1: live test без BETA_LIVE_LAVA)
BETA_LIVE_LAVA=1 python3 -m unittest tests.python.test_lava_render_corpus.LiveLavaRenderTests -v
  → OK (1 test; повторный live-прогон сверен с committed fixture)
git diff --check → PASS
```

Полный `python3 tools/check.py` по карточке намеренно не запускался.
python3 tools/oracle/hud_p4d_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS: pinned client JAR, 8 P4d + 3 supporting class hashes,
    uq/ub/uu/ak/ix/iz/gs/dc/Minecraft/bb/sj bytecode evidence and instruction
    order, 6 portal rows, 111 sleep-tint rows and 5 item-name rows
    (bytecode-derived, not native)
python3 -m unittest tests.python.test_hud_p4d_audit -v
  → Ran 36 tests in ~22 s ... OK
git diff --cached --check
  → PASS
```

Полный `python3 tools/check.py` и cargo-проверки по карточке намеренно не
запускались: Rust в C01 не менялся, а `check.py` запрещён инструкцией.

### Хеши (SHA-256)

```text
native.tsv                    de3ce33a655164b58c55cce55e802f23e68c616255d465e876204a07e5c76ecc
audit.json                    819d1f3b249569bc92c0db583541fc94e943953753611f0d86c758d20dc3be79
input.tsv                     c8656252467dcfa6f68231fca23735372bf720db3c6d85213503ca2f3232c6b6
RedstoneRenderOracle.java     e75ddd8ea85f5f1409daf40909ac234fed95e54eb4d0c92003d0f4b6ce0117b6
test source                   b0a8cc655496f5c3508940b9cb97d13dc1c1f976af4fc43b0cc8fdf8e8778487
LWJGLException stub           cce94ebd4d32eb889a9150e0faf4bdbd1a0964ffe7b494a4f1e4a52629e4023a
suite                         e874fcd7a16011fe4b240e3d38c459a3508de59ec993c34ee657ee971ab545de
client JAR                    af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
```

Классы закреплены в заголовке и audit: `uu cv nw xp sm db xr oi wo jq h ut xq e
vm rw ln jj bt` (19 SHA-256 + CodeSource каждого = закреплённый JAR).

### Что доказано (native execution)

- Настоящий `cv.b` исполнен из закреплённого JAR 188 раз; вершины получены из
  реального `nw`-буфера, а не переписанной формулы. GL draw/flush не
  вызывались, native World/Chunk не загружались.
- Все 188 состояний, кроме закреплённых пустых, дают вершины. `head-36-*`
  (`ut`, render type -1) через `cv.b` возвращает `false` и 0 вершин; это
  зафиксировано как единственные пустые cases, а не ослабление фикстуры.
- `chest 54` через `cv.b` рисует обычный 30-вершинный куб; настоящая
  tile-entity модель сундука этим путём не захватывается.
- wire 55: metadata 0..15 меняет цвет вершин (напр. `ff00004c` → `ff0032ff`),
  но не позиции; боковые соединения меняют UV. Закреплённый рендерер не
  воспроизводит заявленную в карточке «высоту по мете»; это честный native факт.
- Два независимых JVM-прогона побайтово равны; любая мутация вершины, порядка
  cases, счётчика, заголовка или world-call отклоняется parser'ом/audit'ом.

### Ограничения

- Синтетический `xp`-proxy, а не полный World/Chunk: brightness постоянная
  1.0, нет освещения/погоды/redstone-обновлений; соседи — только stone или wire
  с meta 0. Активное поле `sm.a` не симулируется; захваченный render path его
  не читает для wire-соседа (ветка `sm.e` по id).
- Сравнивается только геометрия Tessellator (позиции/UV/цвет/normal/light),
  не пиксельный паритет.
- C02-команда `python3 tools/oracle/redstone_render_corpus.py` в этом worktree
  не существует: ownership C01 ограничен `tests/python/test_redstone_render_corpus.py`,
  поэтому checker/CLI живёт в нём (`python3 tests/python/test_redstone_render_corpus.py`).
  Координатору нужно либо использовать этот путь, либо явно назначить
  `tools/oracle/redstone_render_corpus.py`.

### Следующий шаг

A01: `crates/beta-view/src/redstone.rs` + `redstone_probe`, побитово
воспроизводящий `tests/fixtures/redstone_render/native.tsv` (все 188 cases,
включая 6 пустых head-36). A02: подключение к `render.rs` и block-mapping
только доказанных состояний. C02: strict `cargo test --locked --offline -p
beta-view -p beta-viewer --all-targets`, затем `python3 tools/check.py`.
Координатору: принять `c30fa16603afadfac54500931de709be5c9107b1` и этот handoff.
### Счётчики и хеши (SHA-256)

```text
основные кейсы/вершины        44 / 1242
Nether кейсы/вершины         4 / 54
всего вызовов cv.b           48 (1296 вершин)
native.tsv                   cf8fe02bc872ce8848456d63877e2527561a7b52d887f5470032c0656ee1f3d2
audit.json                   951804ba6969b9287316aebf438d05344a642fc905bee2e321a57626e415460c
input.tsv                    17689a75ebffb63c5d78e53fb54a7ee76d02cba2854c49042d6f456a17c3daaa
provenance.md                a664823568e074482910866941451dbeb13e2e7776292eec16ce476c9703ffb4
LavaOracle.java              b53c6b984ffe789954983c668e8e2b000c175bf3fc48ffc0bfcdd59fd6a66c17
lava_render_corpus.py        674cd79af2a8981912272e1eb4e37798050aaa115833c178fb1393a6f92fadfe
test source                  e8d226a77ad2871538c3c0cdbc0a505139a1748db27a3fe35a9c4edb05293274
client JAR                   af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
```

### Что доказано (native execution)

- `cv.b(uu,int,int,int)` для ID 10/11 (все meta 0..15 и 12 соседних
  конфигураций) исполнен из закреплённого JAR; 44 основных кейса побайтово
  совпадают с ранее закоммиченной lava-фикстурой.
- Nether-сцены при dimension -1 дают стабильную геометрию на y=0/32/126:
  всего 54 вершины; два JVM-прогона побайтово одинаковы.
- Классы/JAR/CodeSource закреплены; любая мутация документа, audit или
  dimension отклоняется.

### Ограничения

- `dimension -1` не наблюдаем через `xp`/`cv.b`: Nether-кейсы доказывают
  геометрию в Nether-координатах с явной записью dimension, а не
  dimension-зависимое поведение.
- Rust-сторона не менялась: `cargo test` не запускался. Существующий тест
  `lava_native_fixture_all_vertices` получает те же 44 case/vertex строки;
  новые `nether_*` строки он игнорирует.
- Группа `lava` не зарегистрирована в `tools/parity/run.py` (ownership
  координатора); `lava_render_corpus.py` работает автономно.
- Только геометрия/атрибуты вершин: без GPU/pixel parity, симуляции потока,
  движения лавы, света и частиц. Только закреплённый client JAR,
  Linux/amd64, JDK 17.

### Следующий шаг

A01: аддитивно поддержать ID 10/11 в `crates/beta-view/src/fluid.rs` и
Nether-строки корпуса; C02: принять фикстуру и зарегистрировать группу
`lava` в parity runner.
portal.tsv      60c41aa4d7016fd529999b147e33dffb0a3f71a7331b8e59c9c796db103ce5e8
damage.tsv      3929e67f5f63d10e566338da476ffe90d25652e43ee46d9bd25e42d5e0069bb7
item_name.tsv   8a7aa1ebf37d7a6d22cbb99ab477b8184891c03132a21fda49f27a7aed956b0a
audit.json      1b1850cc2966865c43a4e6e3d7b3118461942b4dc0807ed7ad8c1060e257de7c
provenance.md   b35a12d8bf9a7ebe995eb37547f98174eaa7e7c1191bfd997132fe2c6eb019a2
oracle source   1024a808bfd8b0182e94a2c4f5d1364152d922579753b76679015d50599b1edd
test source     a9063a66af032dcd88379ee2795024fee423e67e0c2243337729b58fc54579c8
client JAR      af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
```

### Что доказано vs bytecode-derived

- Доказано по закреплённому JAR: JAR/class-хеши, дескрипторы методов, точный
  порядок инструкций трёх методов, константы, blend-режимы, источник UV
  `uu.bf`/`ak.bm`, восстановление GL-состояния.
- Bytecode-derived (не native execution): все три таблицы. У трёх приватных
  методов нет GL-free точки входа — портал и имя предмета вызывают
  GL11/RenderItem, оттенок сна вызывает GL11 через `ub.a(IIIII)V`; это явно
  записано в `audit.json` (`capture.native_execution=false`) и `provenance.md`.

### Найденное расхождение с черновиком

- `dc.P()` разрешается в `gs.P()`, который возвращает `gs.a` — это
  **SleepTimer** (NBT `SleepTimer`, растёт до 100 во сне, сбрасывается на 110
  после пробуждения), а не health/prev-health. Поэтому `damage.tsv` построен
  по sleep timer `0..110`, а «damage/health»-атрибуция черновика зафиксирована
  как несоответствие байткоду в `audit.json` и `provenance.md`. Поля здоровья
  в окне 1032..1132 не используются.

### Ограничения

- Нет pixel parity: текстуры, результат blend и шрифт не рисуются.
- `uu.bf.bm` — runtime-значение реестра блоков; утверждается только формула UV
  и её bytecode-источник, не численное значение `bm`.
- Item-name anchor закреплён для partial `0.0f`, логического viewport 320x240 и
  слота 0; scale-значения от этой геометрии не зависят.
- Только закреплённый client JAR; мир и save не читались и не писались.
  Платформа: Linux/amd64, JDK 17.

### Следующий шаг

A01: реализовать `crates/beta-viewer/src/hud_overlay.rs` аддитивно (portal/
sleep-tint/item-name state и vertices), сравнивая raw bits с этими таблицами и
атомарно отклоняя невалидные значения; затем C02: `python3
tools/oracle/hud_p4d_audit.py --jar ../.local/minecraft/client-b1.7.3.jar`,
`python3 -m unittest tests.python.test_hud_p4d_audit -v`, `cargo test --locked
--offline -p beta-viewer --all-targets`, `python3 tools/check.py`. Координатору:
принять `995eb444a4c10d5319bc44daee9289462bbd89b0` и этот handoff.

## UI-PIXEL-PARITY-001-C02 — финальный парный прогон GUI1/GUI3 и закрытие (эта сессия)

- Задача: `UI-PIXEL-PARITY-001-C02` только. Worktree
  `/home/andrew/173st/ui-pixel-c02`, ветка `agents/ui-pixel-c02`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Предпосылки C01
  (policy v2, comparator, inventory capture) и A01 (in-game GUI scale из
  закреплённой настройки) приняты и не переоткрывались; fixtures и policy v2
  не менялись. Чужие worktree/refs/status не трогались.
  `docs/tasks/status/codex.json` не менялся: записи UI-PIXEL-PARITY-001 в
  `docs/tasks/queue.json` этого worktree нет.
- **SHA коммита с кодом/тестами: `04ee1ca2bfa47fa3f2e317f230b5fd2ef2542d27`**
  (`UI-PIXEL-PARITY-001-C02: pinned in-game GUI scale in viewer smoke`); этот
  handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/UI-PIXEL-PARITY-001.md` (секция C02),
  C01 handoff (`git show d98277f:docs/handoffs/codex.md`: handoff-коммит C01 не
  входит в историю этого worktree, код C01 присутствует через `5c9360b`),
  A01 handoff в `docs/handoffs/agy.md`, `AGENTS.md`, `docs/workflow.md`.
## ENTITIES-004-C01 — native v2 oracle мобов, pinned corpus и parity runner (эта сессия)

- Задача: `ENTITIES-004-C01` только (Rust A01/A02 и C02 не выполнялись). Ветка
  `agents/entities-004-c01`, worktree `/home/andrew/173st/entities-004-c01`;
  модель SubQ Savant 1.4 Free (opencode), без делегирования. Чужие worktree/refs/
  статусы не трогались; `docs/tasks/status/codex.json` не менялся.
- **SHA коммита с кодом/фикстурами/тестами: `6098f61169bfd432baa5ebd092682acfcc1423f4`**
  (`ENTITIES-004-C01: native v2 mob oracle, pinned corpus and parity runner`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью `docs/tasks/ENTITIES-004.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`.
  `config/local.toml` присутствует. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (1465375 байт).

### Файлы

- `tools/viewer_smoke.py` — `ingame_profile(width, height, setting=0)` теперь
  считает scale нативным `qq` (`gui_scale`) от закреплённой настройки, а не
  только auto; setting 0 сохраняет прежний auto-путь. `capture_inventory_screen`
  передаёт `BETA_MENU_GUI_SCALE`, `ingame_gui_scale_source` описывает
  setting-путь.
- `tests/python/test_viewer_smoke.py` — новый
  `test_ingame_profile_uses_pinned_gui_setting`: 854x480/1 → 1,
  1280x720/3 → 3, 854x480/3 → 2 (setting — верхняя граница), setting 0 → auto 2.
- этот handoff.

### Команды и результаты

```text
cargo build --locked --offline -p beta-viewer
  → Finished dev profile in 1m 20s
python3 -m unittest tests.python.test_viewer_smoke -v
  → Ran 11 tests ... OK
python3 -m unittest tests.python.test_menu_pixel_parity tests.python.test_viewer_smoke tests.python.test_native_ui_capture -v
  → Ran 49 tests in 4.883s ... OK (48 C01 + 1 новый)

env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_world_frame_capture.py --profile 1280x720-gui3 \
  --save-fixture tests/fixtures/ui_parity/ui_saves.json --screen inventory \
  --runtime artifacts/ui-pixel-parity/gui3/native-runtime \
  --output artifacts/ui-pixel-parity/gui3/native \
  --emit-prism artifacts/ui-pixel-parity/gui3/rust-prism
  → PASS: native inventory 4ea7330ba65ca4d9c6da02303e354d79ec920c0bbced6109d9099887ade47079 profile=1280x720-gui3
    attempt 2; attempt 1 отклонён ImageMagick import race (записан в
    rejected_attempts); actual_viewport_window 1280x720 at (0,0);
    bad_file_descriptor_in_log=false; chrome 1.0 (4484/4484);
    HUD hotbar 1.0 (1444/1444); inventory-1/2 идентичны в region union
    (0 различающихся из 173844); escape_returns_hud=true; guiScale 3;
    en_US; TZ=UTC в окружении запуска (в манифесте TZ=None, policy это
    допускает)

cd artifacts/ui-pixel-parity/work/gui3
env -u WAYLAND_DISPLAY TZ=UTC BETA_MENU_WINDOW_SIZE=1280x720 BETA_MENU_GUI_SCALE=3 \
  xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 /home/andrew/173st/ui-pixel-c02/tools/viewer_smoke.py \
  --binary /home/andrew/173st/ui-pixel-c02/target/debug/beta-viewer \
  --in-game-screen inventory --output rust
  → exit 0: game_window_size 1280x720, ingame_gui_scale 3, logical_size
    [427,240], inventory-1/2 SHA b24d72c1c4b7d3e463fd2fdcccd81f5e8763e97eb8e51673364ecd23ca67997e
    (идентичны), stability в region union 0 differing, chrome/HUD 1.0,
    escape_returns_hud true

env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 tools/oracle/native_world_frame_capture.py --profile 854x480-gui1 \
  --save-fixture tests/fixtures/ui_parity/ui_saves.json --screen inventory \
  --runtime artifacts/ui-pixel-parity/gui1/native-runtime \
  --output artifacts/ui-pixel-parity/gui1/native \
  --emit-prism artifacts/ui-pixel-parity/gui1/rust-prism
  → PASS: native inventory ae6b4cb477bcd6a824f00a664aaa4a3680a4dd08aa262ce944f831586ff5fafa profile=854x480-gui1
    attempt 1; rejected_attempts пуст; actual_viewport_window 854x480 at
    (0,0); bad_file_descriptor_in_log=false; chrome 1.0 (4484/4484);
    HUD hotbar 1.0 (1444/1444); inventory-1/2 идентичны в region union
    (0 из 19316); escape_returns_hud=true; guiScale 1; en_US

cd artifacts/ui-pixel-parity/work/gui1
env -u WAYLAND_DISPLAY TZ=UTC BETA_MENU_WINDOW_SIZE=854x480 BETA_MENU_GUI_SCALE=1 \
  xvfb-run -a -s '-screen 0 1400x900x24' \
  python3 /home/andrew/173st/ui-pixel-c02/tools/viewer_smoke.py \
  --binary /home/andrew/173st/ui-pixel-c02/target/debug/beta-viewer \
  --in-game-screen inventory --output rust
  → exit 0: game_window_size 854x480, ingame_gui_scale 1, logical_size
    [854,480], inventory-1/2 SHA a0844011c4d9dbcb1db3dde470288b5c0a7db9ba979e6bcf76221f90a407c619
    (идентичны), stability в region union 0 differing, chrome/HUD 1.0,
    escape_returns_hud true

python3 tools/oracle/menu_pixel_parity.py \
  --native artifacts/ui-pixel-parity/gui3/native/manifest.json \
  --native artifacts/ui-pixel-parity/gui1/native/manifest.json \
  --rust artifacts/ui-pixel-parity/work/gui3/rust/report.json \
  --rust artifacts/ui-pixel-parity/work/gui1/rust/report.json \
  --policy tests/fixtures/ui_parity/pixel_policy_v2.json \
  --screen inventory --report artifacts/ui-pixel-parity/pixel-report.json
  → 1280x720-gui3/inventory: PASS residual=0
    854x480-gui1/inventory: PASS residual=0
    VERDICT: PASS ... policy_sha256=3f3ccbe2e6587911abb8bfa95de6beb13380e4687749ab83c5066f5b909730d1

cargo test --locked --offline -p beta-viewer --all-targets
  → exit 0 (lib 182 passed; binary 310 passed, 3 ignored; все targets ok,
    0 failed)
cargo fmt --all -- --check → PASS, exit 0
git diff --check → PASS, exit 0
- `tools/oracle/src/EntityMobOracle.java` — аддитивный v2-режим
  (`EntityMobOracle <jar> v2`); v1-режим и его вывод не изменены.
- `tests/fixtures/entities/native_v2.tsv` (новый) — v2-документ.
- `tools/oracle/entities_corpus.py` — аддитивный `--v2` (строгий парсер,
  audit-проверки, live/write/offline).
- `tools/parity/entities_run.py` — аддитивный `--v2` runner (группа
  `entities-v2` в отчёте).
- `tests/python/test_entities_corpus.py` — 7 новых v2-тестов.
- `tests/fixtures/entities/{audit.json,provenance.md}` — **только source-pin**
  (см. ниже), `native.tsv` не изменён.
- этот handoff.

### Что сделано

- v2 исполняет только настоящий код закреплённого JAR на
  `Unsafe.allocateInstance`-экземплярах подклассов `bx/ww/cn/fr` (конструкторы не
  вызываются), с синтетическим `fd`-миром и RNG через reflection
  (`sn.bs = new Random(seed + offset)`, `fd.r = new Random(seed)`). Проверяются
  JAR SHA и CodeSource + SHA-256 **25** классов
  (`sn ls gs ii bg gz jc fw dh d hl ju cy fd eq iz nu bx ww cn fr sl gm uu ix`).
  `uu` инициализируется до `fr` (static bow `fr` тянет реестр предметов); никакой
  формулы в Java не переписано.
- Сценарии (по 4 seed × 2 tick × 2 input на моба, лексикографический порядок
  `Chicken, Cow, Skeleton, Spider`):
  - Cow/Chicken: `wander` (настоящий `ii.E()`), `panic` (настоящий
    `ls.a(sn,int)` → knockback `a(sn,int,double,double)`; в Beta 1.7.3 у
    EntityAnimal нет отдельного panic-AI, поэтому panic = нативная hurt-реакция:
    velocity `aP/aQ/aR`, `ac`, health, `by/au/aa/ab`, события).
  - Skeleton: `target` (настоящий `ii.g_()` → `gz.g_()`), `arrow` (настоящий
    `fr.a(sn,float)`: решение о выстреле, cooldown `ae`, yaw, pitch звука,
    arrow-y; полёт стрелы не исполняется и скорость стрелы не захватывается,
    потому что её `Random` в `sl` не засеян).
  - Spider: `target` (`cn.g_()` с brightness-gate), `melee` (`cn.a(sn,float)`
    на близкой дистанции → `gz.a`), `leap` (`cn.a` на дистанции 4.0: ветка
    `nextInt(10)==0 && aX` даёт `aP/aQ/aR`), `climb` (3 шага настоящего
    `ls.a_(float,float)` при синтетической стене: `aY`, `p()`, `aQ`).
- v2-документ: header `#ENTITIES_NATIVE_V2 2 <JAR SHA>`, 25 class-pin строк,
  8 row-заголовков и **184 строки данных**: registry 24, wander 32, panic 32,
  target 32, melee 16, leap 16, climb 16, arrow 16; **64 кейса**, файл 218 строк.
  Registry in_scope обновлён только в v2: 8 типов
  (`Chicken, Cow, Creeper, Pig, Sheep, Skeleton, Spider, Zombie`); в v1 осталось 4.
- `entities_run.py --v2` дважды исполняет native oracle, требует побайтово
  одинаковые stdout/audit, сверяет с `native_v2.tsv` и JAR/class-pin'ами; Rust
  `entities_probe` в этом worktree существует, но не выдаёт v2-документ, поэтому
  честный статус `not_implemented` (strict exit 1), никогда `pass`.
- Строгий парсер v2 отклоняет: неверный header/JAR, переставленные class-pin,
  missing/extra/reordered rows, неизвестный row type, неверные field counts,
  неканонические целые, uppercase/короткие hex, неизвестные event tokens,
  неверные flags. Отдельно `verify_v2_header` пересчитывает class pins из JAR.

### Команды и результаты

```text
python3 tools/oracle/entities_corpus.py --v2 --live --write   # один раз
  → PASS: ENTITIES-004 v2 native entity corpus, 64 native v2 cases, 184 rows
    (24 registry); native_v2.tsv SHA-256 5e68ee3a883f30cfa9480f38b93db0a1955131accc51956af3c0fe2300a48ae5
python3 tools/oracle/entities_corpus.py --v2
  → PASS (offline: strict parse + JAR/class pins)
python3 tools/oracle/entities_corpus.py
  → PASS: 64 native entity cases, 472 rows; native SHA-256 7ef554a8...afa47a
python3 tools/parity/run.py entities --strict
  → pass: all ordered native entity rows match; exit=0
    report: artifacts/parity/entities/run-a_bcm9n6/report.json
python3 tools/parity/entities_run.py --v2 --timeout 300
  → not_implemented: Rust entities_probe does not emit the ENTITIES-004 v2 document;
    exit=1; report: artifacts/parity/entities-v2/run-vkmswt9x/report.json
python3 -m unittest tests.python.test_entities_corpus -v
  → 14 tests, OK (1 skip: v1 not_implemented guard при наличии entities_probe)
git diff --check → PASS
```

Полный `python3 tools/check.py` по карточке намеренно не запускался.

### Парный вердикт

- **1280x720/GUI3: PASS.** exact_fraction 1.0 (173844/173844 physical,
  19316 logical), MAE 0, p99 0, max channel delta 0, pixels_over_delta_8 0,
  largest component 0 px; все восемь регионов exact 1.0, centroid shift 0.
  Исключено 747756 px. Residual pixels: пусто.
- **854x480/GUI1: PASS.** exact_fraction 1.0 (19316/19316), MAE 0, p99 0,
  max channel delta 0, pixels_over_delta_8 0, largest component 0 px; все
  восемь регионов exact 1.0, centroid shift 0. Исключено 390604 px.
  Residual pixels: пусто.
- Отчёт: `artifacts/ui-pixel-parity/pixel-report.json`, SHA-256
  `9f9892f5e85aaebeb371fabd6a0d4228e364f006855836b29625c966f5b7410b`.
  `policy_sha256=3f3ccbe2…`, `jar_sha256=af1fa04b…`,
  `save_fixture_sha256=d23bb1a5a829618a422ef692cae701eb46e4d0584f0b848c9379c591acd7069d`,
  `staged_level_dat_sha256=3f0c3e5bbd8b48c38f3ee6172b5440b3393dab1d0986424092ad268a740108d4`,
  mask_bboxes пустые (v2 inventory без масок).

### Остаточные различия

- В region union обоих профилей: **0 residual pixels**.
- Полные кадры различаются (native 4ea7330b… / ae6b4cb4… против Rust
  b24d72c1… / a0844011…): мир за панелью, модель игрока и анимация вне union
  исключены политикой; равенство полного кадра не требуется.
- Declared union 19468 vs exact 19316 logical px (152 px пересечения
  `chrome.right` и `main_slots`) — арифметика прямоугольников карточки.

### Ограничения

- Сравнивается только экран инвентаря; HUD/hotbar readiness — evidence, не
  пара. Модель игрока, «Crafting», font text и мир за панелью не входят.
- Один fixture-мир, только en_US и закреплённые профили 1280x720/GUI3 и
  854x480/GUI1; GUI1 парный только благодаря принятому A01.
- Native GUI3 потребовал вторую попытку запуска из-за гонки ImageMagick
  import (первая отклонена и записана в манифесте); GUI1 снят с первой.
- Rust Prism-дом после прогона байт-идентичен: level.dat и четыре региона в
  обоих профилях совпадают с пинами, записанными при `--emit-prism`
  (level.dat `3f0c3e5b…`; регионы `8a182955…`, `3162f6ea…`, `b9c31c5d…`,
  `fa2830e2…`).
- `artifacts/` не коммитится; отчёты и кадры остаются в worktree.

### Следующий шаг

Координатору: принять `04ee1ca2bfa47fa3f2e317f230b5fd2ef2542d27` и этот
handoff, закрыть UI-PIXEL-PARITY-001. Rust-follow-up не нужен: оба профиля
PASS с нулевыми residual pixels.
### Хеши (SHA-256)

```text
native.tsv (v1, не изменён)  7ef554a840e1a014b9ad82ac94f9c8fdb6c350a075a94f7de427554616afa47a
native_v2.tsv               5e68ee3a883f30cfa9480f38b93db0a1955131accc51956af3c0fe2300a48ae5
audit.json (v1)             0b8cbc958eb98b602d0fd9aeff103d89bf27c4640de7bfb6a9805045b1a3f1f4
provenance.md (v1)          98e6aecb3e5658811ddac858b71d946165f23df8a88302dc8876698827d665d8
EntityMobOracle.java        28f55bfc8bc76dd36794d9c96faf1b7351db62cf8ef50e0e5099e3f73af4ff5f
entities_corpus.py          e23d7bf1d58d8964ad7c32795c6beab2623c22d39807a897ca9711d2e1adbc7e
entities_run.py             09e2b3c97be767bc6dbb8cb70a9b14d4276fb41eb2f6aedd0a6d3b1438b26973
test source                 5c3ca52074c4ca32cff13698435b671897290fc50bd0ac7edee915a2b8199a8e
client JAR                  af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
```

### Что доказано (native execution)

- `ii.E()`, `ls.a(sn,int)`, `ii.g_()`/`cn.g_()`/`gz.g_()`, `cn.a(sn,float)`,
  `cn.p()`, `fr.a(sn,float)`, `ls.a_(float,float)` исполнены из закреплённого JAR;
  наблюдения получены из настоящих объектов, а не из переписанных формул.
- Wander animals даёт реальный путь через `fd.a(sn,int,int,int,float)`; panic
  даёт реальный knockback и hurt-события, а на cooldown-тике (`by=300, au=5`)
  урон не применяется.
- Spider leap: при seed 0/42 и `aX=true` `cn.a` реально выставляет
  `aP=aQ=0.4`; при `aX=false` или других seed'ах — нет. Climb: при стене
  `aY=p()=1` и `aQ` равен нативному climb-значению `0x3fbe1b08a3d70a3e`
  (0.1176), без стены `aY=p()=0` и `aQ=0xbfcd81ebbb2834ac`.
- Skeleton arrow: на `ae=0` и дистанции 4.0 реально создаётся `sl`,
  вызываются `fd.b(sn)` и звук `random.bow`, `ae` становится 30; на `ae=30`
  и на дистанции 12.0 выстрела нет (`far_fired=0`, `far_ae_after=0`).
- Два независимых JVM-прогона v2 побайтово равны; v1-вывод после изменений
  побайтово равен принятому `native.tsv`.

### Ограничения

- Rust v2-реализации нет: strict `entities-v2` = `not_implemented` (exit 1),
  паритет с Rust не доказан. v1 probe существует, но v2-документ не выдаёт.
- Brightness в синтетическом мире всегда 0.0, поэтому проверена только ветка
  `cn.g_()` для тёмного мира; светлая ветка не покрыта.
- Стрела: полёт, столкновения и урон не проверяются; начальная скорость стрелы
  исключена (unseeded `Random` в `sl`), захвачено только решение и его поля.
- «Panic» у животных означает нативную hurt/knockback-реакцию, а не отдельный
  panic-AI (в Beta 1.7.3 EntityAnimal его нет).
- Climb использует синтетическую стену и повторные `ls.a_` вызовы; это не полный
  мир и не проверка всех веток движения.
- **Отклонение от ownership:** `EntityMobOracle.java` пиннится по SHA в v1
  `audit.json`/`provenance.md`, поэтому аддитивное расширение источника сломало
  бы принятую группу `entities`. После финального изменения oracle выполнен
  v1 `--live --write`: `native.tsv` остался байтово тем же (`7ef554a8...`),
  в `audit.json`/`provenance.md` изменились только `source_sha256` и
  производный `provenance_sha256`. Registry in_scope и v1-строки не менялись.
- Группа `entities-v2` не зарегистрирована в `tools/parity/run.py`, потому что
  этот файл не входит в ownership C01. Runner доступен как
  `python3 tools/parity/entities_run.py --v2`; координатору достаточно
  аддитивного патча: choice `entities-v2`, строка в `list` и dispatch
  `from entities_run import run_entities_v2; report, path = run_entities_v2(timeout=args.timeout)`.
- Только закреплённый client JAR; платформа Linux/amd64, JDK 17.

### Следующий шаг

A01: добавить новые `MobKind`/решения в `crates/beta-core/src/entities.rs` и
v2-режим `entities_probe.rs` по контракту `entities_run.py --v2` (вход
5 колонок, выход байтово равен `native_v2.tsv`), затем A02/C02. Координатору:
принять `6098f61169bfd432baa5ebd092682acfcc1423f4` и этот handoff.

## NET-002-C02 — strict runner и protocol review для серверного среза (эта сессия)

- Задача: `NET-002-C02` только (C01/A01/A02 не переоткрывались; C03 не
  выполнялся). Worktree `/home/andrew/173st/net002-c02`, ветка
  `agents/net002-c02`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Чужие worktree/refs/status не трогались;
  `docs/tasks/status/codex.json` не менялся: записи NET-002 в
  `docs/tasks/queue.json` этого worktree нет.
- **SHA коммита с кодом/тестами: `7a1b5982d569e4a7774df394f22b4ea4f931ab19`**
  (`NET-002-C02: strict server parity runner, review and guard tests`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью: `docs/tasks/NET-002.md` (раздел C02), handoffs
  `NET-002-C01` в `docs/handoffs/codex.md` и `NET-002-A01`/`NET-002-A02` в
  `docs/handoffs/agy.md`, `AGENTS.md`, `docs/parity-testing.md`;
  `config/local.toml` присутствует. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (1465375 байт).

### Файлы

- `tools/parity/network_server_run.py` (новый) — strict runner.
- `tools/parity/network_server_review.py` (новый) — review сохранённого
  отчёта и mutation guards.
- `tools/parity/run.py` — аддитивная группа `network-server` (choices, `list`,
  dispatch), 3 строки.
- `tools/parity/verify_report.py` — dispatch `network-server` →
  `network_server_review.verify_report`.
- `tests/python/test_network_server_runner.py` (новый) — 13 тестов.
- этот handoff.

Fixtures, `tools/oracle/`, `crates/beta-protocol/src/server.rs`,
`crates/beta-protocol/examples/server_probe.rs`, `crates/beta-server`,
`Cargo.toml`/`Cargo.lock` не менялись.

### Что сделано

- Runner (`run_network_server`) для каждого документа исполняет
  `server_probe loopback|chunk` дважды, требует побайтово одинаковые повторы и
  сравнивает каждый документ с `tests/fixtures/network_server/{loopback.tsv,
  chunk_apply.tsv}` точным упорядоченным сравнением байтов (без нормализации и
  допусков): `mismatch_count`, `first_mismatch` (строка, значения,
  byte offset). Сборка probe: `cargo build --quiet --locked --offline -p
  beta-protocol --example server_probe`.
- До сравнения runner проверяет JAR SHA закреплённого клиента, SHA-256 всех
  73 guard-классов (`class_hashes_from_jar` против `provenance.json`), а также
  provenance/audit через `network_server_corpus.fixture_check()` (строгий
  разбор трёх документов, пины provenance и audit). JAR хешируется повторно
  после прогона; snapshot исходников сравнивается до/после.
- Отчёт JSON сохраняется в `artifacts/parity/network-server/run-*/report.json`:
  JAR/class hashes, fixture hashes, counts, probe binary hash, git revision и
  dirty-флаг, build/execution durations, по каждому документу fixture/output/
  repeat hashes, mismatch_count, first_mismatch, log paths; пути артефактов
  хранятся относительными к каталогу отчёта, чтобы копия дерева оставалась
  проверяемой.
- Статусы: `pass` только при точном совпадении обоих документов и двух
  одинаковых прогонах каждого; отсутствие probe → `not_implemented`
  (strict exit 1); любая ошибка/таймаут/смена исходников/JAR → `error`;
  `not_implemented`/`error` никогда не `pass`.
- Review (`verify_report`) заново выводит из сохранённых байтов: JAR и class
  hashes, fixture hashes, counts, source snapshot до/после и совпадение с
  текущими исходниками, все process records (строки/hashes), бинарь probe,
  оба исполнения каждого документа, побайтовое равенство с фикстурой и
  пересчитанный итоговый статус. `--protocol` прогоняет **44 guard'а**:
  - report-мутации: status (`fail`/`not_implemented`/`error`), mismatch-count,
    first mismatch, JAR/class/fixture hashes, counts, comparison policy,
    probe presence, пустая revision, dirty-флаг, probe binary hash,
    отрицательные длительности (общая и документа), source hashes
    до/после, process timeout/returncode, path escape и missing log,
    мутации полей документов;
  - artifact-мутации на копии дерева: сторона (`dispatch 09 ox` → `04 hg`)
    и перестановка строк loopback, nibble-мутация chunk, лишняя строка,
    усечённый бинарь, дописанный build stderr — все отклонены hash-проверкой;
  - семантические мутации документов (отклоняются и строгим парсером, и
    `fixture_check`, и сравнение даёт mismatch): сторона, строка no-op `lz`,
    порядок строк, лимит loopback, порядок `se`/`ef`, порядок массивов
    секции, nibble-перестановка, лимит chunk, `lz`-handler и лимит dispatch.
- Тесты: 13 PASS — точность сравнения и first mismatch, пины фикстур/JAR,
  строгие exit codes, отсутствующий JAR → `error` (не pass), лимиты 57/20/2,
  все документные мутации отклоняются, timeout процесса фиксируется и не
  является успехом, реальный прогон pass с двумя исполнениями на документ,
  review принимает отчёт и отклоняет мутации, protocol отклоняет
  artifact/документные мутации; отсутствие probe даёт `not_implemented`,
  который review принимает только пока probe действительно отсутствует.

### Команды и результаты (чистый `7a1b598`)

```text
python3 tools/parity/run.py network-server --strict
  → pass: server_probe reproduces loopback.tsv and chunk_apply.tsv byte-for-byte
    report: artifacts/parity/network-server/run-fb2en022/report.json; exit=0
python3 tools/parity/verify_report.py artifacts/parity/network-server/run-fb2en022/report.json --protocol
  → PASS: every network-server mutation was rejected (44 guards); exit=0
python3 tools/parity/network_server_run.py --strict --protocol
  → pass; PASS: mutations rejected=44; exit=0
python3 -m unittest tests.python.test_network_server_runner -v
  → 13 tests PASS (OK)
cargo fmt --all -- --check → PASS, exit 0
git diff --check → PASS, exit 0
```

Полный `python3 tools/check.py` по карточке C02 намеренно не запускался.

### Побайтовое сравнение

- `loopback.tsv` и `chunk_apply.tsv` совпали полностью: `mismatch_count=0`,
  `first_mismatch=null` для обоих документов; оба документа реально
  исполнены Rust-probe (два прогона на документ, 4 исполнения + сборка = 5
  процессов в отчёте).
- Нативная сторона в C02 не исполняется заново: это принятая C01-фикстура,
  revalidated strict-парсером, provenance/audit и SHA-256 guard-классов
  фактического JAR. Live-захват оракула — приёмка C03.

### Отчёт и хеши (SHA-256)

```text
report.json (run-fb2en022) 378538648d01982835f58c88939f3317597d12b0392cc0863c5659a5106b7f10
probe binary              e6be57c617379d00bd685899431e06959968b2aae633e372fb7ca3b57c88f609
status                    pass, mismatch=0, rust_dirty=false
rust revision             7a1b5982d569e4a7774df394f22b4ea4f931ab19
loopback.tsv/output       d7090bb3e4878da604ef98909781c71d18b2045c18602296d531c8ea9a7a6719
chunk_apply.tsv/output    b2bc861f2c8fe7c790b3d12b4378adb166c1d2c7354837b0d438cf1cdab2e7fb
dispatch.tsv              d77de3fa2eab8464868c38ef9432d28fd714aafa2643d32a562b5c02671121c7
provenance.json           d7007fd6a2306b019404776ceebedb18c1a8e8eda426fd9072763ab6ce415cee
audit.json                218cba5dcb173a3a80c9f0c5740e97ca71eeb1d9a0639ebb0496e5e2d2a05aba
client JAR                af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
build duration            144.0 ms; run duration 571.263 ms
```

### Ограничения

- Нативная сторона C02 — закреплённая C01-фикстура, а не повторный live-JVM
  захват; live-режим остаётся за C03 (`network_server_corpus.py --live`).
- Loopback ограничен одной фиксированной последовательностью из 13 пакетов
  и одним wrong-side disconnect; у Rust-сервера это документированная
  адаптация (сервер сам отклоняет clientbound `hg` и отвечает `0xFF`), а не
  нативный серверный паритет: server JAR отсутствует.
- Chunk-кейсы покрывают block/meta/blockLight/skyLight без сущностей и
  tile entities; no-se control обязателен, хотя формальный лимит ≤2
  применён к двум `se`-кейсам (задокументировано в C01 provenance).
- Тесты и review доказывают строгость контракта и сохранённых артефактов, а
  не полный multiplayer/симуляцию мира.
- Только закреплённый client JAR; платформа Linux/amd64. Rust-probe JAR не
  читает (JAR SHA в заголовке — пин происхождения), но runner/review
  проверяют фактический JAR.

### Следующий шаг

C03: `python3 tools/oracle/network_server_corpus.py --live --write`,
`python3 tools/oracle/network_server_corpus.py`,
`python3 tools/parity/run.py network-server --strict`,
`python3 tools/parity/verify_report.py artifacts/parity/network-server/run-*/report.json --protocol`,
`cargo test -p beta-protocol -p beta-server --locked --offline`,
`cargo build --workspace --all-targets --locked --offline`, `python3 tools/check.py`.
Координатору: принять `7a1b5982d569e4a7774df394f22b4ea4f931ab19` и этот handoff.

## SAVE-002-C01 — native full loaded-world quit-path oracle, pinned corpus и strict runner (эта сессия)

- Задача: `SAVE-002-C01`; ветка `agents/save-full-c01`, worktree
  `/home/andrew/173st/save-full-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust (A01/A02) и C02 не выполнялись; чужие worktree/refs/status
  не трогались.
- **SHA коммита с кодом/фикстурами/тестами: `7ca92399bc146111b88c90dfc151beb0318011ee`**
  (`SAVE-002-C01: native full-save oracle, pinned corpus and strict runner`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью `docs/tasks/SAVE-002.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`.
  JAR SHA до/после: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (1465375 байт). Source manifest до/после каждого прогона совпадал; source world
  только stat/read/hash/copy.
- Файлы: `tools/oracle/src/SaveFullOracle.java`,
  `tools/oracle/src/SaveFullVerify.java`, `tools/oracle/save_full_corpus.py`,
  `tools/parity/save_full_run.py`, `tools/parity/run.py` (аддитивная группа
  `save-full`), `tools/parity/verify_report.py` (dispatch),
  `tests/python/test_save_full_runner.py`,
  `tests/fixtures/save-full/{full.tsv,native.tsv,audit.json,provenance.md,tile-entity/chest.json}`,
  этот handoff.

### Что сделано

- `SaveFullOracle` исполняет настоящий quit-path закреплённого клиента:
  проверяются JAR SHA и SHA-256 + CodeSource **39** классов
  (`mx fm ld to qj hz rj as ij nu ei sn ls gs lm fd xa uu kx cl bf ow ix iz hc yb
  sp xp rh vi gm jc wi dl js p sz eb in`). `W extends fd` аллоцируется через
  `Unsafe` (конструктор не вызывается), `mx(worldDir,"",false)` и `mx.c()` —
  настоящие, `kx` тоже аллоцируется через `Unsafe` (в закреплённом class-файле
  нет ни одного конструктора), поля `e=new ld(worldDir)`, `g=W`,
  `f=new lm[1024]`; `z=new hc(mx)`, `t=xa.a(0)` после `xa.a(0).e()`,
  `d=new ArrayList()`, player-case кладёт `P extends gs` в `d`.
- 25 чанков сцены spawn-centered 5×5 (`cx,cz in [-3..1]`, spawn chunk
  `(-1,-1)`) читаются `ld.a(W,cx,cz)` в `f[(cx&31)+32*(cz&31)]`, `lm.r=W.t()`;
  правки идут по порядку `lm.a(x,y,z,id,meta)` с проверкой source id/meta.
- Сохранение — только настоящий цикл `while (!W.a(i++)) {}`: на первом вызове
  `D()` пишет `level.dat` (проверено: `SizeOnDisk` первого save равен source,
  хотя чанки ещё не сохранены), затем `kx.a(false,null)` сохраняет не более
  двух dirty чанков за вызов (all25 = 13 вызовов). Reload: `mx.c()`,
  `ld.a` затронутых чанков, `gs.e` player, проверка всех полей и инвентаря;
  затем вторая правка + save + reload. `second-save` делает два save без
  перечитывания `ei` между ними.
- `full.tsv` — строгий corpus из **10** обязательных case-классов
  (`all25, cross-region, entity, player, both, no-edit, metadata, new-region,
  tile-entity, second-save`), каждый на отдельной disposable copy. Формат:
  `edit/player/clock/weather/setup(drop-region|inject-tile-entity)/case`;
  player-row содержит все 18 native-полей, main+armor inventory, варианты
  `SpawnX/Y/Z` (`player`) и без (`both`); `metadata` — log 17 meta 0→1;
  `tile-entity` внедряет pinned Chest compound в r.0.0 slot 33 (мутация
  закреплена hash'ем); `new-region` закрывает `rj` cache, удаляет `r.0.0.mcr`,
  правит чанк из него и сохраняет.
- `save_full_corpus.py`: строгий ASCII/TSV-парсер (порядок и форма 10 cases,
  canonical integers, hex-bit floats, ranges), source manifest/pristine copies
  с маркерами `SAVE-002 copied inputs`, инъекция tile entity в disposable copy,
  native capture, канонические проекции, режимы `--live` (два независимых JVM
  прогона; без `--write` сверяет с committed pins) и `--write`, `audit.json`/
  `provenance.md`, mutation guards.
- Каноническая строка (`CANON_FIELDS`): `case_id level_known_sha256
  player_nbt_sha256 chunks_sha256 regions_sha256 last_played_status
  size_on_disk_status level_dat_old_status new_region_status reload_native
  reload_rust`. `player_nbt_sha256` — exact bytes Player tag (native order),
  `chunks_sha256` — 25 sorted `cx,cz` проекций (exact Level bytes либо
  normalized для entity-чанков + canonical multisets), `regions_sha256` —
  sorted `rx,rz:slot:payload_sha256;...` всех занятых слотов четырёх регионов.
  Compressed bytes, offsets, sector counts и timestamps не сравниваются;
  allocation policy проверяется по header-audit каждой стороны отдельно.
- `save_full_run.py` регистрирует группу, исполняет native сторону один раз в
  strict-run и сравнивает canonical rows с `native.tsv` (детерминизм
  подтверждён двумя прогонами corpus `--live`); Rust probe
  `crates/beta-viewer/examples/save_full_probe.rs` отсутствует → честный
  `not_implemented` (strict exit 1). Контракт probe описан в docstring файла.
  `verify_report.py --protocol` прогоняет guard'ы: мутации каждого
  canonical поля, missing/extra/reordered rows, timestamp-only (ignored),
  neighbor payload, chunk block byte, player byte, second-save formula.

### Команды и результаты

```text
python3 tools/oracle/save_full_corpus.py --live --write --timeout 600
  → PASS: SAVE-002 native full-save corpus; cases=10;
    rows_sha256=37610e92f18729dc4c18c5366bd2a7ec4e1cb55d4be306971063a031a5f0a319;
    classes=39 (два независимых JVM прогона canonically identical)
python3 tools/oracle/save_full_corpus.py
  → PASS (offline: strict parse + audit + provenance)
python3 tools/parity/run.py save-full --strict
  → not_implemented: Rust save_full_probe source is absent; native C01 oracle
    executed and matched its pin
    report: artifacts/parity/save-full/run-wvujmdxl/report.json; exit=1
python3 tools/parity/verify_report.py artifacts/parity/save-full/run-wvujmdxl/report.json --protocol
  → PASS: mutations rejected=15 ignored=1
    PASS: saved save-full evidence: cases=10 status=not_implemented
python3 -m unittest tests.python.test_save_full_runner -v
  → 17 PASS
python3 tools/parity/run.py save --strict --timeout 600   # SAVE-001 regression
  → pass: all canonical save rows match
cargo fmt --all -- --check → PASS
git diff --check → PASS
```

Полный `python3 tools/check.py` по карточке C01 намеренно не запускался.
Дополнительно `SaveFullVerify` прогнан на native-копиях: `all25`, `player`,
`tile-entity`, `new-region` (3 задокументированных отсутствующих чанка) и
`second-save` (вторая копия) → `ok`, повторная правка+save+reload проходит.

### Хеши фикстур (SHA-256)

```text
full.tsv             7e68d9690e1ffe259b7276c23964e9af07f48891b961dd05ceeedf40ba9ffc87
native.tsv           37610e92f18729dc4c18c5366bd2a7ec4e1cb55d4be306971063a031a5f0a319
audit.json           abdbbb1439d44a180dc61b1d9658f1176d6e9db3c97ab539be0cb7dc277d1c1a
provenance.md        ca9ddce8cb05d3c11b60db442524cec44ba12f2657c2ce570a8f2b78a88d0301
tile-entity/chest.json 3cfc4b53cb324c2c6f7b3aff72d90a2672aef47788932c3bafff72b17ce0db71
SaveFullOracle.java  f370dc923784b3183da43fb90c284dfc755e0edd213a76a16e3bc044d63492ee
SaveFullVerify.java  fc31e5af926a78c8c32246e73e1e6e229121e61732236100df90fd1539266968
save_full_corpus.py  1eafb6a3c2009ea491859756af387090b67c0651ef4765d7bc0d6ea0f5fb7ecd
save_full_run.py     d279eac89b8286af49e98f7e3b57c12afddee93a06e50c9ada8aa1ce4f756838
test source          d19ff872a2f978969db7a10dfe71d9849a5bab83fb88c8566e55802cd00c5ffe
```

### Что доказано (native execution)

- Реальный quit-path: `level.dat` пишется до чанков (первый save во всех 10
  cases несёт source `SizeOnDisk`), порция — 2 dirty чанка на вызов. 25 чанков
  из четырёх регионов загружены и перечитаны; `all25` пишет все 25 слотов,
  `new-region` создаёт файл заново: delta `12288` = header 8192 + один sector.
- Player: все 18 native полей `gs.d` записаны и перечитаны; `Score` исчезает;
  armor (100–103) в `Inventory`; `SpawnX/Y/Z` присутствует только в `player`
  варианте; `Sleeping=1/SleepTimer=42` (`both`) реально записаны в NBT, а
  `gs.a` при чтении будит игрока (зафиксированный native факт).
- Opaque preservation: multiset Sheep entity в чанке `(0,-3)` и внедрённого
  Chest tile entity в `(1,1)` до/после round-trip канонически равны.
- `level.dat` rotation: после первого save `level.dat_old` = source
  `level.dat`; в `second-save` после второго save = первый save.
- `second-save`: второй `level.dat` несёт `SizeOnDisk` = source + delta
  первого save. В закреплённом мире `qj` переиспользовал сектора, поэтому оба
  delta = 0; формула всё равно проверяется mutation-тестом.
- `new-region`: остальные 3 незагруженных чанка r.0.0 теряются (документировано,
  22 из 25 чанков остаются); `no-edit`/`player` не меняют region-файлы
  (`regions_byte_identical=true`).
- Два независимых JVM прогона дают одинаковые canonical rows и audit pins;
  любая мутация строки/поля/манифеста/timestamp-класса отклоняется.

### Ограничения

- Rust-реализации нет: strict статус `not_implemented` (exit 1), паритет с
  Rust не доказан. `SaveFullVerify` проверен только на native-копиях.
- Только 25 загруженных чанков сцены и один player; нет streaming, runtime
  entities/tile entities, DIM-1, удаления чанков.
- Edits только brightness-preserving (`stone→dirt`) и metadata-only (`log`);
  light-changing edits не классифицированы. Light arrays проходят native
  round-trip, но не сравниваются с Rust light engine.
- `new-region` по определению не является продолжением всего мира.
- `Pos` в corpus задаётся в exact saved NBT units (eye point); oracle держит
  `bo=0`, поэтому сохранённое значение равно aN. `Sleeping=1` проверяется по
  записанным bytes, не по перезагруженному объекту (native wake).
- `SizeOnDisk` accumulation в этом мире численно нулевая из-за sector reuse:
  ненулевой delta не продемонстрирован, только формула и её mutation guard.
- Только закреплённый client JAR; JDK 17 исполняет Java 8 синтаксис.

### Следующий шаг

A01: реализовать в `beta-core` полные native player/level writers, height
rebuild, multi-slot + new-region transaction и `save_full_core_probe` по
протоколу `save_full_run.py`. A02: `save_full_probe` на viewer save pipeline
(F6 + reopen/continue) с тем же raw-row/audit контрактом. Затем C02:
`python3 tools/oracle/save_full_corpus.py --live --write`,
`python3 tools/parity/run.py save-full --strict`,
`python3 tools/parity/verify_report.py artifacts/parity/save-full/run-*/report.json --protocol`.
Координатору: принять `7ca92399bc146111b88c90dfc151beb0318011ee` и этот handoff.

## DIMENSIONS-003-C01 — native Nether terrain oracle (qn via wd), fixtures и guard-тесты (эта сессия)

- Задача: `DIMENSIONS-003-C01`; ветка `agents/nether-c01`, worktree
  `/home/andrew/173st/nether-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust (A01) и viewer (A02) не писались; чужие worktree/refs/status
  не трогались.
- **SHA коммита с кодом/фикстурами/тестами: `10e585977a6b8a350c661d5d581daf4a008177b7`**
  (`DIMENSIONS-003-C01: native Nether terrain oracle, pinned fixtures and guard tests`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью `docs/tasks/DIMENSIONS-003.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`. JAR SHA
  до/после: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (1465375 байт). `docs/tasks/status/codex.json` не менялся: записи DIMENSIONS-003
  в `docs/tasks/queue.json` этого worktree нет.
- Файлы: `tools/oracle/src/DimensionsNetherOracle.java`,
  `tools/oracle/nether_corpus.py`, `tools/parity/nether_run.py`,
  `tools/parity/nether_review.py`, `tools/parity/run.py` (аддитивная группа
  `nether`), `tools/parity/verify_report.py` (dispatch),
  `tests/python/test_dimensions_nether_corpus.py`,
  `tests/fixtures/dimensions_nether/*`, этот handoff.

### Что сделано

- Oracle (Java 8 синтаксис, компилируется `--release 8` на JDK 17) сначала
  проверяет JAR SHA и SHA-256 **14** классов `xa wd hd kd qn fd lm uu cl fv pk
  uf wt in` (переиспользованы пины DIMENSIONS-001/WORLDGEN-001, новые `fv`,
  `pk`, `uf` посчитаны заново), затем исполняет только настоящий код JAR:
  - синтетический `fd`-подкласс `W` аллоцирован через `Unsafe` (ни один `fd`
    конструктор не вызван), поля `x` (ei seed), `v` (cl stub) и `w` (wt stub)
    установлены; любой вызов stub'ов бросает исключение, поэтому успешный
    прогон доказывает `world_constructors=0`, `save_access=false`;
  - на каждый чанк: настоящий `qn(W, seed)`, затем явно `qn.a(II[B)`,
    `qn.b(II[B)`, настоящий `fv.a(qn, W, cx, cz, blocks)` (Hell caves `pk`) и
    `qn.b(II)` (getChunk); блоки явной композиции обязаны совпасть с getChunk;
    - захват: `lm.b` (block ids), `lm.e.a` (metadata, 16384 nibble; обязан быть
      нулевым), `lm.h`, histogram и raw f64 bits `qn.o` (425), `qn.p/q/r` (256).
  - `lm.h` сразу после `qn.b(II)` нулевой (bytecode: qn не вызывает `lm.c()`);
    это отдельно зафиксировано SHA `height_getchunk`, после чего вызывается
    настоящий `lm.b()` heightmap-pass и захватывается его `lm.h`. Ни одна
    формула шума не написана в Java.
  - `wd` документ: настоящий `xa.a(-1)` → `wd`, `xa.a(fd)`, явный `wd.e()`,
    `wd.b()` → `qn`, класс менеджера `hd` и имя `kd.l` (`Hell`), `wd.f()`,
    `wd.a(JF)` f32 bits, `wd.b(FF)` три f64 bits, `e()` массив `f[16]` f32 bits,
    `wd.c()`.
- Канонический набор WORLDGEN-001: seeds `0,1,-1,-(1<<63),(1<<63)-1,12345` ×
  chunks `(0,0),(-1,0),(0,-1),(-1,-1),(7,-3)` = **30** строк. Оракул принимает
  **≤25** строк чанков за один JVM-вызов, поэтому capture разбит на документы
  **25 + 5** плюс отдельный `wd` документ; каждый документ прогоняется дважды и
  два JVM-вывода обязаны быть побайтово равны.
- `nether_corpus.py`: строгий ASCII/LF парсер документов и строк (точные ширины
  hex, канонические целые, histogram пересчитывается из block ids, metadata
  только нули, height 0..127, конечные f64, точный порядок 30 case), проверка
  audit-счётчиков и 240 array SHA, summary/provenance.json пинов, `--live`
  (сравнение живого capture с fixtures) и `--write` (только после двух
  одинаковых JVM-прогонов на документ). Нет JAR → FAIL, никогда pass.
- `nether_run.py`: native-сторона всегда исполняется дважды на документ,
  проверяется против fixtures; без `crates/beta-core/examples/worldgen_nether_probe.rs`
  статус честный `not_implemented` (strict → exit 1). Контракт probe описан в
  docstring: 4-колоночный TSV на stdin → 13-колоночные `chunk`-строки фикстуры.
- `nether_review.py` проверяет сохранённый report (пины, source hashes до/после,
  процессы, retained outputs, статус) и `--protocol` прогоняет 23 guard'а:
  мутации каждого поля чанка, seed/cx/cz/case, missing/extra/reordered, header
  jar/rows, wd-поля, audit output SHA/отсутствующая строка, wrong-JAR,
  altered-JAR и class-hash guard. Все 23 отклонены.
## NET-002-C01 — native server-side protocol oracle, fixtures и crate-скелеты (эта сессия)

- Задача: `NET-002-C01`; ветка `agents/net002-c01`, worktree
  `/home/andrew/173st/net002-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust server core (A01) и world sync (A02) не писались; чужие
  worktree/refs/status не трогались.
- **SHA коммита с кодом/фикстурами/тестами:
  `3e388b6b9b39f2440862cebb0a6c1a441d56f8c2`**
  (`NET-002-C01: native server-side protocol oracle, pinned fixtures and crate
  skeletons`); этот handoff зафиксирован следующим коммитом, его SHA выводится
  из HEAD.
- Прочитаны полностью `docs/tasks/NET-002.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`.
  JAR SHA до и после: `af1fa04b…db4c` (1465375 байт).
- Файлы: `tools/oracle/src/NetworkServerOracle.java`,
  `tools/oracle/network_server_corpus.py`,
  `tests/python/test_network_server_corpus.py`,
  `tests/fixtures/network_server/{dispatch.tsv,loopback.tsv,chunk_apply.tsv,
  provenance.json,audit.json}`, `crates/beta-protocol/src/server.rs` (заглушка),
  `crates/beta-protocol/src/lib.rs` (добавлен только `pub mod server;`),
  `crates/beta-server/{Cargo.toml,src/lib.rs}`, корневые `Cargo.toml`/`Cargo.lock`,
  этот handoff. `docs/tasks/status/codex.json` не менялся: записи NET-002 в
  `docs/tasks/queue.json` этого worktree нет.

### Что сделано

- Oracle (Java 8 синтаксис, компилируется JDK 17) исполняет только настоящие
  классы закреплённого JAR. Сначала проверяются JAR SHA и SHA-256 **73** guard-
  классов: 16 классов карточки (`ki,ti,pf,nb,gg,wz,xj,xl,eb,lm,uv,fd,mm,os,ob,xk`)
  и все **57** классов пакетов из registry (по одному на id), плюс CodeSource
  каждого. Статический stdout клиента подавлен на весь прогон, TSV пишется в
  сохранённый настоящий stdout.
- `dispatch`: для каждого из 57 id вызывается `ki.a(id)` и `packet.a(ti)` на
  записывающем stub'е (`Recorder extends ti`, 50 переопределённых native-методов
  `a(X)` плюс `a(String,Object[])`). Вывод `id \t class \t handler \t arg_class`:
  ровно 57 строк, 50 уникальных handler'ов, `lz` не вызывает ничего,
  `af/vh/ev` наследуют `ig.a(ti)` → `a(ig)` с runtime-классом аргумента
  `af/vh/ev`, `sv/sb/pz` наследуют `uh.a(ti)` → `a(uh)`.
- `loopback`: два настоящих `pf` через 127.0.0.1 (серверный stub `c() == true`),
  фиксированная последовательность `mp,nz,pe,ox,ig,af,vh,ev,jv,ho,mn,lz`
  отправляется реальными очередями/потоками; вывод — порядок 11 диспатчей (без
  `lz`) и затем `hg` (clientbound-only) → disconnect
  `disconnect.genericReason`, `Internal exception: java.io.IOException:
  Bad packet id 4`. Таймауты ограничены (accept/connect 5 s, ожидание 15 s,
  внешний timeout 180 s), пакетов 13 ≤ 20.
- `chunk_apply`: `nb` через `Unsafe.allocateInstance`, настоящий `mm`
  (`new mm(handler, 0L, 0)`), поле `nb.g` установлено рефлексией; паттерн задан
  функциями координат `block=(17x+5y+11z)&255`, `meta=(x+3y+7z)&15`,
  `blockLight=(3x+y+5z)&15`, `skyLight=(7x+13y+z)&15`; payload собирается по
  нативному layout `lm.a([BIIIIIII)I` (blocks `x*2048+z*128+y`, затем nibble-
  массивы metadata/blockLight/skyLight `x*1024+z*64+y/2` для колонки и
  `x*128+z*8+y/2` для секции), применяется `nb.a(ef)`. Кейсы: полная колонка
  16×128×16 (81920 B), секция 16³ со смещением y=32 (10240 B) и контроль без
  `se` на чанке (16,0): `mm.b` отдаёт dummy `li`, данные теряются. Oracle сам
  проверяет весь readback (32768/4096 клеток) против паттерна, для no-se —
  потерю, и печатает SHA-256 payload'а и значения в закреплённых координатах.
- Corpus checker: строгий ASCII TSV (LF, финальный LF, header
  `#<DOC> 1 <JAR SHA>`), точное сравнение каждой строки с независимо
  выведенной из таблицы классов/handler'ов/паттерна/native layout; режимы
  offline, `--live` (два побайтово одинаковых JVM-прогона на режим, JAR SHA
  до/после, javap сверяется с provenance) и `--write` (только после двух
  одинаковых прогонов). Проверяются provenance.json и audit.json.
- Лимиты соблюдены: 57 dispatch-строк, 13 loopback-пакетов, JAR не коммитится,
  запись только в `tests/fixtures/network_server`. Пункт карточки «≤2
  chunk-кейса» конфликтует с обязательными тремя кейсами (item 4): лимит
  применён к двум `se`-кейсам, а обязательный no-se control сохранён отдельно
  и задокументирован в provenance (`chunk_case_limit_note`).

### Команды и результаты

```text
python3 tools/oracle/nether_corpus.py --write --timeout 180
  → PASS: wrote/verified DIMENSIONS-003-C01 Nether corpus; cases=30;
    native_sha256=66fc34e005d3c97194d9c7ab49abf9de30c0fd1aa75110cc260bcc5e6da6c9a3
python3 tools/oracle/nether_corpus.py --live --timeout 180
  → PASS (живой capture совпал с fixtures)
python3 tools/oracle/nether_corpus.py
  → PASS (offline: strict parse + audit + manifest/provenance)
python3 tools/parity/run.py nether --strict
  → not_implemented: Rust worldgen_nether_probe missing; native Nether comparison ran twice
    report: artifacts/parity/nether/run-7antd0_d/report.json; exit=1
python3 tools/parity/verify_report.py artifacts/parity/nether/run-7antd0_d/report.json --protocol
  → PASS: not_implemented, 30 cases, batches 25/5, 13 verified processes, 23/23 guards
python3 -m unittest tests.python.test_dimensions_nether_corpus -v
  → 13 PASS
cargo fmt --all -- --check → PASS
git diff --check → PASS
python3 tools/oracle/network_server_corpus.py --live --write
  → PASS: 57 dispatch, 13 loopback packets (11 dispatch), 3 chunk cases (2 se + no-se);
    два побайтово одинаковых JVM-прогона на каждый режим
python3 tools/oracle/network_server_corpus.py
  → PASS (offline: strict parse, provenance, audit)
python3 tools/oracle/network_server_corpus.py --live
  → PASS (повторный live capture совпал с fixtures; javap совпал с provenance)
python3 -m unittest tests.python.test_network_server_corpus -v
  → 12 PASS
cargo build --locked --offline -p beta-protocol -p beta-server
  → Finished (offline, lockfile без новых внешних зависимостей)
cargo fmt --all -- --check
  → PASS
git diff --check
  → PASS
```

Полный `python3 tools/check.py` по карточке C01 намеренно не запускался.

### Хеши фикстур (SHA-256)

```text
input.tsv            4de7362f783e46784d133458b46fa085dee8caca4674bd86a7fe5762f631cdc1
native.tsv           66fc34e005d3c97194d9c7ab49abf9de30c0fd1aa75110cc260bcc5e6da6c9a3
native-repeat.tsv    66fc34e005d3c97194d9c7ab49abf9de30c0fd1aa75110cc260bcc5e6da6c9a3
native.audit         5bb6f9e6135c7629dbf0320ec08ff06a08fa63a6d751487e6602f76f2d37a001
native-repeat.audit  5bb6f9e6135c7629dbf0320ec08ff06a08fa63a6d751487e6602f76f2d37a001
summary.json         a681832632e7f1800ded368ccab4cfda81ea4d8a5ef6f1e4dd3bd328896c1419
provenance.json      8506935743134db4519d0f903117072f00ca58433061ba2d0aa195b6e55d84f4
provenance.md        634b6899b1a1660e61b8d08241d54b6bee3ce94c518c6d549971aa6d853351d7
oracle source        42fe4886c1d07e2ee7d71393d292871140a30c36ffab245c2d0caf41ece30ca5
corpus checker       ccb304ef50454c074849c4a4a47e50a7dac275057f9ec2c32fe5df58e4c39bbc
nether_run.py        589d4614ba41fe5878c8b4aa6adf860628125fd2bda6e7f61d240022abf15089
nether_review.py     bf1a4a71da684fc736d776d5322f5d3d044381b82a2958eb1b72ed94642ab6f2
test source          c312a6765cab96d79fc89247b7acf375451210545f4ade222630d3b0a91a1296
### Хеши

```text
dispatch.tsv   d77de3fa2eab8464868c38ef9432d28fd714aafa2643d32a562b5c02671121c7
loopback.tsv   d7090bb3e4878da604ef98909781c71d18b2045c18602296d531c8ea9a7a6719
chunk_apply.tsv b2bc861f2c8fe7c790b3d12b4378adb166c1d2c7354837b0d438cf1cdab2e7fb
provenance.json d7007fd6a2306b019404776ceebedb18c1a8e8eda426fd9072763ab6ce415cee
audit.json     218cba5dcb173a3a80c9f0c5740e97ca71eeb1d9a0639ebb0496e5e2d2a05aba
oracle source  db33524d0c78272e5208ab19abb9d380a5de174912b9d2fa24cb7d512ed35dce
corpus checker ff4bfec2b41b0fda72dd9114c0b8fbff038cc45f2bd09cd0561d03d6900f13d4
test source    5d7712fa8eaf854a7d6249666798ec69bb3eb1435c309136aa856f1037b2ed1d
```

### Что доказано (native execution)

- `qn`/`wd`/`hd`/`kd`/`lm`/`fv`/`pk`/`uf` исполнены из закреплённого JAR; блоки,
  metadata, height, density и p/q/r получены из настоящих объектов, не из
  переписанных формул. s00c00 histogram `{0:5317, 7:1548, 13:3, 87:25900}`
  совпадает с scratch-сэмплом карточки; s00c04 содержит lava sea (11).
- Чанк-сид `cx*341873128712L + cz*132897987541L` действительно управляет
  колоночным проходом: явная композиция `a+b+caves` побайтово равна `getChunk`
  на всех 30 случаях (`replay_equal=30`).
- metadata всех 30 чанков нулевая; `lm.h` после getChunk нулевой; height после
  `lm.b()` закреплён.
- `wd`: dimension `-1`, `b()`=`qn`, manager `hd`, biome `Hell`, `f()=false`,
  `a(JF)=0.5f` (`3f000000`), fog `0.2/0.03/0.03` как f64 от f32-констант
  (`3fc99999a0000000`, `3f9eb851e0000000`), 16 fog-цветов, `c()=true`.
- Любая мутация строки/поля/манифеста/audit отклоняется; pass невозможен без
  двух одинаковых JVM-прогонов на документ.

### Ограничения

- Rust-реализации Hell в этом worktree нет (`worldgen_nether_probe` отсутствует),
  поэтому нативный паритет с Rust не доказан: strict честно `not_implemented`
  (exit 1). Unit-тесты и native oracle не заменяют A01.
- Populate Незера, структуры, мобы, огонь, glowstone, mushrooms, lava springs,
  `DIM-1`/region/level.dat и viewer-переключение вне среза; сохранение не
  читалось и не писалось.
- Height в фикстуре — результат явного native `lm.b()` после `qn.b(II)`, а не
  значение, которое getChunk вернул сам (оно нулевое и тоже закреплено);
  обе стороны разделены в provenance.
- `wd`-факты ограничены provider-уровнем (`g`, `b()`, менеджер биомов, fog/sun,
  `f()`, `c()`), без рендера неба/тумана и без переключения измерения.
- Только закреплённый client JAR; server JAR, мир и save пользователя не
  читались. Платформа захвата: Linux/amd64, JDK 17.

### Следующий шаг

A01: реализовать `WorldType::Hell` в `crates/beta-core/src/worldgen.rs` и
`crates/beta-core/examples/worldgen_nether_probe.rs` по контракту
`tools/parity/nether_run.py` (13-колоночные chunk-строки, плотность 425, p/q/r
256, heightmap по `lm`, lava при y<32, колонки, Hell caves без refill lava), затем
C02: `python3 tools/oracle/nether_corpus.py --live --write`,
`python3 tools/parity/run.py nether --strict`,
`python3 tools/parity/verify_report.py artifacts/parity/nether/run-*/report.json --protocol`.
Координатору: принять `10e585977a6b8a350c661d5d581daf4a008177b7` и этот handoff.
- Реестр действительно содержит 57 пакетов; каждый вызывает ровно один handler;
  наследование handler'ов (`ig` для af/vh/ev, `uh` для sv/sb/pz) и no-op `lz`
  наблюдаются исполнением, а не переписаны из байткода.
- Порядок FIFO `pf` подтверждён на реальных read/write потоках и очередях:
  11 диспатчей в отправленном порядке без `lz`, затем ровно один disconnect на
  `hg` с точной причиной. Два JVM-прогона побайтово равны.
- `nb.a(ef)` действительно раскладывает payload через `lm.a` в block/meta/
  blockLight/skyLight всех клеток; полная колонка и секция со смещением
  читаются обратно без расхождений; без `se` данные попадают в dummy `li` и
  теряются. Это исполнено на настоящих `nb/mm/uv/fd/lm`, не формулой.
- Любая мутация строки/поля/манифеста/provenance отклоняется checker'ом; pass
  невозможен без двух одинаковых JVM-прогонов и совпадения JAR/классов.

### Ограничения

- Нет Rust-сервера: `crates/beta-protocol/src/server.rs` и `crates/beta-server`
  — только скелеты; A01/A02 реализуют listener, join и world sync.
- Server JAR отсутствует; серверная сторона проверяется через клиентские
  `pf/ki/ti/nb/mm`, а не через оригинальный сервер. Loopback ограничен одной
  фиксированной последовательностью из 13 пакетов и одним disconnect-сценарием.
- Chunk-кейсы покрывают только block/meta/blockLight/skyLight без сущностей и
  tile entities; no-se control обязателен, несмотря на формальный лимит ≤2.
- `nb` аллоцирован без конструктора (`Unsafe`), проверяются `a(ef)` и пути
  `mm/uv/fd/lm`; остальные методы `nb` не утверждаются. Java 8 синтаксис, но
  исполнение на JDK 17 (Linux/amd64), поэтому межплатформенная побитовая
  эквивалентность не заявлена.

### Следующий шаг

A01: реализовать `Server`/`ServerConnection`/`WorldSource`/`ChunkColumn` в
`crates/beta-protocol/src/server.rs` против `dispatch.tsv`, `loopback.tsv` и
`chunk_apply.tsv`; `server_probe` обязан воспроизвести `loopback.tsv` и
`chunk_apply.tsv` побайтово. A02 после A01: world sources и запускаемый
`beta-server`. Координатору: принять `3e388b6b` и этот handoff.

## CLIENT-UI-001-C01 — native audit Options/Create World/окно, fixtures и guard-тесты (эта сессия)

- Задача: `CLIENT-UI-001-C01`; ветка `agents/client-ui-c01`, worktree
  `/home/andrew/173st/client-ui-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust (A01/A02) не писался; чужие worktree/refs/status не трогались.
- **SHA коммита с кодом/фикстурами/тестами: `5cbe191c6a7cd50902c3c1f934dee21dd26b003d`**
  (`CLIENT-UI-001-C01: native client UI audit, pinned fixtures and guard tests`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью `docs/tasks/CLIENT-UI-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/codex.md`. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1465375 байт).
- Файлы: `tools/oracle/src/ClientUiOracle.java`,
  `tools/oracle/src/client_ui_stubs/org/lwjgl/{LWJGLException,input/{Keyboard,
  Controllers,Mouse},opengl/{Display,DisplayMode,GL},util/glu/GLU}.java`,
  `tools/oracle/client_ui_audit.py`, `tests/python/test_client_ui_audit.py`,
  `tests/fixtures/client_ui/{layout.tsv,settings.tsv,world_create.tsv,audit.json,
  provenance.md}`, этот handoff. `docs/tasks/status/codex.json` не менялся:
  записи CLIENT-UI-001 в `docs/tasks/queue.json` этого worktree нет.

### Что сделано

- Верификатор проверяет размер и SHA-256 JAR, SHA-256 **31** класса (18 классов
  карточки `Minecraft co kv ht fj ro ke ab vz da oz nj up hi mx fm ei fd` плюс
  `fp nl nh in do qb fq nu as ij kq os px`), `SourceFile` у всех, и что
  `java.awt.Frame` упоминается только в `Minecraft`/`kq`
  (`new java.awt.Frame` — единственное место: `Minecraft.a(String,String,
  String)`).
- Точные окна `javap -p -s -c` (timeout 30 s) и method-дескрипторы: `co` ctor/
  `b()`/`a(ke)`/`a(IIF)`, `ht` ctor/`a()Z`/`b()Z`/`c()I`/`d()String`/`a(I)`,
  `kv` ctor без аргументов/load/save/`a(ht,F)`/`a(ht,I)`/`a(ht)F`/`b(ht)Z`/
  `c(ht)String`, `fj` ctor/`b()`/`a(ke)`/`a(nl,String)`/`a(CI)`/`a(III)`/`a(IIF)`/
  `j()`, `ro`/`ke`/`ab`/`vz`/`da`/`oz`/`nj`/`up`, `hi`/`mx`/`fm`/`ei`,
  `Minecraft.a(String,String,String)`, `Minecraft.a()`, `Minecraft.a(fd)`,
  `px.b(F)`. Негативная проверка: в окне `Minecraft.a(fd)` нет
  `java/awt/Frame`/`Display`.
- Oracle (Java 8 syntax, компилируется JDK 17) исполняет настоящие классы без
  окна/GL/мира:
  - `co`, `nj`, `up`, `oz` строятся реально, `b()` initGui работает поверх
    реального `kv`; читаются реальные `ke/ab/vz` (id, x, y, w, h, label).
  - `fj` работает поверх `Unsafe`-`Minecraft` с переопределёнными только
    `l()`, `c()`, `a(da)`, `a(String,String,long)` и абстрактным `a(mh)`;
    реальные `ro`-поля, реальный `fj.k()` sanitizer и реальный
    `fj.a(nl,String)` collision-loop исполняются. `nl` — stub-сессия с набором
    папок.
  - `ht` — настоящий enum, каждая подпись — `kv.c(ht)` на настоящем `kv`.
  - `kv` парсит и сериализует synthetic options.txt через настоящие `a()`/`b()`
    (приватное поле файла указывает на disposable-файл); корпус 30 строк,
    включая `music:true`, `lastServer:example.com:25565`, неизвестный ключ,
    дубликат, `viewDistance:abc`, строку без `:` и `sound:`.
  - `hi` → `mx` → `fm` создают реальную папку мира (data/, session.lock) и
    пишут настоящий gzip `level.dat` атомарно через `level.dat_new` →
    `level.dat_old` → `level.dat`; `as` читает обратно, `fm.c()` строит
    настоящий `ei`. `LastPlayed` маскируется как `now` (wall-clock).
- Формат фикстур определён в `provenance.md`: ASCII TSV, LF, финальный LF,
  `#<DOCUMENT> 1 <JAR SHA>`; канонические целые без ведущих нулей, `-` для
  отсутствия, float-ячейки — big-endian IEEE-754 f32 `Float.floatToIntBits` в
  8 lowercase hex.
- Строгий парсер трёх документов: фиксированные наборы токенов и column count,
  домены значений, согласованность kind/setting/ordinal/value, duplicate/
  missing/extra/reordered rows отклоняются; вся раскладка пересчитывается из
  формул `w/2-155+(k%2)*160`, `h/6+24*(k>>1)`, `h/4+...`, `w/2-100` для всех
  трёх viewport (320x240, 854x480, 1024x768); `audit.json` сравнивается с
  манифестом, полностью выведенным из документов и констант.
- Найдены расхождения черновика карточки с native: пятый widget Options имеет id
  **9** (`ht.j` DIFFICULTY, ordinal), а не 4 (4 — индекс цикла k); подпись
  Sensitivity по умолчанию `Sensitivity: 100%` (0.5*200), min/max —
  `*yawn*`/`HYPERSPEED!!!`. Точная native-формула чувствительности:
  `px.b(F)`: `f=0.6*s+0.2; scale=f*f*f*8.0; dx=MouseDX*scale; dy=MouseDY*scale`
  (scale bits при s=0/0.5/1: `3d83126f`/`3f800000`/`4083126f`).

### Команды и результаты

```text
python3 tools/oracle/client_ui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar --write
  → PASS: 31 classes, 156 layout rows, 173 settings rows, 67 world-create rows;
    two identical JVM runs
python3 tools/oracle/client_ui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS (живой прогон совпал с fixtures)
python3 -m unittest tests.python.test_client_ui_audit -v
  → 28 PASS
git diff --cached --check → PASS
```

Полный `python3 tools/check.py` по карточке C01 намеренно не запускался.

### Хеши фикстур

```text
layout.tsv       9e6de6db1bb36779382d36ef4e9379f3f84cdd3160ab352a9bbe7384a5eb57ad
settings.tsv     884ed228af5ba29e4c65794428b72c9f53c9ba8f5fd95a5c52bc80457f2e1f1a
world_create.tsv 3e68e70b2d236484744d910cb315144ddf002ade0a9e3f7cf3ad8983f845a075
audit.json       18d4d7f52cbdfb77bc8fdf2cdd5c7d80b36a8424e59d01a4aa594e1d3f25e8d2
provenance.md    f1214611fd7ed40901e7cfecf7031742881f6452ebca5c1d1d173e78a1de098a
```

### Что доказано (native execution)

- `co` при 320x240: MUSIC slider (0) `(5,40)`, SOUND (1) `(165,40)`, INVERT_MOUSE
  button (2) `(5,64)`, SENSITIVITY (3) `(165,64)`, DIFFICULTY (9) `(5,88)`, все
  150x20; Video id 101 `(60,148)`, Controls id 100 `(60,172)`, Done id 200
  `(60,208)`, все 200x20; заголовок `Options`.
- `fj` при 320x240: Create id 0 `(60,168)`, Cancel id 1 `(60,192)`, name field
  `(60,60,200,20)` max 32, seed field `(60,116,200,20)` max 0 (без лимита),
  папка по умолчанию `New World`.
- `ht`: 13 значений с ordinal/name/slider/toggle/label key; порядок
  `MUSIC..GUI_SCALE`; `ht.c()` = ordinal.
- `kv`: разбор/сериализация/round-trip 25 полей; `lastServer` теряет порт
  (`example.com:25565` → `example.com`); ключи клавиш в файле называются
  `key_key.forward` и т.п.; три bad-строки пропускаются с точными сообщениями,
  остальные строки применяются.
- `fj` sanitizer: все 15 символов `fp.b` (`/ \n \r \t NUL \f ` ? * \ < > | " :`)
  заменяются на `_`; пустое имя → `World`; коллизии → `-`, `--`.
- Seed: пусто/`0` → случайный, `123`/`-42` → число, `abc`/` 123 `/`0x10` →
  `(long) hashCode`.
- `level.dat` Data: `RandomSeed, SpawnX/Y/Z, Time, SizeOnDisk, LastPlayed,
  LevelName, version=19132, rainTime, raining, thunderTime, thundering`;
  `version` пишет `mx.a(ei,List)` через `ei.d(19132)`; `Player` отсутствует при
  пустом списке.

### Bytecode-derived / stub (не execution)

- Окно: javap-факт, что единственный `new java.awt.Frame` — в
  `Minecraft.a(String,String,String)` (854x480 Canvas, `kq`, `setVisible`,
  window listener), `kq` держит один Frame и меняет его содержимое, а
  `Minecraft.a(fd)` окно не создаёт.
- Якоря заголовков/подписей `co`/`fj` (`(w/2,20)`, `(w/2,h/4-40)`,
  `(w/2-100,47/85/104/140)`) и тексты pause без отрисовки: шрифт/GL не
  используются.
- Controls-screen key names: LWJGL отсутствует в закреплённом JAR, поэтому
  локальный no-op stub `Keyboard`; эти label-ячейки помечены `stub_lwjgl`.

### Ограничения

- Нет pixel parity: ничего не рисуется, шрифтовые текстуры не используются.
- `fj.b()`/`fj.a(ke)` идут через `Unsafe`-`Minecraft`; проверяются только
  UI-поля/ids/layout, seed-ветки и переходы, не игровая логика создания мира.
- `co`/`nj`/`up`/`oz` рендер (`a(IIF)`) не исполняется; `oz` click-ветки
  (Options/pause) не исполняются, только layout и id.
- Точная camera-формула `px.b(F)` закреплена bytecode-окном и записана в
  `audit.json`, но не исполнена (нужен `Minecraft`/`Display`/`Mouse`); `invert`
  и `E`-swap осей описаны по байткоду.
- `LastPlayed` — wall-clock и замаскирован; `session.lock` проверяется только
  по длине 8, содержимое не пиннится.
- Только закреплённый client JAR; server JAR, мир и save пользователя не
  читались и не писались. Oracle пишет только в disposable temp-каталоги и
  удаляет их.
- Платформа захвата: Linux/amd64, JDK 17.

### Следующий шаг

A01: реализовать Options (main menu и pause) против `layout.tsv`/
`settings.tsv`: 5 настроек id `0/1/2/3/9`, slider clamp
`(mouseX-(x+4))/(width-8)` в `[0,1]`, label `kv.c(ht)`, кнопки 101/100/200,
запись только в viewer-owned options-путь, чувствительность камеры по
`px.b(F)` (`((0.6*s+0.2)^3)*8`). A02: Create World по `world_create.tsv`/
`layout.tsv`, staging `level.dat` с полями из `world_create.tsv` и вход через
loader. Координатору: принять `5cbe191c6a7cd50902c3c1f934dee21dd26b003d` и
этот handoff.

## PRESENT-005-C01 — native container-screen audit (chest `hp`/`cd`/`lw`, shared `id`/`da`, `gq`/`sh`/trap.png для F01), fixtures и guard-тесты (эта сессия)

- Задача: `PRESENT-005-C01`; ветка `agents/present005-c01`, worktree
  `/home/andrew/173st/present005-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust не писался; чужие worktree/refs/status не трогались.
- **SHA коммита с кодом/фикстурами/тестами: `3fa815039f65037061a124c544ddde5b3da67929`**
  (`PRESENT-005-C01: native container-screen audit, pinned fixtures and guard tests`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью `docs/tasks/PRESENT-005.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/handoffs/codex.md`. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1465375 байт).
- Файлы: `tools/oracle/src/ContainerUiOracle.java`,
  `tools/oracle/container_ui_audit.py`, `tests/python/test_container_ui_audit.py`,
  `tests/fixtures/container_ui/{slots.tsv,layout.tsv,audit.json,provenance.md}`, этот
  handoff. `docs/tasks/status/codex.json` не менялся: записи PRESENT-005 в очереди
  этого worktree нет.

### Что сделано

- Oracle (Java 8 синтаксис, только reflection/Unsafe, без GL) сначала проверяет
  размер и SHA-256 JAR и SHA-256 всех 19 закреплённых классов, затем подавляет
  stdout статической инициализации `uu` и исполняет настоящие классы:
  `Player extends gs` через `Unsafe.allocateInstance`, `ix inv = new ix(null)`,
  `player.c = inv`, `inv.d = player`, `js chest = new js()`,
  `cd container = new cd(inv, chest)` → все `gp.a/b/c` из `dw.e`, `hp screen =
  new hp(inv, chest)` → `a/i/n/f`, `az dispenser` через `Unsafe.allocateInstance`,
  `sh` → 45 строк, `gq` → `a/i`. Вывод: `#CONTAINER_UI_SLOTS` документ (63 chest +
  45 dispenser строк) и `#CONTAINER_UI_SCREEN` документ (2 строки); два прогона
  JVM байт-идентичны, stderr пуст.
- `container_ui_audit.py`: проверка JAR/19 class/SourceFile/2 PNG-ресурсов
  (SHA, байты, IHDR 256x256, bit depth/color type, zip method, compressed size,
  CRC-32); `javap -p -s -c` с timeout 30 s и обязательными 38 evidence-сниппетами
  и 19 method-дескрипторами; компиляция и два прогона oracle (timeout 60 s,
  побайтово одинаковые stdout/stderr); строгий разбор обоих TSV (header
  magic/version/JAR, column count по префиксу, канонические целые, отказ на
  duplicate, точный упорядоченный набор 63+45 и screen/draw/title); пересчёт
  каждой slot-строки из bytecode-констант `cd`/`sh` (включая `(rows-4)*18`) и
  каждой layout-строки из `hp`/`gq`; сравнение `audit.json`/`provenance.md`;
  `--write` только после двух одинаковых live-прогонов. Мир/save не читается и
  не пишется.
- `layout.tsv` структура: screen-строки — runtime-reflected (hp 176x168 rows=3
  allow=0; gq 176x166 rows=0 allow=0, у gq нет chest-row поля), draw/title
  строки — bytecode-derived: `hp` два blit'а `gui/container.png`
  `(0,0,176,71)` и `(0,126,176,96)` при `y=71`, `gq` `gui/trap.png`
  `(0,0,176,166)`; titles `Chest (8,6)` из `js.c()`, `Inventory (8,74)` из
  `ix.c()`, `Dispenser (60,6)` константа, `Inventory (8,72)`.
- Тесты: 29 PASS, включая все мутации карточки: неверные JAR hash/size, class
  hash, resource hash/bytes/dimensions, malformed TSV header, missing/extra/
  duplicate slot row, swapped chest/dispenser player rows, wrong
  xSize/ySize/rows, wrong draw UV/offset, wrong title anchor, altered bytecode
  evidence, mocked non-deterministic second run, отсутствие JVM/javac как
  документированная ошибка (не ложный pass), плюс live round-trip против
  закоммиченных фикстур.

### Команды и результаты

```text
python3 tools/oracle/container_ui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar --write
  → PASS: 63 chest slots, 45 dispenser slots, 2 screens; two identical JVM runs
python3 tools/oracle/container_ui_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS (живой прогон совпал с fixtures)
python3 -m unittest tests.python.test_container_ui_audit -v
  → 29 PASS
git diff --check → PASS
```

Полный `python3 tools/check.py` по карточке C01 намеренно не запускался.

### Хеши фикстур

```text
slots.tsv      d0cb838af25efe9aebc057d5e4e28ccf72ffa589867b7dee735cc8f0d8b5e88f
layout.tsv     3ffbbff8b1f87db286d92e64ea4ce707ac8c4c4e80ab6b87f74dbb4d66e0a700
audit.json     ae93f7b5f915d05ed7cadc426ed324a9cd5d97e673010906046b1c4434b204e4
provenance.md  29ae5351e45efd0c1eec8267cd28028d0c65240463d09a16f603297e63604ba6
oracle source  89d3a9cf4d2c26037d052987ad4e94ddfd9f36b088aa68abf6aeaf35cc50cad9
verifier       202b6f4e66ef4037db5e294c458afd97915ccf0948b6ab3df6e22fe7a0961ac0
test source    8f7e75057e74a46a5193fef4bdaf9f0552e306cc96e1faae6ad4eb02b5a01cb2
```

### Что доказано

Эталон — настоящие `cd`/`hp`/`sh`/`gq` закреплённого клиента на реальных `ix`/`js`
и `Unsafe`-`az`: 63+45 slot-координаты и экранные размеры получены исполнением,
не формулой. `gui/container.png` (2795 B) и `gui/trap.png` (2121 B) закреплены по
SHA/размеру/256x256; все 19 классов и их method-дескрипторы проверяются по
байткоду. Любая мутация TSV/манифеста/provenance/evidence отклоняется, а pass
невозможен без двух одинаковых JVM-прогонов.

### Ограничения

- Draw/title строки `layout.tsv` — bytecode-derived, не исполнение: `a(F)` и
  `k()` требуют GL/шрифт, GL-free точки входа нет.
- `az` аллоцирован без конструктора (`Unsafe`): проверяются только slot-позиции
  и размер `sh`/`gq`; содержимое dispenser и gameplay не утверждаются.
- У `gq` нет chest-row поля, поэтому `rows=0`; `allow_user_input` наследуется
  от `da` (`false`).
- Нет pixel parity: содержимое текстур, hover-подсветка и заголовки не рисуются.
- Только один 27-slot chest; double/large chest вне scope. Только закреплённый
  client JAR; server JAR, мир и save не читались.
- Oracle использует Java 8 синтаксис, но компилируется установленным JDK 17
  (Linux/amd64).

### Следующий шаг

A01: реализовать `crates/beta-viewer/src/chest_view.rs` против `slots.tsv`
(все 63 chest-строки) и `layout.tsv` hp screen/draw (title rows остаются
audit-only), hitbox 18x18 с offset -1. A02: `chest_screen.rs`/`hud.rs`/`main.rs`
по тем же фикстурам. F01 использует уже закреплённые `gq`/`sh`/`trap.png`.
Координатору: принять `3fa815039f65037061a124c544ddde5b3da67929` и этот handoff.

## PRESENT-004-C01 — native HUD overlay audit (vignette + pumpkin blur), fixtures и guard-тесты (эта сессия)

- Задача: `PRESENT-004-C01`; ветка `agents/present004-c01`, worktree
  `/home/andrew/173st/present004-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust (A01/A02) не выполнялся; чужие worktree/refs/status не трогались.
- **SHA коммита с кодом/фикстурами/тестами: `25c3d4660a51f7f2e87ce099e970089b700b624d`**
  (`PRESENT-004-C01: native HUD overlay audit, pinned fixtures and guard tests`); этот
  handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью `docs/tasks/PRESENT-004.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/handoffs/codex.md`. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1465375 байт).
- Файлы: `tools/oracle/hud_overlay_audit.py`,
  `tests/python/test_hud_overlay_audit.py`,
  `tests/fixtures/hud_overlay/{layout.tsv,vignette.tsv,audit.json,provenance.md}`, этот
  handoff. `docs/tasks/status/codex.json` не менялся: записи PRESENT-004 в очереди
  этого worktree нет (`queue.json` и status не содержат задачи).

### Что сделано

- Верификатор проверяет JAR SHA/size; SHA-256 11 классов P4a (`uq ub qq kv
  Minecraft px sn nw uu ix iz`), `SourceFile` у каждого, `uq extends ub`, плюс
  supporting-класс `ji` (`%blur%`-ветка и выбор `GL_LINEAR`); два PNG
  (`misc/vignette.png`, `misc/pumpkinblur.png`) по SHA, длине, IHDR
  (256x256, bit depth 8, color type 6), zip method 8, compressed size и CRC-32.
- Точные окна `javap -p -s -c` (timeout 20 s) для: `(FZII)V`; приватных
  `(II)V`/`(FII)V`; `ldc` строк `%blur%/misc/{vignette,pumpkinblur}.png`; порядка
  f32/f64 виньетки (`fsub, fcmpg/ifge, fcmpl/ifle, f2d, fsub, f2d, 0.01d, dmul,
  dadd, d2f`); blend `(0,769)`, restore `(770,771)` и pumpkin `(770,771)`;
  всех восьми quad corners с `-90.0d`; gate `kv.A`/`ix.d(3)`/`iz.c`/`uu.bb.bn`;
  `Minecraft.u()` -> `kv.j`; loop `qq` 320x240 и logical size; call site `px`
  offset 506; `draw_order` 11 секций с якорями.
- `layout.tsv`: 6 viewport x 2 overlay x 4 corner = **48 строк**, пересчитаны из
  закреплённого цикла `qq` (целочисленное деление, `kv.I==0` -> 1000, затем
  double-деление и `ceil`); corner order `(0,h,u0,v1) (w,h,u1,v1) (w,0,u1,v0)
  (0,0,u0,v0)`, `z=-90.0d`, `px=lx*scale`.
- `vignette.tsv`: **21 строка** (initial + 20 тиков; brightness `0.0 x8, 0.5 x4,
  1.0 x4, 0.25 x4`), raw 8-hex f32 bits, пересчёт из порядка инструкций
  `uq.a(FII)V`, явно `NOT a native execution`.
- Строгий разбор TSV: header magic/version/JAR SHA, точный column header,
  канонические целые, 8-hex lowercase, отказ на duplicate key/tick, точные
  наборы viewport/overlay/corner, пересчёт scale/logical size/corners/UV и
  ramp; `audit.json` сравнивается с полностью выведенным из констант manifest
  (первое расхождение сообщается с путём), `provenance.md` обязан содержать JAR SHA.
- Найдены и зафиксированы два расхождения черновика карточки с байткодом:
  HUD call site offset 506 находится в `px.b(F)V`, а не `px.a(FJ)V`; пример
  `vignette.tsv` в карточке соответствует начальному `c=0.0f`, тогда как
  конструктор `uq` ставит `c=1.0f` (в audit/manifest оба значения записаны,
  ramp-пин начинается с 0.0f).

### Команды и результаты

```text
python3 tools/oracle/hud_overlay_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS: 11 P4a + 1 supporting class hashes, 2 resources, bytecode evidence,
    48 layout rows and 21 vignette rows
python3 -m unittest tests.python.test_hud_overlay_audit -v
  → 28 PASS
git diff --check
  → PASS (и staged diff --check перед коммитом)
```

Полный `python3 tools/check.py` по карточке C01 намеренно не запускался.

### Хеши фикстур

```text
layout.tsv      967f87a9bafda7555e1c4dd14cb969b93ed2577222169d1daddfa3a16f852f98
vignette.tsv    b420f2612c0e6173178871fdb719f31d6d2cc6c097e33eceb90bbdace991f587
audit.json      020e698c5ec866a92d7123c4f6b4f3f8985951e8392c5d332731ae4c427cd9d9
provenance.md   91f573edb33fe7f805a01d924d944daef08ff0a196e763b16ae39cbb0fff2187
oracle source   6a9539abfa343e8d084a83002bcbb3ff54018b7ca705afbd54d5a33cd1db3937
test source     3fcd2b45cbc64c5dadd815ce137115c36a30298e6319b3072ea3b895756c7eb9
```

### Что доказано

Эталон — закреплённый байткод клиента: хеши всех P4a-классов и обоих ресурсов,
точные окна инструкций для gate'ов, blend, quad corners, f32/f64 порядка
виньетки, цикла масштаба и call site. Обе таблицы детерминированно
пересчитываются из этих фактов, и любой сдвиг строки/заголовка/манифеста
отклоняется; проходят только фикстуры, совпадающие с закреплённым JAR.

### Ограничения

- Нет native numeric capture оверлеев: приватные методы требуют GL11 и
  render engine, GL-free точки входа нет; `layout.tsv` и `vignette.tsv` —
  bytecode-derived, не исполнение на JVM.
- Нет pixel parity: содержимое текстур, фильтрация, порядок blend и depth не
  сравнивались попиксельно.
- `uu.bb.bn` runtime value 86 не перевыводился (static bytecode даёт только
  поле/класс); brightness-вход `sn.a(F)F` и его аппроксимация относятся к A02.
- Только pinned client JAR; server JAR, мир и save не читались.

### Следующий шаг

A01: реализовать `crates/beta-viewer/src/hud_overlay.rs` против `vignette.tsv`
(raw bits, f32/f64 порядок) и `layout.tsv` (corners/UV 28-byte vertex). Затем
A02: ресурсы, linear sampler и draw path. Координатору: принять
`25c3d466` и этот handoff.

## PRESENT-003-C01 — native SoundPool normalization + seeded selection oracle, fixtures и guard-тесты (эта сессия)

- Задача: `PRESENT-003-C01`; ветка `agents/present003-c01`, worktree
  `/home/andrew/173st/present003-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust A01 не выполнялся; чужие worktree/refs/status не трогались.
- **SHA коммита с кодом/фикстурами/тестами: `18a44753ca8511a70646149340a9906e33d7fb56`**
  (`PRESENT-003-C01: native SoundPool oracle, pinned fixtures and guard tests`); этот
  handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью `docs/tasks/PRESENT-003.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/handoffs/codex.md`. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1465375 байт).
- Файлы: `tools/oracle/src/SoundPoolOracle.java`, `tools/oracle/sound_pool_corpus.py`,
  `tests/python/test_sound_pool_corpus.py`,
  `tests/fixtures/sound_pool/{native.tsv,audit.json,provenance.md}`, этот handoff.
  `docs/tasks/status/codex.json` не менялся: записи PRESENT-003 в очереди этого
  worktree нет.

### Что сделано

- Oracle вызывает только настоящие классы закреплённого JAR. Перед прогоном
  проверяются JAR SHA и SHA-256 + CodeSource классов `hr`, `bh`, `kv`
  (`hr f87b416b…`, `bh 6e34bbd2…`, `kv fd62ebcc…`). `kv` пиннится, но не
  инстанцируется: его конструктор требует `Minecraft` и `File`.
- Создаётся настоящий `hr`; через его реальный `a(String, File)` регистрируются 14
  dummy `.ogg` файлов в disposable `artifacts/sound_pool/files`. Нормализованное имя
  читается из настоящей приватной map `hr.d` и связывается с записью по identity;
  никакая формула не переписана.
- Нативное правило подтверждено: отсечение по первому `.`, затем цикл срезания
  всех хвостовых цифр при `hr.b=true`, затем `/` → `.`; регистр сохраняется,
  `say1x` не меняется, `say12` попадает в пул `say`, `foo.bar.ogg` → `foo`.
  `hr.b=false` сохраняет цифры (`say9`). Для имён без точки, `123.ogg` и `.ogg`
  настоящий `hr` бросает `java.lang.StringIndexOutOfBoundsException` и ничего не
  регистрирует.
- Приватный `hr.c` (`java.util.Random`) засевается рефлексией (`setSeed` публичный,
  `--add-opens` не нужен). Каждый выбор сверяется со свежим `new Random(seed)`,
  который продвигается теми же bound'ами из реальных native-списков:
  **48/48 выборов подтверждены**. Для каждого seed отдельно: 8 вызовов `a(String)`
  по ключу с 4 записями и 8 вызовов `a()` по общему списку из 15 записей.
- `native.tsv` — 7 колонок `kind input seed call output normalized ordinal`,
  **69 строк**: 14 norm, 3 reject, 1 no-strip, 3 probe (пустой/отсутствующий
  ключ), 24 select, 24 global. Два независимых JVM-прогона байт-идентичны
  (stdout и audit line); bootstrap stdout = 0 байт.
- `sound_pool_corpus.py`: строгий разбор TSV, проверка каждого поля по типу
  строки, точного порядка сценария, collision-групп и registration ordinal;
  режимы default (offline fixtures), `--live` (два побайтово одинаковых прогона
  и точное сравнение с fixtures) и `--write` (только после такого сравнения);
  `audit.json`/`provenance.md`, mutation guards.

### Команды и результаты

```text
python3 tools/oracle/sound_pool_corpus.py --live --write
  → PASS: 69 native rows (14 norm, 3 reject, 1 no-strip, 3 probe, 24 select, 24 global)
python3 tools/oracle/sound_pool_corpus.py --live
  → PASS (живой capture совпал с fixtures)
python3 tools/oracle/sound_pool_corpus.py
  → PASS (offline: strict parse + manifest + provenance)
python3 -m unittest tests.python.test_sound_pool_corpus -v
  → 16 PASS
git diff --check → PASS
```

Полный `python3 tools/check.py` по карточке C01 намеренно не запускался.

### Хеши

```text
native.tsv     36a144d54c05a5805b55e1a7864e4a4d0e5a17c46afe77a4847d2b15a8f3d7c4
audit.json     682b9ed0ca7176d9be79859bf54e28bf953186e6769b87cbdb6f673b35dab627
provenance.md  d6a623077c2377cc689c61d89b8ed904085a56cd62c5034abe3026ff941fca2d
oracle source  dbe2eee85f779d74a50a0ab2ec46bbc8c199ab703fed19390841b01b4b49abc8
oracle stdout  36a144d54c05a5805b55e1a7864e4a4d0e5a17c46afe77a4847d2b15a8f3d7c4
audit line     67e329112d425577250f4a49128fe4490abe66b04604e7d22cf25352aa97ca6f
```

### Что доказано

Эталон — настоящий код `hr`/`bh` закреплённого клиента: нормализация, выбор из map
и общего списка, коллизии одинаковых имён, поведение флага `b` и исключения
наблюдаются на реальном объекте. Seed действительно доходит до потребляемого
`Random` (shadow-сверка с `new Random(seed)`), поэтому последовательности
детерминированы и воспроизводимы. Любая мутация строки/поля/манифеста/provenance
отклоняется checker'ом; pass невозможен без двух одинаковых JVM-прогонов.

### Ограничения

- `kv` только запинен по SHA/CodeSource, не инстанцирован; поля
  music/sound/sensitivity не исполнялись.
- Аудиовыхода, микширования, streaming, затухания по расстоянию и музыки нет:
  звуковых файлов в закреплённом JAR нет, аудиоустройства в среде проверки нет.
- Seeded replay — протокол oracle, а не порядок случайности в игре; порядок
  итерации `HashMap` не пиннится (в audit зафиксированы отсортированные размеры).
- Проверялись только `hr.a(String,File)`, `hr.a(String)`, `hr.a()`, конструктор и
  флаг `b`; `SoundManager yo` не инстанцировался.
- Платформа захвата: Linux/amd64, JDK 17.

### Следующий шаг

A01: реализовать `crates/beta-viewer/src/sound_events.rs` (нормализация как
native, `JavaRandom` с теми же seed/порядком, событие → имя/громкость/питч,
атомарный отказ невалидных входов) против `native.tsv`. Затем C02: `cargo test
-p beta-viewer --all-targets`, `python3 tools/check.py`, clippy, fmt. Координатору:
принять `18a44753ca8511a70646149340a9906e33d7fb56` и этот handoff.

## PRESENT-002-C01 — native particle oracle, fixtures и guard-тесты (эта сессия)

- Задача: `PRESENT-002-C01`; ветка `agents/present002-c01`, worktree
  `/home/andrew/173st/present002-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust A01/A02 не выполнялись; чужие worktree/refs/status не трогались.
- **SHA коммита с кодом/фикстурами/тестами/status: `3c6b56dccaff6a8220261e54fa33329ea7fdad66`**
  (`PRESENT-002-C01: native particle oracle, pinned fixtures and guard tests`); этот
  handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Прочитаны полностью `docs/tasks/PRESENT-002.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/parity-testing.md`, `docs/handoffs/codex.md`. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1465375 байт).
- Файлы: `tools/oracle/src/ParticleOracle.java`, `tools/oracle/particles_audit.py`,
  `tests/python/test_particles_audit.py`,
  `tests/fixtures/particles/{native.tsv,spawn.tsv,render.tsv,audit.json,provenance.md}`,
  `docs/tasks/status/codex.json`, этот handoff.

### Что сделано

- Oracle вызывает только настоящие классы закреплённого JAR: конструкторы `xw`, `xn`,
  `qu`, `gy`, `qm`, `xw.w_()`, `dn.a(IIIII)` и `xw.a(nw,...)`; формулы частиц не
  переписаны.
- `StubWorld extends fd` аллоцирован `Unsafe.allocateInstance` (конструктор не
  вызывается) и переопределяет ровно 8 методов: `List a(sn,eq) -> []`,
  `int a(III) -> 0`, `ln f(III) -> ln.a`, `int e(III) -> 0`,
  `boolean a(IIIIII) -> true`, `boolean i(III) -> true`, `float c(III) -> 1.0`,
  `float a(IIII) -> 1.0`. Runtime-guard требует ровно 8 declared methods.
- Два независимых RNG: `Math.random()` через
  `Math$RandomNumberGeneratorHolder.randomNumberGenerator` (reflection, сверка
  `seed` с `new Random(seed)`), `sn.bs` через probe-override уже пустого native
  `xw.b()V` (вызывается из `sn.<init>` после создания `bs`); `dn.d = new Random(0)`
  через reflection. Нужны оба `--add-opens`; без них oracle падает с
  документированной ошибкой, а не с ложным pass.
- `native.tsv`: 4 типа x 2 seed x (initial + 100 `w_()`) = **808 строк**; тики
  продолжаются и после `be=true`, смерть sticky.
- `spawn.tsv`: 3 блока x 64 `qm`, все в layer 1 = **192 строки**; исключены
  `max_age,c,d,g` (sn.bs-derived).
- `render.tsv`: 4 типа x tick 0/5 = **8 строк**; partial 0.5, rotations
  (0.25,0.5,0.75,0.5,0.25), `xw.l/m/n` = 12.5/65.25/-3.75; каждая строка pin'ит
  int_count и полный int-буфер hex-словами (48 int'ов = 6 вершин x 8 слов).
  `nw.a.b()` стартует, `nw.a()` (GL draw) не вызывается; приватный `nw.w`
  очищается reflection между строками.
- `particles_audit.py`: проверка JAR/26 class hashes, компиляция во временном
  каталоге, два побайтово одинаковых JVM прогона (stdout и audit line) с timeout
  60 s, строгий парсер трёх TSV, `--write` только после двух одинаковых live
  прогонов, `audit.json`/`provenance.md`, полный набор mutation guards. Мир
  пользователя не читается и не пишется.

### Команды и результаты

- `python3 tools/oracle/particles_audit.py --jar ../.local/minecraft/client-b1.7.3.jar --write`
  → **PASS**: два побайтово одинаковых JVM прогона; 808 native + 192 spawn + 8 render.
- `python3 tools/oracle/particles_audit.py --jar ../.local/minecraft/client-b1.7.3.jar`
  → **PASS**: свежий live capture совпал с fixtures.
- `python3 -m unittest tests.python.test_particles_audit -v` → **20 PASS**.
- `git diff --check` → PASS. Полный `python3 tools/check.py` по карточке C01 не
  запускался.

### Хеши фикстур

```text
native.tsv  636d1627a6a13b67523e249e2b0e07c1d1a803df6697202469037cd4254056e5
spawn.tsv   80c9ab6934b610927e9934fb147186fd90d4f50754f8707d85a1bfafdde67243
render.tsv  b89e72e8e2878f38b320a2a8fa917418b6860f0b4d77bdf6cfb4549f87041310
audit.json  2ecbcb6ab62d531674bc9a7a4285b51498c579a3ff76b743169cf7ea48652a0e
```

### Ограничения

- Только 4 типа `EntityFX` и по одному варианту конструктора; остальные direct
  subclasses и `sy` проверяются только hash'ем класса.
- Мир-заглушка all-air: нет коллизий, жидкостей, огня и света; brightness
  постоянный 1.0.
- Для частиц, созданных внутри `dn`, `sn.bs` засеять нельзя: `max_age,c,d,g`
  исключены из `spawn.tsv` и покрыты только прямым `qm` replay.
- Только геометрия: нет pixel parity, атласа, blend/fog/depth/lighting и audio.
- Протокол использует `Unsafe`, subclass seeding hook и reflection; это не
  утверждение о native gameplay randomness. Одинаковость зафиксирована на этой
  платформе (Linux/amd64, Endianness влияет на packed color word).

### Следующий шаг

A01: реализовать `crates/beta-core/src/particles.rs` против `native.tsv`
(808 строк, raw bits) для `xn/qu/gy/qm`, два `JavaRandom` потока на сценарий,
post-death продолжение и spawn-count/layer. A02 после A01: billboard mesh против
`render.tsv`. Координатору: принять `3c6b56d` и этот handoff.

## LIGHT-UPDATE-002-C01-EXT (продолжение 5) — решающий rotation-эксперимент (эта сессия)

- Задача: продолжение `LIGHT-UPDATE-002-C01-EXT` с `06f1de0`; ветка
  `agents/light-c01-ext`, worktree `/home/andrew/173st/light-c01-ext`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Production viewer не
  редактировался.
- **SHA коммита с кодом/тестами: `5a26f40a08db8b58c263ca17932184d18b8039c4`**
  (`LIGHT-UPDATE-002-C01-EXT: diagnostic forced-pose box opening`); этот
  handoff зафиксирован следующим коммитом.
- Принято замечание координатора: ориентация Rust корректна
  (`camera_yaw_degrees=449.39984`, `camera_pitch_degrees=64.35005`, forward
  `(0.432848, 0.9014555, 0.004534171)` = native-формула для yaw=-89.4,
  pitch=-64.35). Утверждение «yaw теряется» не повторяется.
- Native saved-pre кадр фиксирован (`1e586b34…beb7`); патчился только
  `Rotation` в disposable `level.dat` (Pos не менялся).

### Полная таблица rotation-вариантов (метрика та же: edge maps, world-only маска, ±16 px)

| native-on-load Rotation (yaw, pitch) | best shift | best NCC | NCC(0,0) | global 1/8 NCC @ (dx,dy) |
| --- | --- | --- | --- | --- |
| saved (-449.40, -64.35) | [-16, -16] | 0.0289 | -0.0021 | 0.955 @ (-736, 72) |
| (0, 0) | [9, -14] | **0.0682** | 0.0472 | 0.872 @ (-736, 80) |
| (0, pitch) = (0, -64.35) | [-3, 14] | 0.0068 | -0.0115 | 0.612 @ (88, 96) |
| (yaw, 0) | [5, -1] | 0.0085 | 0.0015 | 0.749 @ (-784, -64) |
| (-yaw, pitch) | [16, 12] | 0.0015 | -0.0110 | 0.789 @ (-784, -96) |
| (yaw, -pitch) | [-4, -16] | 0.0264 | 0.0164 | 0.445 @ (776, -56) |
| (-yaw, -pitch) | [-11, 16] | 0.0117 | -0.0030 | 0.879 @ (-784, -96) |
| (yaw+180, pitch) | [-3, 16] | -0.0033 | -0.0262 | 0.763 @ (-784, -96) |
| (yaw, pitch+180 clamp 90) | [-13, -8] | -0.0044 | -0.0152 | 0.262 @ (616, 96) |

**Какой native-on-load rotation подходит: ни один.** Локально максимум
0.0682 у (0,0), что далеко ниже 0.6; (0,pitch) хуже saved. Гипотеза «native
рендерил yaw≈0» числами не подтверждается: смена yaw-входа почти не двигает
глобальный x-пик (у большинства вариантов он у -736…-784), т.е. глобальный
максимум не чувствителен к yaw и, вероятно, не отражает истинное соответствие.
При уже доказанно корректной ориентации Rust это указывает на
проекцию/масштаб (FOV) или состояние native на момент кадра, а не на знак
rotation.

### Landmark evidence

| кадр | horizon row | top third | bottom third | full mean |
| --- | --- | --- | --- | --- |
| native saved-pre | 82 | 0.523 | 0.198 | 0.332 |
| Rust saved | 118 | 0.563 | 0.153 | 0.341 |
| Rust (0,0) | 104 | 0.453 | 0.300 | 0.325 |
| Rust (0,pitch) | 457 | 0.253 | 0.272 | 0.258 |
| Rust (yaw,0) | 60 | 0.171 | 0.264 | 0.233 |

Средние по третям у saved и (0,0) близки к native, но горизонт и структура не
совпадают; ни один вариант не даёт одновременного совпадения яркости и
горизонта.

### Pinned diagnostic (только для C01, production не использует)

Добавлен `--force-open-box` в `light_replay_pose_check.py`: после подготовки
disposable-мира он вычищает Blocks в точном боксе `saved_player` (радиус
`f64::from(0.6_f32/2.0)`, eye offset `f64::from(1.62_f32)`), чтобы
production safety gate принял точную native readback позу. Это меняет сцену
и никогда не используется production.

- Native readback: Pos `(-8.3, 64.62, -4.5)`, Rotation `(0,0)`.
- Rust после forced-бокса: `start_position=[-8.300000011920929, 63.0, -4.5]`,
  камера eye 64.62 — поза действительно принята.
- Пара: best shift `[-3, 15]`, NCC **0.0229**, NCC(0,0) -0.0074, accepted
  False; global 1/8 0.363 @ (368, 32). Native кадр почти чёрный
  (full mean 0.048, horizon 456), Rust 0.211 (horizon 155), потому что
  вычищенные блоки открывают вид. Диагностика подтверждает механизм позы, но
  для сравнения света непригодна.

### Cluster verdict

Ни одна пара не принята (NCC < 0.6, |dx|,|dy| > 4) → Rust-only тёмные
кластеры не классифицируются; **user frame not reproduced**.

### Команды/проверки

- `python3 tools/oracle/light_replay_pose_check.py --rotation <YAW> <PITCH>
  --output artifacts/light-replay/rot-<name>`; вариант с forced-боксом:
  `--position <X Y Z> --rotation <YAW PITCH> --force-open-box --output …`.
- `python3 -m unittest tests.python.test_light_replay_pose
  tests.python.test_light_replay_frame tests.python.test_light_replay_native_pair -v`
  → **19 PASS**; `git diff --check` → PASS. Полный `tools/check.py` не
  запускался.
- Сырые кадры и `rotation-full.json` остаются в игнорируемом
  `artifacts/light-replay/`.

### Ограничения

- Одна сцена и одна native-поза; global 1/8 — диагностика, официальная метрика
  ±16 px; translation-only; HUD/рука/toast/crosshair замаскированы.
- FOV/scale нельзя проверить без правки production (`Camera::new(..., 70.0,
  ...)` в `main.rs`); native состояние на момент кадра недоказуемо.
- Forced-бокс меняет сцену, поэтому его NCC не является световым сравнением.
- Native физика вне scope; GPU-публикация проверяется только итоговым кадром.

### Следующий шаг

Рекомендация: закрыть C01 с формулировкой «user frame not reproduced».
A01/координатору передать: (a) аудит FOV/projection в `main.rs` при уже
корректной ориентации; (b) политику для native-поз внутри блоков. После
production-изменения повторить saved-пару с теми же порогами.

## LIGHT-UPDATE-002-C01-EXT (продолжение 4) — замкнутый контур «native readback → Rust input» (эта сессия)

- Задача: продолжение `LIGHT-UPDATE-002-C01-EXT` с `9d4d389`; ветка
  `agents/light-c01-ext`, worktree `/home/andrew/173st/light-c01-ext`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Production viewer не
  редактировался.
- **SHA коммита с кодом: `b4be203cfa2714efad16e1ba03a4d99e384cd8dc`**
  (`LIGHT-UPDATE-002-C01-EXT: position+rotation pose variant mode`); этот
  handoff зафиксирован следующим коммитом.
- **Поправка к прошлому handoff**: координатор по viewer-логу установил, что
  ориентация Rust корректна (`camera_yaw_degrees=449.39984`,
  `camera_pitch_degrees=64.35005`, forward `(0.432848, 0.9014555, 0.004534171)`
  = native-формула для yaw=-89.4, pitch=-64.35). Прежний вывод «yaw теряется»
  снят и здесь не повторяется.
- Файлы: `tools/oracle/light_replay_pose_check.py` (диагностический
  `--position X Y Z` в дополнение к `--rotation`), этот handoff.

### Замкнутый контур

Native кадры и readback берутся из тех же сессий, что и раньше
(`native-saved-pre`, `native-pinned-pre`); readback читается из записанного
`level.dat`. Точная финальная поза патчится в disposable-копию и снимается Rust:

```sh
python3 tools/oracle/light_replay_pose_check.py --position <X Y Z> \
  --rotation <YAW PITCH> --output artifacts/light-replay/closed-<name>
python3 tools/oracle/light_replay_frame_capture.py --tag closed-<name> \
  --pre-world artifacts/light-replay/closed-<name> \
  --post-world artifacts/light-replay/closed-<name>
```

| пара | native final readback (Pos / Rotation) | Rust input | Rust actual start_position | best shift | best NCC | NCC(0,0) | global 1/8 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| closed-saved | (-2.039413916356021, 68.62000000476837, 0.22906059360328415) / (-89.399841, -64.350052) | то же | [-2.039413916356021, 67.0, 0.22906059360328415] / [-89.39984, -64.35005] | [-16, -16] | 0.0289 | -0.0021 | 0.955 @ (-736, +72) |
| closed-pinned | (-8.300000011920929, 64.62000000476837, -4.5) / (0, 0) | то же | **[-8.5, 64.0, -4.5]** (safety fallback) | [11, 10] | 0.0449 | -0.0017 | 0.400 @ (-216, -96) |

- saved: финальный readback **точно равен** исходной pinned-позе
  (Pos и Rotation по модулю 360), т.е. гипотеза «native сдвинулся во время
  захвата» для saved не подтверждается. Rust действительно ввёл эту позу
  (`start_position` = eye−1.62, `saved_rotation` тот же). NCC всё равно 0.0289.
- pinned/standing: финальная native поза отличается от входа на
  `(+0.2, -1.0, 0)`; Rust её **не принял** (`position_from_player` отвергает
  бокс, пересекающий песок) и отрендерил safe spawn `[-8.5, 64.0, -4.5]`,
  поэтому пара несравнима по построению.

### Landmark/residual диагностика

| пара | native horizon / top / bottom / full | Rust horizon / top / bottom / full |
| --- | --- | --- |
| closed-saved | 82 / 0.523 / 0.198 / 0.332 | 118 / 0.563 / 0.153 / 0.341 |
| closed-pinned | 456 / 0.047 / 0.045 / 0.048 | 230 / 0.425 / 0.621 / 0.471 |

- saved: средние яркости и трети очень близки (Δ ≤ 0.045), вертикальный профиль
  строк NCC 0.903 при dy=0; но глобальный 2D-максимум требует ≈ −736 px по x
  (≈88.5° при 8.32 px/град). Это не масштаб/FOV и не позиция (readback равен
  входу) и не потеря ориентации камеры (установлено координатором); остаётся
  image-space расхождение view/projection или состояние native на момент
  кадра, вне моих файлов.
- pinned: native почти чёрный (0.048), Rust яркий (0.471) — доминирует различие
  позиции из-за safety fallback, а не проекция.

### Cluster verdict

Ни одна пара не принята (NCC < 0.6) → Rust-only тёмные кластеры не
классифицируются; **user frame not reproduced**. Для saved чисел достаточно,
чтобы исключить позицию и знак pitch; для pinned нужен сначала общий вход.

### Ограничения

- Native frame и readback переиспользованы из одной сессии; повторный native
  прогон может дать другую анимацию, но тот же readback.
- Одна сцена; глобальный поиск на 1/8 разрешении — диагностика, официальная
  метрика остаётся ±16 px; translation-only; HUD/рука/toast/crosshair
  замаскированы; GPU-буферы не снимаются.
- `position_from_player` намеренно не пускает позу внутри блоков; native
  финальная поза стоит внутри песка, поэтому закрыть pinned-пару без
  production-решения нельзя.

### Следующий шаг

Координатору/A01: (a) решить политику для финальной native позы внутри блока
(игрушечный safety gate vs воспроизведение); (b) при уже доказанной корректной
камере разобрать view/projection или состояние native на момент захвата для
saved-пары. После production-правки повторить замкнутый контур с теми же
порогами. C01 остаётся открытым.

## LIGHT-UPDATE-002-C01-EXT (продолжение 3) — изоляция конвенции камеры экспериментом (эта сессия)

- Задача: продолжение `LIGHT-UPDATE-002-C01-EXT` с `ec92d77`; ветка
  `agents/light-c01-ext`, worktree `/home/andrew/173st/light-c01-ext`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Production viewer не
  редактировался.
- **SHA коммита с кодом/тестами: `4e7708c2de1edbecabe9bf8505929dc77f4bc40d`**
  (диагностический режим `--rotation` в `light_replay_pose_check.py`); этот
  handoff зафиксирован следующим коммитом.
- Файлы: `tools/oracle/light_replay_pose_check.py` (новый диагностический
  режим `--rotation YAW PITCH --output DIR`), этот handoff.

### Постановка эксперимента

Native saved-pre кадр зафиксирован:
`artifacts/light-replay/native-saved-pre/world-preview.png`, SHA-256
`1e586b34…beb7` (Pos `(-2.0394, 68.62, 0.2291)`, Rotation
`(-449.3998, -64.3501)`). Для Rust патчился только `Rotation` в disposable
`level.dat` (Pos не менялся), каждый вариант снят через
`light_replay_frame_capture.capture` при 854x480/gui1, метрика та же
(edge maps, world-only маска, поиск ±16 px).

### Таблица вариантов (±16 px, пороги |dx|,|dy| <= 4, NCC >= 0.6)

| вариант | Rotation (yaw, pitch) | best shift | best NCC | NCC(0,0) |
| --- | --- | --- | --- | --- |
| saved | (-449.40, -64.35) | [-16, -16] | 0.0289 | -0.0021 |
| -yaw | (449.40, -64.35) | [16, 12] | 0.0015 | -0.0110 |
| -pitch | (-449.40, 64.35) | [-4, -16] | 0.0264 | 0.0164 |
| -yaw,-pitch | (449.40, 64.35) | [-11, 16] | 0.0117 | -0.0030 |
| yaw+180 | (-269.40, -64.35) | [-3, 16] | -0.0033 | -0.0262 |
| pitch+180 (clamp 90) | (-449.40, 90.00) | [-13, -8] | -0.0044 | -0.0152 |
| saved, Pos.y-1 (extra) | (-449.40, -64.35) | [9, -4] | 0.0494 | 0.0378 |
| saved, Pos.y+1 (extra) | (-449.40, -64.35) | [8, 10] | 0.0234 | 0.0151 |

Ни один вариант не достигает 0.6; максимум 0.0494 у Pos.y-1. Диапазон ±16 px
слишком узок: реальный сдвиг много больше (ниже).

### Landmark-диагностика (почему ±16 недостаточно)

- 1D-профили: строки native vs saved NCC **0.903 при dy=0**; столбцы — 0.552 на
  границе поиска dx=-200.
- Глобальный 2D-поиск на 1/8 разрешении (расширение только для диагностики):
  **saved NCC 0.955 при (dx, dy) = (-736, +72)**, `pos y+1` 0.951 при
  (-728, +72), `-yaw` 0.789, `-yaw,-pitch` 0.879, `-pitch` 0.445,
  `pitch+180` 0.262, `pos y-1` 0.395.
- 736 px при горизонтальном FOV ≈ 102.6° (FOV_y 70°, 854x480) и ≈8.32 px/град
  даёт ≈88.5°, что в пределах оценки совпадает с |saved yaw| = 89.4°. То есть
  viewer рендерит yaw ≈ 0 вместо сохранённого -89.4°, а не меняет знак.
- Landmark-строки: native horizon_row 82, top/bottom/full mean
  0.523/0.198/0.332; saved Rust — 118 и 0.563/0.153/0.341. Вертикальный
  профиль совпадает хорошо (dy=0), остаток dy≈72 px мал по сравнению с
  горизонтальным промахом; сдвиг Pos.y на ±1 его не объясняет.

### Какой mapping подходит

Правильный вход — **saved Rotation без инверсий** (лучший глобальный NCC
0.955). Проблема не в знаке yaw/pitch и не в FOV/масштабе, а в том, что
отрендеренный yaw ≈ 0, а не -89.4°: сохранённый yaw теряется после входа в мир.
Это не harness/pose-input: `level.dat` содержит точные значения, а viewer log
печатает `saved_rotation=Some([-449.39984, -64.35005])`.

### Требуемая правка production (не редактировалась)

- Файл: `crates/beta-viewer/src/main.rs`.
- Точки: startup ~395-402 (yaw/pitch применяются к `controller.state` и
  `camera`), per-frame sync ~6159
  (`self.camera.yaw = -self.controller.state.yaw_degrees.to_radians();`),
  вход в мир/reset ~7433 (`self.controller.reset(self.safe_spawn);`).
- Старая семантика: после `reset` состояние контроллера имеет yaw=0, и
  per-frame sync затирает сохранённый yaw камеры (pitch живёт отдельно в
  `native_pitch_degrees` и поэтому сохраняется).
- Новая семантика: сохранить/восстановить saved yaw (и pitch) в
  `controller.state` после входа в мир до первого mouse-события, либо сделать
  `reset` не сбрасывающим ориентацию. Ожидаемый результат: rendered yaw =
  -89.4°, глобальный сдвиг пары ≈ 0.

### Команды/проверки

- `python3 tools/oracle/light_replay_pose_check.py --rotation <YAW> <PITCH>
  --output artifacts/light-replay/rot-<name>` (воспроизводимая подготовка
  варианта).
- `python3 -m unittest tests.python.test_light_replay_pose
  tests.python.test_light_replay_frame tests.python.test_light_replay_native_pair -v`
  → **18 PASS**; `git diff --check` → PASS. Полный `tools/check.py` не
  запускался.
- Сырые кадры вариантов и `rotation-experiment.json`/`rotation-global.json`
  остаются в игнорируемом `artifacts/light-replay/`.

### Ограничения

- Глобальный поиск — диагностика на 1/8 разрешении, не часть приёмки; ±16 px
  таблица остаётся официальной метрикой.
- Одна сцена и одна native-поза; horizon_row — эвристика по градиенту
  яркости.
- Translation+rotation диагностика не доказывает точную проекцию; GPU
  проверяется только итоговым кадром.

### Следующий шаг

A01/координатору: исправить сохранение yaw/pitch при входе в мир в
`crates/beta-viewer/src/main.rs` (см. выше), затем повторить saved-пару с
теми же ±16 px порогами. После этого C01 можно переоценивать; до правки C01
остаётся открытым с «user frame not reproduced».

## LIGHT-UPDATE-002-C01-EXT (продолжение 2) — проверка гипотезы pause-кадра и защита захвата (эта сессия)

- Задача: продолжение `LIGHT-UPDATE-002-C01-EXT` с `d0cdcee`; ветка
  `agents/light-c01-ext`, worktree `/home/andrew/173st/light-c01-ext`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. Production viewer и
  `crates/beta-core` не менялись.
- **SHA коммита с кодом/тестами: `f024a5af16be9daa11c617ff338272d5fe91c163`**
  (`LIGHT-UPDATE-002-C01-EXT: pause-screen guard for native world capture`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Файлы: `tools/oracle/native_world_frame_capture.py`,
  `tests/python/test_light_replay_native_pair.py`, этот handoff.

### Гипотеза «native world frame = pause screen»: отклонена по AE

AE (пиксели, `compare -metric AE`) для кадров, использованных в парах:

| native кадр | world-preview vs pause | world-preview vs world-before-debug | world-debug vs pause |
| --- | --- | --- | --- |
| saved-pre | 101775 (24.83%) | 611 (0.15%) | 3427.64 (0.84%) |
| saved-post | 101117 (24.67%) | 566.68 (0.14%) | 3305.68 (0.81%) |
| pinned-pre | 19951.6 (4.87%) | 181.23 (0.04%) | 2983.26 (0.73%) |
| pinned-post | 19875.1 (4.85%) | 189.51 (0.05%) | 2791.37 (0.68%) |

`world-preview.png` практически совпадает с in-world кадром перед F3 и
отличается от pause на 25% (saved) / 4.9% (тёмная pinned-сцена). Pause-экраном
являлся только `world-debug.png` после попытки F3. Значит, pause-оверлей
**не** объясняет NCC ≈ 0.

### Что сделано

- В `native_world_frame_capture.py` добавлены `pause_button_counts`,
  `looks_paused` и `ensure_in_world`: перед финальным захватом проверяются
  четыре полосы текста кнопок pause-меню (калибровка: pause `[0,349,300,475]`,
  world `<= 22`). Если экран распознан как pause, выполняется клик по
  «Back to game» (native `oz.b()`: `(width/2-100, height/4+24-16)`, 200x20) и
  повторная проверка (до 3 раз). История `pause_check` пишется в
  `native-report.json`. Новый тест
  `test_pause_detector_requires_text_in_the_lower_button_bands`.
- Native saved pre/post пересняты без F3 (Rust saved кадры не менялись, их
  входы те же):
  `native-saved-pre` → `1e586b34…beb7`, `native-saved-post` →
  `a2934ae2…f84b`; в обоих `pause_check=[{'button_text_counts': [14,9,0,4],
  'paused': False}]`.

### Pair check после пересъёмки (пороги те же: |dx|,|dy| <= 4, NCC >= 0.6)

| пара | best shift | best NCC | NCC(0,0) | accepted |
| --- | --- | --- | --- | --- |
| saved/pre | [-16, -16] | 0.0289 | -0.0021 | нет |
| saved/post | [-16, -16] | 0.0287 | -0.0021 | нет |
| pinned/pre | [11, 10] | 0.0449 | -0.0017 | нет |
| pinned/post | [4, 10] | 0.0472 | -0.0019 | нет |

### Вердикт

Выровненных пар нет → Rust-only тёмные кластеры (0 на всех парах) не
являются доказательством; пользовательский кадр не воспроизведён.
Pause-гипотеза закрыта: native world-кадры детерминированно сняты в игре.
Остаётся расхождение изображения при уже совпадающих eye/rotation (saved):
это camera pitch/render state или проекция в `main.rs`, вне моих файлов.
Самопроверка метрики: NCC изображения с собой = 1.0.

### Ограничения

- Translation-only выравнивание; HUD/рука/toast/crosshair исключены маской.
- Native физика по-прежнему вне scope; standing-поза у native на блок ниже.
- F3 overlay недоступен под Xvfb; `world-debug.png` — pause-экран и для позы
  не используется.
- GPU-публикация проверяется только итоговым кадром.

### Следующий шаг

Координатору/A01: разобрать применение pitch/rotation и render state в
`main.rs` (saved-поза уже совпадает по Pos/Rotation). До этого C01 закрывать с
формулировкой «user frame not reproduced; native world capture works, but the
paired views do not correlate».

## LIGHT-UPDATE-002-C01-EXT (продолжение) — исправление источника позы и повтор пар (эта сессия)

- Задача: продолжение `LIGHT-UPDATE-002-C01-EXT` с `c3624fa`; ветка
  `agents/light-c01-ext`, worktree `/home/andrew/173st/light-c01-ext`; модель
  SubQ Savant 1.4 Free (opencode), без делегирования. A01 (очередь света) не
  выполнялась.
- **SHA коммита с кодом/тестами: `3ee61f2fd258579b3b5d100ce0f6e0056c9adc3a`**
  (`LIGHT-UPDATE-002-C01-EXT: native-style safe spawn and saved-pose collision`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Файлы: `crates/beta-view/src/lib.rs` (только `safe_spawn_near` и его тесты),
  `crates/beta-viewer/src/saved_player.rs` (тесты и документация),
  `crates/beta-viewer/src/main.rs` (только call-site замыкания, см. ниже), этот
  handoff.
- **Отступление от владения**: чтобы `position_from_player` получал реальную
  коллизию, а не «id == 0», пришлось заменить ровно одно замыкание в
  `main.rs` (`interaction.block(...).id == 0` → `scene.colliders_in(Aabb
  клетки)`). Без этого правка `saved_player.rs` не влияет на viewer. Другого
  production-кода не касался.

### Что исправлено

1. `ViewScene::safe_spawn_near`: проверяется footprint игрока 0.6 x 1.8
   (`x±0.3`, `z±0.3`) по всем клеткам, а возвращается y пола под
   подтверждённым двухблочным просветом, поэтому `eye = y + 1.62`. Для пола
   из карточки (верхний блок 64) это 65.62. Обновлены прежние ожидания
   (`[0.5, 2.0, 0.5]` → `[0.5, 1.0, 0.5]`) и добавлен тест
   `safe_spawn_moves_off_a_blocked_column_and_reports_the_floor_level`.
2. `saved_player::position_from_player`: третье замыкание теперь
   `block_collides` (семантика `fd.a`), а не `block_is_air`. Tall grass
   `(-2,67,-1) id=31` больше не отбрасывает пользовательскую позу; solid-клетка
   по-прежнему отбрасывает. Новый тест
   `saved_position_ignores_non_solid_blocks_but_rejects_solid_ones`; прежние
   тесты переведены на семантику коллизии.
3. Yaw: задокументировано, что native пишет нормализованный yaw
   (-449.3998 → -89.3998), а Rust хранит unwrapped и камера периодична по 360°.
   Тест `unwrapped_and_normalised_yaw_share_one_camera_direction` строит
   `Camera` для обоих значений и требует |Δforward| < 1e-5.
4. Native falling physics не симулируется. Протокол пар использует позы,
   которые native уже держит в покое; saved-поза — именно такой случай.

### Команды и результаты

- `cargo test --locked --offline -p beta-view` → **81 passed, 0 failed**
  (doc-tests 0).
- `cargo test --locked --offline -p beta-viewer --all-targets` → **все цели
  PASS**: 133 lib + 268 bin unit-тестов и все integration/example targets,
  0 failed (3 ignored).
- `python3 -m unittest tests.python.test_light_replay_pose
  tests.python.test_light_replay_frame tests.python.test_light_replay_native_pair -v`
  → **17 PASS**.
- `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS. Полный
  `python3 tools/check.py` по назначению не запускался.
- `python3 tools/oracle/light_replay_pose_check.py --standing` → Pos
  `[-8.5, 65.62, -4.5]`, Motion 0, OnGround 1, Rotation `[0,0]`, level.dat
  `c9de0969…fd70`.
- Повтор native standing (обе камеры): кадры `0f186610…fd19` и
  `1b395855…8103`, mean 0.04819/0.04864; readback обоих:
  Pos `(-8.300000011920929, 64.62000000476837, -4.5)`, Rotation `(0,0)`.
  Δ к pinned `(-8.5,65.62,-4.5)` = `(+0.2, -1.0, 0)` → приёмка позы FAIL,
  native физика вне scope.
- Rust standing после правок: `start_position=[-8.5, 64.0, -4.5]`
  (`safe_spawn=[-8.5, 64.0, -4.5]`, камера 65.62), кадры различаются
  (mean 0.438/0.453). Native стоит на блок ниже (64.62).
- Rust saved после правки 2: `start_position=[-2.039413916356021, 67.0,
  0.22906059360328418]`, `saved_rotation=Some([-449.39984, -64.35005])`,
  камера снова совпадает с native readback
  `(-2.0394, 68.62, 0.2291)`/`(-89.3998, -64.3501)`. Native saved кадры не
  переснимались: их входы (мир и level.dat) побайтно те же.

### Best shift / NCC (пороги те же: |dx|,|dy| <= 4 px, NCC >= 0.6)

| пара | best shift | best NCC | NCC(0,0) | accepted |
| --- | --- | --- | --- | --- |
| saved/pre | [-16, -16] | 0.0294 | -0.0017 | нет |
| saved/post | [-16, -16] | 0.0293 | -0.0015 | нет |
| pinned/pre | [11, 10] | 0.0449 | -0.0017 | нет |
| pinned/post | [4, 10] | 0.0472 | -0.0019 | нет |

### Вердикт по кластерам

Ни одна пара не выровнена → **Rust-only тёмных кластеров как доказательства
нет**; списки (0 на всех парах) не интерпретируются, `clusters_trusted=false`.
Пользовательский кадр не воспроизведён. Saved-пара теперь совпадает по позе
обеих сторон, но изображения не коррелируют даже при нулевом сдвиге
(NCC ≈ 0), то есть расхождение больше трансляции: остаётся различие камеры
(pitch/render state) в `main.rs`, вне разрешённых файлов, либо иная проекция.
Самопроверка метрики: NCC одного изображения с собой = 1.0, так что это не
ошибка компаратора.

### Ограничения

- Native физика не симулируется и не должна: pin через level.dat не
  воспроизводит её; standing-поза остаётся на блок ниже у native.
- Saved native кадры переиспользованы (входы не изменились), standing
  переснят; F3 overlay по-прежнему недоступен под Xvfb (pause-экран, OCR пуст).
- Translation-only выравнивание; HUD/рука/toast/crosshair исключены маской;
  GPU-публикация проверяется только итоговым кадром.

### Следующий шаг

Координатору/A01: разобраться с pitch/render state камеры в `main.rs`
(почему при одинаковом eye/rotation кадры не коррелируют), после чего
повторить ровно эти пары и пороги. C01 закрывать с ограничением
«пользовательский кадр не воспроизведён» до этого фикса.

## LIGHT-UPDATE-002-C01-EXT — выровненные парные кадры и выбор корневой причины (эта сессия)

- Задача: `LIGHT-UPDATE-002-C01-EXT`; ветка `agents/light-c01-ext`, worktree
  `/home/andrew/173st/light-c01-ext`; модель SubQ Savant 1.4 Free (opencode),
  без делегирования. A01 (очередь света в `crates/beta-core`) не выполнялась;
  `crates/beta-core/src/block.rs`, production viewer path и чужие
  worktree/refs/status не трогались.
- **SHA коммита с кодом/тестами: `c18c1771d1f4ecea15317a1f25ebb2b66921aa40`**
  (`LIGHT-UPDATE-002-C01-EXT: aligned-frame tooling and pose-source investigation`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Файлы: `crates/beta-viewer/examples/light_replay_world_probe.rs`,
  `tools/oracle/light_replay_pose_check.py`,
  `tools/oracle/native_world_frame_capture.py`,
  `tools/oracle/light_replay_frame_capture.py`,
  `tools/oracle/light_replay_pair_check.py`,
  `tests/python/test_light_replay_{pose,frame,native_pair}.py`, этот handoff.
- Прочитаны полностью карточка, `docs/tasks/LIGHT-UPDATE-002.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/codex.md`. JAR
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

### Восстановление ignored-артефактов (свежий worktree)

`artifacts/` был пуст. Копия мира создана только для чтения исходного
Prism-сохранения `New World` (mtime 2026-11-08, не изменялась) в
`artifacts/viewer/world-select-1794414677062889324` с манифестом
`.preview-source-hashes.tsv` по формату `world_select::snapshot`.
Доказательство, что копия соответствует прежней: `python3
tools/oracle/light_replay_check.py --native-only` → два одинаковых native
захвата, SHA-256
`8c2422d8dd16eb05967800b337df4eb56e70b56199e7c5e5828b08d97d2e0da5`, что
совпадает с закреплённым `tests/fixtures/light_replay/summary.json`.
`python3 tools/oracle/light_replay_save_check.py` → PASS, две независимые
native-записи post-edit мира; payload регионов `a9a0665e…6ab7`,
`15d30fd8…a004`, `970cd873…a133`, `8fdc5c92…d3aa`. Дефолтная pinned-поза даёт
`level.dat` SHA-256
`bebd04703fc1929f4d8fc3759db6d1d384bdc67e7654e8493e6e0d43f1719dbe`, т.е.
побайтно прежнюю закреплённую позу.

### Точные команды и результаты

- `cargo run --locked --offline -p beta-viewer --example
  light_replay_world_probe -- artifacts/viewer/world-select-1794414677062889324
  ../.local/minecraft/terrain.png --surface -9 -5` → `scene: chunks=25
  mappings=97 spawn=[-9, 64, -5]`, `surface (-9,-5): top=64 id=12 eye_y=65.62`.
- `python3 tools/oracle/light_replay_pose_check.py --standing` → safe cell
  `[-9, 65, -5]`, top 64 (sand), Pos `[-8.5, 65.62, -4.5]`, Rotation `[0,0]`,
  Motion `[0,0,0]`, OnGround 1; `pose-pre/post-world` level.dat
  `c9de0969…fd70`.
- `python3 tools/oracle/light_replay_pose_check.py --saved` → Pos
  `(-2.039413916356021, 68.62000000476837, 0.22906059360328418)`, Rotation
  `(-449.39984130859375, -64.35005187988281)` не патчатся; `saved-pre/post-world`
  level.dat `8c243f2e…8139` (совпадает с исходным).
- Native-съёмки (каждая под
  `env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' python3
  tools/oracle/native_world_frame_capture.py --world … --output … --debug-overlay`):
  - `native-saved-pre` → PASS, кадр `5f65d234…8220`, mean 0.326145;
  - `native-saved-post` → PASS, `1203bc47…7a27`, mean 0.324468;
  - `native-pinned-pre`/`-post` (standing) → PASS, оба `6ad154ec…3bbc`,
    mean 0.0481831;
  - `native-safe-pre` (дефолтная pinned-поза) → PASS, `677afe8d…74d6`,
    mean 0.330791.
- `python3 tools/oracle/light_replay_frame_capture.py --tag saved
  --pre-world artifacts/viewer/world-select-1794414677062889324 --post-world
  artifacts/light-replay/post-edit-world` → `WARN: pre/post Rust frames are
  identical; the camera may not see the edits`, оба кадра
  `de98dab9…d589`, mean 0.439251.
- `… --tag pinned --pre-world artifacts/light-replay/pose-pre-world
  --post-world artifacts/light-replay/pose-post-world` (standing) → PASS
  pre/post различаются, means 0.379 / 0.377.
- `python3 tools/oracle/light_replay_pair_check.py --tag saved --tag pinned`:
  | пара | best shift (dx,dy) | best NCC | NCC при (0,0) | accepted |
  | --- | --- | --- | --- | --- |
  | saved/pre | [13, -2] | 0.0512 | 0.0468 | нет |
  | saved/post | [13, -2] | 0.0511 | 0.0466 | нет |
  | pinned/pre | [10, 0] | 0.0275 | 0.0064 | нет |
  | pinned/post | [4, -11] | 0.0098 | -0.0133 | нет |
  Порог зафиксирован до прогона: |dx|,|dy| <= 4 px и NCC >= 0.6; world-only
  маска исключает HUD снизу, руку справа-снизу, tutorial toast справа-сверху и
  crosshair. Все пары вне приёмки; списки «Rust-only тёмных» кластеров
  (saved 51/51, pinned 0/0) помечены `clusters_trusted=false` и не являются
  доказательством.
- `python3 -m unittest tests.python.test_light_replay_pose
  tests.python.test_light_replay_frame tests.python.test_light_replay_native_pair -v`
  → **17 PASS**. `cargo fmt --all -- --check` → PASS; `cargo clippy --locked
  --offline -p beta-viewer --example light_replay_world_probe -- -D warnings`
  → PASS; `git diff --check` → PASS. Полный `python3 tools/check.py` по
  назначению не запускался.

### Pose readback (level.dat после Escape → Save and quit to title)

- saved: Pos `(-2.039413916356021, 68.62000000476837, 0.22906059360328415)`,
  Rotation `(-89.39984130859375, -64.35005187988281)`. От pinned
  `(-2.0394,68.62,0.2291)`/`(-449.3998,-64.3501)` Pos совпадает (<1e-16), pitch
  совпадает, yaw отличается ровно на 360° (native нормализует) → приёмка PASS по
  модулю 360. Повторено на pre и post детерминированно.
- standing: Pos `(-8.300000011920929, 64.62000000476837, -4.5)`, Rotation
  `(0,0)` против pinned `(-8.5, 65.62, -4.5)` → **FAIL**: Δ=(+0.2, −1.0, 0).
- дефолтная pinned-поза (safe): Pos `(-7.579735638337611, 65.62000000476837,
  -4.5)` против pinned `(-8.5, 66.62, -4.5)` → **FAIL**: Δ=(+0.9203, −1.0, 0).
- Rust: `viewer.start` для saved печатает
  `position=[-8.5, 65.0, -4.5] saved_rotation=Some([-449.39984, -64.35005])`,
  `safe_spawn=[-8.5, 65.0, -4.5]`; для standing и safe — то же положение с
  rotation `[0,0]`.

### Вердикт по кластерам и корневой причине

Ни одной выровненной пары нет, поэтому Rust-only тёмный кластер не
классифицируется: **пользовательский кадр не воспроизведён; камера и build SHA
отсутствуют**. Подтверждены расхождения не света, а источника позы (передать
A01/координатору):
1. `beta-view::ViewScene::safe_spawn_near` проверяет только центральную
   колонку; для 0.6-широкого бокса поверхность может быть на 1 блок выше.
   Native оседает на eye 65.62 (feet 64), Rust safe spawn — feet 65 (eye 66.62).
2. `beta-viewer::saved_player::position_from_player` требует air во всех клетках
   бокса. В пользовательской позе единственная не-air клетка —
   `(-2,67,-1) id=31` (tall grass); native её игнорирует и сохраняет Pos точно,
   а Rust отбрасывает камеру пользователя и уходит на safe spawn.
3. Native физика сдвигает pinned-позы на один блок вниз (и по x), Rust движение
   не симулирует; pin через level.dat не даёт общей позы.
4. Native нормализует yaw при сохранении (-449.3998 → -89.3998, ровно 360°).

### Ограничения

- F3 overlay не снят: под Xvfb без WM синтетический фокус оставляет клиент в
  pause-состоянии; `world-debug.png` совпадает с `pause.png` (AE ≈ 2781),
  OCR пуст, `screen_matches_pause=true`. Точная поза получена через
  Save and quit → level.dat. Замечание к карточке: `0xffc5` — это XK_F8,
  XK_F3 = `0xffc0` (проверено по `keysymdef.h`).
- Одна сцена и позы saved/standing/safe; пользовательская камера момента
  артефакта неизвестна; HUD/рука/toast/crosshair исключены маской;
  translation-only выравнивание не доказывает одинаковую проекцию.
- GPU-публикация судится только по итоговому кадру.

### Следующий шаг

Координатору: закрыть C01 с ограничением «пользовательский кадр не
воспроизведён» либо выдать A01 карточку на позу (safe_spawn по боксу и
допустимые non-solid клетки saved-позы), после чего повторить ровно эти команды
и пороги. A01 также получает подтверждённые расхождения roof-hole, sparse,
unloaded-column и queue semantics из родительской карточки.

## NET-001-C02 — strict network runner и protocol review сетевого корпуса (эта сессия)

- Задача: `NET-001-C02`; ветка `agents/net-c02`, worktree
  `/home/andrew/173st/net-c02`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Предпосылки приняты и не переоткрывались: `NET-001-C01`
  (native oracle + fixtures) и A01 (Rust codec + `network_probe`, побайтово
  равный native). Fixtures, oracle, Rust codec/probe не менялись; чужие
  worktree/refs/status не трогались.
- **SHA коммита с кодом/тестами: `0dc223913cc9435c39076ccae8c47cbbb0bf77df`**
  (`NET-001-C02: strict network parity runner and retained-evidence review`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится из HEAD.
- Файлы: `tools/parity/network_run.py` (new),
  `tools/parity/network_review.py` (new),
  `tests/python/test_network_runner.py` (new), `tools/parity/run.py` (только
  регистрация группы `network` — карточка NET-001 прямо закрепляет её за C02),
  этот handoff.
- Runner: сначала `network_codec_corpus.fixture_check()` перепроверяет весь
  C01-корпус (registry/provenance/audit, лимиты, 0x33 h/g, 0x34 f, max строк),
  затем байты `input/native/registry/provenance/audit` под worktree
  связываются с закреплёнными SHA. Конфигурируемый JAR
  (`config/local.toml` → `client_jar`) хешируется до и после прогона и должен
  быть `af1fa04b…db4c`. Probe собирается строго
  `cargo build --quiet --locked --offline -p beta-protocol --example
  network_probe`, исполняется дважды на `input.tsv`; оба stdout обязаны
  совпасть между собой и с `native.tsv` целиком побайтово (без нормализации).
  Отчёт хранит JAR/probe/fixture/input/output hashes, case counts по типам,
  registry rows/directions, `mismatch_count`, `first_mismatch` (line +
  native/rust text + byte offset), build/execution/total durations и пути
  сохранённых логов, бинаря, входа и ожидаемого потока. Нет probe →
  `not_implemented` и ненулевой `--strict`; нет/неверный JAR → `error`,
  никогда не pass.
- Review: пересчитывает из сохранённых байтов JAR-пин, все fixture-хеши,
  counts, source snapshot до/после и против текущего дерева, наличие probe,
  сохранённые бинарь/input/expected/оба stdout, хеши и детерминизм,
  сравнение и выведенный статус. `--protocol` требует отказа каждой
  синтетической мутации: **43 отклонено** = 27 report-полей (status, mismatch,
  first mismatch, все хеши, executions, probe presence, revision, dirty,
  counts, case kinds, registry rows, policy, duration, escape/missing log,
  source hashes) + 6 артефактов (подмена/перестановка/удаление stdout,
  усечение бинаря, подмена expected/input) + 7 семантических мутаций потока
  (id, сторона, байт payload, поле, порядок пакетов stream, h 0x33, g 0x33;
  каждая отклоняется независимым парсером, закреплённым fixture-checker и
  строгим сравнением) + 3 мутации входа (строка сверх max, 0x33 h ≠ |g|,
  0x34 f ≠ |c|/|d|/|e|; каждая отклоняется общим парсером и сохранённым
  Rust-probe).
- Точные команды и результаты на чистой `0dc2239`:
  - `python3 tools/parity/run.py network --strict` → **pass, exit 0**,
    mismatch=0, `rust_dirty=false`; отчёт
    `artifacts/parity/network/run-avwey6me/report.json`;
  - `python3 tools/parity/network_review.py artifacts/parity/network/run-avwey6me --protocol`
    → **PASS, exit 0**, 43 мутации отклонено;
  - `python3 -m unittest tests.python.test_network_runner -v` → **10 PASS**;
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
    Полный `python3 tools/check.py` намеренно не запускался (C03).
- Хеши: JAR `af1fa04b…db4c`; fixtures `input` `d04580fc…751a`,
  `native` `c744230b…a88e`, `registry` `ed098325…68ed`,
  `provenance` `01aefeb9…f151`, `audit` `c66ed709…1d85`; Rust probe stdout
  обоих исполнений = native `c744230b…a88e`; probe binary
  `cc0ea2c3d00eed9a6bd249c161ac7d132820037ec4ae2df8c9447041cc72c1b0`;
  report SHA-256 `c3c37cff8d1d8699dc90109a28d2ce3ca2ffff700408e147e97e28742577b9f1`,
  protocol-review `991b850e24d16319ada4e9270463334fe4960f58d84e9cb3f1a75100145cedc3`.
- Что доказано: Rust-сторона реально исполнена дважды и побайтово
  воспроизвела все 42 native-строки; native-сторона не перезапускалась в C02,
  но это закреплённый C01-capture, чей JAR проверен live по SHA, а
  provenance/audit/registry перепроверены. Любая мутация отчёта, сохранённых
  артефактов, native-потока или входа отклоняется; pass невозможен без
  реального исполнения probe и совпадения обоих прогонов.
- Ограничения: native capture в C02 live не перезапускается (это инструмент
  C01); codec покрывает 21 из 57 пакетов, серверного JAR нет, сокеты/шифрование
  и полный multiplayer не проверяются; `tools/parity/verify_report.py` пока не
  имеет ветки `network` в этом worktree (вне владения C02) — C03 должен
  вызвать `network_review.py` напрямую либо добавить диспетчеризацию при
  приёмке; отчёты лежат в игнорируемом локальном `artifacts/`.
- Следующий шаг: координатору (C03) принять `0dc2239…` и handoff-коммит,
  выполнить `python3 tools/parity/run.py network --strict`, review
  `--protocol`, затем полный `python3 tools/check.py`.

## PRESENT-001-C01 — native texture-animation frame oracle, fixtures и guard-тесты (эта сессия)

- Задача: `PRESENT-001-C01`; ветка `agents/present-c01`, worktree
  `/home/andrew/173st/present-c01`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Rust A01 и интеграция C02 не выполнялись; чужие
  worktree/refs/status не трогались.
- **SHA коммита с кодом/фикстурами/тестами/status:
  `0bdf7f399a36592536a7b74da46983b189497d7e`**
  (`PRESENT-001-C01: native texture-animation frame oracle, pinned fixtures
  and guard tests`); этот handoff зафиксирован следующим коммитом, его SHA
  выводится Git.
- Прочитаны полностью `docs/tasks/PRESENT-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`.
  Сигнатуры и bytecode сверены `javap -p -c` по `aw, ji, in, uu, cg, if, hs,
  sd, vs, oh` и `net.minecraft.client.Minecraft.k()`. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1465375 байт).
- Файлы: `tools/oracle/src/TextureAnimationOracle.java`,
  `tools/oracle/texture_animation_audit.py`,
  `tests/python/test_texture_animation_audit.py`,
  `tests/fixtures/texture_animation/{native.tsv,frames.tsv,audit.json,provenance.md}`,
  `docs/tasks/status/codex.json`, этот handoff.
- Реализация: oracle вызывает только настоящие классы закреплённого JAR через
  reflection. Сначала проверяются JAR SHA и SHA каждого из 10 классов плюс
  CodeSource, затем force-init `uu`, `in` и шести animation-классов с
  подавлением stdout (bootstrap 28 байт, SHA-256
  `0b280c253ec80f2690447bfc42cadac3ed78f1d388bdbe2d10b340c76daacc4e`,
  `16 achievements\n151 recipes\n`). Для каждого (type, seed): seed
  `java.util.Random` за `Math.random()` через
  `java.lang.Math$RandomNumberGeneratorHolder.randomNumberGenerator`,
  `setSeed`, затем сверка внутреннего `seed` и gaussian-флага со свежим
  `new Random(seed)`; при этом `--add-opens java.base/java.lang=ALL-UNNAMED`
  нужен для holder-поля, а `--add-opens java.base/java.util=ALL-UNNAMED` — для
  приватных полей `Random`. Без флагов oracle печатает документированную ошибку
  и завершается ненулевым кодом (проверено тестом), а не молча проходит.
  Далее создаётся fresh instance (`sd(0)` для flame; Java проверяет icon 31),
  и 64 раза вызывается `aw.a()`, после каждого — SHA-256 1024-байтного `aw.a`.
  `hs` использует собственный `new Random(100L)` и не зависит от seed (тест
  требует одинаковых кадров для всех трёх seed). `aw.a(Lji;)V` не исполняется
  (нужен LWJGL/OpenGL), факты драйвера `ji.a()V` раз в кадр и `aw.c = kv.g`
  зафиксированы из bytecode в `audit.json`.
- Counts: **1152 native-строки = 6 types × 3 seeds (0,1,1234) × 64 frames**,
  **10 полных кадров** в `frames.tsv`; pinned icons: cg 237, if 238, hs 14,
  sd 31, vs 205, oh 206.
- SHA-256 фикстур: `native.tsv`
  `c752a143eb2f7efb1bc6a2dd76bb184a1d0afcd87d7ea471d44f92c471a4c058`,
  `frames.tsv`
  `19720acdb2ec2a0680512262bf3922ffbde7a12654f35e15ba1d4c3ef2759bea`,
  `audit.json`
  `1616a80969aa526d201499ad6f4464532bd382817b9309e041a7ff5b76cece27`;
  oracle stdout
  `5a7ee32f0d68952d5873959c43d379f28ac41e6397b62bf3e592d7a9c92e7f0f`;
  источник `TextureAnimationOracle.java`
  `17d71ea2d53acc6bce69fc267797af8f27db6bfdcd5c429e1dc990eff85bd5ac`.
- Точные команды и результаты (exit 0 при PASS):
  - `python3 tools/oracle/texture_animation_audit.py --jar ../.local/minecraft/client-b1.7.3.jar --write`
    → PASS: два независимых JVM-прогона побайтово совпали (stdout и audit
    stderr), записаны фикстуры;
  - `python3 tools/oracle/texture_animation_audit.py --jar ../.local/minecraft/client-b1.7.3.jar`
    → PASS: повторный живой capture совпал с `native.tsv`, `frames.tsv` и
    `audit.json`;
  - `python3 -m unittest tests.python.test_texture_animation_audit -v`
    → **PASS: 16 тестов** (пины JAR/классов/SourceFile/манифеста, hs
    seed-independence, malformed header, missing/extra/duplicate/reordered
    rows, bad SHA/hex, unknown type, seed/frame вне сценария, icon mismatch,
    мутации fixture-файлов и audit.json, mocked недетерминированный второй
    прогон, отсутствие `--add-opens` как документированная ошибка);
  - `git diff --check` → PASS. Полный `python3 tools/check.py` намеренно не
    запускался для C01.
- Что доказано: эталон — настоящий frame math шести оригинальных классов
  закреплённого клиента, а не переписанная формула; два JVM-прогона
  идентичны; Math.random replay действительно управляет последовательностью
  (внутреннее состояние сверено с `new Random(seed)`); любая мутация
  fixture/строки/пина отклоняется checker-ом. Ни одна строка не «подогнана».
- Ограничения: только шесть классов анимации; renderer, atlas upload,
  визуальный и аудио-паритет не проверялись; seeded replay — протокол oracle,
  а не порядок случайности в игре; локально JDK 17, серверный JAR не нужен;
  Rust-сторона (A01) отсутствует, поэтому Rust↔native сравнение ещё не
  выполнялось.
- Следующий шаг: координатору принять
  `0bdf7f399a36592536a7b74da46983b189497d7e`; A01 реализует
  `crates/beta-viewer/src/texture_animation.rs` и mip-0 atlas update по
  закреплённым TSV, C02 выполнит интеграцию и приёмку.

## REDSTONE-001-C02 — строгий parity-runner и review для redstone-наборов (эта сессия)

- Задача: `REDSTONE-001-C02`; ветка `agents/redstone-c02`, worktree
  `/home/andrew/173st/redstone-c02`; модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Предпосылки приняты и не переоткрывались: `REDSTONE-001-C01`
  (oracle + core/extended fixtures), A01 (signal core) и A02
  (piston/dispenser); `crates/beta-core/examples/redstone_probe.rs` совпадает с
  обоими fixtures побайтово. Чужие worktree/refs/status не трогались.
- **SHA коммита с кодом/тестами: `61c5e5382728784d1e4d0e1c53343b5e573c4b42`**
  (`REDSTONE-001-C02: strict redstone parity runner and retained-evidence review`);
  этот handoff и status-запись REDSTONE-001-C02 зафиксированы следующим коммитом,
  его SHA выводится Git.
- Файлы: `tools/parity/redstone_run.py` (new),
  `tools/parity/redstone_review.py` (new),
  `tests/python/test_redstone_runner.py` (new), `docs/tasks/status/codex.json`,
  этот handoff. `tools/parity/run.py` не менялся (регистрация группы — C03);
  fixtures, oracle, Rust и probe не трогались.
- Реализация runner: протокол как у `ticks_queue_run.py`, но на два набора.
  Вход — `tests/fixtures/redstone/input.tsv` (core) и
  `tests/fixtures/redstone_extended/input.tsv` (extended) в stdin
  `redstone_probe`. Expected — полный native-поток из `native.tsv`: header,
  setup/methods/bounds, `case/place/tileinv/step/act`,
  `event/power/state/tiles/queue/identities/summary`, `#case_end`, `#totals`.
  Сравнение строгое побайтовое и упорядоченное, без нормализации и допусков.
  Перед сравнением `redstone_corpus.fixture_check(suite)` проверяет audit, JAR,
  хеши классов и исходника oracle, а `fixture_reference` — что байты в worktree
  совпадают с закреплённым C01 capture. Зонд собирается
  `cargo build --quiet --locked --offline -p beta-core --example redstone_probe`
  и исполняется дважды на каждый набор; два вывода обязаны совпасть между собой
  и с native побайтово. Отчёт на набор хранит JAR/probe/fixture/input/source
  hashes, case/step/event counts, case names, event-kind counts,
  comparison policy, executions, `mismatch_count`/`first_mismatch`
  (line + native/rust text + byte offset), `duration_ms`, rust
  revision/dirty, binary/output/repeat hashes.
- `--strict`: pass возможен только при реальном исполнении обеих сторон;
  отсутствие probe даёт `not_implemented` и ненулевой код (guard-тест), а не
  успех.
- `redstone_review.py` проверяет сохранённый отчёт: схему/scenario, JAR и
  audit-пины, fixture/input/audit hashes, counts, source snapshot до/после и
  против текущих входов, наличие probe, retained binary/input/expected/оба
  stdout по SHA, пересчитывает `compare` и сверяет status/mismatch/first
  mismatch; для pass требуются два исполнения и детерминированные выходы.
  `--protocol` дополнительно прогоняет синтетические мутации и требует отказа
  каждой: **77 отклонено (38 core + 39 extended)**. Это мутации report-полей
  (status, mismatch, first mismatch, все хеши, executions, probe presence,
  revision, counts, case names, suite, source hashes, comparison policy,
  escape/missing log), сохранённых артефактов (подмена/удаление stdout,
  усечение probe binary, подмена expected/input) и семантические мутации
  потока: перестановка notify, due ±1, withheld schedule, мета провода ±1,
  burnout 8→7 (перенос fizz-evidence на один off-transition раньше плюс
  source-pin мутация `BURNOUT_LIMIT 8→7` в source_hashes отчёта; Rust-порог не
  менялся).
- Точные команды и результаты на чистой `61c5e53`:
  - `python3 tools/parity/redstone_run.py --strict` → **PASS, exit 0**:
    core 9 кейсов/47 шагов/653 события, extended 13/72/921, mismatch=0,
    `rust_dirty=false`; отчёты
    `artifacts/parity/redstone/run-gard23sy/{core,extended}/report.json`;
  - `python3 tools/parity/redstone_review.py artifacts/parity/redstone/run-gard23sy --protocol`
    → **PASS, exit 0**, 77 мутаций отклонено;
  - `python3 -m unittest tests.python.test_redstone_runner -v` → **8 PASS**;
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
    Полный `python3 tools/check.py` намеренно не запускался (C03).
- Хеши: JAR `af1fa04b…db4c`; native/expected core
  `271ef0d2138161b928a19dfea4a7c24d4aa0d414e7f3beb0b7170802192faef7`,
  extended `a69a567c52c1aba06d46e65cbb39dd2b12c4b33e2404e993901ebe93e35a5e10`;
  input core `9f14213e…b4880`, extended `d6d29847…cab5`; Rust probe stdout
  равен native SHA в обоих наборах; probe binary
  `562f4d2b0344f1b5f327eabe069a8c700e2e6eb632a93e923d8cb0c2eadf8222`;
  report SHA-256 core `4e02da0633edb756c9f372f27d5243ecbed5e54e021ce3f959e89c84aca2acc0`,
  extended `e344642ee6b8b2435c5c10719057632ea4b9415de827dfbd4e31e6fd7cc4a3e1`.
- Что доказано: native-сторона — замороженный C01 capture, проверенный по
  audit/JAR/классам/исходнику oracle; Rust-сторона реально исполнена дважды на
  каждый набор и побайтово воспроизвела весь поток. Любая мутация ожидаемого
  потока, отчёта или сохранённых артефактов отклоняется, а pass невозможен без
  реального исполнения зонда.
- Ограничения: native-сторона в C02 не перезапускалась live (это C01-инструмент;
  сравнение идёт с закреплённым native capture); покрыты только закреплённые
  core/extended кейсы; burnout 8→7 проверяется на уровне source-pin и
  stream-представления, Rust-порог не менялся (вне владения C02). Регистрация
  группы в `run.py` и приёмка в main — C03.
- Следующий шаг: координатору (C03) принять `61c5e53…` и handoff-коммит,
  добавить группу `redstone` в `tools/parity/run.py`, выполнить
  `python3 tools/parity/run.py redstone --strict`, review и полный
  `python3 tools/check.py`.

## NET-001-C01 — native packet registry и codec oracle, закреплённые fixtures и skeleton крейта (эта сессия)

- Задача: `NET-001-C01`; ветка `agents/net-c01`, worktree `/home/andrew/173st/net-c01`; модель Flint 1.1 Free (opencode), без делегирования; чужие worktree/refs не трогались.
- Прочитаны полностью `docs/tasks/NET-001.md`, `AGENTS.md`, `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`.
- **SHA коммита с кодом/фикстурами/тестами/status: `5a5d465b5f7e2143427b16c05e91e5f3e8af2337`** (`NET-001-C01: native packet registry and codec oracle, pinned fixtures and crate skeleton`); этот handoff — следующим коммитом, его SHA выводится из HEAD.
- Файлы: `tools/oracle/src/NetworkCodecOracle.java`, `tools/oracle/network_codec_corpus.py`, `tests/fixtures/network/{input.tsv,native.tsv,registry.tsv,provenance.json,audit.json}`, `tests/python/test_network_codec_corpus.py`, корневые `Cargo.toml`/`Cargo.lock`, `crates/beta-protocol/{Cargo.toml,src/lib.rs,src/codec.rs,src/connection.rs,src/packet.rs,src/registry.rs}`, `docs/tasks/status/codex.json`, этот handoff.
- Доработки WIP: исправлен `findField` (lookup полного иерархии классов вместо остановки на `ki`), исправлен SHA-256 класса `nz` (реальный `53890c540e0032ba32c2e1b284913759e4b2b707c5ad21395731188682bbe71e`), зафиксировано расхождение `0x08 eu` = i16 в wire (`readShort`/`writeShort` в байткоде), исправлена ошибка приоритета `%` при построении пути `src/%s.rs` в `tests/python/test_network_codec_corpus.py`.
- Что сделано: registry — для id 0..255 через `ki.a(id)`, проверка `c()==id`, направления через рефлексию `ki.c`/`ki.d`; 57 строк (36 clientbound-only, 7 serverbound-only, 14 bidirectional). codec — инстанс только через `ki.a(id)`, поля рефлексией по имени, сериализация `ki.a(packet, DataOutputStream)`, десериализация `ki.a(DataInputStream, side)`; stream — склейка codec-кейсов без length-prefix, разбор до `null`; reject/truncated — неверная сторона, id 0x1A, строка сверх max, отрицательная длина, битый zlib для 0x33, обрезанный payload; stdout bootstrap (`Reached end of stream`) подавляется, в TSV не попадает. Лимиты: ef d/e/f ∈ 1..16, h = длина сжатых данных ≤ 4096, wu f ≤ 8 с |c|=|d|=|e|=f; ≤2 stream, ≤8 reject/truncated.
- Точные команды и результаты (exit 0 при PASS):
  - `python3 tools/oracle/network_codec_corpus.py --live --write` → PASS; два независимых JVM-прогона побайтово идентичны; фикстуры записаны.
  - `python3 tools/oracle/network_codec_corpus.py` → PASS (проверка закреплённых фикстур и модели).
  - `python3 tools/oracle/network_codec_corpus.py --live` → PASS (живой вывод совпадает с фикстурами).
  - `python3 -m unittest tests.python.test_network_codec_corpus -v` → **PASS: 14 тестов**.
  - `cargo build --locked --offline -p beta-protocol` → PASS.
  - `cargo fmt --all -- --check` → PASS.
  - `git diff --check` → PASS.
- Counts: input_cases 42 (codec 33, stream 2, reject 6, truncated 1), registry_rows 57 (clientbound_only 36, serverbound_only 7, bidirectional 14); все 21 in-scope пакетов покрыты codec-кейсами.
- Fixture SHA-256: input `d04580fcae963df30237f6ea84151e450d2df10c585dc2e51f457f56bf6b751a`, native `c744230b1c5f2067e155e31ff41b831f5faf59f4cd9fd28ab1c872efa50aa88e`, registry `ed098325f300f36b6d7e18693809a76b675b5e036277c7500cbdc238e58f68ed`, provenance `01aefeb94c57d32dbf4d013fc2f3d1c07b4574a816af96c13f807ca67854f151`, audit `c66ed709b97acb456ad157af28334e5d5d0be63b646923f5d22ae5bd1cda1d85`, oracle source `071768f157edfcc9d835d43fb9d460be2cc369600a5706556711ad9b4a74b343`; JAR `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
- Что доказано: байткод `ki/ti/pf/nb/wz/gg` и 21 класс пакетов закреплены (SHA-256 классов, javap-сигнатуры, CodeSource = закреплённый JAR); поведение пакетов сверено с независимой Python-моделью (wire-байты, поля, 0x33 inflate с h/g несогласованностью, 0x34 f/|c|/|d|/|e|, усечения i16/u8/i8, raw-bit f32/f64, NaN canonicalization, surrogate строки); две JVM-прогона идентичны; guard-тесты отклоняют изменение JAR SHA, class hash, отсутствие/лишние/reordered строк, одиночные мутации полей, и превращение truncated в error.
- Ограничения: codec покрывает только 21 из 57 пакетов; серверной стороны нет (Server JAR отсутствует); A01 (Rust packet/registry/codec), A02 (connection loop) и C02 (runner) не реализованы; skeleton крейта не содержит реализации; полный `python3 tools/check.py` не запускался (делает координатор в C03).
- Следующий шаг: координатору принять `5a5d465…` как доставку NET-001-C01; следующие задачи — NET-001-A01, NET-001-A02, NET-001-C02.

## MENU-PARITY-001-C02 (M6–M8) — pixel policy v1, парное native/Rust сравнение: вердикт FAIL (эта сессия)

- Задача: `MENU-PARITY-001-C02`, пункты M6–M8 из
  `docs/tasks/MENU-PARITY-001-CLOSE.md` §2.1 и pixel policy §3; ветка
  `agents/menu-parity-c02`, worktree `/home/andrew/173st/menu-parity-c02`;
  модель Muse Ember 1.1 Free (opencode), без делегирования. Предпосылки
  C01 (M1–M5) и A01 (R1–R9, интегрированы как `f1ad097`) приняты и не
  переоткрывались; чужие worktree/refs не трогались.
- **SHA коммита с кодом/фикстурами/тестами/статусом:
  `16693ad284276c549cf5e171f620ae26fa8f1304`**
  (`MENU-PARITY-001-C02: pinned pixel policy v1, paired comparator and
  stable smoke readiness`); этот handoff — следующим коммитом, его SHA
  выводится из HEAD. Полный `python3 tools/check.py` не запускался по
  назначению.
- Прочитаны полностью `docs/tasks/MENU-PARITY-001.md`,
  `docs/tasks/MENU-PARITY-001-CLOSE.md` (§2.1 M6–M9, §3), `AGENTS.md`,
  `docs/workflow.md`, `docs/handoffs/codex.md`.
- Файлы: `tests/fixtures/menu_parity/pixel_policy.json` (new),
  `tools/oracle/menu_pixel_parity.py` (new),
  `tests/python/test_menu_pixel_parity.py` (new),
  `tools/viewer_smoke.py`, `tests/python/test_viewer_smoke.py`,
  `docs/tasks/status/codex.json` (только запись C02 → `in_progress`),
  этот handoff. Rust `crates/*`, принятые C01/A01 fixtures и
  `native_menu_capture.py` не изменялись.
- **M6.** `pixel_policy.json` создан побайтно по §3 карточки (schema_version
  1, constrained profiles/JAR, splash/hover masks, structural, global и
  region thresholds, required report fields, immutability).
  SHA-256 файла: `4a3f42602966f5171b2017ce2fb12acef4f5a0ef0ed8224907c26d89f6b020de`.
  Компаратор содержит каноническую копию v1 и отвергает любое отклонение
  (`validate_policy`); unittest пинит SHA файла и отвергает мутации
  порогов/профилей/масок/версии без новой версии политики.
- **M7.** `tools/oracle/menu_pixel_parity.py`: вход — repeatable `--native`
  manifest.json (один или по-манифесту-на-профиль), repeatable `--rust`
  report.json, `--policy`, `--report`. Проверяет pinned JAR, профили,
  размеры кадров, SHA native-кадров из манифеста, TZ/locale/pointer
  constraints, splash-маску только по правилу политики (union per-frame
  yellow bboxes +6 px, каждый bbox записан; hover-маска не применяется),
  global метрики (exact fraction, MAE, p99, max, pixels>8, компоненты>8),
  region метрики (exact fraction; centroid shift = расстояние между
  native/Rust ink-центроидами, ink = max channel ≥128, маска исключена) и
  записывает JSON-отчёт с `policy_sha256`, `jar_sha256`, `frame_sha256`,
  `mask_bboxes`, `global_metrics`, `region_metrics`, `residual_pixels`,
  `verdict`. Residual = каждый немаскированный пиксель с max delta >8
  (компакт `[x,y,native_rgb,rust_rgb,max_delta]`, один раз в top-level
  aggregate, пары ссылаются ключом); субпороговые различия не скрыты —
  считаются в `non_exact_pixels_le_delta_8` и в
  `pixel_max_delta_histogram`, участвуют в exact/MAE/p99. Structural
  (`logical_rects`/`text_baselines`) компаратор не выводит из пикселей:
  в отчёте честно `not_evaluated_by_pixel_tool` со ссылкой на vertex dump +
  audit fixture принятых C01/A01. Negative control: сдвинутый кадр и
  перекрашенный блок на буферах → FAIL; CLI на настоящих PNG 854×480/GUI1:
  идентичные → PASS/exit 0, сдвинутые → FAIL/exit 1.
- **M8.** `tools/viewer_smoke.py`: `wait_for_page_transition` требует после
  перехода (a) отличие от предыдущего кадра (32×32 signature) и (b) для
  неанимированного списка стабильность — два подряд одинаковых по полным
  RGBA-пикселям capture (`frame_pixel_sha256`). Для cancel→main
  стабильность не требуется (splash анимирован) — явно записан
  `require_stable=false`. Указатель паркуется в root (0,0) до main-кадра;
  в report добавлены `window_size`, `logical_size`, `gui_scale_setting`,
  `environment`, `pointer_before_main`, `page_transitions`.
- Точные команды и результаты (до paired-прогона):
  - `python3 tools/oracle/menu_parity_audit.py` → PASS (JAR
    `af1fa04b…db4c`, 9 scaled-resolution, 256 glyph metrics);
  - `python3 tools/oracle/menu_save_list_audit.py` → PASS;
  - `python3 -m unittest tests.python.test_menu_pixel_parity
    tests.python.test_viewer_smoke` → **PASS: 19 тестов** (пин/мутации
    политики, геометрия GUI3 rects/rows, identical/shifted/recolored/
    splash-mask буферы, CLI identical PASS + shifted FAIL, stable
    transition ×3);
  - `cargo build --locked --offline -p beta-viewer` → PASS;
    `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
- Paired native capture. Один Xvfb-сеанс на все профили детерминированно
  падал на GUI2 startup-poll (`import: missing an image filename`, окно
  `0x200008`); поэтому каждый профиль снят отдельной сессией
  (`--profile`, repeatable-манифесты поддержаны компаратором), один
  прерывистый сбой GUI1 startup-poll успешно повторён. Команды вида:
  `env -u WAYLAND_DISPLAY TZ=UTC LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
  xvfb-run -a -s '-screen 0 1400x900x24' python3
  tools/oracle/native_menu_capture.py --runtime
  artifacts/menu-parity-close/native-runtime --output
  artifacts/menu-parity-close/native-gui{1,3,2} --save-set parity
  --profile <profile>` → все три `capture_complete=true`,
  `Bad file descriptor` отсутствует, verified rows GUI1 `[183,149,153]`,
  GUI3 `[1647,1341,1377]`, GUI2 `[732,596,612]`; native main/list SHA-256:
  GUI1 `25f2607d…/87d0e589…`, GUI3 `bf46bf43…/05cfde8b…`,
  GUI2 `6b85e3d6…/aac49be6…` (полные — в pixel report).
- Paired Rust capture. После native Play-сценариев сейвы перегенерированы
  pristine тем же `--prepare-only` в отдельный output (21 файл, SHA
  совпали с reprepare-манифестом). Rust запускался из staging cwd
  `artifacts/menu-parity-close/rust-cwd` с `config/local.toml`:
  `prism_instance = …/artifacts/menu-parity-close/native-runtime/home`,
  внутри disposable runtime создан симлинк `home/minecraft -> .minecraft`
  (Rust стыкует `prism_instance/minecraft/saves`, native хранит
  `.minecraft/saves` — без симлинка Rust падает с ENOENT на старте).
  Команды вида (последовательно, не параллельно):
  `env -u WAYLAND_DISPLAY TZ=UTC LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
  BETA_MENU_WINDOW_SIZE=<854x480|1280x720|1024x768>
  BETA_MENU_GUI_SCALE=<1|3|2> xvfb-run -a -s '-screen 0 1400x900x24'
  python3 /home/andrew/173st/menu-parity-c02/tools/viewer_smoke.py
  --binary …/target/debug/beta-viewer --output …/rust-gui{1,3,2}` →
  все PASS (`list cancel and menu quit passed`), world-list
  `stable=true, attempts=2` на всех профилях, `pointer_before_main=[0,0]`;
  SHA всех 21 save-файла после Rust-прогонов неизменны.
- Paired pixel comparison (финальный код, политика v1 без изменений):
  `python3 tools/oracle/menu_pixel_parity.py --native
  artifacts/menu-parity-close/native-gui1/manifest.json --native
  …/native-gui3/manifest.json --native …/native-gui2/manifest.json
  --rust …/rust-gui1/report.json --rust …/rust-gui3/report.json --rust
  …/rust-gui2/report.json --policy
  tests/fixtures/menu_parity/pixel_policy.json --report
  artifacts/menu-parity-close/pixel-report.json` → **exit 1, VERDICT
  FAIL**; report `artifacts/menu-parity-close/pixel-report.json` (7.7 МБ
  compact JSON), SHA-256
  `588e9c91224223ce71659766d5017b154823bf0af7dc43656fab1a389e78424f`,
  `policy_sha256=4a3f4260…20de`, `jar_sha256=af1fa04b…db4c`.
- **Вердикт по профилям** (main / world-list / cancel; профиль = FAIL,
  если любая пара FAIL):
  - **854×480/GUI1: FAIL** — main PASS (exact 0.999995, MAE 0.0002,
    over>8 = 2, крупнейших компонент 2), cancel PASS (те же числа);
    world-list FAIL (exact 0.442328, MAE 4.23478, p99 113, max 250,
    over>8 = 25646, largest component 833; rows exact 0.211/0.227/0.213,
    centroid shifts 4.95/12.43/11.97 px).
  - **1280×720/GUI3: FAIL** — main FAIL (exact 0.998070 < 0.999, MAE
    0.01998, p99 0, max 240 > 64, over>8 = 621, largest component 18;
    все button/logo регионы exact 1.0, footer centroid shift 0.9665 > 0.25),
    cancel FAIL (exact 0.998085, остальное то же), world-list FAIL
    (exact 0.539183, MAE 10.29746, p99 181, over>8 = 118303, largest
    11169; rows exact 0.183/0.206/0.200, shifts 6.10/24.14/15.72 px).
  - **1024×768/GUI2: FAIL** — main FAIL (exact 0.999989 и MAE 0.00139
    проходят, но max 236 > 64, largest component 4 > 2, footer centroid
    shift 0.4833 > 0.25; over>8 = 8), cancel FAIL (то же), world-list
    FAIL (exact 0.470446, MAE 5.95776, p99 119, over>8 = 63946, largest
    2388; rows exact 0.208/0.231/0.211, shifts 9.90/24.85/23.94 px).
  - Splash-маски (только они скрыты, bbox в отчёте): GUI1 native
    `[455,38,120,52]` / Rust `[455,37,130,56]`; GUI3 native
    `[734,108,325,154]` / Rust `[712,111,401,166]`; GUI2 native
    `[651,67,62,76]` / Rust `[563,74,265,111]` (expanded 6 px, доля кадра
    2.4–8.1 %). Title и все button-регионы списка при этом PASS.
- **Residual-различия (причины, все перечислены в отчёте):**
  1. World-list на всех профилях: Rust показывает лишнюю safety-строку
     `Malformed world / MenuInvalid …` (native `hi.b` отбрасывает
     невалидный каталог — известное ограничение M5), из-за 4 строк вместо
     3 меняется short-list центрирование/scroll и фаза overlay-dirt;
     строка `Native Backup` рисуется серым safety-текстом
     `MenuFallback — level.dat unavailable; metadata from level.dat_old`
     вместо native summary `MenuFallback (11/14/23 10:16 PM, 0.32 MB)`
     (тоже M5 safety-расширение A01), виден scrollbar-thumb. Отсюда
     exact 0.44–0.54 и сдвиги центроидов строк.
  2. GUI1 main/cancel: ровно 2 residual-пикселя (851,476) и (851,477),
     native тень копирайта (63,63,63) vs Rust dirt (30,21,15), delta 48 —
     в допуске политики, пара PASS.
  3. GUI3 main/cancel: 621 пикселей >8 и 1014 пикселей delta ≤8
     (гистограмма: delta8 ×930, delta16 ×366, delta24 ×138, delta19 ×93,
     delta2 ×84, delta29 ×12, delta221/236/240 ×12) сконцентрированы в
     правых dirt-колонках x=1265/1271/1277 на всю высоту — фазовый сдвиг
     текстуры dirt в последней неполной 32px-плитке при GUI3; плюс
     отсутствует последняя колонка глифа финальной точки копирайта
     (native ink (1270–1271, 705–710) vs Rust dirt), что даёт footer
     centroid shift 0.9665 px.
  4. GUI2 main/cancel: только 8 residual-пикселей в той же финальной
     точке копирайта (native ink x=1017, y=758–761 и тень x=1019 vs Rust
     dirt, delta 236/44, компонента 4) — exact/MAE проходят, но max,
     размер компоненты и footer centroid (0.4833) вне политики.
- Ограничения: splash случаен/анимирован и маскируется только по правилу
  политики (bbox записаны); structural parity пикселями не проверялась
  (принятые C01/A01 vertex/audit доказательства); покрыты только en_US,
  TZ=UTC и три pinned профиля; hover/selected/enter/escape кадры native
  capture в paired-сравнение не входили (Rust smoke снимает
  main/list/cancel); Options/Multiplayer/Mods и Create/Rename/Delete —
  presentation-only по §2.3, не pixel scope; native startup-poll import
  прерывисто падает при resize окна (повтор отдельной сессией проходит,
  причина не доказана — похоже на смену window id после resize).
- Следующий шаг: координатору принять `16693ad…` как доставку M6–M8 с
  честным FAIL; для закрытия C02 нужна Rust follow-up задача: (a)
  решить/убрать safety-строки списка для пиксельного паритета (показывать
  native summary для backup-мира при сохранении launchable-гейта внутри и
  не сдвигать центрирование из-за invalid-строки — либо явный амендмент
  scope с принятым отклонением M5), (b) dirt-плитка у правого края при
  GUI3 (x1265/1271/1277) и (c) последняя колонка финального глифа
  копирайта при GUI2/GUI3. После Rust-фиксов повторить ровно те же paired
  команды и этот же pixel report; политику v1 при этом не ослаблять.


- Задачи: `TICKS-001-C02` и зависимая `TICKS-001-A02` (C02 к началу работы не был
  выполнен, поэтому обе части сделаны в этой worktree по порядку: oracle, затем
  Rust); ветка `agents/ticks-a02`, worktree `/home/andrew/173st/ticks-a02`;
  модель Muse Ember 1.1 Free (opencode), без делегирования.
- **SHA коммита с кодом/фикстурами: `67534f110e88e04e7d70ec94772967d9095e7d59`**
  (`TICKS-001-C02/A02: native fire/mushroom oracles, corpora and Rust parity`);
  этот handoff зафиксирован следующим коммитом.
- Прочитаны полностью `docs/tasks/TICKS-001.md` (C02/A02), `AGENTS.md`,
  `docs/workflow.md`, обе handoff-цепочки; сигнатуры/байткод `yq.a/b`, `tl.a/g`,
  `fd.a/e/d/h/C/t/m/f/b/c`, `lm.a`, `qy`, `uu` сверены `javap -p -c` по
  закреплённому JAR `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
- Файлы: `tools/oracle/src/TicksFireOracle.java`, `tools/oracle/src/TicksMushroomOracle.java`,
  `tools/oracle/ticks_fire_corpus.py`, `tools/oracle/ticks_mushroom_corpus.py`,
  `tests/fixtures/ticks_fire/{input.tsv,native.tsv,audit.json}`,
  `tests/fixtures/ticks_mushroom/{input.tsv,native.tsv,audit.json}`,
  `tests/python/test_ticks_{fire,mushroom}_corpus.py`,
  `tools/parity/ticks_{fire,mushroom}_{run,review}.py`, аддитивные группы
  `ticks-fire`/`ticks-mushroom` в `tools/parity/run.py`, Rust A02
  (`fire_block.rs`, `mushroom_tick.rs`, зонды, fixture-тесты, dispatch 39/40/51,
  по одной `pub mod` строке в `lib.rs`), этот handoff. Замороженные
  `fluids/water/falling_entity_tick/sand_fall/fire_tick` и C01-фикстуры не тронуты.
- Реализация C02: настоящие `yq.a(fd,III,Random)`, `yq.b(fd,III,Random)` и
  `tl.a` (id 39/40 через `uu.m`) вызываются на `Unsafe.allocateInstance`
  синтетическом `fd`; allowlist-вызовы `fd` (block/meta/air/normal/raining/
  strike/light/saved-light, `f`/`b`/`e(IIII)` правки, `fd.c` в настоящую
  `qy`-очередь, звук/частицы) перехватываются и пишутся в упорядоченный трейс
  вместе с каждым RNG-дро. Правки применяются к byte-array `lm` по lm-правилам
  (тот же id/meta → false, мета при `f` сбрасывается в 0); neighbor/light
  каскады вне allowlist не симулируются. `fd.t` в bounded-сцене — raining &&
  явный exposed-набор; `fd.m` грибов — явная константа `savelight` кейса.
  Лимиты: fire ≤256 правок/≤4096 дро, mushroom ≤16/≤256 (проверяет и oracle,
  и Python-checker). Классы: fire `fd,uu,yq,lm`, mushroom `fd,uu,tl,lm`;
  CodeSource каждого класса — закреплённый JAR; два JVM-прогона идентичны.
- Корпусы: fire **16 кейсов / 3254 record-строки** (3041 `q`, 127 `draw`,
  18 `edit`, 12 `schedule`, 1 `sound`, 7 `particle`), mushroom **7 кейсов /
  77 record-строк** (19 `q`, 35 `draw`, 2 `edit`). SHA-256: fire
  `input 80b763cc…5d2b`, `native f2905b80…2bad`, `audit 616e58e6…fc1d9`;
  mushroom `input f024667f…86d0`, `native dbba7825…5842`,
  `audit aaeebb72…d7f4`.
- Точные команды и результаты на чистой `67534f1`:
  - `python3 tools/oracle/ticks_fire_corpus.py --live --write` → PASS (один раз);
    `python3 tools/oracle/ticks_fire_corpus.py` и `--live` → PASS;
    `python3 tools/oracle/ticks_mushroom_corpus.py --live --write` → PASS;
    повторные статический и `--live` → PASS;
  - `python3 -m unittest tests.python.test_ticks_fire_corpus
    tests.python.test_ticks_mushroom_corpus` → **22 PASS** (пины JAR/классов,
    формы кейсов, неверный JAR и class hash, пропуски/лишки/перестановки,
    одиночные мутации полей, drift входа и источника, `not_implemented` без
    зонда во временном корне);
  - `python3 tools/parity/run.py ticks-fire --strict` → **pass, exit 0**,
    mismatch=0, 16 кейсов, `rust_dirty=false`, отчёт
    `artifacts/parity/ticks-fire/run-i8r8zz_p/report.json`;
    `ticks-mushroom --strict` → **pass, exit 0**, mismatch=0, 7 кейсов, отчёт
    `artifacts/parity/ticks-mushroom/run-t1crwdkc/report.json`;
  - `ticks_fire_review.py`/`ticks_mushroom_review.py` по сохранённым отчётам
    → PASS;
  - `cargo test --locked --offline -p beta-core` → **PASS: 370, 0 failed**;
    `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`
    → PASS; `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS;
  - полный `python3 tools/check.py` не запускался по назначению (делает
    координатор в C03).
- Что доказано: эталон — настоящий байткод `yq`/`tl` закреплённого клиента;
  Rust-зонды воспроизводят все 3254+77 record-строк побайтово (SHA probe-вывода
  = SHA native-записей: fire `de98a943…c9f4`, mushroom `56298fcb…e21b41`);
  strict-группы без зонда были бы `not_implemented` (guard-тест), с зондом —
  честный pass/mismatch; notably зафиксированы: rain-порядок centre/west/east/
  north/south, цикл y[-1..y+4], west-квirk по центральному z, burnout-условие
  `!normal_below || meta>3`, мёртвые дро грибов и недостижимость `fd.f=false`
  после обеих грибных проверок (сценарий — занятая клетка).
- Ограничения: synthetic `fd.t` (высота/биом/гроза) и neighbor/light каскады
  правок вне bounded-сцены; TNT id 46 в fire-сценах нет (priming — только trait
  + unit-тест); грибной `fd.f=false` после проверок недостижим по байткоду.
  Viewer-подключение огня/грибов не выполнено (A03). Локально JDK 17,
  компиляция `--release 8`; серверного JAR нет.
- Следующий шаг: координатору принять `67534f1…` и выполнить C03:
  `python3 tools/parity/run.py ticks-fire --strict`,
  `ticks-mushroom --strict`, регрессии `ticks-queue/ticks-random/water-tick/
  water-schedule/fluids-tick`, `python3 tools/check.py`.
## REDSTONE-001-C01 — нативный redstone oracle (core+extended), закреплённые fixtures и guard-тесты (эта сессия)

- Задача: `REDSTONE-001-C01`; ветка `agents/redstone-c01`, worktree
  `/home/andrew/173st/redstone-c01`. Модель SubQ Savant 1.4 Free
  (opencode), без делегирования; чужие worktree/refs/status не трогались.
  **SHA коммита C01: `4b1c0b5a086fecd1e295dfa5300f72e915c0a228`**
  (`REDSTONE-001-C01: native redstone oracle, pinned core+extended
  fixtures and guard tests`); этот handoff — следующим коммитом.
- Прочитаны полностью `docs/tasks/REDSTONE-001.md` (секция C01),
  `AGENTS.md`, `docs/workflow.md`, `docs/parity-testing.md`,
  `docs/handoffs/codex.md`; сигнатуры и bytecode сверены `javap -p -c`
  по классам `fd, lm, uu, sm, db, wo, jq, xr, oi, bv, le, xq, az, uk,
  ut, h, qy, ei, xa, gs, sn, cl, wj, vm, rw, ow, eq, iz, gm` из
  закреплённого JAR. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
- Файлы: `tools/oracle/src/RedstoneOracle.java`,
  `tools/oracle/redstone_corpus.py`,
  `tests/fixtures/redstone/{input.tsv,native.tsv,audit.json,provenance.md}`,
  `tests/fixtures/redstone_extended/{input.tsv,native.tsv,audit.json,provenance.md}`,
  `tests/python/test_redstone_corpus.py`, этот handoff. Rust (A01/A02/A03),
  строгий runner (C02) и `tools/parity/run.py` (C03) не создавались и не
  изменялись.
- Реализация: гибрид `LightUpdateOracle.W` (чанки `lm(fd,cx,cz)`,
  `lm.c()` + drain `fd.j()`, `x,z=-1..1`) и `TicksQueueOracle`
  (поля мира/очереди `E/F/P`, `Q=0`, `o=B=a=false`, `v`=stub `cl`,
  `t=xa.a(0)`, `x=ei`, `r`=TrackedRandom, `g=0`, `qy.f=0` перед кейсом).
  `TrackedWorld` переопределяет ровно методы карточки: schedule
  `c(IIIII)`, setblock `f/b` только при реальном изменении, setmeta
  `d(IIII)`, rawmeta `e(IIII)`, notify `i(IIII)`, blockevent
  `d(IIIII)` (с `super`), playevent `a(gs,…)`, blockfx `e(…)`, sound,
  fx, spawn-запись `b(sn)` без добавления в мир, tileset/removetile
  `a(III,ow)/p(III)`, entityquery `b(sn,eq)/a(Class,eq)` со
  скриптованным токеном (`none|mob|player|any`); `TrackedRandom`
  пишет сырые `next(bits)`; активации — `Unsafe`-аллоцированный
  `DummyPlayer extends gs`. `db.b` burnout-список и `sm.b` HashSet
  провода (свежий на кейс: bucket-order JDK17 без истории) чистятся
  reflection; `az.b` заменяется на tracked world Random. JAR SHA,
  SHA каждого из 16 классов и CodeSource проверяются до вызовов.
  Лимиты: 64 place, 40 шагов, 512 событий/шаг, очередь 1005
  (проверяются и в Java, и в Python).
- Корпус: **core 9 кейсов / 47 шагов / 653 события** (wire-line-lever,
  wire-weak-through-stone, torch-inversion с задержкой ровно 2,
  repeater-delay-2-4-8 с циклированием delay 2→4→6→8, button-pulse
  20 тиков, plate-wood-player, plate-stone-mob,
  plate-stone-player-rejected, lever-direct-power) и **extended
  13 кейсов / 72 шага / 921 событие** (x-torch-burnout — 8-й
  off-переход с fizz/smoke и лок на следующем turn-on; x-repeater-locked
  — в Beta 1.7.3 лока нет; x-door-iron-power, x-door-wood-click,
  x-piston-push, x-piston-sticky-pull, x-piston-limit13,
  x-piston-obsidian, x-dispenser-empty, x-dispenser-arrow,
  x-wire-slope, x-wire-support-lost, x-button-wall). Каждый кейс
  показывает ненулевой эффект в `power/state` (проверяется чекером);
  сцены с «отказом» (limit13/obsidian/player-rejected) сначала
  выполняют успешную фазу. SHA-256: core `input.tsv`
  `9f14213eb3f9bf277d5d212df4fbed7e3d6943255b8a8b2c6c25a791d03b4880`,
  `native.tsv` `271ef0d2138161b928a19dfea4a7c24d4aa0d414e7f3beb0b7170802192faef7`;
  extended `input.tsv`
  `d6d29847acef1ef070094d364aef27fa68755fea558b892a93b4ec982813cab5`,
  `native.tsv`
  `a69a567c52c1aba06d46e65cbb39dd2b12c4b33e2404e993901ebe93e35a5e10`;
  источник `RedstoneOracle.java`
  `437042fcd57be973eb5becbb9b520bf54cd7785b8263dbd88da5ea959dcece34`.
  Два независимых JVM-прогона (и два захвата внутри каждого) байтово
  идентичны.
- Точные команды и результаты:
  - `python3 tools/oracle/redstone_corpus.py --live --write` (один раз)
    → PASS: core 9/47/653 и extended 13/72/921;
  - `python3 tools/oracle/redstone_corpus.py` → PASS (строгий checker
    обеих сюит);
  - `python3 -m unittest tests.python.test_redstone_corpus -v` →
    **15 PASS** (пины JAR/классов/хешей, форма и лимиты, семантика
    провода/факела/повторителя/кнопки/плит/дверей/поршней/диспенсера,
    неверный JAR/class hash, отсутствующие/лишние/переставленные
    строки, single-field мутации, drift входа, перечень
    переопределений TrackedWorld и отсутствие save-доступа);
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
    Полный `python3 tools/check.py` намеренно не запускался.
- Что доказано: эталон — настоящий bytecode закреплённого клиента на
  синтетических in-memory чанках, не формула; задержки факела (2),
  повторителя (2/4/6/8) и кнопки (20), burnout-лок факела, отсутствие
  лока повторителя, weak-through-stone в `power`, плиты через
  `steppedOn`+скриптованный токен, лимит поршня 12 и отказ обсидиана,
  пост-`blockEvent` транзиенты `36`+`uk`, пустой/заряженный диспенсер
  получены вызовами реальных методов; два JVM-прогона совпадают;
  любая мутация fixture/пинов отклоняется.
- Ограничения: Rust A01–A03 не реализованы, строгого runner нет (C02) —
  сравнение Rust↔native не выполнялось. `uk.n_()` tile-тик не
  драйвится: поршневые снимки — транзиенты сразу после `blockEvent`
  (клетка поршня при retract сама становится `36`+`uk`). Random-tick
  путь вне границ (только scheduled + явный `tickblock`); у спавна
  записываются класс+позиция (+предмет для `hl`), без моушна (у `sl`
  он берётся из недетерминированного entity-Random). Плиты — только
  скриптованный токен запросов. Локально JDK 17 с `--release 8`, не
  отдельный Java 8 runtime. Серверного JAR нет.
- Следующий шаг: координатору принять `4b1c0b5…`; A01 реализует
  `crates/beta-core/src/redstone.rs` и `examples/redstone_probe.rs`
  по замороженному TSV (см. `provenance.md`), A02 — поршень и
  диспенсер; C02 создаёт строгий runner и регистрирует группу только
  в C03.
## DIMENSIONS-001-C01 — нативный oracle портала/путешествия/транспорта, multi-tick погода, корпус и strict-группа (эта сессия)

- Задача: `DIMENSIONS-001-C01`; ветка `agents/dimensions-c01`, worktree
  `/home/andrew/173st/dimensions-c01`. Модель Muse Ember 1.1 Free
  (opencode), без делегирования. **SHA коммита с кодом/фикстурами/тестами:
  `f788507f4976b359e19cb1dc923f57e23de84af7`**
  (`DIMENSIONS-001-C01: native portal/travel/transport oracle, pinned fixtures and strict runner`);
  этот handoff зафиксирован следующим коммитом, его SHA выводится Git.
  Rust A01 и C02 не выполнялись; `crates/*` и чужие worktree/refs/status не трогались.
- Прочитаны полностью `docs/tasks/DIMENSIONS-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`;
  сигнатуры и bytecode сверены `javap -p -c` по классам
  `xa,rh,wd,ay,fd,ei,sn,ls,gs,dc,ak,jp,yq,ye,ur,fz,yl,pc,uu,gm,rl,vd,qn,lm,hd,kd,xv,iz,hl,in,eq,wi,ln,cl,wt,bf,qy,ud,net.minecraft.client.Minecraft`
  из закреплённого JAR. JAR SHA до/после:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1465375 байт).
- Файлы: `tools/oracle/src/DimensionsPortalOracle.java`,
  `tools/oracle/src/DimensionsTransportOracle.java`,
  аддитивный multi-tick режим в `tools/oracle/src/WeatherNativeOracle.java`,
  `tools/oracle/dimensions_corpus.py`,
  `tests/fixtures/dimensions/{input.tsv,portal-native.tsv,transport-native.tsv,weather-multi-native.tsv,audit.json,provenance.json}`,
  `tools/parity/dimensions_run.py`, `tools/parity/dimensions_review.py`,
  аддитивная группа `dimensions` в `tools/parity/run.py` и dispatch в
  `tools/parity/verify_report.py`, `tests/python/test_dimensions_corpus.py`,
  этот handoff.
- Реализация: синтетический `W extends fd` (прецедент `LightUpdateOracle.W`)
  через настоящий конструктор `fd(fd,xa)` поверх Unsafe-seed с синтетическим
  `wt`; настоящий `lm`-чанк (один на мир, `c(II)` возвращает его же),
  `B=false`, переопределения только `a(III)I`, `c(II)Llm`, `b(eq,ln)Z`,
  `f(IIII)Z` (запись `set/onAdded/onRemoved` с флагом `fd.o`) плюс
  sound/particle-рекордеры; `v` — `cl`-stub (как в LightUpdate), чтобы
  настоящий `fd.a(sn,eq)` видел загруженный чанк (0,0). Реальные вызовы:
  `ak.a_`, `ak.b`, `ak.a(I)`-контакт через `ak.a(fd,III,sn)` → виртуальный
  `gs.S()`, `yq.c` (через onAdded внутри `fd.f`-аналога), `ye.a` на
  Unsafe-`gs` stub (`gm.b`/`fd.r`/`sn.bs`/`ur.a` — `new Random(seed)`
  рефлексией), `fd(fd,xa)`, `ur.a/b/c`, `fd.m` (только multi-tick),
  `fz.w_`, `yl.w_`, `fz.a(sn,int)`, `fz.a(gs)`, `yl.a(gs)` type 0.
  `Minecraft.m()` сам не исполняется: масштаб ÷/×8 — из его байткода,
  каждая travel-строка помечена `scale_source=bytecode:Minecraft.m-not-executed`.
- Корпус: **28 кейсов = 15 portal/travel + 9 transport + 4 weather-multi**;
  portal 45 строк данных, transport 58, weather-multi 12 (4×3 тика).
  Портал: активация `ye` по обеим осям, direct `ak.a_`, разрушение `ak.b`,
  контакт `z=5→10` и `z=0→A=true`; невалидные — missing-side, missing-bottom,
  stone-inside, width-3, fire-not-on-obsidian (все: portal_count=0).
  Отдельно запинена нативная особенность: `ak.a_` пропускает четыре
  геометрических угла в скан-циклах, поэтому missing-geometric-corner
  активируется (portal_count=6) — фикстура не ослаблена под «ожидаемый false».
  Travel: OH (80.5,64,-40.5) → Nether (10.0625,64,-5.0625) по ×/÷8 с
  существующим порталом в обе стороны (`ur.b` r=128), `ur.c` r=16 создаёт
  рамку (80 set-вызовов, 20 уникальных клеток) и второй `ur.b` находит её;
  pos — raw f64 bits, motion=0, yaw сохранён, pitch=0, провайдер dest
  `rh`/`wd`, поля `ei` равны после `new ei(ei)`/`fd(fd,xa)`.
  Транспорт: лодка dry/partial/full × rider/no-rider, 5 тиков `fz.w_`;
  вагонетка — прямой рельс 66 meta 1 по X, `aP=0.1`, 3 тика `yl.w_`;
  урон лодки amount=5 → damage=50, дропы ровно 3×wood(5) + 2×stick(280),
  ездок выброшен. Два независимых JVM-прогона каждого oracle байтово равны.
- SHA-256 фикстур: `input.tsv` `716a59184465cd2da981654b97674289737f75f9e62dea98257b37df1a9f6d03`,
  `portal-native.tsv` `51d51ab2aebdab28c61df320719191d3e50b23bab17b2840844c8adfbb55f599`,
  `transport-native.tsv` `2f0bf8d0823bb7736eff85df81e96d293c012159729223ce9782499dc6e81f88`,
  `weather-multi-native.tsv` `9e666a23825939a46571f4d915f681d8e5d00a8141d50faebbd408923cfaba6f`,
  `audit.json` `dc25bcfba3a7643d77b96be8016a97b80ea70d566195cc42fead92c53b36c9d5`,
  `provenance.json` `6451cca049e156e3ad49970f4fd591ced87c9ab0e9d2f8d9c19f9a9c3bdcea11`;
  источники `DimensionsPortalOracle.java` `ea48706fd3baf757ee37d0ceb84ff73a87938ff67eebd3ecf0c883807454ec41`,
  `DimensionsTransportOracle.java` `9a7b3f9111d6f9a5b4b73f0517473061c569c46d1ca63c0c078218b461246ac0`,
  `WeatherNativeOracle.java` `0b4ff0163bb6dbbc5f77dc461bbb87b23fce58d7bb739bd294eead68cbc20aaf`,
  `LightUpdateOracle.java` `a9c54b3f0eacd067fad15ff340f2165faecdec0b45a54e9f56af8226dd9c7431`,
  `dimensions_corpus.py` `6a232684f5c65ec4df89a6212636671a789c8e36a7fc9d2ea55a83285c67ea19`.
  В provenance: SHA всех 39 запиненных `.class` (27 из карточки + 12 зависимостей,
  хеши из JAR; Java дополнительно сверяет CodeSource загруженных классов,
  `Minecraft` только хешируется по ZIP и не инициализируется/исполняется)
  и точные javap-сигнатуры вызываемых методов.
- Точные команды и результаты:
  - `python3 tools/oracle/dimensions_corpus.py --live --write` → PASS: cases=28,
    portal/transport/weather-multi SHA выше. (Первый запуск упёрся в
    `KeyError: 'light'` в пост-проверке манифеста после записи файлов;
    ключ исправлен на `light_update`, повторный успешный запуск дал те же
    детерминированные выходы; фикстуры не «подгонялись», а переписаны тем же
    native-прогоном.)
  - `python3 tools/oracle/dimensions_corpus.py` → PASS (строгий checker);
  - `python3 -m unittest tests.python.test_dimensions_corpus -v` → **7 PASS**
    (пины, 28/15/9/4 форма и семантика, malformed/лишние/переставленные строки,
    неверный JAR и изменённый class hash вживую через Java, live-мутации,
    mandatory not_implemented);
  - `python3 tools/parity/run.py dimensions --strict` →
    **not_implemented, exit 1** (Rust `dimensions_probe` отсутствует; нативные
    oracle выполнены дважды, погода default-режима сверена с замороженной
    фикстурой), отчёт `artifacts/parity/dimensions/run-zcc533eg/report.json`;
  - `python3 tools/parity/verify_report.py artifacts/parity/dimensions/run-zcc533eg/report.json --protocol`
    → exit 0: status `not_implemented`, 28 кейсов, 13 верифицированных
    процессов, 15 live-guard’ов отклонены (wrong JAR, altered ak.class,
    single-field/reordered/extra/missing на всех трёх TSV, мутированный input);
  - `python3 tools/parity/run.py list` → группа `dimensions` видна;
    `python3 -m unittest tests.python.test_death_respawn_corpus` → OK
    (7 тестов, 1 opt-in skip) — аддитивные dispatch-правки ничего не сломали;
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
    Полный `python3 tools/check.py` намеренно не запускался (его выполняет C02).
- Что доказано: эталон — настоящий bytecode закреплённого клиента, не формула:
  активация идёт настоящим `ye→yq.c→ak.a_` с порядком
  `setBlock(fire) → onAdded → portalCheck → o=true → 6×set(90) → o=false`,
  разрушение и контакт — настоящие `ak.b`/`gs.S`, телепорт — настоящие
  `fd(fd,xa)`+`ur.a/b/c` на `xa.a(0/-1)+e()`, лодка/вагонетка — настоящие
  `fz.w_`/`yl.w_`/`fz.a`; JAR, SHA каждого класса и CodeSource проверены до
  вызовов; два JVM-прогона совпадают; multi-tick погода — 3 последовательных
  `fd.m()` на одном `Random(seed)` с пересечениями таймеров, Nether-последовательность
  неизменна и RNG не тронут (next_rng совпал с существующей nether-строкой),
  существующие `weather_tick` фикстуры байтово не изменились (default-режим
  `WeatherNativeOracle` сверен с `native.tsv` db40bfc6…ca4 при каждом capture);
  любая мутация fixture/пинов отклоняется, без Rust-зонда `pass` невозможен.
- Ограничения: Rust A01 не реализован, поэтому strict честно `not_implemented`.
  Масштаб 8:1 — bytecode-derived (`Minecraft.m` не исполняется, GUI не нужен
  подделать нельзя — он просто не запускался). Один чанк на мир: `fd.c`
  schedule-gate (8-блока проверка загруженности) отклоняет планирование в
  синтетике, поэтому невалидные огни остаются клетками 51 с пустой очередью —
  это записанный нативный исход именно этого окружения. Для `ur.c` нужен пол
  (y<64 камень): в полностью пустой колонке второй поиск спускается ниже
  мира бесконечно и в настоящем Nether не встречается. `rl`/`vd` spawn-методы
  не вызывались (только конструкторы сущностей по scope). Склоны/кривые/
  powered-рейл/типы вагонеток 1-2/инвентарь/посадка игрока сверх записанных
  mount-вызовов — вне scope. Локально JDK 17: dimensions-oracle компилируются
  `--release 8`, а предсуществующие `Weather/LightUpdate` (Path.of/HexFormat)
  — дефолтным javac. Серверного JAR нет.
- Следующий шаг: координатору принять `f788507…`; A01 реализует
  `crates/beta-core/src/dimensions.rs` (подмодули portal/travel/transport) и
  `crates/beta-core/examples/dimensions_probe.rs`: probe читает
  `tests/fixtures/dimensions/input.tsv` и печатает конкатенацию
  `portal-native.tsv + transport-native.tsv + weather-multi-native.tsv`;
  затем C02 повторяет `python3 tools/parity/run.py dimensions --strict` и приёмку.

## SURVIVAL-001-C02 — нативный oracle damage/death/drop/timers/respawn, корпус и strict-группа (эта сессия)

- Задача: `SURVIVAL-001-C02`; ветка `agents/survival-c02`, worktree
  `/home/andrew/173st/survival-c02`. Модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Предпосылка `SURVIVAL-001-C01` принята; Rust A03/A04 не
  реализовывались, A01/A02 и принятые fixtures не переоткрывались.
  **SHA коммита с кодом/фикстурами/тестами:
  `3e08a37c2a68696430f71a4534a8555b01dfb1f0`**; коммит с этим handoff —
  следующий, его SHA сообщён координатору в итоговом отчёте.
- Прочитаны полностью `docs/tasks/SURVIVAL-001.md` (секция C02),
  `AGENTS.md`, `docs/workflow.md`, `docs/parity-testing.md`,
  `docs/handoffs/codex.md`, `docs/handoffs/agy.md`; сигнатуры и bytecode
  сверены `javap -p -c` по классам `ls, gs, dc, ch, ke, sn, ix, iz, dw, hl,
  fd, ud, qq, du, da, xa, cl, ob, ve, net.minecraft.client.Minecraft` из
  закреплённого JAR. JAR: SHA-256
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
- Файлы: `tools/oracle/src/DeathRespawnOracle.java`,
  `tools/oracle/death_respawn_corpus.py`,
  `tests/fixtures/death_respawn/{input.tsv,native.tsv,audit.json,provenance.md}`,
  `tools/parity/death_respawn_run.py`, `tools/parity/death_respawn_review.py`,
  `tests/python/test_death_respawn_corpus.py`, аддитивные группа
  `death-respawn` в `tools/parity/run.py` и dispatch в
  `tools/parity/verify_report.py`, этот handoff. `crates/*`, Rust-фикстуры
  других карточек и чужие worktree/refs/status не трогались.
- Реализация: настоящие нативные методы вызываются на `Unsafe.allocateInstance`
  подклассах; конструкторы `fd/dc/Minecraft/...` не исполняются
  (`synthetic_fd_ctor_calls=0`, `native_world_constructors=0`).
  `SpyWorld extends fd` переопределяет только world-эффекты (частицы, звук,
  spawn/add/remove, profiler-заглушки `d/v/p`, block/meta/solid/air запросы) и
  ничего не пишет в сохранение. `SpyPlayer extends dc` перехватывает
  `a(sn,int)`, `b(int)`, `b(sn)`, `K()`, `U()`, `p_()`, `a(vr,int)`, `c/ a`,
  `Q/a(br)`, `c(DDDFF)`, `t_()`, `v()`, `b(String)` только для упорядоченной
  трассы, вызывая `super`; `SpyMinecraft extends Minecraft` исполняет реальные
  `a(boolean,int)` и `a(da)`, а `SpyLoadingScreen/SpyStats/SpyController/
  SpyContainer/SpyChunkProvider/SpyWorldProvider` изолируют loading-screen,
  stats, controller, container и chunk-provider side effects. Реальный
  приватный loading-loop `Minecraft.a(ZI)` исполняется и считается:
  `progress_calls = world_calls_j = 289 * respawn_calls = 2023`.
- Формат `native.tsv`: `#DEATH_RESPAWN_NATIVE 1 <JAR_SHA>`, заголовок
  `case seq kind payload`; payload — упорядоченные `key=value` через `;`
  (внутри armor/inventory/buttons — `|`), float/double — raw IEEE bits hex.
  Покрыты: порядок armor -> health -> death, death timers `ad/ae/aa/by/ah/be`,
  drops inventory/armor/cursor через `world.b(hl)` с item ID/count/damage,
  `ls.U()` deathTime 0..22, `gs.b(sn)`, `gs.K()`, реальный
  `Minecraft.a(false,0)` и `a(true,0)` с bed/spawn resolution через
  `gs.a(fd,br)`, `dc.p_()`/`ch.a(ke)`, открытие `ch` через `Minecraft.a(da)`.
- Корпус: **30 кейсов**, **549 event rows + 30 state rows = 579 строк данных**.
  SHA-256: `input.tsv`
  `b3fdfe3ce02cd00bb4d3556712b08c626509d5e87e0686ad03aaed4caf54fd50`,
  `native.tsv`
  `8d2b774e9173f30a337eb70bfd9f7bb065e0da93d9ab9174f58f3a6c4384c996`,
  `audit.json`
  `974dcaf557931ce182ad8d0433465467587f6ddd00d3b6bf8c69e176a84335fb`,
  `provenance.md`
  `01aaf8e452bf9bd3017bb424d37493466fa84d4dc5f43b3352e4f357b55a76a1`;
  источник `DeathRespawnOracle.java`
  `f4fddd94d9c06baf094c405453e969ab16c2a88756145c862fd44edb3b1f39aa`.
  Два независимых JVM-прогона байтово идентичны по stdout и audit.
- Точные команды и результаты:
  - `python3 tools/oracle/death_respawn_corpus.py --live --write` (один раз)
    → PASS: 30 кейсов, 579 строк, native SHA `8d2b774e…c996`; повторный diff
    показал, что fixtures не изменились;
  - `python3 tools/oracle/death_respawn_corpus.py` → PASS (строгий checker);
  - `python3 -m unittest tests.python.test_death_respawn_corpus -v` →
    **7 PASS** (пины, форма/порядок 30/549/30, malformed/лишние/переставленные
    строки, неверный JAR, изменённый class hash, live-мутации, mandatory
    `not_implemented`);
  - `python3 tools/parity/run.py death-respawn --strict` → **not_implemented,
    exit 1** (Rust `death_probe` отсутствует; нативная сторона выполнена
    дважды), отчёт
    `artifacts/parity/death-respawn/run-qpg2oolt/report.json`;
  - `python3 tools/parity/verify_report.py artifacts/parity/death-respawn/run-qpg2oolt/report.json --protocol`
    → exit 0: status `not_implemented`, 30 кейсов, 549 event rows, 6
    верифицированных процессов; живые guard’ы (неверный JAR, изменённый class,
    single-field/reordered/extra/missing rows, мутированный input) отклонены;
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS. Полный
    `python3 tools/check.py` намеренно не запускался.
- Что доказано: эталон — настоящий bytecode закреплённого клиента, не формула;
  JAR, SHA каждого класса и CodeSource проверены до вызовов; урон/броня/
  здоровье/смерть/дропы/таймеры/респавн получены вызовами реальных методов;
  два прогона совпадают; любая мутация fixture или пинов отклоняется; отсутствие
  Rust-зонда никогда не даёт `pass`.
- Ограничения: Rust A03/A04 не реализованы, поэтому strict-группа честно
  `not_implemented` с ненулевым кодом. Это синтетический player/world без окна,
  GPU, GUI-рендера, чанков, сети и сохранений (`save_access=false`,
  `save_api_calls=0`); экран `ch` только строится/переключается, не рисуется.
  Не покрыты Nether-provider ветка `kx` (dimension только как поле `m`),
  enchantment/protection путь брони, лут мобов и полный игровой цикл. Локально
  JDK 17, компиляция `--release 8`, не отдельный Java 8 runtime. Серверный JAR
  отсутствует; multiplayer/server-side не заявляется.
- Следующий шаг: координатору принять `3e08a37…`; A03 реализует
  `crates/beta-core/src/death.rs` и `examples/death_probe.rs` по замороженному
  TSV-протоколу, после чего C02 повторит
  `python3 tools/parity/run.py death-respawn --strict`.

## POPULATE-001-C01 — нативный oracle population, corpus и строгий runner (эта сессия)

- Задача: `POPULATE-001-C01`; ветка `agents/populate-c01`, worktree
  `/home/andrew/173st/populate-c01`. Модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Родительская ревизия `5acb9881e73ca282595c4f82b3548db9161a1fcb`.
  **SHA коммита с кодом/фикстурами:
  `52405afdda87b2c776bbcbc29e833c259aad4296`**; коммит с этим handoff —
  следующий, его SHA сообщён координатору в итоговом отчёте.
- Прочитаны полностью `docs/tasks/POPULATE-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`;
  сигнатуры и bytecode проверены `javap -p -c` по классам закреплённого JAR.
- Файлы: `tools/oracle/src/PopulateOracle.java`,
  `tools/oracle/src/populate_stub/{dj,er,ms,fl,ap,kt,be,ir,wx,fx,xo}.java`,
  `tools/oracle/populate_corpus.py`, `tests/fixtures/populate/{input.tsv,
  native.tsv,native-repeat.tsv,native.audit,native-repeat.audit,summary.json,
  provenance.md}`, `tools/parity/populate_run.py`, `tools/parity/populate_review.py`,
  `tests/python/test_populate_corpus.py`, аддитивные правки
  `tools/parity/run.py` (группа `populate`) и `tools/parity/verify_report.py`
  (dispatch), `docs/tasks/status/codex.json`, этот handoff. Rust, A01, C02 и
  чужие fixture/oracle не изменялись.
- JAR SHA до и после прогонов:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
  Java 8 source/API (`javac --release 8`), эталон исполняется на локальной JVM;
  никаких JAR, декомпиляций или игровых ресурсов в Git нет.
- Реализация: настоящие `yf.a(cl,int,int)`/`jd.a(cl,int,int)` вызываются
  рефлексией на `Unsafe.allocateInstance`-подклассе `fd` (конструктор `fd` не
  вызывается), `cl`-stub отдаёт `lm`-чанки. Базовый чанк сначала генерируется
  нативно тем же конвейером, что принятый WORLDGEN-001 (terrain, surface, caves,
  `lm.c()`), и встроен в `input.tsv`; полный прогон заново генерирует его и
  отказывается работать при любом расхождении blocks/metadata/height/biomes/raw
  climate. Соседи: `(cx+1,cz)` и `(cx,cz+1)` pre-loaded пустыми, остальные
  запрошенные — пустые по требованию и кэшируются; порядок `cl.b(int,int)`
  фиксируется первым обращением. Подменённые `pg`-классы (`shadow_classes`)
  загружаются child-first loader’ом из проверенных байтов JAR, а реальные
  feature-объекты — вторым loader’ом; shadow лишь логирует ctor args, координаты,
  успех и рефлексивно вызывает неизменённый native `a(fd,Random,int,int,int)`.
  `Random` трассируется подклассом (nextInt/nextInt(bound)/nextLong/nextDouble/
  nextFloat/nextBoolean, caller и сквозной индекс). Проверяются SHA JAR, SHA
  каждого класса, CodeSource; аудит: `world_constructors=0`,
  `synthetic_fd_ctor_calls=0`, `save_access=false`, `save_api_calls=0`,
  счётчики вызовов и подавленный bootstrap stdout (28 байт, SHA
  `0b280c25…cc4e`).
- Формат `native.tsv`: `populate-tsv 1`, затем на кейс `case`, `base`,
  `neighbor*`, `feature*`, `callers`, `rng*` (до 16 записей в строке),
  `cell*` (до 8), `marker*`, `chunk_sha256`. RNG-запись
  `<kind>:<bound>:<value>:<caller-index>` (double/float — raw IEEE bits hex),
  cell — `x,y,z,before_id:before_meta,after_id:after_meta` в native write order,
  marker — entity/tile без NBT. Формат и ограничения описаны в
  `tests/fixtures/populate/provenance.md`.
- Corpus: **35 кейсов** (6 seeds × 5 чанков = 30 normal `yf` + seed 0 × 5 чанков
  hell `jd`), 20 939 строк `native.tsv`. SHA-256: JAR `af1fa04b…db4c`;
  `input.tsv` `bd46514c2cb7990bdcc06dd7230383c0e2b8e11a28375acf3f88e9f1a71e8167`;
  `native.tsv`/`native-repeat.tsv`
  `bcac3dbd3598737408b27990b2724f9bbc68cf32aff0dc4fb840f3d5ee63436f`;
  `native.audit`/`native-repeat.audit`
  `9d9166e05a828c895c1650e1606d5094564726b3e4ceb64b9300826b47130109`;
  `summary.json` `7d17fd5e97fca037ce2b6c92ac54c6a04bca1390d77bab62ee03b21631976433`;
  `provenance.md` `c21162c9bf0187d70cb0dcdb53cab71227ae34d1c3e536ae0f8fa39b46a2cb7e`;
  источник `PopulateOracle.java`
  `0cb1b11ebf8eff0ee579b8b69d9394b8093b0d52cc820ee0d57afee4c470eea0`.
  Два независимых JVM-прогона байтово идентичны по stdout и audit.
- Итоговые native-счётчики: 6499 feature attempts (er:280, ms:350, fl:2870,
  be:67, ap:24, ir:350, xo:2450, dj:11, kt:16, wx:1, fx:80), 168 584 RNG draws,
  28 089 changed cells, 0 markers, 33 532 write calls.
- Точные команды и результаты на чистой ревизии `52405af`:
  - `python3 tools/oracle/populate_corpus.py --write` → PASS: два JVM-захвата
    (base и population) байтово равны; cases=35;
    native_sha256=bcac3dbd…3436f (после правок источника запускалось повторно,
    чтобы перепинить `oracle_sha256`; итоговый fixture — от последнего прогона);
  - `python3 tools/oracle/populate_corpus.py` → PASS (строгий статический checker);
  - `python3 tools/oracle/populate_corpus.py --live` → PASS: живой base и
    population capture равны закреплённому fixture;
  - `python3 -m unittest tests.python.test_populate_corpus -v` → **10 тестов:
    8 PASS, 2 opt-in skip** (пины, framing/группы, аудит и его мутации, битые
    input/output, неверный JAR и подменённый class hash, single-field мутации
    runner’а, отказ non-pass report, strict exit code);
  - `python3 tools/parity/run.py list` → группа `populate` видна;
  - `python3 tools/parity/run.py populate --strict` → **not_implemented, exit 1**
    (Rust `populate_probe` отсутствует; native-сторона выполнена дважды),
    report `artifacts/parity/populate/run-rpcfh6pb/report.json`;
  - `python3 tools/parity/verify_report.py <not_implemented report> --protocol`
    → exit 1 «invalid populate evidence: successful populate report required»
    (ожидаемо: без Rust `pass` невозможен);
  - `python3 -m unittest tests.python.test_worldgen_corpus tests.python.test_entities_corpus tests.python.test_evidence`
    → 24 теста OK, 8 skip (аддитивные правки `run.py`/`verify_report.py` ничего
    не сломали);
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
    Полный `python3 tools/check.py` намеренно не запускался — его выполняет
    координатор при приёмке.
- Что доказано: эталон — настоящий bytecode закреплённого клиента (не формула);
  population реально выполняет `yf`/`jd` с native feature-классами, traced RNG,
  фиксированным порядком обращений к соседним чанкам и записью changed cells в
  native порядке; JAR/class/CodeSource проверены до вызовов; два независимых
  JVM-прогона идентичны; любая структурная/однополевая мутация fixture или
  пинов отклоняется, а отсутствие Rust-зонда никогда не даёт `pass`.
- Ограничения: только один population-вызов на кейс в синтетическом окружении
  (центровой базовый чанк + пустые соседи); нет streaming, сохранений, тиков,
  спавна мобов, свечения/NBT-нагрузки сущностей и сундуков. С пустыми соседями
  ни один dungeon (`er`) не проходит проверку проёмов, поэтому маркеры в этом
  корпусе пусты (формат и парсер маркеров реализованы и покрыты guard-тестами).
  Принятый WORLDGEN-001 конвейер в этих сценах не вырезает пещеры (0 air под
  землёй и в его fixture), что дополнительно исключает проёмы. `callers` хранит
  Java-имена классов из native stack — это часть замороженного протокола для
  A01. Rust-сравнение не выполнялось: `populate_probe` ещё нет.
- Следующий шаг: координатору принять `52405af…`, передать контракт A01;
  A01 реализует `crates/beta-core/src/populate.rs` и
  `crates/beta-core/examples/populate_probe.rs` по этому TSV-протоколу, затем C02
  повторит `python3 tools/parity/run.py populate --strict` и приёмку.
## ENTITIES-002-C01 — нативная геометрия моделей мобов: oracle, корпус и строгая группа (эта сессия)

- Задача: `ENTITIES-002-C01`; ветка `agents/entities-render-c01`, worktree
  `/home/andrew/173st/entities-render-c01`. Модель SubQ Savant 1.4 Free (opencode),
  без делегирования; чужие worktree и refs не трогались.
- Коммит с кодом и фикстурами: `b6a34d8b0bec496ca46a339d0d4db22d18b94538`
  (`ENTITIES-002-C01: native mob model geometry oracle, pinned corpus and strict runner`).
  Этот handoff зафиксирован следующим коммитом.
- Файлы: `tools/oracle/src/EntityRenderOracle.java`,
  `tools/oracle/stub/org/lwjgl/opengl/GL11.java`,
  `tools/oracle/entities_render_corpus.py`,
  `tests/fixtures/entities_render/{native.tsv,audit.json,provenance.md}`,
  `tools/parity/entities_render_run.py`, `tools/parity/entities_render_review.py`,
  аддитивная группа `entities-render` в `tools/parity/run.py` и dispatch в
  `tools/parity/verify_report.py`, `tests/python/test_entities_render_corpus.py`,
  этот handoff. Rust-геометрия (A01), viewer (A02) и C02 не выполнялись;
  `crates/*` не изменялись.
- Native-факты: реально создаются модели `il()` (Creeper), `eh()` (Pig),
  `mw()` (Sheep), `ej()` (Zombie); фиксируется поза `P0` (`ko.m=0.0f`,
  `ko.n=false`, аргументы render `0,0,0,0,0,0.0625f`). Вызывается настоящий
  `ko.a(...)` (он же `ko.b(...)`, `ps.a(float)`, `tz.a(nw,float)`, `nw.b()`,
  `nw.b(FFF)`, `nw.a(DDDDD)`, `nw.a()`, `ge.a(int)`), квады читаются
  рефлексией `ps.k -> tz.a -> ib.a/b/c`, координаты — из `bt.a/b/c`.
  `org.lwjgl.opengl.GL11` заменён no-op stub’ом, который считает только
  `glDrawArrays`; GL-контекст, окно, GPU и LWJGL native не создаются.
- Маска `rendered` получена нативно: скрыть все `ps.i`, открыть одну часть,
  вызвать render и проверить `glDrawArrays count > 0`. Итог: Creeper 6/7,
  Pig 6/6, Sheep 6/6, Zombie 7/9; частей 7/6/6/9 = 28.
- TSV: `#ENTITIES_RENDER_NATIVE 1 <JAR_SHA>` + 14 `#class_sha256` + три `#row`;
  **4 case + 28 part + 672 vertex = 704 строки данных** (722 строки файла).
  Порядок: кейсы Creeper,Pig,Sheep,Zombie; части лексикографически по
  `<объявляющий_класс>.<поле>` (`il.a..g`, `nn.d..i`, `nn.d..i`, `fh.a..i`);
  `part_index` — глобальный 0..27; квады 0..5; углы 0..3. Все float — 8-hex
  `Float.floatToRawIntBits` (включая `-0.0` = `80000000`), boolean 0/1, LF.
  Case `part_count`/`vertex_count` = 7/168, 6/144, 6/144, 9/216 (все части,
  включая нерендерящиеся). Oracle падает, если `tz.b != 4` или `tz.c != false`,
  или если double-координата не представима точно как float.
- JAR SHA до и после: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
  Class SHA (первые байты): `ko 8720a56e…`, `ps 1eae7027…`, `tz 001cabb5…`,
  `ib c8c4c3bc…`, `bt 32018dce…`, `nw 2facc45f…`, `ge 4c302c84…`,
  `il 69fdf86e…`, `eh 4434e730…`, `nn a882688b…`, `mw 57bc569a…`,
  `ej d3883f66…`, `fh ea1aa5fc…`, `in 8693f317…`; полные хеши в `audit.json`.
  Каждый класс проверен через `CodeSource`; stub обязан быть не из JAR.
- SHA-256 фикстур: `native.tsv`
  `2aa5bfc45b52c1cd0ceb3931499fa526df107afef385558ca202215437ae8c9e`,
  `audit.json` `867d2778fbe747f79c0234d56cfc2b3fcc767e9027e5a49f87585bd21c10998d`,
  `provenance.md` `fe9c758aabf1f45c41d93b095accf6fed4d7158f52dcec347e9afb389141806e`;
  источник `EntityRenderOracle.java`
  `7255c074510018bf9bffba9d30a2921fbad4ef5487437a2700cee4e1826c74e8`,
  stub `GL11.java` `4da5b0b1bafe4b46dd448ceaa3c1f4017ce211af36e430f97f6df7c0cbdbff56`.
  Два независимых JVM-запуска дали байтово идентичные stdout и AUDIT.
- Точные команды и результаты:
  - `python3 tools/oracle/entities_render_corpus.py --live --write` → PASS
    (выполнено **один раз**);
  - `python3 tools/oracle/entities_render_corpus.py` → PASS (аудит сохранённой фикстуры);
  - `python3 tools/oracle/entities_render_corpus.py --live` → PASS (свежий захват равен фикстуре);
  - `python3 -m unittest tests.python.test_entities_render_corpus -v` → **8 PASS**
    (пины, форма 4/28/672/704 и rendered 6/6/6/7, отказ на усечение/лишнюю/
    переставленные/мутированные строки, неверный JAR, изменённый class hash,
    не-канонический int, не-finite bits, смена pose и rendered mask, аудит,
    vertex-bit и UV 1-ulp через точное сравнение, not_implemented);
  - `python3 tools/parity/run.py entities-render --strict` → **not_implemented,
    exit 1** (Rust `mob_model_probe` отсутствует; нативный oracle выполнен дважды):
    `artifacts/parity/entities-render/run-38mrb7bs/report.json`;
  - `python3 tools/parity/verify_report.py artifacts/parity/entities-render/run-38mrb7bs/report.json --protocol`
    → exit 0, все 9 guard’ов отклонены (неверный JAR, изменённый class, vertex-bit,
    UV 1-ulp, rendered mask, pose, порядок кейсов, порядок частей, усечение):
    `artifacts/parity/entities-render/run-38mrb7bs/protocol-review.json`;
  - `python3 -m unittest tests.python.test_entities_corpus tests.python.test_color_corpus tests.python.test_color_runner`
    → 18 тестов OK (5 skip) — аддитивные правки `run.py`/`verify_report.py` ничего не сломали;
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
  Полный `python3 tools/check.py` намеренно не запускался (запрещён задачей; его выполняет координатор).
- Что доказано: эталон — настоящий байткод закреплённого клиента, а не формула:
  реальные конструкторы моделей, реальный `ko.a` с внутренним `ko.b`, реальные
  `ps/tz/nw/ge` и native-driven маска; хеши JAR и каждого класса проверены до
  вызова; порядок частей/квадов/углов детерминирован; два JVM-прогона
  совпадают побайтово; любая мутация фикстуры (бит вершины, UV 1 ulp, маска,
  поза, порядок, усечение) отклоняется, а отсутствие Rust-зонда никогда не даёт
  `pass`.
- Ограничения: это model-space CPU-геометрия при фиксированной позе P0, без
  сущностей, мира, viewer, текстурированного кадра и пиксельного паритета.
  Числа углов — уже после `setRotationAngles`; `x/y/z` — точные float-биты
  double-значений Vec3. Охвачены только 4 модели и 14 классов; рендереры
  `gv/m/me/xy/yx/v/th/bw` не исполнялись. `audit.json` хранит абсолютный путь
  JAR. Rust probe отсутствует, поэтому строгая группа честно `not_implemented`.
- Следующий шаг: A01 реализует `crates/beta-view/src/mob.rs` и
  `crates/beta-view/examples/mob_model_probe.rs` по замороженному
  `native.tsv`; затем C02 выполнит `python3 tools/parity/run.py entities-render --strict`,
  `verify_report.py --protocol` и общую приёмку.
## SURVIVAL-001-C01 — нативные oracle furnace/durability, корпуса и parity-группы (эта сессия)

- Задача: `SURVIVAL-001-C01`; ветка `agents/survival-c01`, worktree
  `/home/andrew/173st/survival-c01`. Модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Родительская ревизия
  `27187b0b1fa90ef56cd0a37291b5277ec4f04ef5`. SHA коммита с этой карточкой
  выводится Git и сообщён координатору в итоговом отчёте (в файл не вписывается
  во избежание самоссылки).
- Прочитаны полностью `docs/tasks/SURVIVAL-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`;
  сигнатуры и bytecode сверены `javap -p -c` по классам `sk, ow, ey, iz, gm, uu,
  tc, fd, gs, sn, jl, vr, ln` из закреплённого JAR. Модель структуры взята из
  `tools/oracle/src/WorldGenOracle.java` и `tools/oracle/worldgen_corpus.py`.
- Файлы: `tools/oracle/src/FurnaceOracle.java`,
  `tools/oracle/src/DurabilityOracle.java`, `tools/oracle/furnace_corpus.py`,
  `tools/oracle/durability_corpus.py`,
  `tests/fixtures/furnace/{input.tsv,native.tsv,registry.tsv,audit.json,provenance.md}`,
  `tests/fixtures/durability/{input.tsv,native.tsv,audit.json,provenance.md}`,
  `tests/python/test_furnace_corpus.py`, `tests/python/test_durability_corpus.py`,
  `tools/parity/furnace_run.py`, `tools/parity/furnace_review.py`,
  `tools/parity/durability_run.py`, `tools/parity/durability_review.py`,
  аддитивные группы `furnace`/`durability` в `tools/parity/run.py`, этот handoff.
  `crates/*`, чужие fixture/oracle/status-файлы и другие worktree/refs не трогались.
- JAR: SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`,
  size 1465375. Class SHA (full в audit.json):
  furnace `sk=c445dab1…ab61d, ow=b3d2c691…89cf, ey=e9d28081…591b,
  iz=3e8a07bf…d6d6, gm=f9d971a8…90c7, uu=caeaf354…0845, tc=95d1a432…1b277,
  fd=b91d4726…4100`; durability `iz, gm, gs=52e2d977…9202`. CodeSource каждого
  класса проверен через `getProtectionDomain().getCodeSource()`.
- Реализация furnace: настоящий `sk` (`new sk()`), синтетический
  `TrackedWorld extends fd` через `Unsafe.allocateInstance` (конструктор `fd`
  никогда не исполняется), поля `d,e,f,g`, `a,b,c` и слоты через нативный
  `sk.a(int, iz)`. `TrackedWorld` переопределяет только `e(III)I` (metadata=2),
  `b(III)Low`, `f(IIII)Z`, `d(IIII)V`, `a(IIILow)V`, `b(IIILow)V` и пишет
  упорядоченные события `set_block/set_meta/set_te/mark_dirty`; `ow.y_()`
  даёт `mark_dirty`. Каждый тик вызывает настоящий `sk.n_()`; `canSmelt` —
  приватный нативный `sk.l()` до и после. `k_calls` считает реальный подкласс
  `sk`, чей `k()` вызывает `super.k()`. Registry — настоящие `ey.a().b()`,
  `ey.a(int)` и `sk.a(iz)` (private reflection) по всем 202 существующим item ID.
- Реализация durability: настоящий `iz` (`new iz(id,count,damage)`) на матрице
  `ids × counts × damages × amounts × holders` (288 строк) и
  `repeat_until_break` (по одной строке на шаг до `count==0`, bound
  `count*(max+2)`), нативный `iz.a(int,sn)`. Holder player —
  `HolderPlayer extends gs` через Unsafe; его `a(vr,int)` только записывает
  нативное stat-событие и проверяет, что индекс в `jl.F` равен item ID стека.
  Non-player holder — `null`. `event` — нативный `iz.g()` после вызова.
- Количества: furnace **17 cases / 3938 tick rows** + **10 recipe / 19 fuel**
  (202 fuel probes, `k_calls=9`, `n_calls=3938`, `l_direct_calls=7876`,
  8×set_block/set_meta/set_te, 18×mark_dirty). Durability **288 matrix rows +
  2303 repeat rows = 2591**, max damage `256:250, 267:250, 276:1561, 359:238`,
  68 stat-событий. Два независимых JVM-запуска на каждый режим дали
  byte-identical stdout и нормализованный audit.
- SHA-256 фикстур: furnace `input.tsv`
  `3f55cc589ffff2d96677f8e899a3970a50b2c983e2f21ee9a8ee04b8828960e6`
  (совпадает с draft карточки), `native.tsv`
  `a86487c461154a74d881b6741da50d386460072a9c3fcc99f94a7bbfa2818820`,
  `registry.tsv` `31065cdd9c80757c1b5523510f387be2a1be595dfe016ac770ba5af76bb3a116`,
  `audit.json` `c3c4f72e9a0fff619a35671a92cde16bcfe0c8f56578878b0af360056b3573b2`,
  `provenance.md` `eae1040755c56b9c295314567670f65799c73f5000b9aeddc8963ea058518b32`;
  durability `input.tsv`
  `bd64fdc7a0587e6e68726bfff42d7f5132fdabdcecda9f633c64ab4072ce25df`
  (совпадает с draft карточки), `native.tsv`
  `e4cd8492b467b757ff7b4e5217532f4f0fbf26415e9e44e93a756c26fd0f78cc`,
  `audit.json` `bdfbc3132e40b22bdebd8c8815978df19e3b4b3748e6edd8b344db4c1fc41447`,
  `provenance.md` `06ecba9edfdf890c0748096b276a8165aea513ebab91828017927bd1e4fd0138`.
  Источники: `FurnaceOracle.java`
  `3b5cb01c001a1444a52a09e513b2f17964da9a59026c1fd878e78723979e667e`,
  `DurabilityOracle.java`
  `e89234967256a3f5c50c5a04dff7ce7d1ba77daeb162c4117992be58662ea032`,
  `furnace_corpus.py`
  `77accc98882ef4604198278e675d187e5890052ff6d1060c9b9be5e37a44bb38`,
  `durability_corpus.py`
  `a32e59f4d4acd9de616edd3a9440d2d10d7f2ad6a85c88f13d42a27a0354b539`.
- Точные команды и результаты (все exit 0, кроме strict-групп):
  - `python3 tools/oracle/furnace_corpus.py --write` → PASS (выполнено один раз,
    после двух одинаковых JVM-захватов); повторный
    `python3 tools/oracle/furnace_corpus.py` → PASS; `--live` → PASS;
    `python3 tools/oracle/durability_corpus.py --write` → PASS; повторный
    `python3 tools/oracle/durability_corpus.py` → PASS; `--live` → PASS;
  - `python3 -m unittest tests.python.test_furnace_corpus -v` → **7 PASS**;
    `python3 -m unittest tests.python.test_durability_corpus -v` → **7 PASS**
    (пины, форма/порядок, malformed/лишние/переставленные/мутированные строки,
    неверный JAR, изменённый class hash, live-мутации, mandatory
    not_implemented);
  - `python3 tools/parity/run.py furnace --strict` → `not_implemented`, exit 1,
    нативный oracle выполнен дважды; отчёт
    `artifacts/parity/furnace/run-phuhdz_h/report.json`;
    `python3 tools/parity/furnace_review.py <report> --protocol` → PASS;
  - `python3 tools/parity/run.py durability --strict` → `not_implemented`,
    exit 1; отчёт `artifacts/parity/durability/run-7k_zl1ho/report.json`;
    `python3 tools/parity/durability_review.py <report> --protocol` → PASS;
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
    Полный `python3 tools/check.py` намеренно не запускался.
- Что доказано: эталон — настоящий байткод закреплённого клиента, а не формула;
  JAR и происхождение классов проверены до вызова; рецепты/топливо/тик и
  damage/break/stat получены вызовами реальных методов на настоящих `sk`/`iz`;
  воспроизводимость подтверждена двумя прогонами; любая мутация fixture или
  пинов ломает проверку; отсутствие Rust-зонда никогда не даёт `pass`.
- Ограничения: Rust A01/A02 не реализованы, поэтому strict-группы честно
  `not_implemented` с ненулевым кодом. Приватные нативные `sk.l()`/`sk.a(iz)`,
  вызываемые внутри `n_()`, нельзя перехватить без инструментации байткода;
  audit считает только прямые вызовы (`l_direct_calls`, `fuel_ticks_calls`), а
  `k_calls` перехвачен подклассом. Проверяется только синтетический мир и узкая
  матрица; furnace GUI/container (`bm/ov`, `/gui/furnace.png`), NBT persistence,
  интеграция в inventory и полный survival playthrough не покрыты. Локально
  доступен JDK 17, компиляция с `--release 8` (не отдельный Java 8 runtime).
  Серверный JAR отсутствует; multiplayer/server-side не заявляется.
- Следующий шаг: координатору принять этот коммит и передать зафиксированный
  контракт A01 (`beta_core::furnace` + `furnace_probe.rs`) и A02
  (`apply_damage` + `durability_probe.rs`); после их коммитов выполнить
  `python3 tools/parity/run.py furnace --strict` и
  `python3 tools/parity/run.py durability --strict`.
## SAVE-001-C01 — нативный oracle сохранения/перезагрузки, corpus и строгий runner (эта сессия)

- Задача: `SAVE-001-C01`; ветка `agents/save-c01`, worktree
  `/home/andrew/173st/save-c01`. Модель SubQ Savant 1.4 Free (opencode), без
  делегирования. Родительская ревизия `500666b`. **SHA коммита C01:
  `56e7f5dd9cd6ad94205d56b71248adbf037cf339`** (`SAVE-001-C01: native
  save/reload oracle, pinned corpus and strict runner`); этот handoff добавлен
  следующим коммитом.
- Прочитаны полностью `docs/tasks/SAVE-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`;
  сигнатуры и bytecode ключевых методов проверены `javap -p -c` по закреплённому
  клиентскому JAR.
- Файлы: `tools/oracle/src/SaveOracle.java`,
  `tools/oracle/src/SaveVerify.java`, `tools/oracle/save_corpus.py`,
  `tools/parity/save_run.py`, `tools/parity/save_review.py`, аддитивные группы
  `save` в `tools/parity/run.py` и dispatch в `tools/parity/verify_report.py`,
  `tests/fixtures/save/{live.tsv,native.tsv,audit.json,provenance.md}`,
  `tests/python/test_save_runner.py`, раздел в `tools/oracle/README.md`, этот
  handoff. Rust-код, `crates/*`, чужие worktree/refs/status-JSON не трогались.
- Read-only boundary: пользовательский мир только `stat/read/hash/copy`.
  `artifacts/user-world-postplay.sha256` (локальный ignored baseline)
  сверяется до и после каждого захвата и в конце runner'а: `level.dat`
  `8c243f2e…`, `level.dat_old` `082f3cb1…`, регионы `8671b7d8…`, `ffbf3720…`,
  `95300792…`, `f48c1f90…`. Ни один native save class не получает source path
  (`fm/mx` пишут `session.lock`, `qj` открывает `"rw"`); все прогоны идут на
  копиях под `artifacts/` с маркерами `.save-input-copy`/`.save-case-copy`.
- JAR SHA: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
  `SaveOracle` пиннит 18 классов (`mx,fm,ld,to,qj,hz,rj,as,ij,nu,ei,sn,ls,gs,lm,fd,xa,uu`),
  SHA каждого `.class` и `CodeSource`; при неверном JAR/классе отказывает.
  Синтетический `W extends fd` создан через `Unsafe` (reflection, чтобы
  компилировалось с `--release 8`): `fd.w=mx`, `fd.x=ei`,
  `fd.t=xa.a(0)` после `xa.a(0).e()`, `fd.v=fake cl`, списки `C/d`;
  `Class.forName("uu")` до создания `gs`. Настоящие вызовы:
  `mx(File,String,boolean)`, `mx.a(ei,List)`, `fm.c()`, `ld(File)`,
  `ld.a(fd,int,int)`, `ld.a(fd,lm)`, `to.a(lm,fd,nu)`, `qj.a(int,int)`,
  `qj.b(int,int)`, `rj.*`, `as/ij/nu`, `ei(nu)`, `gs(fd)`, `sn.e(nu)`,
  `gs.a/b(nu)`, `lm.a/b(...)`, `fd.r/x()`, `xa.a/e()`. GUI/LWJGL, source world и
  server JAR не используются.
- Corpus `tests/fixtures/save/live.tsv`: ровно строки карточки
  (`save-block-01` edit (0,0,3,10,4) 1→3; `save-player-01` Pos
  `-9.0,66.62000000476837,-5.0`, Health 17, Air 321, Fire -80, inventory
  `0:1:5:0;35:17:2:3`; `save-both-01` обе строки). `66.62000000476837` пишется
  в NBT точными битами (`0x4050a7ae14800000`); колонка spawn `(-9,-5)` в чанке
  `(-1,-1)` проверена как air на y=65..67 (песок до y=64) и это записано в audit.
  Target chunk (0,0) имеет пустые `Entities`/`TileEntities`, блок (3,10,4)=1.
- Протокол: `SaveOracle` делает первый bounded save (chunk через
  `ld.a(w,lm)`, player/metadata через `mx.a(ei,List)`), перечитывает нативным
  read-path, проверяет player и chunk, делает вторую ограниченную правку
  (block (4,10,4) 1→3 и Health 17→18), сохраняет и перечитывает снова
  (`reload_native=ok`). Строка канонического сравнения (10 полей): case_id,
  canonical typed `level.dat` projection без Player/LastPlayed/SizeOnDisk,
  player projection (Pos raw f64 bits, Health/Air/Fire, main slots 0–35 по
  Slot/id/Count/Damage; armor opaque), точный SHA Level NBT, SHA decompressed
  target region record, logical прочих слотов, last_played_status,
  size_on_disk_status, reload_native, reload_rust. Сжатые байты, timestamps,
  числовые LastPlayed/SizeOnDisk не сравниваются.
- Точные команды и результаты:
  - `python3 tools/oracle/save_corpus.py --live --write` (один раз; два
    независимых JVM-прогона сравниваются) → PASS, cases=3;
  - `python3 tools/oracle/save_corpus.py` → PASS (static pins);
  - `python3 tools/parity/run.py save --strict` → **not_implemented**, exit 1
    (Rust `save_probe` отсутствует; native oracle выполнен и совпал с пином);
  - `python3 tools/parity/verify_report.py artifacts/parity/save/run-osy91oro/report.json --protocol`
    → PASS: mutations rejected=9, ignored=1 (timestamp);
  - `python3 -m unittest tests.python.test_save_runner -v` → **13 PASS**
    (пины/классы, corpus-форма и отказ missing/extra/reordered/duplicate,
    NBT-парсер, Level/player projections, region timestamp-vs-payload,
    comparator masking reload_rust и мутации полей, неверный JAR, неверный
    class pin, timeout, strict not_implemented);
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
    Полный `python3 tools/check.py` намеренно не запускался.
- Хеши фикстур: `live.tsv` (corpus)
  `f412509128357001c5411b96494533e81d11a12f4a5d75e0379f8c28a3ef5b78`,
  `native.tsv` (canonical rows)
  `6fcbfca9b4b46ed8ad6516031795f797a1cb46197d7656c4a5e591e140196f84`,
  `SaveOracle.java`
  `92ade11c4c43bc3594975cec253026c9142e91ec825716fac31be7a117a6d2d2`,
  `SaveVerify.java`
  `121b8e57d642c10edb032f61e00338283f4a891e70db3374a8dcb4aee1701201`.
  Два независимых native прогона дали побайтово одинаковые canonical rows.
- Что доказано: настоящий закреплённый save handler пишет и перечитывает
  bounded chunk+player сессию на одноразовых копиях; `mx.a(ei,List)` обновляет
  version/LastPlayed/SizeOnDisk и делает rotation `level.dat`; `ld.a(fd,lm)`
  пишет target chunk через `to/qj/hz`; нативный reload и вторая правка
  продолжают сессию; native `gs.d` теряет `Score` (зафиксированный факт);
  source world и pristine копии не изменяются; любая мутация канонического поля
  или отсутствие Rust-зонда не даёт `pass`.
- Ограничения: один chunk в одном существующем регионе и один player compound;
  нет entities/tile entities, DIM-1, новых регионов, streaming, production
  overwrite. Light reconciliation для меняющих opacity правок, armor changes,
  Dimension/Sleeping/Spawn и Rust continuation не входят. Rust `save_probe`
  ещё не существует, поэтому strict-группа честно `not_implemented` с
  ненулевым кодом. Сжатые region/gzip байты и timestamps у Java и Rust
  принципиально различаются; сравниваются только decompressed payload и
  логические слоты.
- Следующий шаг: координатору принять `56e7f5dd9cd6ad94205d56b71248adbf037cf339`,
  передать формат `save_corpus.py`/`save_run.py` исполнителю A01/A02; после
  появления `crates/beta-viewer/examples/save_probe.rs` повторить
  `python3 tools/parity/run.py save --strict` и C02-приёмку.
## TICKS-001-C01 — нативные oracle очереди и random-tick выборок, corpus и строгие runner (эта сессия)

- Задача: `TICKS-001-C01`; ветка `agents/ticks-c01`, worktree
  `/home/andrew/173st/ticks-c01`. Модель SubQ Savant 1.4 Free (opencode), без
  делегирования; чужие worktree, refs и status-JSON не трогались.
  Родительская ревизия `500666bfe1306c405b3d6d208ab2192d82a073e9`.
  **SHA коммита C01: `c7c32ea486395a9edb5d626a1bf0995ee263d35a`**
  (`TICKS-001-C01: native scheduled/random tick oracles, corpus and strict runners`).
  Этот раздел handoff добавлен следующим коммитом поверх него.
- Прочитаны полностью `docs/tasks/TICKS-001.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/parity-testing.md`, `docs/handoffs/codex.md`; сигнатуры и байткод
  `fd, qy, yy, uu, gk, ne, lm, ei, wt, bf, cl, xv, kd, gs, c, sn` перепроверены
  `javap -p -c` по закреплённому JAR.
- Файлы: `tools/oracle/src/TicksQueueOracle.java`,
  `tools/oracle/src/TicksRandomOracle.java`,
  `tools/oracle/ticks_queue_corpus.py`, `tools/oracle/ticks_random_corpus.py`,
  `tests/fixtures/ticks_queue/{input.tsv,native.tsv,audit.json}`,
  `tests/fixtures/ticks_random/{input.tsv,native.tsv,audit.json}`,
  `tests/python/test_ticks_queue_corpus.py`,
  `tests/python/test_ticks_random_corpus.py`,
  `tools/parity/ticks_queue_{run,review}.py`,
  `tools/parity/ticks_random_{run,review}.py`, аддитивные группы
  `ticks-queue`/`ticks-random` в `tools/parity/run.py`, этот handoff.
  `crates/*`, A01/A02/A03, C02/C03 и замороженные fixtures не изменялись.
- JAR SHA до и после каждого нативного захвата:
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
  Class SHA в заголовках: `fd,qy,yy,uu,gk,ne,lm,ei` (queue) и дополнительно
  `wp,he,ni,vl,or,ri,tl,yq,bk` (random); CodeSource каждого класса проверен
  через `getProtectionDomain().getCodeSource()`. Bootstrap stdout подавлен.
- Нативные факты, перепроверенные по байткоду и зафиксированные oracle:
  `fd.c(IIIII)` всегда создаёт `new qy` (расходует `qy.f` даже при отказе);
  **важная поправка к тексту карточки**: ветка установки due проверяет не
  `delay > 0`, а `id > 0` (`iload 4 ifle`), поэтому при `id>0` и
  `delay=-5`/`worldTime=0` due = -5, а не 0; `delay=0` даёт due=worldTime.
  Fixture честно хранит `-5` и не ослаблен. Далее: дедупликация по
  `(x,y,z,id)` в `F`, порядок `E` по `(due,sequence)`, лимит 1000,
  удаление до callback, y-границы `-8..=135` при постановке и удаление без
  callback вне `0..127`, remote-путь, переполнение long.
- C01-Q: **18 сценариев / 43 шага / 23 pump / 38 событий** (26 callback,
  4 set, 4 вложенных schedule, 4 draw), `qy_f` и `E/F` фиксируются на каждом шаге;
  `pump-limit-1000` хранит count/first/last, а не 1001 строку.
  SHA-256: `input.tsv`
  `b7f31ce0db55f0909beb9129388243f80e013d50b9415b6a796ec4a5926efa7c`,
  `native.tsv`
  `7ef3553fce7d8deca881b2bb0e318aec0fe831032f4c5b1107b61307b7273090`,
  `audit.json`
  `065affe68ce5c8b14c46ea317d89ad4dc96b3091489b1a72deccf64e02a8092a`.
- C01-R: **15 кейсов = 12 семейств** (lcg-extremes развёрнут в четыре значения
  `MIN/MAX/0/-1`), по 80 выборок на кейс = **1200 selection**, **422 draw**,
  **388 callback**, 2 edit, 13 query, 1 spawn. Один активный `yy` через
  `AbstractSet` (clear/add no-op), реальный `fd.n()`; `r` — записывающий
  `Random`; `200` tickable и `201` inert зарегистрированы до создания мира.
  SHA-256: `input.tsv`
  `373daa02582b89f6724d816e5bf334abe92b43ded654cf5092bd8a643f39a68a`,
  `native.tsv`
  `e89c58193ed8d1be61faddffe6c04f642b21c71171fdd89c17e0dd9eb6cd1f9e`,
  `audit.json`
  `02919d659251eb99a95e02d1c90da2f038b7b2cebcb92dec2df7e84c403ae585`.
- Точные команды и результаты в этой worktree:
  - `python3 tools/oracle/ticks_queue_corpus.py --live --write` → PASS (один раз;
    два независимых JVM-захвата байтово совпали), затем
    `python3 tools/oracle/ticks_queue_corpus.py` и `--live` → PASS;
  - `python3 tools/oracle/ticks_random_corpus.py --live --write` → PASS (один раз),
    затем `python3 tools/oracle/ticks_random_corpus.py` и `--live` → PASS;
  - `python3 -m unittest tests.python.test_ticks_queue_corpus -v` → **10 PASS**;
  - `python3 -m unittest tests.python.test_ticks_random_corpus -v` → **10 PASS**
    (пины, формы, JAR/class hash, отсутствующие/лишние/переставленные строки,
    одиночные мутации, drift входа, not_implemented, отсутствие save-доступа);
  - `python3 tools/parity/run.py ticks-queue --strict` → `not_implemented`,
    exit 1; `python3 tools/parity/run.py ticks-random --strict` →
    `not_implemented`, exit 1 (Rust-зондов A01 ещё нет, `pass` невозможен);
  - `python3 tools/parity/ticks_queue_review.py <report>` → PASS
    (`status=not_implemented; cases=18`);
    `python3 tools/parity/ticks_random_review.py <report>` → PASS
    (`status=not_implemented; cases=15`);
  - регрессии замороженных контрактов: `python3 tools/oracle/fluids_tick_corpus.py`
    → PASS, `python3 tools/oracle/water_tick_corpus.py` → PASS,
    `python3 -m unittest tests.python.test_fluids_tick_corpus
    tests.python.test_water_tick_corpus tests.python.test_water_schedule_corpus`
    → 26 PASS;
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
    Полный `python3 tools/check.py` намеренно не запускался (его выполняет
    координатор при приёмке).
- Что доказано: эталон получен вызовом настоящих `fd.c/fd.a(Z)/fd.n/qy/gk/uu`
  закреплённого клиента на синтетических in-memory byte-array чанках, а не
  переписанной формулой; два независимых JVM-прогона идентичны; JAR и каждый
  class проверены до вызова; Python-checker отвергает неверный JAR/class hash,
  пропуск/лишнюю/переставленную строку, одиночные мутации полей и drift входа;
  strict-группы без Rust-зондов честно `not_implemented` с ненулевым кодом.
- Ограничения: Rust `ticks_queue_probe`/`ticks_random_probe` и A01 не
  реализованы, поэтому сравнение Rust↔native не выполнялось. Порядок обхода
  `HashSet` активных чанков не объявлен контрактом: C01-R использует ровно один
  чанк. Синтетические `uu` 200/201 и временная маршрутизация выборок через
  recorder проверяют только `fd.n`, не поведение реальных блоков; исходный
  реестр восстанавливается после каждого кейса. Снимок очереди/RNG для
  сохранения и NBT принадлежит SAVE-001 и здесь не определялся. Серверный JAR
  отсутствует; всё снято с клиентского JAR. C02 (огонь/грибы) и C03
  (интеграция/приёмка) не входят в эту карточку. Мульти-чанковый порядок,
  потоковая загрузка и полная симуляция мира не покрыты.
- Следующий шаг: A01 реализует `tick_queue.rs`, `random_tick.rs`,
  `random_block_runtime.rs` и зонды `ticks_queue_probe`/`ticks_random_probe` по
  зафиксированному протоколу; затем C03/координатор выполняет
  `python3 tools/parity/run.py ticks-queue --strict`,
  `python3 tools/parity/run.py ticks-random --strict` на общей ревизии.
## MENU-PARITY-001-C01 (M1–M5) — исправленный native-аудит меню, parity-сохранения и захват (эта сессия)

- Задача: `MENU-PARITY-001-C01`, только M1–M5 из
  `docs/tasks/MENU-PARITY-001-CLOSE.md`; ветка `agents/menu-parity-close`,
  worktree `/home/andrew/173st/menu-parity-close`. Модель SubQ Savant 1.4 Free
  (opencode), без делегирования. Чужие worktree/ref и Rust-изменения R1–R9 не
  трогались; C02 (M6–M8) не выполнялся.
- Коммит с кодом/фикстурами/тестами:
  `8be402480a0db311c220ca12f19c052f7d5a1178`
  (`MENU-PARITY-001-C01: fix native menu audit facts, add parity saves and
  capture evidence`). Этот handoff записан следующим коммитом; его SHA
  выводится Git и сообщён координатору.
- Прочитаны полностью `docs/tasks/MENU-PARITY-001.md`,
  `docs/tasks/MENU-PARITY-001-CLOSE.md`, `AGENTS.md`, `docs/workflow.md`,
  `docs/handoffs/codex.md`; байткод `da/mg/lg/rq/ke/qq/kv/sj/nh` проверен
  `javap -p -c` по закреплённому JAR
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
- **M1**: `EXPECTED_LAYOUT` и `tests/fixtures/menu_parity/audit.json` исправлены
  по фактическому байткоду: `da.b` рисует ОДИН quad `(0,0)-(width,height)` с
  цветом `0x404040` и UV `x/32,(y+scroll)/32` (GL_REPEAT, а не «32-px плитки»);
  `lg` рисует overlay списка с tint `0x202020` и UV `x/32,(y+(int)scroll)/32`;
  все позиции — Java int division (`width/2`, `height/4`, ...), а логическая
  мышь — `mouseX*width/displayWidth` (`da.f`), не `physical/scale`; `mg` рисует
  текст слева `width/2-106` в строках `row_y+1/+12/+22` (conversion-строка
  цветом 8421504); Create всегда enabled (`mg.a(int,boolean)` трогает только
  select/rename/delete); row hitbox `width/2±110`,
  `y=mouse_y-top-r+(int)scroll-4`, row=`y/36`. В `EVIDENCE.mg` добавлены
  `bipush 10`, `iconst_2`, `iconst_1`, точный вызов
  `rq.b:(Lsj;Ljava/lang/String;III)V`; в `lg`/`da` — `bipush 92/16`,
  `int 2105376`, `idiv`. Добавлены 8 mutation-тестов (фон, overlay, text_x/y,
  Create, hitbox, f32-половины, mg-evidence); `test_menu_parity_audit` → 11 PASS.
- **M2**: новый `tests/fixtures/menu_parity/parity_saves.json`
  (SHA-256 `ef288d2e22b3e6b96e86c098268dc4fe8bb6f1a610643d5b00f8c00312bc46c9`)
  и генератор `create_parity_saves`/`spawn_region_payloads` в
  `native_menu_capture.py`; `synthetic_saves.json` не изменён. Те же 4 кейса
  (каталог, имя, LastPlayed, SizeOnDisk, RandomSeed, version, corrupt/backup), но
  spawn нормализован на `(8,64,8)`, чтобы окно 5×5 было единым; native-список
  этого поля не отображает и на parity-сохранениях выдаёт тот же закреплённый
  TSV (`menu_save_list_audit.py --save-set parity` → PASS).
  Регионы: 25 spawn-центрированных чанков с валидным Level NBT
  (`xPos/zPos/Blocks/Data/BlockLight/SkyLight/HeightMap/LastUpdate(long)/
  TerrainPopulated`). **Отклонение от буквы плана**: чанк (0,0) лежит на углу
  региона, поэтому окно 5×5 пересекает четыре файла
  (`r.-1.-1.mcr`, `r.-1.0.mcr`, `r.0.-1.mcr`, `r.0.0.mcr`; в `r.0.0.mcr` — 9
  чанков). Один `r.0.0.mcr` с 25 чанками возможен только при spawn-чанке в
  диапазоне 2..29; это записано в фикстуре.
- **M3**: точная команда
  `env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 1400x900x24' python3 tools/oracle/native_menu_capture.py --runtime artifacts/menu-parity-close/parity-runtime --output artifacts/menu-parity-close/parity-frames --save-set parity`
  → **PASS, 22 native кадра**, 0 rejected attempts. Добавлены: `TZ=UTC` и JVM
  `-Duser.language=en -Duser.country=US`; указатель в `(0,0)` перед main;
  hover строки; Return no-op (`frame_unchanged_from_selected=true`); Cancel;
  Escape; bounded double-click/Play сценарий (`--play-timeout 45`) на профиле
  `1024x768-gui2`. Проверка строк по пиксельным band'ам: `[183,149,153]`
  (854×480/GUI1), `[1647,1341,1377]` (1280×720/GUI3), `[732,596,612]`
  (1024×768/GUI2); actual viewport равен профилю во всех трёх. Кадр с
  `Bad file descriptor` в логе или без ожидаемых строк отвергается и
  повторяется (до 3 попыток); в прогоне таких не было.
- **M4**: scale-3 conversion row закрыт как интермиттирующий native/JVM-сбой
  чтения metadata (EBADF), а не правило GUI scale. Сделаны **3 чистых повтора**
  `--profile 1280x720-gui3 --attempts 1`: во всех трёх кадр списка
  `05cfde8b3ce8167f14f14e3496357571702af4406c375ddac18cf8c825c125e4`, 3 строки
  подтверждены, EBADF нет, 5 metadata-файлов совпадают побайтно
  (`MenuConvert/level.dat a215bfc1…`, `MenuCurrent/level.dat 6e11a86f…`,
  `MenuFallback/level.dat c1d573a0…`, `MenuFallback/level.dat_old 3cab55a9…`,
  `MenuInvalid/level.dat c1d573a0…`), регионы `8a182955…/b9c31c5d…/3162f6ea…/
  739919db…`. Правило: эталон = захват со всеми 3 строками и без EBADF;
  2-строчный кадр rejected. Ранее предоставленное доказательство (кадры
  745d/9f85 с 2 строками против 7811/1949 с 3 при тех же 5 SHA-256; в старом
  `1280x720-gui3.log` `java.io.IOException: Bad file descriptor` в стеке
  `as.a → tq.b → hi.b → rq.l`) не перечитывалось из чужого worktree.
- **M5**: недоступные сохранения — native UI-эквивалента нет (`hi.b`
  отбрасывает невалидные каталоги). Это явно закреплено в audit-фикстуре
  (`LIMITATIONS`, mutation-тест) и в manifest (`unavailable_save_case`);
  Rust safety-state проверяется отдельным Rust-тестом
  `crates/beta-viewer/tests/menu_parity_saves.rs`, не выдаётся за native parity.
- Точные команды и результаты:
  - `python3 tools/oracle/menu_parity_audit.py` → PASS;
  - `python3 tools/oracle/menu_save_list_audit.py` → PASS;
  - `python3 tools/oracle/menu_save_list_audit.py --save-set parity` → PASS
    (тот же закреплённый native TSV);
  - `python3 -m unittest tests.python.test_menu_parity_audit tests.python.test_menu_save_list_audit -v`
    → **17 PASS**; вместе с `tests.python.test_menu_parity_saves` → **22 PASS**;
  - `MENU_PARITY_SAVES=$PWD/artifacts/menu-parity-close/parity-runtime/home/.minecraft/saves cargo test --locked --offline -p beta-viewer --test menu_parity_saves`
    → **2 passed** (MenuConvert/MenuCurrent launchable с 4 регионами; MenuInvalid
    и мир без region отклоняются как Rust safety-state);
  - `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
  - Полный `python3 tools/check.py` намеренно не запускался (по инструкции).
- Ограничения: MenuFallback в текущем Rust не launchable, пока не реализован
  R4b (`level.dat_old` fallback); после R4b тест ожидает его строку. Play-сценарий
  доказывает активацию double-click (кадр отличается от списка), но полную
  загрузку мира не утверждает. M4-доказательство старое перечитано не из
  чужого worktree; EBADF в этой сессии не воспроизвёлся. Pixel parity, C02 и
  R1–R9 остаются вне этой карточки.
- Следующий шаг: координатору принять
  `8be402480a0db311c220ca12f19c052f7d5a1178` и handoff-коммит, затем agy
  выполняет R1–R9 в своём worktree; C02 (M6–M8) запускается после Rust-фиксов.

## ENTITIES-001-C01 — нативный oracle мобов/сущностей и строгий corpus (эта сессия)

- Задача: `ENTITIES-001-C01`; ветка `agents/entities-c01`, worktree
  `/home/andrew/173st/entities-c01`. Модель Hy4 flash Free (opencode), без
  делегирования. Родительская ревизия `dca2852b77aa3ee48e1dd836d8b7a22a13f36d60`.
  Итоговый SHA коммита с этим разделом выводится Git и сообщается координатору
  в итоговом отчёте (в файл SHA не вписывается во избежание самоссылки).
- Прочитаны полностью `docs/tasks/ENTITIES-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`;
  сигнатуры и bytecode проверены `javap -p -c` по classes из закреплённого JAR.
- Файлы: `tools/oracle/src/EntityMobOracle.java`,
  `tools/oracle/entities_corpus.py`, `tests/fixtures/entities/{native.tsv,audit.json,provenance.md}`,
  `tools/parity/entities_run.py`, `tools/parity/entities_review.py`,
  `tests/python/test_entities_corpus.py`, аддитивные правки `tools/parity/run.py`
  (группа `entities`) и `tools/parity/verify_report.py` (dispatch),
  этот handoff. `crates/*`, A01, чужие fixture/oracle/status-файлы не трогались.
- JAR SHA до и после каждого прогона: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
  В provenance зафиксированы 17 хешей `.class` (`sn,ls,gs,ii,bg,gz,jc,fw,dh,d,hl,ju,cy,fd,eq,iz,nu`),
  CodeSource каждого класса и 16 точных javap-сигнатур вызываемых методов.
- Реальные нативные вызовы: `jc.a(String,fd)` (с сверкой `jc.a(sn)`/`jc.b(sn)`),
  `ls.a(sn,int)`, `ls.b(sn)` → `ls.q()` → `b(int,int)`/`a(iz,float)`,
  `ii.E()`, `gz.g_()`, `gz.o()` (включая `ii.f_()`, `gz.a(sn,float)`),
  `fw.a(sn,sn,float)` и `fw.a(sn,int,int,int,float)`, `cy.n_()`. Экземпляры —
  `Unsafe.allocateInstance` подклассов `uz/gb/wh/dl/gs` с переопределёнными
  сайд-эффектами; синтетический `fd` даёт детерминированные block/material/
  collision/coordinate ответы. RNG: `sn.bs` и `fd.r = new Random(seed)` через
  reflection. Ветвей `Math.random()` нет (источник задан, расстояние > 0.01);
  это записано в audit. GUI/LWJGL, пользовательский мир и server JAR не используются.
- TSV: 24 registry-строки + по 7 строк на кейс в лексикографическом порядке
  `(mobName, seed, tick, input)` = **64 кейса / 472 строки данных / 498 строк файла**;
  raw double — 16 hex через `Double.doubleToRawLongBits`. Два независимых
  JVM-запуска дали байтово идентичные stdout и audit.
- SHA-256 фикстур: `native.tsv` `7ef554a840e1a014b9ad82ac94f9c8fdb6c350a075a94f7de427554616afa47a`,
  `audit.json` `ce52d6640168ebabc9b12bdae37a0467259922dc081956dcb12978302b31a025`,
  `provenance.md` `f58db8d556620121b9e1c32687b5dc7abea243c58d408433406beaeb015971fb`;
  источник `EntityMobOracle.java` `614b832c3844dcbf1cd64f2daca3468f330cde64ec8c4beeb4e28c606c74fda6`.
- Точные команды и результаты: `javac --release 8 -encoding UTF-8 -cp <jar> -d <build>
  tools/oracle/src/EntityMobOracle.java` → PASS;
  `python3 tools/oracle/entities_corpus.py --live --write` → PASS (выполнено один раз);
  `python3 tools/oracle/entities_corpus.py` → PASS;
  `python3 tools/oracle/entities_corpus.py --live` → PASS;
  `python3 -m unittest tests.python.test_entities_corpus -v` → **7 PASS**
  (пины, 64/472 форма, неверный JAR, изменённый class hash, отсутствующие/лишние/
  переставленные/мутированные строки, отказ точного сравнения, not_implemented);
  `python3 tools/parity/run.py entities --strict` → **not_implemented, код 1**
  (Rust `entities_probe` отсутствует; нативный oracle выполнен дважды);
  `python3 tools/parity/verify_report.py artifacts/parity/entities/run-<id>/report.json --protocol`
  → PASS (живые guard’ы: неверный JAR, изменённый class, бит/id/порядок/событие);
  регрессия 59 unittest (items/block/java/light/movement runner + crafting + entities)
  → PASS (2 opt-in skip); `cargo fmt --all -- --check` → PASS; `git diff --check` → PASS.
  Полный `python3 tools/check.py` намеренно не запускался — его делает координатор.
- Что доказано: эталон — настоящий байткод закреплённого клиента, а не формула;
  хеш JAR и происхождение каждого класса проверены до вызова; порядок реестра,
  урон/cooldown, дробы, wander, target/attack, A*-путь и спавнер получены
  вызовами реальных методов; воспроизводимость подтверждена двумя прогонами;
  любая мутация фикстуры или пинов ломает проверку, а отсутствие Rust-зонда
  никогда не даёт `pass`.
- Ограничения: только синтетическая сетка 16×4×16 и узкий набор типов
  (`Zombie/Creeper/Pig/Sheep`); нет полного игрового цикла, natural spawning,
  рендера,breeding, GoalSelector, Owner/leash/variants, воды/огня/звука,
  серверного JAR. Report хранит абсолютные realpath локального JAR — переносимость
  в иную структуру каталогов не проверялась. Строгий parity ожидает A01-зонд
  `crates/beta-core/examples/entities_probe.rs`; до его появления статус
  `not_implemented` и ненулевой код — это корректный результат, а не ошибка oracle.
- Следующий шаг: координатору принять этот коммит, передать зафиксированный
  контракт A01 и после коммита agy выполнить C02:
  `python3 tools/parity/run.py entities --strict`,
  `python3 tools/parity/verify_report.py artifacts/parity/entities/run-*/report.json --protocol`
  и `python3 tools/check.py`.
## CRAFTS-001-C02 — строгий parity-runner и доказательства приёмки (эта сессия)

- Задача: `CRAFTS-001-C02`; ветка `agents/crafts-c02`, worktree
  `/home/andrew/173st/crafts-c02`. Модель Hy4 flash Free (opencode), без
  делегирования. Чужие worktree, ref и статус-JSON не трогались.
- Принятые prerequisites: `CRAFTS-001-C01` (`8a499b9`, нативный oracle) и
  `CRAFTS-001-A01` (`d205702`, 151 рецепт + зонд). Родительская ревизия этой
  работы — `d20570210730ebc6f7ead03d960605c189856578`. **SHA коммита C02:
  `8812c0686b2654a326c87c50153560a4c0ca0a5f`**
  (`CRAFTS-001-C02: strict crafting registry parity runner and retained-evidence
  review`); все итоговые проверки выполнены на этой чистой ревизии.
- Прочитаны полностью `docs/tasks/CRAFTS-001.md`, `docs/parity-testing.md`,
  `AGENTS.md`, `docs/handoffs/codex.md`, `docs/handoffs/agy.md`, а также
  `tools/oracle/crafting_registry_check.py`,
  `tools/oracle/src/RecipeRegistryOracle.java`,
  `crates/beta-core/examples/crafting_registry_probe.rs`,
  `tests/fixtures/crafting_registry/*` и существующие группы
  `tools/parity/color_run.py`/`color_review.py`/`items_run.py`/`items_review.py`.
- Изменённые файлы (только владение C02): `tools/parity/crafting_run.py`
  (новый), `tools/parity/crafting_review.py` (новый), аддитивная группа
  `crafting` в `tools/parity/run.py`, `tests/python/test_crafting_runner.py`
  (новый), `tests/fixtures/crafting_registry/input.tsv` (байтовая копия
  `native.tsv`, SHA `fd43f114…c47c49`), этот handoff. Java-оракул,
  Rust-реализация, зонд, `native.tsv`, `limits.tsv`, `audit.json`,
  `provenance.md`, `docs/tasks/status/*` не изменялись.
- Реализация runner'а: runner вызывает **обе стороны по-настоящему**:
  1. `python3 tools/oracle/crafting_registry_check.py` — компилирует Java 8
     адаптер, делает два независимых нативных capture через `hk.a()/hk.b()`,
     сверяет их побайтово, проверяет SHA JAR и всех десяти class code source,
     заново подтверждает замороженный `native.tsv`;
  2. `cargo run --locked --offline -p beta-core --example crafting_registry_probe`
     с тем же `input.tsv` на stdin (два прогона для проверки
     детерминированности) — 683 самописывающихся case + 2 header, всего 685 строк.
  Сравнение строгое и упорядоченное: 151 строка `positive` сопоставляется с
  151 нативной записью по индексу, поля `result_id/result_count/result_damage`
  обязаны совпадать дословно; дополнительно проверяются канонический порядок
  recipe/variant, SHA в шапке, формат всех 683 строк и согласие `count_one`/
  `wildcard_alt` со своим `positive`. Допусков, нормализации и подмножеств нет.
- Отчёт сохраняется в `artifacts/parity/crafting/run-*/report.json` (не в Git) и
  содержит `schema_version`, suite/scenario/scope, статус и причину,
  `reference_side/version/jar_sha256`, runtime-версии, platform/toolchain,
  `adapter_sha256`, `class_sha256` (10 классов), `probe_sha256`,
  `rust_binary_sha256`, `rust_revision`/`rust_dirty`, `source_hashes` до/после,
  `input_sha256`, `fixture_sha256`, `comparison_policy`, `fixture_origin`,
  `case_count=151`, `probe_case_count=683`, `mismatch_count`,
  `first_mismatch`, `variant_disagreement_count`, `duration_ms`,
  `reference_output_sha256`, `rust_output_sha256`, `rust_repeat_output_sha256`,
  все `processes` с командами/кодами/таймаутами/хешами логов и `log_paths`.
  --strict возвращает ненулевой код для `fail`, `error`, `not_implemented` и
  `skip`; `pass` возможен только при реальном выполнении обеих сторон.
- `crafting_review.py` проверяет сохранённый отчёт: схему, обязательные
  процессы, команды/cwd/коды, хеши логов, JAR/class/adapter/probe/fixture/input
  хеши, детерминированность Rust-вывода, сходимость source snapshot и
  повторный вызов компаратора. `--mutations` отклоняет шесть синтетических
  мутаций: изменённое поле результата, переставленную строку, отсутствующую
  строку, лишнюю строку, неверный хеш и удалённый процесс.
- Точные команды и результаты на чистой ревизии `8812c06`:
  - `python3 tools/parity/run.py list` → exit 0, группа `crafting` видна;
  - `python3 tools/oracle/crafting_registry_check.py` → exit 0, PASS: 151
    рецепт (120 `is` / 31 `tt`), два одинаковых capture, native SHA
    `fd43f11455c9d138fc7dadc9595485bd1fc0341ae4aae4aef87888ccf4c47c49`, limits
    SHA `8af15e37057f13cb965798e2d10d5056ed6cb2c9137d16a4b3516977c09c3b63`;
  - `python3 tools/parity/run.py crafting --strict` → exit 0, **pass**,
    причина `all 151 native recipe results match the Rust probe exactly`,
    `case_count=151`, `probe_case_count=683`, `mismatch_count=0`, `duration_ms≈5194`;
  - `python3 tools/parity/crafting_review.py artifacts/parity/crafting/run-_iiar980/report.json --mutations`
    → exit 0, `PASS: saved crafting evidence; mutations rejected=6; cases=151; mismatches=0`;
  - `python3 -m unittest tests.python.test_crafting_runner -v` → exit 0,
    **8 PASS**, 0 failures;
  - `cargo test --locked --offline -p beta-core` → exit 0, все lib/integration/
    doc-тесты PASS (включая 226 lib-тестов A01);
  - `git diff --check` → exit 0;
  - `python3 tools/check.py` → exit 1: 362 теста, 20 skip, **1 failure и 7 errors —
    все из набора `test_light_replay*` (LIGHT-UPDATE-002)** из-за отсутствия в
    этом свежем worktree игнорируемых артефактов `artifacts/light-replay/`
    (`FileNotFoundError`, `pinned native replay capture is missing`). К
    CRAFTS-001 отношения не имеют, не исправлялись и не маскировались; все новые
    crafting-тесты в этом прогоне прошли. Rust fmt/check/clippy в check.py до
    Python-ошибки не дошли, поэтому отдельно не заявлены.
- Итоговый отчёт: `artifacts/parity/crafting/run-_iiar980/report.json`
  (в Git не коммитится, путь зафиксирован в этом handoff). `rust_dirty=false`,
  `rust_revision=8812c0686b2654a326c87c50153560a4c0ca0a5f`.
- Хеши: JAR `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`;
  `native.tsv`/`input.tsv`/reference output
  `fd43f11455c9d138fc7dadc9595485bd1fc0341ae4aae4aef87888ccf4c47c49`;
  Rust probe stdout (оба прогона)
  `81c51849e0f26d8c6b823895ef2df65bf7b8658d49ac5ee410deeae59670ef9b`;
  probe source `crates/beta-core/examples/crafting_registry_probe.rs`
  `8d7de95514295ed7ea5e99fa17a5f20729b1bac0b53e4fe7b128bb44ef777a2b`;
  probe binary `5c590b5bfed20182fa90cd32abf1b04244cf51cc6e4e63a3c81ec6689cd60c99`;
  10 class SHA и Java adapter SHA записаны в отчёте и совпадают с
  `tests/fixtures/crafting_registry/audit.json`.
- Что доказано: Java и Rust действительно выполнялись в одном прогоне; два
  нативных capture байтово совпали; все 151 нативных результатов рецептов
  совпадают с Rust зондом дословно и в порядке; 683 строки зонда
  детерминированы; любая из шести мутаций доказательства отклоняется.
- Ограничения: сравнение покрывает только таблицу рецептов и её lookup на
  зафиксированном TSV; 683 строки near-miss проверяются как Rust-семантика
  (канонический порядок и согласие вариантов), а не как отдельный Java-запрос —
  отдельного Java-адаптера для 683 сеток в C01 нет и он не мог быть добавлен
  без нарушения владения файлами. Нет плавки/топлива, прочности, голода, GUI
  pixel parity, world/save записей. Live-сравнение привязано к закреплённому
  клиентскому JAR и нативному реестру `hk/is/tt/iz`; это не проверка полного
  игрового процесса. `python3 tools/check.py` в этой worktree завершился exit 1 только
  из-за восьми artifact-dependent тестов LIGHT-UPDATE-002 без артефактов
  `artifacts/light-replay/`; это не исправлялось и не маскировалось.
- Следующий шаг: координатору (C03) принять `8812c0686b2654a326c87c50153560a4c0ca0a5f`,
  выполнить интеграцию C01+A01+A02+C02 в `main` и повторить приёмку на общей
  ревизии (в том числе `python3 tools/parity/run.py crafting --strict` и
  `python3 tools/check.py` с наличными артефактами); обновлять progress/estimate
  только после принятой интеграции.

## CRAFTS-001-C01 — нативный reflective oracle полного реестра рецептов (эта сессия)

- Задача: `CRAFTS-001-C01`; ветка `agents/crafts-c01-oracle`, worktree
  `/home/andrew/173st/crafts-c01-oracle`. Модель Hy4 flash Free (opencode),
  без делегирования. Итоговая ревизия — коммит, содержащий этот раздел;
  точный SHA выводится Git после коммита и сообщён координатору в отчёте.
- Прочитаны полностью `docs/tasks/CRAFTS-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`;
  для стиля — `tools/oracle/light_material_audit.py`,
  `tests/python/test_light_replay*.py` и существующие Java-адаптеры.
- Файлы: `tools/oracle/src/RecipeRegistryOracle.java`,
  `tools/oracle/crafting_registry_check.py`,
  `tests/python/test_crafting_registry.py`,
  `tests/fixtures/crafting_registry/{native.tsv,limits.tsv,audit.json,provenance.md}`,
  раздел в `tools/oracle/README.md`, этот handoff. `crates/*`, runner parity,
  чужие fixture и oracle не изменялись; `docs/tasks/status/codex.json`
  не обновлялся: записи `CRAFTS-001` там не было, выдумывать её нельзя.
- Нативный адаптер компилируется с `--release 8` (Java 8), проверяет SHA JAR
  `af1fa04b…` и code source всех десяти классов `hk,is,tt,dt,ky,mq,iz,aa,wl,uu`,
  гасит stdout `Class.forName("uu")` и `hk.<clinit>`, перечисляет рецепты через
  `hk.a().b()` со сверкой поля `hk.b`, читает `is.b/c/d/e` и `tt.a/b`,
  проверяет порядок нативным компаратором `ky.a(dt,dt)`. `iz.c/a/i()` дают
  id/count/damage, `-1` и неединичные count сохраняются дословно. Режим
  `--limits` запрашивает у натива `iz.c()` (count limit) и `iz.j()`
  (damage limit) для каждого из 143 ID рецептов; ничего не угадано.
- Результат: **151 рецепт** (120 `is`, 31 `tt`), 143 distinct item ID,
  642 ингредиента, 204 wildcards. SHA-256: `native.tsv`
  `fd43f11455c9d138fc7dadc9595485bd1fc0341ae4aae4aef87888ccf4c47c49`,
  `limits.tsv` `8af15e37057f13cb965798e2d10d5056ed6cb2c9137d16a4b3516977c09c3b63`,
  `audit.json` `78f62e80be6d6296ce89862b6322d3d6826bb64988dd8830059bd22ed94965af`,
  `provenance.md` `37655ad0289a6ddd1269452e3d53f6483ae4b465263edd7113fe3f43dedf6ddf`,
  источник `RecipeRegistryOracle.java`
  `aed616a811422747322408b1cd6786dccc84ee982b8b0bc2fabd119a32eee76f`.
  Два независимых прогона байтово идентичны по stdout и по audit в stderr.
- Точные команды: `python3 tools/oracle/crafting_registry_check.py --write`
  (выполнено **один раз**) → PASS; повторный
  `python3 tools/oracle/crafting_registry_check.py` → PASS, оба хеша выше;
  `python3 -m unittest tests.python.test_crafting_registry -v` → 8 PASS
  (пины, форма 151/120/31 и 143 ID, отклонение отсутствующих/лишних/
  переставленных/мутированных строк, неверный JAR, ошибка процесса, мутация
  limits, обязательный `--write` и отказ `--write` при неверном JAR);
  `javac --release 8 …` → PASS; `cargo fmt --all -- --check` → PASS;
  `git diff --check` → PASS. `python3 tools/check.py` намеренно не запускался:
  полную проверку делает координатор на приёмке.
- Что доказано: Эталон — настоящий оригинальный Java-код из закреплённого JAR,
  а не формула из Rust; хеш JAR и происхождение каждого класса проверены до
  вызова, порядок реестра подтверждён нативным `ky`, фикс воспроизводим двумя
  одинаковыми прогонами, а любые изменения fixture/пинов/лимитов ломают check.
  Контракт TSV зафиксирован до начала A01/A02.
- Ограничения: только таблица рецептов; нет плавки/топлива, прочности,
  голода, времени consumption, GUI pixel parity и работы с миром/сохранениями.
  `--limits` сообщает нативные `iz.c()`/`iz.j()`, а не полную модель предметов.
  В `audit.json` code sources записаны абсолютными realpath локального JAR —
  переносимость в иную структуру каталогов не проверялась. Rust и parity runner
  в этой карточке не создавались; parity `crafting --strict` ещё не запускался.
- Следующий шаг: координатору принять этот коммит, передать зафиксированный
  контракт A01/A02 и после их коммитов выполнить C02:
  `python3 tools/parity/run.py crafting --strict` и `python3 tools/check.py`.
## WORLDGEN-001-C01 — нативный оракул террейна, корпус и строгий runner (эта сессия)

- Задача: `WORLDGEN-001-C01`; ветка `agents/worldgen-c01`, worktree
  `/home/andrew/173st/worldgen-c01`. Родительский коммит: `90ffda57870a2235bbf260e56240a10b83a2c647`.
  SHA коммита с этой карточкой: `5ca76cbfd1037d3f159a4c5c8fd28ccd8fa3ea7a`
  (следующий коммит только записывает этот SHA в handoff). Модель Hy4 flash
  Free (opencode), без делегирования.
- Прочитаны полностью `docs/tasks/WORLDGEN-001.md`, `AGENTS.md`,
  `docs/workflow.md`, `docs/parity-testing.md`, `docs/handoffs/codex.md`;
  проверены pwd, ветка, чистое дерево и свободная отметка сессии.
- Реализован `tools/oracle/src/WorldGenOracle.java` (Java 8 source/API,
  `javac --release 8`): JAR/class SHA и `CodeSource` guards для 22 нативных
  классов, только reflection-вызовы, Unsafe-подкласс `fd` с override `s()/a()`,
  `cl`-stub и `fd.v = stub` (никогда `yf`). Конвейер: `xa.a(0)→rh`, `ei(0,"memory")`,
  `xv(fd)`, `yf(fd,seed)`, `xv.a(kd[]/double[])`, `Random.setSeed(cx*341873128712
  + cz*132897987541)`, два прохода `yf.a`, `fv.a` через `sq`, `lm(fd,byte[],…)`
  и `lm.c()`. Формулы шума в Java не портированы, сохранения не читаются.
  stdout перехвачен во время инициализации нативного реестра (28 байт bootstrap
  ушли только в audit); в stdout — только полный TSV после успешного разбора.
- Формат зафиксирован в `tests/fixtures/worldgen/provenance.md`: вход
  `id seed cx cz`; выход — 12-колоночная строка чанка (ID, упакованные metadata
  nibbles, height, biome IDs, raw f64 temp/rain/mix, capture SHA) плюс пять
  `noise`-строк с raw битами октав `yf.g/h/d/e/f`. Audit на stderr содержит
  `WORLDGEN_ARRAY_SHA` для всех 12 массивов, 256 `kd.n` на случай и итоговую
  строку `WORLDGEN_NATIVE_AUDIT` со счётчиками вызовов, `world_constructors=0`,
  `save_access=false`.
- Один раз выполнено `python3 tools/oracle/worldgen_corpus.py --write`: два
  независимых JVM-запуска побайтово совпали. **30 кейсов** (6 seed × 5 чанков),
  180 выходных строк. Хеши: `input.tsv`
  `4de7362f783e46784d133458b46fa085dee8caca4674bd86a7fe5762f631cdc1`,
  `native.tsv`/`native-repeat.tsv`
  `a6a5826901f3223e01b2ff3daabdc13151394bb7c7487595c7ad25bb291625c0`
  (3 999 420 байт), `native.audit`/`native-repeat.audit`
  `2647f9a616bb7a586848c6c8312ea9132b8384e689ea61357ee7b94a97198b9c`,
  `summary.json` `1157bf6d092b75814d02538b3d101fa198d033dfc0b7140281426046340535a4`.
- Точные команды и результаты в этой worktree:
  - `python3 tools/oracle/worldgen_corpus.py --write` → PASS, cases=30,
    native_sha256=a6a58269…;
  - `python3 tools/oracle/worldgen_check.py` → PASS, cases=30;
  - `python3 tools/oracle/worldgen_corpus.py --live` → PASS (живой захват равен фикстуре);
  - `BETA_LIVE_WORLDGEN=1 python3 -m unittest tests.python.test_worldgen_corpus -v`
    → 9 PASS (2 live-теста: два JVM-запуска и отказ на неверном JAR/поздней
    некорректной строке без stdout);
  - `python3 -m unittest tests.python.test_worldgen_corpus -v` → 7 PASS,
    2 opt-in skip;
  - `python3 tools/parity/worldgen_run.py --input tests/fixtures/worldgen/input.tsv --strict`
    → `not_implemented`, exit 1 (probe Rust отсутствует, нативный прогон
    выполнен дважды, `reference_output_sha256` совпал с фикстурой);
  - `python3 tools/parity/run.py worldgen --strict` → `not_implemented`, exit 1;
  - `python3 tools/parity/run.py list` → группа `worldgen` видна;
  - `python3 -m unittest tests.python.test_color_corpus tests.python.test_color_runner`
    → 11 PASS / 4 skip (аддитивные правки `run.py`/`verify_report.py` ничего не сломали);
  - `git diff --check` → PASS.
- Добавлены `tools/parity/worldgen_run.py` (строгий runner: точный упорядоченный
  TSV, raw IEEE-биты, проверки тайм-аута/неверного JAR/битых и лишних строк,
  сохранение хешей входа, источника, адаптера, JAR и отчёта), `worldgen_review.py`
  (проверка сохранённых доказательств и мутаций), ветка `verify_report.py` и
  группа `worldgen` в `tools/parity/run.py`. При отсутствии `worldgen_probe`
  статус честно `not_implemented` и strict завершается ненулевым кодом; `pass`
  невозможен без настоящего Rust-вывода.
- Ограничения: нет ни Rust `worldgen_probe`, ни доказательства совпадения с Rust —
  C01 фиксирует только native expectation и протокол. Population, руды, деревья,
  структуры, сущности, сохранение и viewer в эту карточку не входят. Серверный
  JAR отсутствует; эталон — только закреплённый клиентский JAR. Локально доступен
  JDK 17, поэтому компиляция велась с `--release 8` (исходный код и API — Java 8),
  а не на отдельном Java 8 runtime. Сохранённый TSV ~3.8 MiB на копию, что ниже
  лимита карточки 8 MiB на файл. В Git нет JAR, декомпиляции или молодых миров.
- Следующий шаг: A01 реализует `crates/beta-core/examples/worldgen_probe.rs` по
  этому формату, затем C02/C03 берут точный SHA и повторяют strict-прогон;
  POPULATE-001 начинается только после принятого WORLDGEN-001-C03.
## FLUIDS-001-C01 — нативный оракул жидкостей, корпус и строгий runner (эта сессия)

- Задача: `FLUIDS-001-C01`; ветка `agents/fluids-c01`, worktree `/home/andrew/173st/fluids-c01`.
  Модель Hy4 flash Free (opencode). Делегирования не было; чужие worktree и refs не трогались.
- Коммит с кодом/фикстурами: `205c0afac1aea3f88d067bf5a3a049ec30e71161`
  (`FLUIDS-001-C01: native water/lava tick oracle, pinned corpus and strict runner`).
  Текущий handoff с точным SHA зафиксирован следующим коммитом.
- Файлы: `tools/oracle/src/FluidsTickOracle.java` (Java 8, компилируется с
  `javac --release 8`), `tools/oracle/fluids_tick_corpus.py`,
  `tests/fixtures/fluids_tick/{input.tsv,native.tsv,audit.json}`,
  `tests/python/test_fluids_tick_corpus.py`, `tools/parity/fluids_tick_run.py`,
  `tools/parity/fluids_tick_review.py`, добавлена группа `fluids-tick` в
  `tools/parity/run.py` (только аддитивно), этот handoff.
- JAR закреплён: SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
  Class SHA: `uu=caeaf354…0845`, `om=189fe9f8…fb2`, `nx=0a2191ee…d213`,
  `rp=659aba3f…bec6`, `fd=b91d4726…a4100`, `qy=500a13a8…0c83`,
  `lm=ce93bdff…3aa2`. Header фиксирует точный набор полей; class source проверен
  через `getProtectionDomain().getCodeSource()`.
- Нативные вызовы: `om.a(fd,int,int,int,Random)`, `nx.b(fd,int,int,int,int)`,
  `nx.a(fd,int,int,int,Random)`, `fd.c(int,int,int,int,int)`, `fd.i(int,int,int,int)`,
  `fd.a(boolean)`; запись через `fd.a(int,int,int,int,int)`. Прямые вызовы — только
  перечисленные карточкой методы. RNG: `new Random(fixedSeed)` с наблюдением
  каждого draw через подкласс `Random`; `fd.r` и `fd.g` выставляются рефлексом.
  `TrackedWorld` перехватывает edit/schedule/neighbor/light/lightupdate, а
  синтетический `wt/bf` — запросы загрузки чанков. Диск/сохранение/генератор/GL
  не используются; только byte-array `lm`.
- Матрица: **45 сцен** — вода 20, лава 12, очереди 8, границы 5; **47 шагов**
  с полным состоянием по 100 клеток и **1196** упорядоченных событий. Покрыты
  still/flowing/meta 0/1/4/8, decay 2/3/7/9/15, downward, basin, ties, два
  источника и контролы, два тика; лава meta 0/1/4/8/decay, downward, overworld
  delay 30 против nether delay 10, random-tick still-lava; очереди
  placement/adjacent-solid/support-removal/дубликаты/earlier/later/same/batch;
  границы unloaded-neighbor/edge-flow/load-notification/отрицательные
  координаты/y-limit. `rp.e()` = 5 (вода) и 30 (лава), `ln.g`/`ln.h` сверены.
- Точные команды и результаты:
  - `MINECRAFT_BETA_173_JAR=/home/andrew/173st/.local/minecraft/client-b1.7.3.jar python3 tools/oracle/fluids_tick_corpus.py --live --write` → PASS: два независимых JVM-запуска байтово равны, `case_count=45`, `state_count=47`, `events=1196`, `oracle_source_sha256=4b5ff37068632281cb1ce9e84f72317eb02cb4db6d2a562e5b6bfb240752bb64`.
  - `python3 tools/oracle/fluids_tick_corpus.py` → PASS (saved audit).
  - `python3 tools/oracle/fluids_tick_corpus.py --live` → PASS, свежие capture равны закреплённому фикстуре.
  - `python3 -m unittest tests.python.test_fluids_tick_corpus -v` → **12 PASS**.
  - `python3 tools/parity/run.py fluids-tick --strict` → `not_implemented`, exit 1
    (Rust `fluids_tick_probe.rs` отсутствует; сравнение не выполнялось).
    Отчёт `artifacts/parity/fluids-tick/run-16o0kr7x/report.json`;
    `python3 tools/parity/fluids_tick_review.py <report>` → PASS.
  - `python3 -m unittest tests.python.test_water_tick_corpus tests.python.test_water_tick_runner tests.python.test_water_schedule_corpus tests.python.test_water_schedule_runner` → 22 PASS; `python3 tools/oracle/water_tick_corpus.py` → PASS. Прежние water-фикстуры/оракулы не изменялись.
  - `javac --release 8 -cp <jar> -d <classes> tools/oracle/src/FluidsTickOracle.java` → PASS; два JVM-прогона имеют SHA-256 `0e20ae5f01a35b9e6cb3033e9674ba44b2c7b8180680d9db2368ad78e05f0165`.
  - `python3 -m py_compile ...` и `git diff --check` → PASS. Полный `tools/check.py` не запускался (его выполняет координатор при приёмке).
- Хеши фикстур: `input.tsv` `098336336113c6ae584f82344a02671315566db4b5d08157aef9fce7574905f2`,
  `native.tsv` `0e20ae5f01a35b9e6cb3033e9674ba44b2c7b8180680d9db2368ad78e05f0165`,
  `audit.json` `9b331cfcfc371496def13f38db695aa9134d49eb243d00d64efde7278e3cecce`.
- Доказано: настоящие нативные fluid-тики вызвали original `om/nx/fd` на синтетических
  byte-array чанках; два независимых JVM-прогона байтово идентичны; Python-checker
  отвергает неверный JAR/class hash, изменение magic/setup/registry, пропуск,
  перестановку и мутацию строк/задержек; strict-группа честно возвращает
  `not_implemented` и ненулевой код, а не pass.
- Ограничения: Rust probe и A01/A02 не реализованы; C02-приёмка не выполнялась.
  "Unloaded" в граничных сценах выражен events запросов загрузки синтетического
  провайдера, а не состоянием чанка из сохранения; полный цикл `fd.n()` и
  произвольная геометрия не охвачены. Random-tick зафиксирован как последовательность
  draw фиксированного RNG, не как мировая симуляция. Lava-геометрия/drop и viewer
  вне карточки. Визуальная/pixel проверка не заявлена.
- Следующий шаг: A01 реализует `beta_core::fluids` и
  `crates/beta-core/examples/fluids_tick_probe.rs` по замороженному протоколу
  `fluids_tick_run.py` (cell/queue/run/direct → result/events/queue_after/state/rng),
  затем C02 и интеграция координатором.

## LIGHT-UPDATE-002-C01 — парные кадры original/Rust в игровом мире (эта сессия)

- Задача: `LIGHT-UPDATE-002-C01`; коммит с изменениями: `58a260d` (родитель
  `278b7b1`), ветка `codex/verification`. Продолжение по
  `docs/agent-prompts/codex-continuation.md`; модель Hy4 flash Free (opencode).
  Для read-only разведки нативного харнесса по явному разрешению пользователя
  был запущен отдельный агент; он не менял репозиторий и не делал коммитов.
- Прочитаны `AGENTS.md`, `docs/agent-readme.md`, `docs/workflow.md`,
  `docs/project-requirements.md`, `docs/parity-testing.md`, `docs/progress.md`,
  `docs/completion-estimate.md`, `docs/tasks/CODEX.md`, очередь и карточка.
  Ветка, worktree, сессия `codex` и чистое дерево проверены в начале.
- **Реальная capability**: `crates/beta-viewer/src/saved_player.rs` теперь читает
  `Player.Rotation` (два float: yaw, pitch) и `main.rs` применяет их к контроллеру
  и камере при загрузке сохранения. Раньше мир всегда открывался с yaw/pitch=0.
  Нативный bytecode `sn.e` подтверждает порядок: элемент 0 → aS (yaw),
  элемент 1 → aT (pitch). Невалидные/non-finite значения и |pitch|>90 отклоняются.
  2 теста PASS. В общую оценку процент не зачислен: изменение не интегрировано
  в `main`, а правила разрешают повышение только при принятой интеграции.
- Разведка показала, что Java-агент для позы не нужен: оригинальный клиент сам
  читает `Player.Pos`/`Player.Rotation` из `level.dat`. Поэтому
  `tools/oracle/light_replay_pose_check.py` в disposable-копиях фиксирует одинаковую
  позу `Pos=[-8.5,66.62,-4.5]`, `Rotation=[0,0]`; оба `level.dat` получили SHA-256
  `bebd04703fc1929f4d8fc3759db6d1d384bdc67e7654e8493e6e0d43f1719dbe`.
  Диагностика вьюера подтвердила `position=[-8.5,65,-4.5]`, `saved_rotation=[0,0]`.
- `tools/oracle/native_world_frame_capture.py` — новый харнесс, который повторно
  использует закреплённый Java 8/LWJGL-стек из `native_menu_capture.py`, кладёт
  настоящий save в `<user.home>/.minecraft/saves/light-replay-frame/{level.dat,region/}`
  и делает проверенные клики Singleplayer (427,178) → первая строка (427,226) →
  Play (348,438). Заголовок окна оригинала не меняется, поэтому готовность кадра
  определяется по разности изображений; process завершается в `finally`.
  Под отдельным Xvfb получены настоящие in-world кадры: pre
  `bafa48c5d8db1d18d1f6c58c02cc84472651f53da17e2b1543deacc210b4a369` (mean 0.326)
  и post `2e3cb290a51f414e5551caad87ca318623ae3e16557b89d38e6ec6c85c50f0af`
  (mean 0.339). На кадре видны поставленные каменные блоки.
- `tools/oracle/light_replay_pair_check.py` связывает четыре кадра (original/Rust,
  до/после) с SHA клиентского JAR, replay-захвата, `level.dat` и регионов в
  `artifacts/light-replay/pair-report.json`. В отчёте прямо записано, что это
  **не pixel-parity**: ракурсы двух клиентов не совпадают пиксель-в-пиксель,
  пользовательская камера не зафиксирована, HUD/рука/original-toast не сравниваются.
- Ни на одном из снятых кадров чёрной области нет; дефект пользователя с его
  камеры не воспроизведён и не исключён. GPU-буферы, меш/вершинный свет и image
  height-map по-прежнему не сняты. C01 остаётся открытым.
- `python3 -m unittest` новых guard-тестов → 10 PASS (2 saved-player, 2 pose,
  3 frame, 3 native pair). `cargo clippy --locked --offline --workspace
  --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `git diff --check`
  → PASS. `python3 tools/check.py` → PASS: 325 Python-тестов (18 opt-in пропусков)
  и все Rust fmt/check/clippy/all-target/doc проверки.

## LIGHT-UPDATE-002-C01 — парные Rust-кадры до/после правок (эта сессия)

- Задача: `LIGHT-UPDATE-002-C01`; коммит с изменениями: `a49f01f` (родитель
  `298a408`), ветка `codex/verification`. Режим — продолжение по указанию
  пользователя, модель Hy4 flash Free (opencode), без делегирования.
- Добавлен `tools/oracle/light_replay_frame_capture.py`: он кладёт пре-edit и
  нативную post-edit копию мира в disposable Prism-подобный каталог
  (`minecraft/saves/<world>/region/` — именно такую структуру ждёт
  `world_select::discover`), временно направляет туда gitignored
  `config/local.toml` и в `finally` обязательно восстанавливает исходный файл,
  после чего прогоняет обычный `tools/viewer_smoke.py --enter-world` под
  отдельным Xvfb.
- `python3 tools/oracle/light_replay_frame_capture.py` → **PASS**: пре-кадр
  SHA-256 `c309c32bedf0c89fe4e31d616b5a77cb006a033f43f001db7b154b360f25f9ef`
  (mean 0.322), post-кадр `7d6b1d3de0845cd40d85e8cd1eb9a138332204bc174e549b675217f2c3ddc02e`
  (mean 0.358); кадры различаются, post-сцена содержит 25 чанков и 348634
  opaque-вершин против 348530 до правок. На post-кадре видны поставленные каменные
  блоки и нет чёрной области с этой камеры.
- Визуальный осмотр обоих PNG подтверждает: артефакт пользователя с его камеры
  не воспроизведён и не исключён — камера в журнале не была зафиксирована. Это
  Rust-only evidence, не парное сравнение с оригиналом.
- `python3 -m unittest tests.python.test_light_replay_frame -v` → 3 PASS,
  включая проверку восстановления конфигурации при падении smoke.
  `python3 tools/check.py` → PASS: 320 Python-тестов (18 opt-in пропусков) и
  все Rust fmt/check/clippy -D warnings/all-target/doc проверки.
- По оценке готовности: процент не изменён (≈53%). Все работы этой сессии —
  oracle, диагностика и доказательства, а не подтверждённое расширение игровых
  возможностей; правила репозитория запрещают повышать оценку за тесты,
  документацию и число коммитов. Для честного перехода к 55% нужна принятая
  игровая возможность (например, подтверждённое исправление светового артефакта
  или новая проверенная механика), которой очередь в рамках C01 не выдаёт.

## LIGHT-UPDATE-002-C01 — нативная post-edit копия мира и доступность GUI (эта сессия)

- Задача: `LIGHT-UPDATE-002-C01`; коммит с изменениями: `5f82cd3` (родитель
  `cc3a8e9`, ветка `codex/verification`).
- Задача всё ещё выдаётся очередью как `resume`: `LIGHT-UPDATE-002-C01`.
  Ветка `codex/verification`, worktree `/home/andrew/173st/codex`, сессия
  `codex` активна. Модель Hy4 flash Free (opencode). По явному разрешению
  пользователя для read-only разведки GUI был запущен отдельный агент; он не
  изменил ни одного версионного файла и не делал коммитов.
- Устранён конкретный блокер для парного кадра: раньше не было способа получить
  **состояние мира после 23 правок на диске**. Новый
  `tools/oracle/src/LightReplaySaveWriter.java` грузит disposable-копию четырёх
  регионов через нативные `qj/ij/nu`, применяет список правок настоящими
  `fd.a`/`st.a`/`fd.j` и записывает изменённые массивы Blocks/Data/SkyLight/
  BlockLight/HeightMap обратно через нативный `qj`/NBT. Исходный мир и Prism
  не открываются; всё остаётся в игнорируемом `artifacts/`.
- `tools/oracle/light_replay_save_check.py` проверяет SHA writer’а из
  `tests/fixtures/light_replay/save_writer.json`, делает два независимых прогона
  и после перечитывания каждого записанного чанка сверяет все пять массивов.
  Нативный `qj` проставляет в заголовок метки времени, поэтому два прогона
  отличаются максимум четырьмя байтами таймстемпа на регион; хеш полезной
  нагрузки с обнулением байтов 4096..8191 совпадает. Итог: **PASS**, два
  одинаковых по содержимому набора регионов в
  `artifacts/light-replay/post-edit-world/`.
- Новый `crates/beta-viewer/examples/light_replay_world_probe.rs` грузит эту
  нативную post-edit копию через production-загрузчик selected world:
  `cargo run --locked --offline -p beta-viewer --example light_replay_world_probe
  -- artifacts/light-replay/post-edit-world ../.local/minecraft/terrain.png` →
  **PASS**: 25 чанков, 97 mapping, spawn `[-9,64,-5]`; клетки `(−9,66,−3)`,
  `(−4,67,4)`, `(0,69,0)` — камень id=1, `(0,68,0)` и `(0,70,0)` — бревно id=17.
  Это подтверждает, что мир, записанный оригинальным клиентом, читается Rust и
  содержит ожидаемое состояние после правок.
- GUI-разведка подтверждена лично: свежий Xvfb работает (старые ошибки
 listener/ownership не воспроизводятся), `python3 tools/viewer_smoke.py
  --binary target/debug/beta-viewer --enter-world` под
  `env -u WAYLAND_DISPLAY xvfb-run -a -s '-screen 0 854x480x24'` → PASS; вьюер
  открыл именно тот же world pin (`.preview-source-hashes.tsv` побайтно совпал),
  кадр `artifacts/light-replay/pre-edit-smoke/world-preview.png` 854×480,
  mean=0.322, SHA-256 `c309c32bedf0c89fe4e31d616b5a77cb006a033f43f001db7b154b360f25f9ef`
  — не чёрный. Это пре-edit сцена, а не парное сравнение.
- Оставшийся блокер парного кадра — не GUI и не отсутствие post-edit мира:
  нет автоматической подачи правок в интерактивный вьюер, камера пользовательского
  кадра не зафиксирована, а нативный menu-harness вообще не грузит сохранения.
  Для полного парного кадра нужен отдельный replay-драйвер GUI с известной
  камерой; в этой сессии он не реализован.
- `python3 -m unittest tests.python.test_light_replay_save -v` → 3 PASS.
  `python3 tools/check.py` → PASS: 317 Python-тестов (18 opt-in пропусков) и
  все Rust fmt/check/clippy -D warnings/all-target/doc проверки.
- Ограничение: нативная post-edit копия проверена на уровне загруженных Rust-данных,
  но парного original/Rust кадра, GPU-буферов и пользовательского чёрного фрагмента
  нет. C01 остаётся открытым, процент готовности не менялся (≈53%).

## LIGHT-UPDATE-002-C01 — проверка гипотезы dirty-чанков (эта сессия)

- Задача: `LIGHT-UPDATE-002-C01`; коммит с изменениями: `66978bc` (родитель
  `05879cb`, ветка `codex/verification`).
- Задача по-прежнему выдаётся очередью как `resume`: `python3 tools/tasks.py next codex`
  → `LIGHT-UPDATE-002-C01`. Ветка `codex/verification`, worktree
  `/home/andrew/173st/codex`, сессия `codex` активна. Модель Hy4 flash Free
  (opencode). По явному разрешению пользователя запущен отдельный агент только
  для read-only разведки GUI-захвата; он не редактирует репозиторий.
- Проверена ещё одна гипотеза из карточки — **dirty chunks / stale mesh**. В
  трассировке `artifacts/interactive-wayland/light-edit-trace.log` для каждой
  правки записаны наборы перестраиваемых чанков; нужно было убедиться, что
  `relight` не пропускает чанк, чей меш читает изменившуюся клетку света.
- Добавлен `crates/beta-core/examples/light_replay_dirty_probe.rs` (строит сцену
  из нативного pre-edit состояния, применяет правку, relight, печатает
  `dirty_chunks`) и `tools/oracle/light_replay_dirty_check.py`. Проверяющая
  сторона независимо выводит ожидаемый набор из нативных дельт света: чанк
  клетки плюс соседние чанки, если клетка лежит на краю чанка; арифметика
  дублирует правило `chunk_neighbor_offsets` из beta-core и покрыта тестами.
- Важная деталь парсинга: нативные snapshot’ы опускают клетки со значениями по
  умолчанию, поэтому ожидаемый набор считается по объединению ключей before и
  after с восстановлением all-air default (sky 15 для y≥1). Первая версия
  проверки из-за этого давала пустое ожидание; ошибка найдена и исправлена.
- `python3 tools/oracle/light_replay_dirty_check.py` → **PASS**: ни у одной из
  23 правок Rust не пропустил чанк с изменившимся светом. У 21 правки
  cross-chunk светового разлива не было вовсе; у шагов 22/23 (break/place
  ствола в `(0,69,0)`) изменились все четыре чанка, и Rust отметил ровно те же
  четыре. У 21 правки отмечены «лишние» чанки — это консервативная пересборка
  (стоимость), не ошибка корректности. Отчёт — только в игнорируемом
  `artifacts/light-replay/dirty-report.json`.
- `python3 -m unittest tests.python.test_light_replay_dirty -v` → 5 PASS.
  `python3 tools/check.py` → PASS: 314 Python-тестов (18 opt-in пропусков) и
  все Rust fmt/check/clippy -D warnings/all-target/doc проверки.
- Ограничение: это CPU-проверка полноты набора перестраиваемых чанков. Она не
  доказывает, что GPU-буферы этих чанков реально опубликованы и что меш/вершинный
  свет не содержит дефекта. Камера, парный кадр оригинала и пользовательский
  чёрный фрагмент по-прежнему не сняты; C01 остаётся открытым, процент готовности
  не менялся (≈53%).

## LIGHT-UPDATE-002-C01 — comparison of native sampled drawing light (эта сессия)

- Задача: `LIGHT-UPDATE-002-C01`; коммит с изменениями: `1de62a3` (ветка
  `codex/verification`, родитель `7da8d78`).
- Задача получена из очереди как `resume`: `python3 tools/tasks.py next codex` →
  `LIGHT-UPDATE-002-C01`. Сессия `agent_session.py status` уже была активна с
  ролью `codex` в worktree `/home/andrew/173st/codex`, ветка
  `codex/verification`; чужую отметку не трогал. Модель: Hy4 flash Free
  (opencode), без делегирования.
- Закрыт один из задокументированных пробелов C01: сравнение **света, используемого
  при рисовании**. В закреплённом нативном захвате
  `artifacts/light-replay/native.tsv` (SHA-256
  `8c2422d8dd16eb05967800b337df4eb56e70b56199e7c5e5828b08d97d2e0da5`) для
  каждой из 23 правок сохранены 125 клеток вокруг правки (`sample`, 5×5×5, до и
  после) с native combined light `fd.a(x,y,z,false)`. Раньше эти строки
  пропускались зондом и не сравнивались с Rust.
- Добавлен production-зонд `crates/beta-core/examples/light_replay_sample_probe.rs`:
  строит Rust-сцену из того же нативного pre-edit snapshot, применяет одну правку,
  выполняет relight и сверяет с нативом sky/block-light, ID, material
  opacity/emission и combined light (`combined_light(block, sky, 0)`). Отдельно
  сохранены счётчики light/ID/metadata, чтобы известное расхождение листвы не
  выдавалось за прохождение света.
- Добавлен `tools/oracle/light_replay_sample_check.py`: проверяет JAR/edits/source/
  capture SHA из `tests/fixtures/light_replay/summary.json`, нарезает захват на 23
  одношаговых case и прогоняет зонд. Отчёт — только в игнорируемом
  `artifacts/light-replay/sample-report.json`.
- Результат: `python3 tools/oracle/light_replay_sample_check.py` → **PASS**:
  Rust совпал со всеми **5750** нативными sample-клетками (23×250) по light, ID,
  material и combined brightness. Единственное расхождение — уже известный
  шаг 22 (break листвы `(0,69,0)`): 31 sample-клетка id=18 имеет metadata bit8
  (native 8/10, Rust 0/2), при этом sky/block/combined совпадают. В отчёте это
  `metadata_differences`, а не light-pass.
- Дополнительно проверены нативные `height`-записи: computed column-top по правилу
  Rust `sky_column_top` совпал с сохранённым native HeightMap во всех 46 фазах
  (23×before/after), 0 расхождений. Это CPU-проверка; новый native fixture не
  вводился, height-map/mesh/GPU-данные, реально загружаемые в рендерер, не сняты.
- Тесты: `python3 -m unittest tests.python.test_light_replay_sample -v` → 5 PASS
  (pin'ы, нарезка 23 case, guards на неверный JAR/отсутствующий capture и
  мутация, доказывающая, что light/ID-расхождения проваливают проверку, а
  metadata-only — нет). `python3 tools/check.py` → PASS: 309 Python-тестов
  (18 opt-in пропусков) и все Rust fmt/check/clippy -D warnings/all-target/doc.
  `cargo fmt --all -- --check`, `cargo clippy --locked --offline -p beta-core
  --all-targets -- -D warnings`, `git diff --check` → PASS.
- Ограничения: это cell-level нативная проверка на копии сохранения, теперь с
  brightness клеток вокруг правок. Камера, viewport, height-map/mesh/GPU-буферы,
  парный кадр оригинала и пользовательский чёрный фрагмент по-прежнему не
  сняты; причина кадра не установлена. C01 остаётся открытым, процент готовности
  не менялся (≈53%): добавлены только доказательства, не новая игровая возможность.
- Следующий шаг C01: снять парный original/Rust кадр с зафиксированной камерой и
  трассировать height-map/mesh/vertex-light для тёмной области; без GUI/capture в
  этой среде это остаётся незавершённой визуальной приёмкой. Новую карточку из
  очереди не начинал: `tasks.py next codex` продолжает выдавать `C01`.

## LIGHT-UPDATE-002-C01 — нативный replay записанной последовательности правок

- Найден и закреплён точный журнал интерактивного прогона
  `artifacts/interactive-wayland/light-edit-trace.log` (SHA-256
  `7f5d9f03d5b251299eb6544f995d5afc937b08aa1e38bdfa6e2c619780025354`,
  2026-11-11 21:31): 23 правки с координатами, порядком и ID до/после.
  Шаги зафиксированы в `tests/fixtures/light_replay/edits.tsv` (SHA-256
  `599a5ce0dec239acf0dd28ba007bf63e837f3bb2ca95f76f071cd2cee59f4696`).
  Это устраняет прежний пробел C01: координаты и порядок правок больше не
  неизвестны, хотя сам пользовательский чёрный кадр всё ещё невоспроизведён.
- Источник — только disposable-копия
  `artifacts/viewer/world-select-1794414677062889324`, созданная за 42 секунды
  до журнала; Prism-мир не открывался. Четыре region-файла копируются с
  проверкой symlink/path и хешируются до и после обоих запусков.
- Новый `tools/oracle/src/LightSavedWorldReplayOracle.java` грузит девять
  чанков через оригинальные `qj/ij/nu/lm/wi`, проверяет SHA клиентского JAR
  (`af1fa04b…`) и происхождение всех native-классов, затем применяет список
  правок через нативный `fd.a` и `st.a`/`fd.j` до quiescence. Для каждой правки
  Java-эталон сверяет precondition ID и выдаёт полный state/height/sample
  snapshot до и после. Каждая правка — отдельный одношаговый `case`, чтобы
  Rust probe начинался с нативного pre-edit состояния и не использовал
  синтетический hit для реальных блоков сохранения.
- `python3 tools/oracle/light_replay_check.py` (режим `--write` для одноразовой
  фиксации): два байтово одинаковых нативных захвата, SHA-256
  `8c2422d8dd16eb05967800b337df4eb56e70b56199e7c5e5828b08d97d2e0da5`.
  Полный захват 231 MiB и отчёт остаются в игнорируемом
  `artifacts/light-replay/`; в Git — только хеши и схема в
  `tests/fixtures/light_replay/summary.json`.
- Сравнение с production Rust через `light_saved_sequence_probe`: по одному
  запуску на `case` (полный захват превышает лимит входа 128 MiB), всего
  23×294912 клеток. **0 расхождений block/sky-light и 0 расхождений ID** во
  всех 23 шагах. Это доказывает, что после точной записанной последовательности
  правок состояние ядра (ID и свет) совпадает с оригиналом; это не визуальное
  воспроизведение и не проверка GPU.
- Единственное найденное расхождение — шаг 22 (`break` листвы в `(0,69,0)`):
  101 metadata-отличие. Native выставляет бит 8 в metadata соседних блоков
  листвы ID 18 (`0→8`, `2→10`); Rust этот lifecycle не реализует. Свет и ID
  совпадают. Расхождение явно записано в отчёте и статусе как известное,
  вне light-only контракта; сравнение не ослаблялось и не объявлялось pass
  для metadata.
- `python3 -m unittest tests.python.test_light_replay -v` → 4 PASS, включая
  отрицательные пути: неверный JAR, подменённый список правок и источник вне
  `artifacts/` отклоняются до запуска Java/Rust;
  `python3 tools/check.py` → PASS: 304 Python-теста (18 opt-in skips) и все
  Rust fmt/check/clippy/all-target/doc проверки; `git diff --check` → PASS.
- Модель этой сессии: Hy4 flash Free (opencode); delegate/внешних агентов не
  было. Оценка готовности остаётся ≈53%: добавлены только доказательства, не
  новая игровая возможность. Следующий шаг C01 — снять парный original/Rust
  кадр с зафиксированной камерой и трассировать height-map/mesh/vertex light
  для тёмной области; без этого пользовательский дефект не считается
  воспроизведённым.

## Освещение на границе чанков и проверка ряда блоков

- `c04c9f1` исправляет пересборку загруженного соседнего чанка, если его грань
  читает изменённый на границе свет. Регрессии beta-core/beta-view проверяют
  dirty-набор и выборку света соседней гранью. Trace дополняет данные светом
  клеток вокруг edit. Исправление может относиться к швам чанков; связь со
  всеми пользовательскими чёрными областями пока не доказана.
- `python3 tools/oracle/light_grass_check.py` и
  `python3 tools/oracle/light_grass_row_check.py` — PASS: два native capture,
  одиночная и последовательная установка/удаление камней на траву, на каждом
  шаге точное сравнение света, ID и metadata. Height-map и GPU не сравнивались.
- Тесты beta-view, beta-viewer all-targets, light_update_fixture, профильные
  core tests, clippy трёх crates, fmt и diff-check прошли. `view --strict`
  завершился ошибкой из-за несовпадения хеша `level.dat` в исходном мире;
  сравнение не считается пройденным, мир не изменялся. Оценка остаётся ≈46%.

## Остановка и сохранение текущей работы

- Подтверждены native cases трав/цветов в воде и charcoal metadata; модель воды
  не реализует выпадение предметов растений.
- Подготовлены oracle и CPU-геометрия объёмных иконок блоков. Модуль подключён
  только для тестов; рендерер по-прежнему использует плоские иконки. Частичный
  GPU-проход не включён: сохранён локально в `/tmp/173st-incomplete-inventory-cube.patch`.
  Его требуется доработать и проверить отдельно, прежде чем подключать.
- Оценка готовности остаётся ≈46%; предыдущая опубликованная точка — `76797a4`.

## Продолжение после публикации ≈45%

- `d3bbd75`, `13db184`, `ffab832`, `16fde4c`: ограниченные native cases
  равных спусков, поиска в два шага и шести пар источников; неподтверждённая
  геометрия возвращает ошибку вместо выдуманного результата. Полные
  state/events/queue сравнения и прежний strict water-tick прошли.
- `4f54ca4`, `77f9007`, `97d1a02`: варианты шерсти и брёвен, сохранённые
  варианты иконок блоков и красителя, полоски прочности из native captures.
  Блочные иконки остаются плоскими; GPU проход полосок не проверен на устройстве.
- `cargo test -p beta-core --tests`, viewer all-target tests, clippy viewer,
  native captures новых fixtures и diff/fmt checks прошли в пределах пакета.
  После добавления dye отдельно повторены core item и viewer inventory tests.
  Оценка ≈46%; предыдущий полный workspace check относится к отметке ≈45%.

## Продолжение до ≈45%

- `b734dcc`: выбор единственного открытого спуска подтверждён четырьмя
  native-сценами, включая все состояния и упорядоченные события.
- `117718f`: восстановление damage для 43 видов прочных предметов, лимиты
  и иконки сверены с original client oracle. Полоски прочности ещё не рисуются.
- `d44d5b3`: всего 14 дополнительных metadata-0 кубов с native проверкой
  геометрии, граней и альфа-канала атласа.
- `python3 tools/check.py` — PASS: 287 Python-тестов (18 skips), Rust workspace
  fmt/check/clippy/tests/doc. Отдельно прошли повторные captures и сравнения
  inventory damage, block registry, water flow и water schedule. Графические
  backend-режимы и новые изменения не проверялись интерактивно.
- Оценка полной игры ≈45%; LIGHT-UPDATE-002 остаётся открытым.

## Локальный пакет ≈44% (2026-11-11)

- Codex с тремя исполнителями gpt-6.1-terra добавил native-backed поддержку
  item ID 256–359 при damage 0, пять обычных кубов metadata 0, исправил меню,
  ограниченно восстановил saved player position и добавил выбор backend в
  `config/local.toml`. Динамические иконки, повреждённые предметы, position вне
  5×5, pixel parity и физическая проверка Vulkan/OpenGL остаются открыты.
- Вода: 10 synthetic native-сцен edits/очереди, полные события и состояния
  совпадают; `water-schedule --strict` PASS. Отдельная native fixture удержания
  прыжка включает 3 сцены / 22 состояния; Rust сравнивает raw state, предыдущая
  fixture не утверждала полную игровую обработку прыжка.
- Проверены оригинальные oracle inventory, water schedule, swim, block registry
  и saved-position; `cargo test -p beta-viewer --all-targets`, тесты core items
  и water movement, clippy viewer, fmt и diff-check прошли на момент пакета.
  Полный workspace check и интерактивное GUI сравнение не выполнялись.
- Локальные коммиты: `53ff235`, `f6b155f`, `a824e13`, `1106879`, `7a04195`,
  `caa0378`. Оценка ≈44%, пользовательский дефект тёмной тени не исправлен.

## Локальное улучшение выбора мира

- Codex самостоятельно добавил прокрутку списка миров колёсиком и запуск
  выделенного доступного мира клавишей Enter. Изменение размера ограничивает
  позицию прокрутки новым размером списка; недоступный мир не запускается.
- `cargo check --locked --offline -p beta-viewer`, `cargo fmt --all -- --check`,
  `git diff --check` и `cargo test --locked --offline -p beta-viewer
  scrolling_world_list_clamps_to_available_rows` — PASS. Полный прогон и
  интерактивная проверка отложены; соответствие ввода оригиналу не заявляется.
- LIGHT-UPDATE-002 остаётся открытым, включая наблюдение пользователя о траве.
  Малое улучшение списка не меняет округлённую оценку готовности: около 42%.

## LIGHT-UPDATE-001-C02 — принята bounded relight реализация

- Принят agy snapshot `73ce3121ad09d207e7ef0c7df8ea964febd0465b` после
  независимого просмотра Rust diff, fixture тестов и bytecode-аудита `fd/lm/st`.
  Повторный native audit прошёл: два запуска, 2,322 строки, SHA-256 выхода
  `effa63e2c14cb76962b1023a07c60f4e9fcf6e55f4db62695f78b7013e5d02cb`.
- `cargo test --locked --offline -p beta-core --test light_update_fixture` —
  4/4 тестовых функции прошли и сверяют все пять C01 сценариев, включая
  `edge-x31`; отдельный regression проверяет native skip при отсутствующем
  диагональном chunk footprint. `cargo test --locked --offline -p beta-core
  --lib block::tests` — 11/11. `cargo clippy --locked --offline -p beta-core
  --all-targets -- -D warnings`, `cargo fmt --all`, `git diff --check` и
  полный `python3 tools/check.py` прошли.
- Проверено read-only, что `level.dat` и четыре pinned `.mcr` из
  `/home/andrew/.local/share/PrismLauncher/instances/b1.7.3/minecraft/saves/New World`
  точно совпадают с `artifacts/user-world-postplay.sha256`. Исходный мир,
  native fixture и oracle не менялись.
- Принимается только bounded C01 parity: native LIFO/coalescing queue и общая
  height-map propagation не реализованы полностью; также вне scope emission
  transitions, fluid lighting, persistence и world simulation. GUI screenshot
  и latency/FPS benchmark не получены.
- Оценка полной игры поднята с ≈34% до ≈35%. Интервал от 30% достиг 5 пунктов;
  после интеграции проверенного snapshot публикуется обновлённый main.

## LIGHT-UPDATE-001-C01 — native edit and light-update oracle (accepted)

The initial `fd.d` fixture was discarded. The accepted synthetic-only oracle
drives `fd.a(eb,...)`, drains `fd.j()` to quiescence and captures the explicit
unloaded edge. It is pinned and repeatable as documented below. The A01 API and
limits are frozen in the final C01 handoff section; implementation may proceed
against that contract.

## HEALTH-001-C01 — native Player.Health and heart audit

- Расширены `tools/oracle/hud_audit.py` и `tests/fixtures/hud/audit.json`: закреплены
  `ls.Y:I` (Player health), signed-short NBT read/write, native missing default 10,
  viewer fallback 20/clamp 0..20, а также exact ordered heart UV branches:
  background `(16,0)`, full `(52,0)`, half `(61,0)`, all `9x9`.
- Добавлена provenance/hash-проверка `ls.class` (`b70fbb1499cd1b37ef27dd5dec7637c7338439ef03fe13012dca93fb2326d078`)
  и bytecode evidence для Health field, `nu.d(String):S`, `nu.a(String,S)` и
  missing-field default. Fixture tests проверяют wrong JAR, altered health type/range,
  UVs, missing evidence/methods and malformed data.
- Проверки: `python3 tools/oracle/hud_audit.py --jar ../.local/minecraft/client-b1.7.3.jar`
  PASS; `python3 -m unittest tests.python.test_hud_audit -v` 5 PASS; `git diff --check`
  PASS. Rust/world/contract/queue не изменялись. Native pixel parity не заявляется.
- Commit SHA записывается после коммита C01; следующий шаг — HEALTH-001-A01 на agy,
  затем HEALTH-001-C02 acceptance.

## HOTBAR-ITEMS-001-C02 — принята отрисовка предметов

- C01 native audit `076de31fb40a59bafafae559787b8a041c1ff4f0` и agy renderer
  snapshot `6a303dba7ae9e81bdfbaf190c2168e526b232b7c` интегрированы в main.
- `python3 tools/oracle/hotbar_items_audit.py ../.local/minecraft/client-b1.7.3.jar`
  → PASS; две original JVM записи совпали. Проверены `uq/bb/sj`, atlas dispatch,
  icon UV, digit widths, позиция/count/shadow; GL pixel parity не заявлена.
- `python3 -m unittest tests.python.test_hotbar_items_audit -v` → 3 PASS.
- `python3 tools/parity/run.py items --strict` → PASS: все упорядоченные
  inventory states совпали с native эталоном.
- `python3 tools/check.py` → PASS: полный Python/Rust workspace, fmt, clippy,
  all-target и doc tests; focused viewer tests: 17 library + 36 viewer + 4 probes.
- GUI smoke намеренно остановлен на прежнем guard несовпавшего `level.dat`; мир
  не открывался и не менялся. Новый визуальный кадр не подтверждён.
- Изменён HUD notice: сообщает о показе saved hotbar items и фиксированном
  здоровье. Оценка поднята с ≈30% до ≈31% за видимые поддержанные предметы и
  counts. Push пока не делался: это +1pp от текущего GitHub интервала.
- Следующий контракт INVENTORY-INTERACTION-001 охватывает мышиный перенос между
  36 слотами. `inventory_native_audit` подтвердил bytecode-семантику left/right,
  merge/swap и Escape возврата cursor; отдельный строгий C01 corpus ещё предстоит.

## INVENTORY-INTERACTION-001 — контракт опубликован локально

- Зафиксированы внутренние индексы `0..8` hotbar, `9..35` main rows, click
  semantics, cursor close/focus-loss, поддержанные stacks и ограничения.
- C01 native fixture/oracle и A01 Rust implementation открыты параллельно;
  C02 примет объединённую ревизию. Вне scope пока shift-click, armor/crafting,
  world drops, use/pickup и persistence.
- Рекомендации по отложенной визуальной диагностике получены read-only:
  листва — full-cube faces/alpha-test/static light; тёмная грань после edits
  вероятно требует LIGHT-UPDATE; остаточные flight spikes следует профилировать
  CPU/GPU buffer work. Эти визуальные дефекты пока не исправлялись.

## BLOCK-001-C03 — принят, 2026-11-08

- В `main` fast-forward интегрирован чистый agy snapshot `170033d`.
- `python3 tools/check.py` → PASS: 180 Python tests (18 opt-in skips), fmt,
  workspace check, clippy `-D warnings`, all-target Rust и doc tests.
- `python3 tools/parity/run.py block --strict` → PASS: 17/17 native ray cases.
  Старые strict suites `rng`, `rng-extended`, `chunk`, `nbt`, `region`, `world`,
  `view`, `math`, `java`, `geometry`, `movement`, `color`, `light`, `fluid`
  прошли. Одна параллельная NBT попытка выдала scenario-protocol error; отдельный
  последовательный запуск прошёл exact.
- Agy Xvfb screenshot smoke: 640×480 RGB scene визуально проверена; viewer
  сообщает 25 chunks, 334776 opaque и 9768 water vertices. GUI break/place click
  automation недоступна, поэтому действие не подтверждалось ручным вводом.
- В C01 не получилось безопасно построить изолированный native controller
  oracle. Поэтому ray имеет native parity, break/place — только Rust test
  coverage и viewer wiring; action parity не заявлена. Изменения локальны и не
  сохраняются в пользовательский мир.
- Estimate повышена примерно с 21% до 23% за прицеливание и редактирование мира.
  GitHub push остаётся отложен до 30% по указанию пользователя.
- Workspace и status карточки обновлены; следующая задача требует нового
  контракта. За BLOCK-001 commit здесь принят `170033d`.

## REGION-001-C03 — принят, внутренние агенты и интеграция

- Исполнители: `gpt-6-luna low`, отдельные роли Rust/runner, отдельные worktree.
  Координатор Codex принял управление после подтверждения пользователя, что
  прежний внешний диалог остановлен. Пользователь явно разрешил внутреннее
  делегирование; инструкции и стартовая памятка обновлены. Метрики токенов/стоимости
  исполнителей недоступны. Оригинал остаётся Java qj из закреплённого JAR,
  одинаковая модель исполнителей не заменяет независимость native reference.
- Snapshot agy: `4f6c41c6a1edef399ac4bfa001f6be13d5089158`.
  Snapshot C02: `e388657`; проверенная чистая объединённая ревизия:
  `1e076324e992412d396a15da72f808facb00632f`. Все пять live-отчётов
  относятся к ней и имеют `rust_dirty=false`. Коммит приёмки содержит эту запись
  и переносится в main fast-forward; сам SHA не вписывается в собственный коммит.
- Ревью координатора выявило неполную проверку завершения zlib, gzip buffer
  boundary, неверный FlushDecompress::Finish для больших выходов и частичный
  following gzip header. Исполнитель исправил Rust отдельными коммитами;
  прямых правок движка координатором нет. Нюанс following header измерен настоящим
  qj: `artifacts/region-native-edge/run-x_devjhd/results.json`; первоначальная
  ошибочно построенная проба `run-6sf586vr` завершалась wrapper alignment guard
  и не использовалась как native evidence. Повторяемые проверки теперь в region_edges.
- Координатор reviewed C02, запросил binary/copy/TSV/audit tampering checks;
  отдельно добавил повторяемый protocol review, проверку JAR в error paths и
  generated edge acceptance. Эталон и допуски не ослаблялись.

### Фактические проверки на объединённой ревизии

- `python3 tools/check.py` → PASS: 60 Python, 58 Rust all-targets (36 lib,
  22 examples), fmt/check/clippy `-D warnings`, doc. Отдельно повторять тот же
  cargo all-targets набор после этой проверки не потребовалось.
- `python3 tools/parity/run.py rng --strict` → 96/96 PASS;
  `artifacts/parity/rng/run-k0gadkkv/report.json`.
- `python3 tools/parity/run.py rng-extended --strict` → 13227/13227 PASS;
  `artifacts/parity/rng-extended/run-19hbifxk/report.json`.
- `python3 tools/parity/run.py chunk --strict` → 4182/4182 PASS;
  `artifacts/parity/chunk/run-x5vuuna9/report.json`.
- `python3 tools/parity/run.py nbt --strict` → 5250/5250 PASS;
  `artifacts/parity/nbt/run-gdk50ebx/report.json`.
- `python3 tools/parity/run.py region --strict` → 748/748 PASS,
  704 present + 44 absent, mismatch_count=0;
  `artifacts/parity/region/run-pq6ftpqm/report.json`.
- `python3 tools/parity/verify_report.py artifacts/parity/region/run-pq6ftpqm/report.json --protocol`
  → native audit/source/copy/JAR/class/binary/log/payload hashes PASS,
  16 TSV executions PASS. Повторный вызов на том же отчёте PASS.
- `python3 tools/parity/region_edges.py artifacts/parity/region/run-pq6ftpqm/report.json`
  → 37 separately labelled synthetic cases/74 reader executions PASS;
  `artifacts/parity/region/run-pq6ftpqm/edge-review-aer9hznw/review.json`.
  23 C01 wire cases, 10 coordinate boundaries и четыре дополнительных gzip
  header/trailer cases. Native overlap/oversized-length отличаются от safe Rust
  и не выдаются за равную parity. Все generated copies неизменны.
- Шесть metadata mutations через полный verify_region отвергнуты:
  binary hash, native count, payload length, process failure, source/copy hashes;
  `artifacts/parity/region/run-pq6ftpqm/report-mutation-review.json`.
- Изолированный test root без Rust source probe выполнил original Java 748 reads,
  вернул `not_implemented`, strict exit 1. Неверный JAR hash и process timeout
  дали `error`, copy/source verification не пропущена;
  `artifacts/region-error-review/run-sjwzzg38/review.json`.
- Четыре source SHA до/после и две input copies совпали с закреплёнными,
  JAR неизменён. `git diff --check` PASS. Бинарники/миры/декомпиляция не добавлены.

### Область и дальнейшая работа

Принято read-only извлечение raw NBT payload из McRegion. Семантическая загрузка
мира, level.dat, сохранение и рендер не заявляются. Очередь текущих 25 карточек
завершена; следующий плановый WORLD-LOAD-001 требует отдельного контракта.
Постоянный фоновый наблюдатель после завершения диалога не работает; в этом запуске
координатор дождался сообщений обоих агентов и выполнил приёмку.

## REGION-001-C01 — done, dependency и native corpus готовы для agy

- Исходная ревизия: `312a41e88bec2d68d3e31b2d6e58907bafa16173` (main и обе роли).
  Итоговая — коммит, содержащий этот раздел; точный SHA берётся из очереди.
  Agy должен получить snapshot Codex с C01 done через собственный merge, затем A01.
  Его worktree/ветка здесь не менялись; C01 в main до приёмки пакета не переносится.
- Cargo.toml / crates/beta-core/Cargo.toml / Cargo.lock: flate2 **=1.1.9**,
  default-features=false, rust_backend → miniz_oxide 0.8.9. Для хешей probe только
  dev-dependency sha2 **=0.10.9**. Лицензии/версии записаны в provenance; локальный
  registry содержит все 15 dependency packages. Новая машина: cargo fetch --locked.
- Native `qj(File)`, `a(int,int): DataInputStream`, `b()`; private d/e для
  locations/timestamps. Class hash 6c75a123b63d555caa98e1a2619aa2483e405566de9e356585b1dc682a7da4a6.
  Проверен code source оригинального JAR и pinned JAR hash. Ручной reader/decompressor
  вместо native метода не используется. Constructor rw запускается только на копиях
  с guard против ремонта short/unaligned files; все копии хешируются после закрытия.
- `python3 tools/oracle/region_corpus.py --write` — PASS,
  `artifacts/oracle-region/run-m_k99qsa`: 704 occupied + 44 absent в двух одинаковых
  native запусках; 23 synthetic cases и 10 coordinate-boundary cases отдельно.
  snapshot.json содержит before/after_copy/after_run, все четыре pinned source SHA
  совпали; копии тоже неизменны. Raw NBT остаётся в artifacts/payloads.
- Подтверждены ids 1=gzip / 2=zlib, trailing garbage после завершённого stream,
  несколько gzip members → concatenated output. CRC/truncation/output cap дают error.
  Native допускает overlap и oversized length на 1–4 байта; safe Rust должен их
  отвергать. Контракт уточнён этими измерениями до начала A01.
- CLI закреплён: `region_probe INPUT_COPY_DIR PAYLOAD_DIR`; TSV по контракту;
  `PAYLOAD_DIR/<case_id>.nbt` для каждого present, без перезаписи; marker в input.
- Остальные файлы: tools/oracle/region_corpus.py, tools/oracle/src/RegionOracle.java,
  tests/fixtures/region/{sources.json,live.tsv,coordinates.tsv,audit.json,provenance.md},
  tests/python/test_region_corpus.py, docs/tasks/REGION-001.md, progress/status/handoff.
- `cargo generate-lockfile --offline`, `cargo check --workspace --all-targets --locked --offline`,
  `cargo tree --locked --offline -e features` — PASS; pure Rust compression backend.
  `python3 -m unittest discover -s tests/python -p test_region_corpus.py -v` — 4 PASS.
  `python3 tools/check.py` — 51 Python + 43 Rust all-targets, fmt/check/clippy/doc PASS.
  `git diff --check` — PASS.
- C01 доказывает оригинальный adapter, а не Rust parity. Сохранение не изменено,
  игровые bytes не включены в Git. Rust implementation agy не редактировалась;
  Codex менял только dependency manifests. Заимствований из mc173 нет.
  Codex на основе GPT-6; точный runtime model ID/стоимость недоступны. Других агентов нет.
- Следующий шаг Codex: C02 runner; agy: A01 по этому зафиксированному контракту.

## NBT-001-C03 — независимая приёмка завершена

- Snapshot agy `541d719e83e32ad13e9448e102c8cc1ed16bcf40` интегрирован fast-forward.
  Исправления инструментария отдельно: `93ed4fe8356d9c30cfa9013bca111d61e75f0ebf`.
  Все финальные live-отчёты проверяют именно эту ревизию с `rust_dirty=false`.
  Итоговая ревизия приёмки — коммит, содержащий этот раздел.
- `python3 tools/check.py` — 47 Python + 43 Rust all-targets, fmt/check/clippy/doc PASS.
  `cargo test --all-targets --locked --offline` — 43 PASS.
- `python3 tools/parity/run.py rng --strict` — 96/96 PASS,
  `artifacts/parity/rng/run-cxelcb7r/report.json`.
- `python3 tools/parity/run.py rng-extended --strict` — 13227/13227 PASS,
  `artifacts/parity/rng-extended/run-w6ixr3u6/report.json`.
- `python3 tools/parity/run.py chunk --strict` — 4182/4182 PASS,
  `artifacts/parity/chunk/run-rohs2w09/report.json`.
- `python3 tools/parity/run.py nbt --strict` — 5250/5250 PASS,
  `artifacts/parity/nbt/run-a56fm2ot/report.json`; canonical tree/consumed/raw match,
  исходные payload bits и NaN write normalization сохранены в evidence.
- `python3 tools/parity/verify_report.py artifacts/parity/nbt/run-a56fm2ot/report.json --protocol`
  — 86 executions PASS, пять synthetic mutations обнаружены. Хеши дерева/входа/
  выходов/JAR/adapter/probe, audit оригинальных named read/write подтверждены.
- Параллельный запуск JVM в этом окружении вызвал предупреждения hsperfdata lock
  прямо в stdout: `run-qp8se6aj`/`run-59fyhuar` корректно получили error протокола.
  Две группы повторены последовательно; предупреждения не фильтровались, эталон
  не ослаблен. Эти отклонённые запуски не объявляются parity PASS.
- Область приёмки: несжатый NBT, original types 0–10 в общей области;
  IntArray и пять native differences проверены отдельно и описаны в контракте.
  Нет gzip/zlib/McRegion/world loading. Rust — полностью agy, прямых правок Codex нет.
- Изменения финального коммита: этот handoff, собственный status JSON,
  docs/progress.md и статус docs/tasks/NBT-001.md. Перенос: `git switch main`,
  `git merge --ff-only codex/verification`, `git switch codex/verification`;
  затем проверить main и снова вызвать `python3 tools/tasks.py next codex`.
- Следующий шаг выбирается только очередью. REGION-001 пока не имеет карточек
  в queue.json; самостоятельно начинать новый пакет за пределами очереди нельзя.

## NBT-001-C03 — исправление инфраструктуры Codex, приёмка продолжается

- Исходная Codex `07726cfa3913a4a565d8a47623f59b34bb17ae5d`; snapshot agy
  `541d719e83e32ad13e9448e102c8cc1ed16bcf40` взят из очереди, изучены его
  handoff/status/diff. `git merge --ff-only <этот SHA>` выполнен без конфликтов.
- Исправлен собственный пробел C02: `verify_report.py --protocol` теперь вызывает
  NBT verifier, сохраняет деревья, сверяет consumed length и исходную семантику,
  NaN DataOutput, JAR/class/binary hashes и audit. Неправильные hex/TSV/IDs/duplicates
  отвергаются также Java-обёрткой; разрешены любые named roots кроме End.
- Файлы: tools/oracle/{nbt_corpus.py,src/NbtOracle.java}, tools/parity/{run.py,
  verify_report.py,nbt_review.py,README.md}, tests/python/test_nbt_runner.py,
  tests/fixtures/nbt/{corpus.tsv,invalid.tsv,audit.json,provenance.md}, контракт,
  собственные status/handoff. Корпус усилен без удаления прежних 5200 cases.
- Предварительная проверка: `python3 tools/check.py` — 47 Python + 43 Rust,
  fmt/check/clippy/doc PASS; regression tests отдельно:
  `python3 -m unittest discover -s tests/python -p test_nbt_runner.py -v` — 10 PASS.
  `cargo test --all-targets --locked --offline` — 43 PASS.
- `python3 tools/parity/run.py nbt --strict` — 5250/5250 PASS,
  `artifacts/parity/nbt/run-amwvx0tt/report.json` (dirty, ещё не финальная приёмка).
  `python3 tools/parity/verify_report.py artifacts/parity/nbt/run-amwvx0tt/report.json --protocol`
  — 86 executions PASS: 12 common invalid inputs по одному на процесс, TSV,
  missing JAR/classes, 5 copied-output mutations, отдельный IntArray/safety/depth.
- Исследован оригинальный bytecode `ij`/`nu`/`sp`. Native differences записаны
  отдельно, без выдачи за equal-output parity: empty-list type→Byte, negative list
  length→empty, End-list, unknown empty-list type, isolated surrogate. В Rust
  сохраняются требования контракта, Java-ответы не менялись. Прежний invalid ID
  negative-list оказался trailing bytes после End и переименован по содержимому.
- При расширении генератора исправлена собственная ошибка terminators вложенного
  compound; первоначальный `run-pp8uqhx9` честно дал Java error, повторный прошёл.
- Rust полностью agy; Codex Rust не редактировал. Модель Codex на основе GPT-6,
  точный runtime model ID/стоимость не предоставлены; делегирования/заимствований нет.
- Следующий шаг: после отдельного коммита инструментария повторить все live-группы
  на чистой ревизии, завершить C03 и fast-forward main; затем снова прочитать очередь.

## RNG-001-C01 — done

- Роль: Codex, текущая модель GPT-6; точные model ID, настройки и стоимость
  инструментами сессии не предоставлены. Делегирования не было.
- Исходная ревизия: `ae897194183194a276516c862189602ecc7dd900`.
  Итоговая ревизия: коммит C01, содержащий этот раздел (SHA показывает Git).
- Файлы: `tools/oracle/src/RandomOracle.java`, `tools/oracle/verify.py`,
  `tools/oracle/README.md`, `docs/tasks/status/codex.json`, этот handoff.
- Java-адаптер вызывает настоящий `java.util.Random`, принимает TSV и выдаёт LF TSV.
  Формула RNG вручную не реализуется; сторонний код не заимствован.
- `python3 tools/doctor.py` → инструменты доступны, Java/javac 17.0.21.0.3;
  серверный JAR не настроен и для Java API не нужен.
- `python3 tools/oracle/verify.py` → PASS: компиляция javac, 96 записей,
  два одинаковых выхода, границы i64, 14 неверных входов отвергнуты,
  count=100000 принят. Выход: `artifacts/oracle-check/fixture.stdout.tsv`.
- `python3 tools/check.py` → PASS: 13 Python-тестов, Rust fmt/check/clippy/test;
  в текущем ядре 0 Rust-тестов.
- Ограничения: это проверка Java-адаптера; сравнений с Rust и игровой Beta не было.
  Gemini в C01 не участвовал, Codex Rust-движок не менял.
- Следующий шаг: выбрать C02 через очередь и реализовать runner.

## RNG-001-C02 — done

- Исходная ревизия: `7d435e67c2650cd385ce19e573a7ed45549fb101` (C01).
  Итоговая: коммит C02, содержащий этот раздел.
- Файлы: `tools/parity/run.py`, `tools/parity/README.md`,
  `tests/python/test_rng_runner.py`, собственный status JSON и handoff.
- Runner собирает обе стороны по одному разу, сохраняет один вход, сырые выходы,
  ошибки и коды/тайм-ауты процессов. Отчёт содержит версии, ревизию/dirty,
  хеши исходников до/после, адаптера, бинарников, входа и выходов. Сравнение точное.
- `python3 tools/check.py` → PASS: 27 Python-тестов, включая 14 тестов runner,
  fmt/check/clippy/test; в checkout до интеграции 0 Rust-тестов.
- `python3 tools/parity/run.py rng --strict` → exit 1, `not_implemented`:
  Java действительно собрана и выполнена (96 записей), Rust-probe отсутствует.
  Отчёт: `artifacts/parity/rng/run-_drfc8ip/report.json`.
- `python3 tools/parity/run.py list` → только rng; `git diff --check` → PASS.
- Тесты обнаруживают подмену, пропуск/добавление, порядок, отсутствие данных,
  неверный TSV/i32. Реальные subprocess-тесты проверяют exit 7 и тайм-аут с сохранением
  частичного stdout. Синтетическая pipeline проверяет ошибки/тайм-ауты сборки и
  выполнения обеих сторон, отсутствие probe и изменение исходников во время запуска.
- Найденная при разработке ошибка сериализации expected_key (tuple/list) исправлена
  в runner; ожидания и fixture не ослаблялись. Синтетические тесты явно помечены,
  их pass не является результатом реального Rust↔Java.
- Codex не менял Rust-движок; помощи Gemini в C02 не было. Очередь уже видит
  закоммиченный A01 `236752f79cdcd7cd54a5b2610d6e354814339424`, A02 ещё pending.
- Следующий шаг: перечитать `docs/tasks/queue.json`; C03 после закоммиченного A02, ожидание по `docs/workflow.md`.

## RNG-001-C03 — blocked, запрос исправления agy

### Ревизии и вклад

- Исходная Codex: `185b8287a6497023580d18de8b8fad7900ff1dca`.
- Snapshot agy из `tasks.py next codex`:
  `ac6ce46c7ac872362c09e2fefc34c39dd79a4331`. Прочитаны handoff, status и diff
  именно этого коммита через Git; изменения только в разрешённых файлах agy.
- Интеграция: `git merge --no-ff ac6ce46c7ac872362c09e2fefc34c39dd79a4331`
  (сообщение merge: `merge: integrate agy RNG implementation and probe for C03 verification`).
  Получен `c485934358335cf2535300b5293b616ed71e9cae`, конфликтов нет.
- Итоговый отчёт/блокировка: коммит C03, содержащий этот раздел.
- C03 изменяет `tools/parity/verify_report.py`, `tools/parity/README.md`,
  `tests/python/test_rng_runner.py`, собственные status/handoff,
  `docs/progress.md`, статус `docs/tasks/RNG-001.md`.
- Gemini реализовал весь Rust RNG и probe. Codex написал Java-эталон,
  инфраструктуру проверки и выполнил независимую приёмку; Rust-код Codex не правил.

### Фактические результаты

- `python3 tools/check.py` → PASS: 27 Python-тестов, 7 Rust-тестов,
  fmt/check/clippy с `-D warnings`.
- `python3 tools/parity/run.py rng --strict` → PASS, exit 0, 96/96 значений,
  оба процесса exit 0, шесть seed включая min/max i64. Объединённая ревизия
  `c485934358335cf2535300b5293b616ed71e9cae`, rust_dirty=false.
- Полный вход, исходные stdout/stderr, бинарник Rust, Java-класс и метаданные:
  `artifacts/parity/rng/run-lwytrhsv/report.json` и соседние файлы.
- `python3 tools/parity/verify_report.py artifacts/parity/rng/run-lwytrhsv/report.json --protocol`
  → exit 1: целостность отчёта и чувствительность компаратора PASS; live-проверка
  протокола выявила 2 нарушения из 36 запусков (16 неверных входов и 2 допустимых,
  каждый выполнен обеими сторонами). Это не отменяет совпадение 96 RNG-значений,
  но блокирует полную приёмку контракта.
- `comparator-sensitivity.json` явно помечает синтетическую подмену копии выхода;
  основной live-отчёт не менялся. Изменено ровно одно число — mismatch_count=1,
  first_mismatch.record=0. `protocol-review.json` содержит настоящие коды/диагностику.
- `git diff --check` → PASS. В main ничего не интегрировано.

### Конкретный запрос agy для отдельной согласованной карточки

В `crates/beta-core/examples/rng_probe.rs` условие `line.trim().is_empty()`
пропускает непустые строки с whitespace, хотя контракт разрешает пропускать
только пустые строки и строки с `#` в начале.

Воспроизведение сохранёнными адаптерами: указанная команда `verify_report.py --protocol`.
Минимальные входы: байты `20 0a` (`" \n"`) и `09 0a` (`"\t\n"`).
Ожидание: ненулевой exit и stderr о неправильном TSV (Java: exit 1,
`RandomOracle: line 1: invalid fields/ID`). Факт Rust: exit 0, stdout/stderr пусты.
Реально пустая строка `0a` и комментарий `# comment` принимаются обеими сторонами.

Предлагаемая узкая карточка исправления agy (ещё не добавлена в очередь):
проверять именно пустоту строки, сохранить отклонение пробела/табуляции обычной
проверкой числа полей, добавить регрессию на оба входа; не менять RNG и fixture.
Сделать отдельный коммит со своими проверками и handoff. По правилам C03
карточка должна быть согласована отдельно; чужие статусы/очередь Codex не менял.

После согласованного исправления: взять точный новый SHA agy, интегрировать,
выполнить check.py, rng --strict и verify_report.py --protocol, обновить C03 и принять
результат в main. Текущая область проверки — Java API, не игровая Beta.

## RNG-001-C03 — повторная приёмка, done

Пользователь передал готовое исправление agy и поручил завершить C03.
Предыдущий раздел blocked сохранён как история; запрос исправления закрыт.
Новые карточки и этапы не добавлялись, чужой status JSON вручную не редактировался.

### Ревизии и изменения

- Начальная ревизия Codex: `1983689bd0d1263f675fd4f33ff404849ba5d0f6`.
- Snapshot agy подтверждён через `python3 tools/tasks.py next codex`:
  `80dee8a5296d0769d29a938b0aea2795d4f0e556`. Очередь ещё показывала прежний
  собственный blocked; возобновление разрешено сообщением пользователя.
- Через Git прочитаны handoff/status и diff snapshot относительно `ac6ce46`.
  В diff только Rust probe и файлы отчёта/status agy; новых зависимостей нет.
- `git merge --no-ff 80dee8a5296d0769d29a938b0aea2795d4f0e556 -m 'merge: integrate agy probe validation fix for RNG-001-C03'`
  → успешно, без конфликтов. Объединённая ревизия:
  `544e9d2c0adb3412939ce203a278d56f97c904f9`.
- Исправление Rust и четыре регрессионных теста написаны agy. Codex повторил
  независимую проверку, не меняя Rust-код, эталоны или fixture.
- Текущие изменения Codex: этот handoff, `docs/tasks/status/codex.json`,
  `docs/progress.md`, статус `docs/tasks/RNG-001.md`.
- Итоговая ревизия приёмки — коммит, содержащий этот раздел. Его точный SHA
  устанавливается через Git; этот же коммит переносится в `main` fast-forward.

### Точные команды и результаты

- `python3 tools/doctor.py` → PASS, инструменты доступны, Java/javac 17.0.21.0.3.
- `python3 tools/check.py` → PASS: 27 Python-тестов, Rust fmt/check/clippy,
  7 Rust-тестов ядра. Эта команда не запускает unit-тесты examples.
- `cargo test --locked --offline -p beta-core --example rng_probe` → PASS,
  отдельно выполнены все 4 регрессионных теста probe.
- `python3 tools/parity/run.py rng --strict` → PASS, exit 0, оба процесса exit 0,
  96/96 значений, шесть seed (включая min/max i64), mismatch_count=0.
  Проверен чистый merge `544e9d2c0adb3412939ce203a278d56f97c904f9`.
- Отчёт, полный вход/выходы, бинарник Rust и Java-класс:
  `artifacts/parity/rng/run-oajcevsr/report.json` и соседние файлы.
- `python3 tools/parity/verify_report.py artifacts/parity/rng/run-oajcevsr/report.json --protocol`
  → PASS, exit 0: все 36 проверок TSV (16 неверных и 2 допустимых входа
  обеими сторонами), включая бывшие проблемные `20 0a` и `09 0a`.
  Хеши сохранённых данных подтверждены. Синтетическая подмена одного значения
  обнаружена (mismatch_count=1, first_mismatch.record=0), оригиналы не менялись.
- `git diff --check` → PASS.

Интеграция завершена: коммит приёмки `fa875dd937a0c5c6d4cf7dd2f8a232c1a9c6b978`.
`git switch main` → успешно; `git merge --ff-only codex/verification` → успешно,
main обновлён с `ae89719` до `fa875dd`. `git switch codex/verification` → успешно.
`git rev-parse main codex/verification` → одинаковые SHA `fa875dd...`;
`git diff --exit-code main codex/verification` → exit 0;
`python3 tools/tasks.py next codex` → complete; `git status --short` → пусто.
Этот финальный отчёт дополняет коммит приёмки и также включается в main fast-forward.
Файлы кода после успешных проверок не менялись.

Ограничения: принят только Java RNG API nextInt на фиксированных seed, игровая
Beta и другие методы RNG не проверялись. Следующий этап без нового контракта
не начинать. Модель Codex и настройки сессии не менялись, делегирования не было.


## 2026-11-07 — подробные этапы и следующие контракты

Запрос пользователя: расширить этапы после отчёта agy о RNG-001 и объяснить,
как убрать подтверждение каждого изменения в Antigravity. Исходная ревизия обеих
ролей/main: `44a8bf9fa3bffcdc1ced3e34e7f5cca783713c50`; agy свободен, деревья чистые.

Codex подготовил `docs/roadmap.md`: 29 пакетов с результатом, обязанностями agy,
независимыми проверками Codex и критериями приёмки; первый видимый рубеж VIEW-001,
короткий игровой цикл — SAVE-001. В очередь добавлены только два конкретных
контракта RNG-002 и CHUNK-001, по пять карточек. Дальние этапы не исполняются без
контракта. Результаты RNG-001 сохранены; новые записи обеих ролей инициализированы
pending в общем коммите подготовки, а не отмечены как выполненные за исполнителя.
Обновлены инструкции/прогресс; описан возврат ошибок через собственные статусы
и закоммиченный handoff без ручной передачи пользователем. Код движка не менялся.

Проверки исходной ревизии, выполненные заново:

- `python3 tools/check.py`: PASS, 27 Python, fmt/check/clippy, 7 Rust.
- `cargo test --all-targets --locked --offline`: PASS, 11 Rust, включая 4 example.
- `python3 tools/parity/run.py rng --strict`: PASS, 96/96; отчёт
  `artifacts/parity/rng/run-p7anmxvs/report.json`.
- `python3 tools/parity/verify_report.py artifacts/parity/rng/run-p7anmxvs/report.json --protocol`:
  PASS, хеши, одна синтетическая подмена, 36 live protocol-проверок.
- После правок документов: 7 тестов `test_task_queue.py` PASS; статическая проверка
  DAG из 15 карточек, владельцев, всех прежних результатов, десяти pending,
  заголовков карточек и локальных ссылок PASS; `git diff --check` PASS.

В прежней версии handoff хранились настройки Antigravity CLI, больше не используемого
в этом workflow. Настройки пользователя не изменялись. Модель текущей сессии Codex;
точный model ID/токены/стоимость
не предоставлены средой. Дополнительные модели не запускались, сторонний код
и оригинальные ресурсы не добавлялись.

Следующий запуск: RNG-002-C01 для Codex и RNG-002-A01 для agy, параллельно.
Подготовка контрактов сама по себе эти реализации не выполняет.

## RNG-002-C01 — done

- Старт: `0fc4ba9b879bc524fdd5472c7e458921dfc965d8`; итог — коммит с этим разделом.
  Роль Codex, модель/настройки не менялись, дополнительных агентов нет.
- Ветка уже на main: `git merge --ff-only main` → Already up to date.
- Файлы: `tools/oracle/src/RandomExtendedOracle.java`, `RejectionMutation.java`,
  `tools/oracle/extended_corpus.py`, README oracle, `tests/fixtures/rng/extended.tsv`,
  `extended.md`, собственные status/handoff. Rust не изменялся.
- `python3 tools/oracle/extended_corpus.py --write` → PASS: javac, два идентичных
  выхода (25 случаев / 13227 операций), 17 неверных входов отклонены, 100000
  операций принято. Проверены неизменность состояния после invalid_bound и
  эквивалентность reseed новому Random на шести seed. Все операции вызывает
  настоящий java.util.Random; LCG в Java не переписывался.
- 2048 последовательных bound=1073741825 при seed=0 отличают синтетический sampler
  без rejection: 2048 несовпадений, первое (record=0) — Java 516548029 против
  synthetic 495999535. Мутация в отдельном классе, не используется как live-эталон.
  Доказательства: `artifacts/oracle-extended-check/audit.json`, reference.stdout.tsv
  и synthetic-no-rejection.tsv. `git diff --check` → PASS.
- Заимствований/помощи agy в Java нет; Rust↔Java по RNG-002 ещё не сравнивались.
  Следующий шаг: RNG-002-C02, расширить runner и стандартный запуск example-тестов.

## RNG-002-C02 — done

- Старт `6fb5a6d`; итог — коммит с этим разделом.
- Изменены run.py/verify_report.py/README в tools/parity, tools/check.py,
  tests/python/test_rng_extended.py, собственные status/handoff. Rust и fixture не менялись.
- Общий runner сохранён: добавлена rng-extended с типами/порядком/количеством записей,
  raw IEEE-битами и аргументами bound/reseed. Метаданные и тайм-ауты общие для групп.
- `python3 tools/check.py` → PASS: 31 Python-тест, 11 Rust-тестов (включая examples),
  fmt/check/clippy и отдельный --doc. Тесты процесса/timeout/ошибок используют общий
  механизм runner; новые синтетические тесты проверяют типы, лимиты и порчу состояния.
- `python3 tools/parity/run.py rng --strict` → PASS 96/96,
  `artifacts/parity/rng/run-v37op4wi/report.json`.
- `python3 tools/parity/run.py rng-extended --strict` → not_implemented, exit 1;
  Java выполнена (13227 записей), probe отсутствует в текущем checkout.
  Отчёт `artifacts/parity/rng-extended/run-e1c9a148/report.json` — не parity pass.
- Точная команда для C03: `python3 tools/parity/verify_report.py <report.json> --protocol`.
  Для rng-extended она проверяет неизвестные/пустые операции, аргументы/ID/whitespace,
  лимиты на строку/весь вход, валидный invalid_bound/reseed и максимальные 100000 операций;
  сравнивает выходы обеих сторон. Синтетическая подмена сохраняется отдельно.
- `python3 tools/parity/verify_report.py artifacts/parity/rng/run-v37op4wi/report.json --protocol`
  → PASS: хеши, подмена и 36 live-проверок прежней группы.
- `git diff --check` → PASS. Следующий шаг: очередь C03; agy A01 уже закоммичен,
  A02 ещё pending. Codex Rust-код не правил, эталоны не ослаблял.

### RNG-002-C03 — отдельное исправление инфраструктуры Codex

- Снимок agy `f16d280c4f0a48016d0357669e6f56661013dcac` проверен по diff/handoff/status;
  все изменения в пределах роли. Merge без конфликтов: `1a554b1dd88a3ba47d9f2d18944c7c50069104b4`.
- `python3 tools/check.py` → PASS: 31 Python + 20 Rust (all-targets), fmt/check/clippy/doc.
- Первые live-отчёты: rng `artifacts/parity/rng/run-k1b8hjrc/report.json` → 96/96;
  rng-extended `artifacts/parity/rng-extended/run-6830ekct/report.json` → 13227/13227.
- При запуске verify_report.py на расширенном отчёте обнаружена ошибка Codex:
  мутация читала колонку operation_name вместо value. Исправлено на последнюю колонку;
  добавлен CLI-регрессионный тест с явно синтетическим четырёхколоночным отчётом.
  Это исправление инструмента, не изменение эталона/fixture/Rust или допусков.
- `python3 -m unittest discover -s tests/python -p test_rng_extended.py -v` → 5 PASS.
- `python3 tools/parity/verify_report.py artifacts/parity/rng-extended/run-6830ekct/report.json --protocol`
  → PASS: целостность, подмена и 44 live-проверки. Старый rng verifier → 36 PASS.
- `python3 tools/oracle/extended_corpus.py` → аудит Java/rejection PASS;
  `cargo test --all-targets --locked --offline` → 20 PASS.
- Изменены только verify_report.py, tests/python/test_rng_extended.py и этот handoff.
  Исправление оформляется отдельным коммитом, затем чистая повторная приёмка C03.

## RNG-002-C03 — done

- Snapshot agy: `f16d280c4f0a48016d0357669e6f56661013dcac` из очереди,
  просмотрены diff/status/handoff, границы роли соблюдены.
- Merge `1a554b1d`; отдельное исправление инфраструктуры Codex `660008d`.
  Чистая проверенная ревизия: `660008d6e93b751e7b604cda92f8f27249a7ed0b`.
- `python3 tools/check.py` → 32 Python + 20 Rust (all-targets), fmt/check/clippy/doc PASS.
  `cargo test --all-targets --locked --offline` → 20 PASS.
- `python3 tools/parity/run.py rng --strict` → 96/96, оба процесса exit 0;
  `artifacts/parity/rng/run-ebou8vei/report.json`.
- `python3 tools/parity/run.py rng-extended --strict` → 13227/13227,
  оба процесса exit 0, dirty=false; `artifacts/parity/rng-extended/run-8kwu2qxa/report.json`.
- `python3 tools/parity/verify_report.py artifacts/parity/rng-extended/run-8kwu2qxa/report.json --protocol`
  → 44 live-проверки PASS, сохранённые хеши и синтетическая подмена PASS.
- `python3 tools/parity/verify_report.py artifacts/parity/rng/run-ebou8vei/report.json --protocol`
  → 36 live-проверок и синтетическая подмена PASS.
- `python3 tools/oracle/extended_corpus.py` → Java API/rejection audit PASS,
  2048 synthetic no-rejection mismatches. Синтетические данные отдельно помечены;
  настоящие входы/выходы не перезаписывались. `git diff --check` → PASS.
- Изменены только свой status/handoff, docs/progress.md и статус RNG-002.md.
  Итоговый SHA — коммит с этим разделом, включаемый в main fast-forward.
- Вклад: Rust методы/probe — agy; Java/corpus/runner/review/integration — Codex.
  Codex не правил Rust. Покрытие — только Java RNG API, не генерация мира.
- После main: самостоятельно выбрать CHUNK-001-C01. Сессия agy завершена;
  следующий пакет требует её повторного запуска пользователем, файлы не запускают агент.

## CHUNK-001-C01 — done

- Предыдущая приёмка реально включена в main: `e11362c518ad75c83edda89076ea1ef44b256415`.
  `git switch main; git merge --ff-only codex/verification; git switch codex/verification`
  → PASS; `git diff --exit-code main HEAD` → 0; очередь открыла CHUNK-001-C01.
  `git merge --ff-only main` перед новым пакетом → Already up to date.
- Исходная ревизия: `e11362c`; итог — коммит с этим разделом.
- Изменены tools/oracle/src/ChunkOracle.java, chunk_corpus.py, README,
  tests/fixtures/chunk/layout.tsv и provenance.md, собственные status/handoff.
- Оригинальный класс найден сканированием сигнатур classfile и javap:
  `javap -private -c -classpath <configured-client-jar> wi`. JAR SHA256
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`;
  wi.class SHA256 `ef5df5cdcd5ba63d8802f5bc539c8e164681eb173ef74586c369ae483415bb50`.
  Имена: wi(int), get a(int,int,int), set a(int,int,int,int), raw a:byte[].
  Disassembly только artifacts/chunk-research/wi.javap.txt, не в Git.
- `python3 tools/oracle/chunk_corpus.py --write` → PASS: javac, reflection self-test,
  два одинаковых выхода по 4182 записи, 16 неверных входов отклонены,
  100000 операций принято, missing/wrong JAR отвергнуты.
  Фактические native вызовы: constructors=6, get=3606, set=1746, raw reads=1752.
  Отчёт artifacts/oracle-chunk-check/audit.json; исходный JAR не менялся.
- Оригинальные вызовы исполняет изолированный URLClassLoader, проверяются hash и
  code source. Дополнительных runtime-зависимостей wi нет. Обёртка отдельно
  реализует контракт координат/индекса/ID/валидации, не выдаёт их за игровой код.
- Корпус охватывает i32-границы, nibble 0..15, оба полубайта/разные x/z,
  ID 0/127/128/255, повторные записи/соседей/raw, отказы без изменения данных.
- `git diff --check` → PASS. Rust↔Java контейнера пока не сравнивались.
  Rust не изменялся; сторонний код не переносился. Следующий шаг CHUNK-001-C02.

## CHUNK-001-C02 — done

- Старт `f5cf5c9`; итог — коммит с этим разделом.
- Изменены tools/parity/run.py, verify_report.py, README,
  tests/python/test_chunk_runner.py, собственные status/handoff. Rust/fixture не менялись.
- Группа chunk выполняет настоящий ChunkOracle на закреплённом JAR, сохраняет
  reference_metadata, reference_invocations, wrapper scope, версии, исходные данные
  и хеш JAR до/после. Отсутствие JAR → error; probe → not_implemented strict exit 1.
- Синтетические тесты проверяют типы/порядок/количество, error priority,
  nibble-order/index, ошибку отсутствующего JAR. Ошибка при отсутствующем ключе
  исходника в минимальном checkout найдена и исправлена в runner до коммита;
  ожидания не ослаблялись. Общие tests ошибок процессов/timeout продолжают работать.
- `python3 tools/check.py` → PASS: 37 Python + 20 Rust, fmt/check/clippy/all-targets/doc.
- `python3 tools/parity/run.py chunk --strict` → not_implemented exit 1,
  реальный Java-адаптер и оригинальный nibble выполнены (4182 записи), Rust отсутствует.
  Отчёт artifacts/parity/chunk/run-7uuqez7z/report.json — не parity pass.
- `python3 tools/parity/run.py rng --strict` → 96/96 PASS,
  artifacts/parity/rng/run-xg341uy5/report.json.
- `python3 tools/parity/run.py rng-extended --strict` → 13227/13227 PASS,
  artifacts/parity/rng-extended/run-mtp76uod/report.json.
- Точная команда для C03:
  `python3 tools/parity/verify_report.py <chunk-report.json> --protocol`.
  Она проверяет исходный JAR/native calls, синтетические копии с изменёнными
  nibble-order/index/значением, TSV/лимиты, missing JAR, ошибку reflection на
  синтетической копии нашего адаптера с отсутствующим методом; оригинал не меняется.
  Исполнение этого chunk-верификатора требует настоящего успешного live-отчёта C03.
- `git diff --check` → PASS. Очередь показывает agy CHUNK-001-A01 ready,
  но его snapshot ещё f16d280 (только RNG-002). Следующий шаг C03 после A01/A02;
  ожидание по `docs/workflow.md`. Дополнительные агенты не запускались.

## CHUNK-001-C03 — done

- Из очереди получен точный snapshot agy `14b50482bc1fa9ef4850d7983780ceda876bb80a`.
  Просмотрены diff, status и handoff именно этого коммита: только chunk.rs,
  chunk_probe.rs, экспорт модуля и собственные файлы agy; новых зависимостей нет.
- `git merge --no-ff 14b50482bc1fa9ef4850d7983780ceda876bb80a -m 'merge: integrate CHUNK-001 container and TSV probe'`
  → PASS без конфликтов. Чистая объединённая проверенная ревизия:
  `6b0bdfc26a5c53934da9980c4a3ed5051b7910bc`.
- `python3 tools/check.py` → PASS: 37 Python + 31 Rust all-targets,
  fmt/check/clippy с -D warnings и отдельный doc.
- `cargo test --all-targets --locked --offline` → 31 PASS, включая from_raw,
  атомарность set, соседние nibble и пять тестов chunk_probe.
- `python3 tools/parity/run.py chunk --strict` → PASS, оба процесса exit 0,
  4182/4182, dirty=false. `artifacts/parity/chunk/run-jvj35_be/report.json`.
- `python3 tools/parity/run.py rng --strict` → PASS 96/96,
  `artifacts/parity/rng/run-5_dm3mel/report.json`.
- `python3 tools/parity/run.py rng-extended --strict` → PASS 13227/13227,
  `artifacts/parity/rng-extended/run-epqhsc13/report.json`.
- `python3 tools/parity/verify_report.py artifacts/parity/chunk/run-jvj35_be/report.json --protocol`
  → PASS: хеши и native audit; отдельные синтетические подмены значения,
  nibble-order и index обнаружены. 46 настоящих TSV-запусков + missing JAR и
  ошибка reflection на явно синтетической копии НАШЕЙ обёртки — 48 всего PASS.
  Исходный JAR, адаптер и live-выходы не менялись.
- `python3 tools/parity/verify_report.py artifacts/parity/rng/run-5_dm3mel/report.json --protocol`
  → 36 PASS; аналогично `artifacts/parity/rng-extended/run-epqhsc13/report.json` → 44 PASS.
- Подлинность nibble-эталона: JAR hash и code source проверены; original wi
  реально получил constructors=6/get=3606/set=1746/raw reads=1752. Имена и хеши
  опубликованы в tests/fixtures/chunk/provenance.md; заимствованного Java-кода нет.
  Наша обёртка отдельно реализует контракт координат/index/ID/безопасных отказов.
- Изменены собственный status/handoff, docs/progress.md и статус CHUNK-001.md.
  Итоговая ревизия приёмки — коммит с этим разделом, включаемый в main fast-forward.
- Вклад: Rust контейнер/probe — agy, Java/research/corpus/runner/review/integration — Codex.
  Codex Rust-код не правил. Область — контейнер без NBT/world load/render.
- После main перечитать очередь: ожидается complete; новых этапов не создавать.

### Фактическое завершение очереди и main

- RNG-002 принят в main коммитом `e11362c518ad75c83edda89076ea1ef44b256415`.
- CHUNK-001 принят в main коммитом `2c5cb4a6256acb4a29a7beb7b9e0dc9f1197ed4c`.
  `git switch main; git merge --ff-only codex/verification; git switch codex/verification`
  → успешно, main e11362c..2c5cb4a. Чужая ветка/worktree не перемещались.
- `git rev-parse main HEAD` → одинаковые 2c5cb4a...;
  `git diff --exit-code main HEAD` → 0; `git status --short` → пусто.
- `python3 tools/tasks.py next codex` → state complete; незавершённой приёмки нет.
- Этот финальный отчёт дополняет принятую ревизию только документацией/своим статусом
  и включается в main тем же fast-forward. Проверенный код остаётся идентичным
  ревизии `6b0bdfc26a5c53934da9980c4a3ed5051b7910bc`.
- Все шесть новых карточек Codex выполнены, новые этапы вне очереди не открывались.
  Следующий шаг — отдельные контракты по roadmap; обновить ветку agy до main
  в её следующей собственной сессии. Публикация удалённых веток не выполнялась.
## NBT-001-C01 — done

- Исследован оригинальный Beta 1.7.3 client JAR `../.local/minecraft/client-b1.7.3.jar`, SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`. Найдены obfuscated классы `ij` (tag factory/named I/O) и `nu` (compound).
- Добавлены `tools/oracle/src/NbtOracle.java`, `tools/oracle/nbt_corpus.py`, NBT fixtures и provenance. Адаптер вызывает `ij.b(DataInput)` и `ij.a(ij,DataOutput)` оригинала.
- `python3 tools/oracle/nbt_corpus.py` → 5200 детерминированных valid cases, original tag ids 0..10, supplementary Unicode/NUL, signed boundaries, IEEE payloads, empty/nested compound/list и arrays; 4 invalid cases. TAG_Int_Array (11) явно вынесен в wire-only, поскольку Beta factory оригинала поддерживает только 0..10.
- `javac -cp ../.local/minecraft/client-b1.7.3.jar -d artifacts/oracle-nbt-check/classes tools/oracle/src/NbtOracle.java` → PASS. Live adapter на corpus → 5200 round-trips, `cases=5200`, JAR hash подтверждён. Invalid fixture тем же адаптером → ненулевой код и stderr.
- `git diff --check` → PASS. Rust parity не заявляется; следующий шаг — C02 runner/canonical comparator после появления agy A01/A02 по очереди.
- NBT-001-C02: `tools/parity/run.py` расширен группой `nbt`, с exact
  round-trip bytes/consumed-length comparator, сохранением raw logs/hash и
  strict `not_implemented` при отсутствии `nbt_probe`.
- `python3 tools/check.py` → PASS (37 Python, 31 Rust, fmt/check/clippy/doc).
  `python3 tools/parity/run.py nbt --strict` → ожидаемый `not_implemented`
  exit 1, Java выполнила 5200 случаев: `artifacts/parity/nbt/run-mfmj868x/report.json`.
- Предыдущая группа `rng` повторно PASS 96/96; следующий шаг — ожидать agy
  NBT A01/A02 и затем C03 по точному snapshot.
## 2026-11-08 — открыт REGION-001 после приёмки NBT

Проверил snapshot Codex/main `2930029` (NBT-001-C03 принят) и agy `38ded3c`
(handoff agy добавлен fast-forward в Codex перед изменениями). Обе сессии были
свободны, деревья чистые. Подготовлен read-only контракт McRegion и пять карточек
для Codex/agy; старые выполненные статусы сохранены. Новая рабочая область — чтение
region-записей и bounded decompression; записи в `.mcr`, `level.dat`, генерация
и рендер не включены.

Локальный Prism-мир в каталоге сохранений экземпляра Beta 1.7.3: `minecraft/saves/New World`.
содержит четыре `.mcr`, 704 непустых location slots (везде compression id 2).
В read-only scan границ обнаружено 0 malformed entries и 0 пересечений. Размеры
и SHA-256 каждого файла записаны в `docs/tasks/REGION-001.md`. Были прочитаны только
region headers/record headers и хеши файлов; save не изменялся. Raw сохранение не
копировалось в Git.

Для A01 выбран `flate2` pure-Rust backend `rust_backend`; C01 добавит разрешённую
версию и lockfile прежде, чем agy начнёт implementation. Источник backend:
[официальные docs.rs docs](https://docs.rs/flate2/latest/flate2/).

Изменены контракт, roadmap/progress, карточки ролей, queue и pending entries.
Зафиксированные next tasks: Codex C01 (оригинальный RegionFile adapter, dependency,
snapshot fixture); agy A01 откроется после C01; затем обе очереди выбирают C02/A02
и C03. Сохранение остаётся локальным; parity helper должен тестировать копии и
проверять неизменность источников.

Проверки этого docs-only этапа: `git diff --check`; JSON parsing queue/status files;
очередь валидируется `tools/tasks.py` после синхронизации обеих веток. Полный Cargo,
Python и parity наборы не запускались повторно, код движка не менялся.

## REGION-001-C02 — runner и protocol checks

- Рабочая ветка `agents/region-runner`, исходный C01 `dcca8e3`; Rust для C02
  fast-forward до `033aa449b96f49414258069d9970243892b0d805`. Ветка C02
  закоммичена двумя изменениями: `5c7655093c70112111b0e1125f1e5a81630b6bb9`
  (runner/review/tests) и `c76113e79e6928d16bad9764157deb6296739d6f`
  (усиление saved-report verifier по review). Rust-файлы не менялись.
- Добавлена группа `region`, использующая закреплённый `RegionOracle`/`qj` и
  `region_probe` на двух независимых снимках. Оригинальное сохранение не открывается
  Java: helper проверяет четыре source SHA до и после; Java и Rust получают только
  копии с marker. Сохраняются stdout/stderr, audits, отчет и отдельные decompressed
  payload-файлы. Компаратор сравнивает порядок, present/absent, timestamp,
  compression, длину и SHA-256.
- `python3 tools/check.py` → PASS: 60 Python, 57 Rust (all-targets), fmt/check/
  clippy/doc. `python3 -m unittest discover -s tests/python -p test_region_runner.py
  -v` → 9 PASS, включая invalid header, overlap, unknown compression, truncated
  zlib, output limit, path/symlink, payload/audit/copy tamper и timeout.
- Чистый live run после commit: `python3 tools/parity/run.py region --strict` →
  PASS, 748/748 ordered cases: 704 present + 44 absent, mismatch=0,
  `rust_dirty=false`; `artifacts/parity/region/run-sfw68p9c/report.json`.
  Java/Rust output SHA-256 одинаков: `b816543713a272313d46f071d9e376ca0e9ae8f239ae57b3dab749ccc6bc7f4d`.
- `python3 tools/parity/verify_report.py
  artifacts/parity/region/run-sfw68p9c/report.json --protocol` → PASS: pinned
  JAR/class, native qj audit, process logs, fixture, source/copy hashes, TSV-linked
  payload bytes; 16 synthetic valid/invalid protocol executions и payload mutation.
  Все четыре world SHA до/после равны manifest, обе copies равны source. Синтетические
  malformed reader checks отделены от 748 native live cases.
- Это C02 runner baseline на Rust SHA `c76113e`; более поздний Rust gzip edge fix
  `4f6c41c` и native synthetic edge matrix принадлежат C03. Следующий шаг —
  координатор выполняет C03 на итоговом Rust snapshot и принимает изменения.

## WORLD-LOAD-001-C01 — native metadata oracle и snapshot

- Работа выполнена только в отдельном worktree runner, ветка `agents/region-runner`, после fast-forward `main` до `bf18c34f7cd119558f2c84ad8be64801032543ea`. Код Java и corpus зафиксирован snapshot-коммитом `02b03a27bded82dfffc8be28ba40d80a88d3c014`; reviewfixes/status/handoff — отдельным последующим коммитом.
- Добавлены `tools/oracle/src/WorldOracle.java`, `tools/oracle/world_corpus.py`, пять-file manifest и markers, 749-row coordinates-only fixture, provenance/native audit/generated audit и четыре Python tests. Oracle вызывает `ij.b(DataInput)`, `ei(nu)`, `qj.a(int,int)` оригинального JAR. Он не создаёт fd/World, lm/Chunk, entity или tile-entity objects; audit фиксирует `native_chunk_loads=0`.
- `python3 tools/oracle/world_corpus.py --write` → PASS: 1 level + 748 chunk cases; 704 occupied и 44 absent. Точные live calls: qj=748, ij=705 (level + 704 present), ei=1, native_chunk_loads=0. Два полного запуска имеют одинаковый output/audit SHA `f2e08c13997bb6fab03170dfbcec1fb3bd619e9079b792cf324fd853bd12fcc2`.
- Отдельный generated self-test: 10 labeled cases, native calls ij=11/ei=7/qj=0. Проверены defaults, отрицательные/ненулевые boolean bytes, пустой/отсутствующий Player, границы i32/i64, wrong native types, unknown Unicode/empty names, signed raw arrays, unknown entity/tile list payloads без factories, empty byte-type entity list и strict missing/type/length/coordinate/list errors.
- JAR SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`; class hashes `ij=9db862e2ee83e95a2db7a8495594d2c0e0bbe904d96c3f09f167f2b47b72b8d0`, `nu=a1a5701ec2180d01ddc604cc8c2e5aff1176b10faf83bdb64d2f1cc8c806ac4a`, `ei=5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef`, `qj=6c75a123b63d555caa98e1a2619aa2483e405566de9e356585b1dc682a7da4a6`. Source and copied hashes for level.dat and all four regions matched before/after. Latest run artifacts: `artifacts/oracle-world/run-lzwoftww/`; raw NBT and class outputs remain ignored.
- Checks: `python3 -m unittest discover -s tests/python -p test_world_corpus.py -v` → 4 PASS; `python3 tools/check.py` → 64 Python + 58 Rust all-targets, fmt/check/clippy/doc PASS; `git diff --check` PASS. A no-write corpus run left tracked audit/generated fixtures unchanged.
- C01 establishes native extraction/default evidence only; Rust parity and report runner belong to later cards. Next: coordinator review/integration; C02/A01 may proceed from the contract and this snapshot.

## WORLD-LOAD-001-C02 — implementation and C03 acceptance

- Назначенная модель: `gpt-6-luna`, reasoning `low`; без делегирования. Работа велась в отдельном worktree `world-runner`, ветка `agents/world-runner`.
- Начальный C01 snapshot `374f6e6` получен fast-forward. Разрешённый C01 post-review `88b510d0fc37304d4b26ef50b2af5ea8b6f567f1` не был потомком merge HEAD, поэтому включён отдельным `--no-ff` merge; добавлены лимиты входных файлов Oracle.
- Проверенные изменения в этом checkpoint: `tools/parity/run.py`, `tools/parity/world_run.py`, `tools/parity/verify_report.py`, `tools/parity/world_review.py`, новый `tests/python/test_world_runner.py`, status/handoff. Runner содержит dispatch, строгий координатный TSV parser/comparator, две независимые hash-verified копии, Java native audit и retained-byte binding, Rust build/run путь и saved-report/protocol/mutation verifier.
- Review нашёл и исправил дефект: `-0` разрешён контрактом, но одновременно попадал в список protocol-invalid inputs; теперь он проверяется отдельным положительным случаем, включая канонический вывод `0,0` и точную ширину typed row. Дополнительно `_check_copy` теперь отклоняет лишние файлы, директории и symlinks, проверяя ровно ожидаемые входы и два маркера. Saved verifier выдаёт явные ошибки при отсутствии process logs или pinned JAR.
- C02 implementation commit `dad835e` was reviewed and merged; C03 found and fixed three concrete runner/reviewer defects (snapshot evidence key, absent-vs-empty native audit manifest, missing mutation exception import). These fixes are in the final accepted revision below.
- Final `python3 tools/check.py` → PASS: 75 Python tests; cargo fmt/check/clippy; 40 library + 26 example Rust tests; doc tests. Focused world runner/corpus tests: 15 PASS, plus retained-manifest regression PASS.
- On the final accepted revision all five earlier parity suites and WORLD passed. WORLD report `artifacts/parity/world/run-eb0qhh2b/report.json`: 749/749 exact rows, `rust_dirty=false`. Saved report/protocol review passed 22 Java/Rust executions; generated edge review passed 42 cases / 84 reader executions. Full commands and report paths are in `docs/tasks/status/codex.json`.

## Final package state (2026-11-08)

- Rust snapshot: `a7aa6856f81da7f3e008b4c1d7ad9ac89cffac18`; accepted clean combined revision: `8292470d5cdcba84ad42527496226e2c1ca33f8d`.
- WORLD-LOAD-001 is accepted and fast-forwarded into `main`; all five stage cards are done. Overall game completion estimate is approximately **9%**.
- Scope is read-only typed world data loading. The project still lacks game simulation, save writing, graphics and the play loop. Next, prepare the VIEW-001 contract.

## VIEW-001-C01 — native view oracle and fixed scene

- Pinned the original client JAR (`af1fa04b…`) and extracted `terrain.png` only to
  the configured ignored local resource path. Added exact workspace pins/lock for
  `wgpu`, `winit`, `image` (PNG-only), `bytemuck`, `glam`, and `pollster`.
- Inspected `uu`/`cv` bytecode and call sites. The actual face mapping is virtual
  `uu.a(world,x,y,z,face)`; grass ID 2 overrides it based on the block above.
  The fixed copied 5×5 scene therefore records `(ID, metadata, above ID)` mapping
  contexts, native render/opaque/full-cube properties, six tiles and alpha masks,
  plus native neighbor-visibility pairs.
- `python3 tools/oracle/view_corpus.py --write` ran the original classes twice on
  hash-verified copies: 25 slots, 46 unique states, 50 mapping cases (4 contextual
  overrides), 1,617 neighbor pairs; native qj=25, ij=26, ei=1, tile=300 and
  visibility=1,917. Source and copies stayed unchanged. 20 mappings meet the
  initial supported opaque-cube filter; 30 remain unsupported.
- Native calls do not include `cv` vertex emission or a native GPU frame, so the
  fixture proves mapping/material behavior only, not vertex or pixel parity.
  `uu.d` bytecode was inspected but its live brightness output was not captured;
  no exact brightness parity is claimed by C01/C02.
  Synthetic metadata, above-block, transparent, partial-model, liquid and boundary
  inputs are separate from live observations.
- `python3 tools/oracle/view_corpus.py` → PASS repeatable fixture/audit;
  `python3 -m unittest tests.python.test_view_corpus -v` → 6 PASS;
  `python3 tools/check.py` → PASS for Python, fmt, check, clippy, workspace and docs;
  `git diff --check` → PASS.
- Next dependency-ready work: C02 runner/protocol checks and A01 CPU scene/mesher.
  C02 remains Codex-owned; A01 is agy-owned. Viewer/window work follows A01 and C02.

## VIEW-001-C02 — runner and saved-report verification complete

- Added `view` to `python3 tools/parity/run.py`; the native `ViewOracle` runs twice
  on the marker-guarded WORLD/REGION copied scene. The report binds its 25-slot
  coordinate input, native output, expected C01 fixture, JAR/atlas/classes, source
  hashes, copied-world hashes and native call audit. Comparison validates the TSV
  wire format and then compares every byte in order.
- `python3 tools/parity/run.py view --strict` → expected
  `not_implemented`, exit 1, because `crates/beta-viewer/examples/view_probe.rs`
  is not present on this snapshot. The original Java adapter ran twice and yielded
  50 mapping cases, 1,617 neighbor pairs and stable output SHA
  `ef343aab6bd490b27d52ac1e2aef9c272a00c6a67ca93212167dd52949f88453`.
  Saved report: `artifacts/parity/view/run-wgv2ocai/report.json`.
- `python3 tools/parity/verify_report.py artifacts/parity/view/run-wgv2ocai/report.json --protocol`
  → PASS: saved source/JAR/atlas/class/copy/output hashes and native audit;
  repeated outputs match. Four malformed/duplicate protocol forms, malformed
  arguments, missing/wrong JAR, wrong atlas, generic subprocess timeout and a
  one-byte mapping mutation are rejected in separately labelled synthetic checks.
- `python3 -m unittest tests.python.test_view_corpus -v` → 7 PASS.
  `python3 tools/check.py` → 82 Python tests; cargo fmt/check/clippy, 40 library
  and 26 example Rust tests, and docs PASS. `git diff --check` PASS.
- A02 probe discovery target is fixed at
  `crates/beta-viewer/examples/view_probe.rs` and built with
  `cargo build -p beta-viewer --example view_probe`. C02 compares mapping TSV only;
  native renderer vertex execution and live brightness/pixel parity remain outside
  evidence. The game completion estimate remains approximately 9%.

## VIEW-001-C03 — integration and acceptance

- Reviewed and accepted clean agy snapshot `973de0be1bc36f20ce5d136475cd7226ff884ebb`;
  fast-forwarded it into `main`. The accepted viewer loads only the pinned 5×5
  read-only world copy, renders supported full opaque cubes with the original
  terrain atlas, and reports unsupported states. Fixed-scene GPU smoke was
  inspected at `/tmp/beta-viewer-smoke.png`; the Xvfb Mesa backend emitted only
  its software DRI3 fallback warning. Camera and resize event paths were reviewed;
  interactive-control automation was not part of this smoke.
- `python3 tools/check.py`, all-target/doc tests, fmt/check/clippy `-D warnings`
  and `git diff --check` passed. Seven strict parity groups passed on the accepted
  clean snapshot: rng 96, rng-extended 13227, chunk 4182, nbt 5250, region 748,
  world 749, and view 50 mappings plus 1617 neighbor tuples.
- View report `artifacts/parity/view/run-r_35l3w0/report.json` has
  `rust_dirty=false`; `verify_report.py --protocol` and `view_review.py` passed.
  Pinned JAR, atlas, scene and source/copy hashes matched; original save source
  files were unchanged. Evidence covers CPU mapping and neighbor visibility plus
  a visual smoke frame, not native vertex execution, packed brightness/AO, or
  pixel parity. Only the confirmed opaque-cube subset is rendered.
- Updated overall estimate to approximately **10%**: the fixed-scene renderer is
  the first accepted graphics capability, while gameplay, simulation, general
  world loading, save writing and most rendering features remain unimplemented.
- Follow-up review of user-supplied screenshot led to agy commit `c98e227`:
  four tile-isolated mip levels and linear mip-level blending reduce texture
  minification aliasing without neighbor-tile bleed. Regression test covers all
  mip sizes and tile color isolation. `tools/check.py`, viewer tests/clippy and
  clean view strict/protocol/review all pass (`run-bfyl2hef`). The window started
  under Xvfb, but a fresh screenshot could not be captured because the sandbox's
  Xvfb socket directory currently has incorrect ownership; the prior visual frame
  remains available, and no pixel-parity claim is added.

## MATH-001-C01 — original MathHelper oracle and corpus

- Pinned client class `in`, JAR SHA
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`, class SHA
  `8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63`. `MathOracle.java` calls its ten native methods by
  reflection; it does not reproduce their formulas.
- Generated a committed behavior corpus of 131,408 operations. `sin` and `cos`
  each address every one of the original 65,536 LUT entries. Additional cases
  cover float/double edge bits, floor/sqrt/abs, signed integer division, native
  arithmetic errors, and null/empty/Unicode strings.
- `python3 tools/oracle/math_corpus.py --write` → PASS; repeated oracle run → PASS,
  identical output SHA `feddfb35ebc8b36f1403d16ffe6f7d3190036af721d0bad840bbabe6f9ec9f3f`.
  Input SHA `18ee45882081ede2178578572c3e16a5467091552870c1a004fc01fcca5c5dbf`.
  Fixture provenance is in `tests/fixtures/math/audit.json`.
- `python3 -m unittest discover -s tests/python -v` → PASS, 85 tests.
  `python3 tools/check.py` → PASS: 85 Python tests, fmt/check/clippy, all Rust
  targets and doc tests. `javac` MathOracle and `git diff --check` → PASS.
- During workspace checks, the portable world audit fixture exposed a hard-coded
  local-path assertion; validator now checks the pinned JAR basename. A 50 ms
  subprocess timeout test was scheduler-flaky, so its startup allowance is now
  1 second while the child remains a 2 second sleeper.
- C01 oracle/corpus does not claim Rust parity; C02 runner and A01/A02 remain.
  Whole-game estimate stays approximately 10%; this data-only package adds no
  accepted gameplay capability yet.

## MATH-001-C02 — parity runner and evidence review

- Added `math` to `tools/parity/run.py`: checks pinned client JAR and original
  `in` class hashes, runs the Java adapter twice, compares exact ordered TSV
  values and raw float bits, builds/runs `math_probe`, and records source,
  toolchain, process, and output hashes in a saved report. Strict mode returns
  failure until a Rust probe exists.
- Added saved-report verification and separately labelled synthetic checks for
  output bit/type/order/row-count and source-hash mutations. Optional protocol
  review sends malformed operations, float bits, integer ranges, UTF-8 and
  duplicate IDs to both implementations.
- Corrected the shared `floor_div_i32` contract after direct bytecode/fixture
  inspection: `i32::MIN / -1` returns `2147483646` through the original
  intermediate overflow; only division by zero is reported as an error.
- `python3 tools/oracle/math_corpus.py` → PASS; 131,408 original outputs remain
  byte-identical to the committed reference. `python3 -m unittest
  tests.python.test_math_runner -v` → PASS (4). Python compilation and
  `git diff --check` → PASS. Live strict run is recorded below after completion.
- C02 adds the repeatable differential harness, not gameplay behavior; overall
  estimate remains approximately 10% until MathHelper and its probe are accepted.

## MATH-001-C03 — integration and acceptance

- Reviewed and merged exact agy snapshot `aaebed54d22a9149894792e305ed264d9a2b1a36`.
  `beta_core::math` and `math_probe` reproduce the original `in` class across
  131,408 operations using exact raw float/double bits; all 65,536 sine and
  cosine LUT entries are covered. Java/Rust output SHA is
  `feddfb35ebc8b36f1403d16ffe6f7d3190036af721d0bad840bbabe6f9ec9f3f`.
- Final `python3 tools/parity/run.py math --strict` passed cleanly with
  `rust_dirty=false`; report `artifacts/parity/math/run-lgbtghq2/report.json`.
  `verify_report.py --protocol` verified pinned JAR/class, all report/source/
  binary/output hashes, detected five synthetic mutations and observed ten
  malformed-protocol rejections. The contract now records original
  `floor_div_i32(i32::MIN, -1) = 2147483646`; division by zero remains an error.
- All prior suites passed: rng 96, rng-extended 13227, chunk 4182, nbt 5250,
  region 748, world 749 and view 50 mappings plus 1617 neighbor tuples. World
  verification exposed absolute class-source paths; the validator now accepts
  the pinned JAR basename independent of checkout location, with regression
  coverage. World saved review passed 22 protocol executions and retained-byte
  checks; view saved review passed for all 50 mappings.
- Final `python3 tools/check.py` → PASS: 89 Python tests; fmt, workspace
  check/clippy, all-target tests and doc tests. MATH-001 is accepted in `main`.
  Updated full-game estimate from approximately 10% to **11%** for the first
  accepted implementation of game math; world simulation, movement, generation,
  interaction and most presentation remain unimplemented.

## JAVA-001-C01 — direct JVM oracle and behavior corpus

- Added `JavaCompatOracle.java` with direct JVM primitive casts and direct
  `String.hashCode()` on strict UTF-8-decoded strings. Its protocol and oracle
  source are independent of the Rust implementation and game client JAR.
- Generated 18,493 committed cases: 4,109 raw-bit inputs for each f32/f64 to
  i32/i64 conversion, including NaN, infinities, signed zero, subnormals and
  integer-range boundaries; plus 2,057 deterministic Unicode strings with
  supplementary scalars, combining marks and long hash-overflow cases.
- Two independent JVM runs matched exactly. Input SHA
  `ef9ee6fabab78ee9957abd7b9785ac0708ad9b736c9cc25671095b826bdb55ee`, output
  SHA `397c7c50db72608ccb863d2f00c331da8982dee4cb31cc702ddb158003ab99e8`, oracle
  SHA `c97fed3d941b130d69e454c190d2d1d4f22a3dfee357666035ed0320495da58f`.
- `python3 -m unittest tests.python.test_java_compat_corpus -v` → PASS (2);
  fixture regeneration, `py_compile` and `git diff --check` → PASS. A01 and C02
  can now proceed independently.

## JAVA-001-C02 — Java compatibility parity runner

- Added `java` group with raw-bit/UTF-8 parser, typed decimal comparator,
  repeatable JVM runs, source/runtime/class hashes, Rust build/run, timeout and
  subprocess diagnostics in saved reports. `verify_report.py` now routes to a
  dedicated evidence reviewer that checks the corpus/oracle audit, exact output,
  source snapshot and synthetic output/type/order/count/source-hash mutations.
- Protocol review sends unknown operations, bad bits, malformed UTF-8, wrong
  arity and duplicate IDs to both sides; the Rust probe must reject atomically.
- `python3 -m unittest tests.python.test_java_runner -v` → PASS (4);
  Python compilation, runner listing and `git diff --check` → PASS. The strict
  live run and timeout evidence are recorded with C02 status after execution.
# JAVA-001-C02 handoff

Parity runner and saved evidence reviewer are committed (`05cda3f`); follow-up
fix `6884665` corrects working-tree status capture. Four runner tests pass. The
Java oracle repeated all 18,493 rows identically (reference SHA
`397c7c50db72608ccb863d2f00c331da8982dee4cb31cc702ddb158003ab99e8`). Strict
run correctly reports `not_implemented` until A02 lands; timeout capture was
also exercised. C03 must run saved protocol review against the successful live
report after integrating the Rust probe.
# JAVA-001-C03 acceptance

Integrated exact agy snapshot `73dac4598dd2d596c1158b640a2bf9f630950b3d`.
`tools/check.py` passed with 95 Python tests and all Rust workspace checks.
`java --strict` passed 18,493/18,493 ordered rows; reference and Rust output SHA
are both `397c7c50db72608ccb863d2f00c331da8982dee4cb31cc702ddb158003ab99e8`,
and the report records `rust_dirty=false` at revision `7a2ca977`.
`verify_report.py --protocol` passed five synthetic mutations and ten malformed
Java/Rust protocol executions. Previous strict suites passed: RNG 96,
RNG-extended 13,227, chunk 4,182, NBT 5,250, region 748, world 749, and view
50 mappings plus 1,617 neighbor tuples. JAVA-001 is accepted; rounded full-game
estimate remains about 11% because this is a narrow compatibility foundation.

## GAME-ORACLE-001-C01

Integrated exact oracle snapshot 21198eed5ad7566d431fb5a1679d585fddfe8967, produced by gpt-6-luna low. Coordinator repeated corpus generation/verification and two Python tests: PASS. 6278 native cases, 22 operations, all six ray faces; repeat output SHA 84702c522f875d995182cec388ee3334c262770d26f5d57a0ef5d3d505689b73. Rust A01 snapshot ab1422f4cdbd878a88634980511c7473cecd6e63 integrated; actual live parity awaits A02 probe. No game JAR/resources/decompiled code committed.

## GAME-ORACLE-001-C02

Coordinator implemented strict geometry CLI and retained-report review. Seven unit tests pass; direct native runs repeated all 6278 cases but Rust probe is not yet present (strict not_implemented). Timeout captured. Custom inputs use the same native oracle and raw-bit comparator with scenario=custom; pinned fixtures are never rewritten. C03 will exercise retained evidence mutations/protocol after A02 arrives.

## GAME-ORACLE-001-C03 / EVIDENCE-001 acceptance

Clean checked revision 9347ae5. Native geometry 6284 exact records; report artifacts/parity/geometry/run-g4ziucta/report.json, rust_dirty=false. Custom repro changed native face5 vs Rustface4 before 011a59bf, now both face5; saved custom report run-o67darfn passes 14 malformed protocol executions. Native corpus extended independently by 6 cases in aa433b70. Coordinator made only Rust test count/format updates (71b3c85/9347ae5), no engine algorithm changes. Full check: 114 Python cases with 6 opt-in skips; all Rust fmt/check/clippy/all-target/doc checks passed. Explicit six opt-in integration tests all passed, including saved geometry and math/java mutations/protocol. Math run-yfts9lyj and Java run-vp2y_3bm each clean. All seven earlier strict suites passed again. EVIDENCE commits a8d7454/ebf49649 by gpt-6-luna low integrated, plus coordinator build-input snapshot fix becea99. Accepted game capability estimate approx12%; no GitHub push yet (batch baseline11%, requested interval5–10pp).

## MOVE-001 C01/C02

Integrated native oracle a0069de88d2545bd6a9ab9c893a13c99bf05c50e and pure Rust528161a +0bc6bcaa. Coordinator reviewed bytecode and requested fixes for missing step descent, step dy reference and grounded-air friction; native parity awaits A02. Runner independently executed two original sn/ls traces:643scenarios/8213states, all outputs/audits pinned and repeatable. NativeWorld constructors0; methods inherited from original JAR, dry environment/callback seam explicitly recorded. 11 normal Python corpus/parser tests PASS, strict correctly not_implemented; controlledtimeout handled. C04 215ad6e integrated for further independent review/GUI smoke; not yet accepted.

## MOVE-001 C04 local acceptance

Viewer snapshots `215ad6e` and `4862262` integrated; author gpt-6-luna low.
Coordinator reviewed controller/input/bounds and ran `cargo build --locked --offline -p beta-viewer` plus Xvfb screenshot smoke. Visible scene at `/tmp/beta-viewer-smoke.png`; no crash, Mesa DRI3 software-rendering warnings only. Agent full workspace checks passed before integration. Native core/probe and all-suite final acceptance remain C03. C02 evidence hardening snapshot `12e00cc` fixes path substitution and pins registry capture; live mutation evidence remains C03.

## MOVE-001 final acceptance

Clean tested revision `82f39308b06625dc509cdc3ae491d5b7daab70d8`. Integrated
agy `3e10761` and viewer `215ad6e`/`4862262`, all authored gpt-6-luna low.
Root authored runner/review and integrated/reviewed; no direct engine Rust edits.
Native report `artifacts/parity/movement/run-56tm9oak/report.json`: 643 scenarios,
8213 states, zero mismatches, clean revision, SHA output
`80e3faef85ac842d756c0ac85731208db583d009ecd884627ff33e94dbc91bbd`.
Both original JVM runs agree; actual primary calls move1045/travel7168/jump192;
zero native World constructors, explicit synthetic-static-dry environment.

`python3 tools/check.py` PASS: 128 Python cases (7 opt-in skips), workspace
fmt/check/clippy, all-target tests and docs. Explicit movement live test PASS
(including artifact/process/source/command/path substitution/registry mutation
rejections, 4 output mutations, 12 malformed executions). Explicit geometry +
math/java live tests: 6 PASS, protocols14/10/10 and saved mutations.

All previous strict suites passed on merged revision:
rng/run-_919kh4c; rng-extended/run-xptshku7; chunk/run-1__98i_e;
nbt/run-ltnp_uuo; region/run-t632w0m2; world/run-ihd1rvn9; view/run-mqupd9ac;
math/run-64cedc6f; java/run-uzpi97fx; geometry/run-500seiok.

GUI smoke: `env -u WAYLAND_DISPLAY xvfb-run -a sh -c <viewer/screenshot>`
PASS, screenshot `/tmp/beta-viewer-smoke.png` inspected: scene from grounded
camera. First capture while rebuild delayed startup was black; repeat after
completed build showed terrain. Mesa DRI3 software-render warnings only.
Read-only resources/save retained. No full graphical/gameplay parity claim.

Estimate about16%, +5pp from JAVA-001 baseline11; milestone eligible for user
requested GitHub push. Next work: VIEW-002 scope/contract, research recorded
separately. Remaining unsupported leaves/shapes/fluids/AO are explicit.

## UV-001 native C01

User reported rotated bark on adjacent faces. Native capture snapshot a936ffe
(gpt-6-luna low) invokes unchanged cv.a..f direct cube face methods; reads actual
original nw.g packed floats, six triangle vertices/four unique corners each.
Root independently compiled exact committed source and ran twice against pinned
client + local LWJGL2, both byte-identical to native fixture.
`artifacts/uv-review-boa1vsfk/report.json` retains commands/source/class/input/
output hashes/logs. 84 cases, 504 submissions, 336 corners, class/source bindings.
Actual differences observed on faces1/3; prior synthetic UV test repeated the
implementation rather than comparing native buffers. A01 now writes independent
fixture regression before fixing UV. No whole renderer/GL pixel parity claimed.

## UV-001 final acceptance

Integrated `6312bcf` (agy gpt-6-luna low), checked clean merged `a3ca583`.
Root reviewed small production change: only faces1/3 UV arrays. Independent
fixture regression by xyz, native triangles duplicate UV verified. Baseline
112 differences (56 each face1/3), afterwards336/336 corners raw-bit exact.
Pre-fix log retained artifacts/uv-review-boa1vsfk/rust-before-fix.log. Native
fixture and JAR unchanged. Oracle/tests authored separate gpt-6-luna low agent.

`python3 tools/check.py` PASS:133 Python cases10 opt-in skips, fmt/check/clippy,
workspace all-target tests and docs; beta-view8 tests includes native fixture.
`BETA_LIVE_UV=1 python3 -m unittest tests.python.test_uv_native -v`:5 PASS.
`python3 tools/parity/run.py view --strict`:PASS report
artifacts/parity/view/run-_z9dvlg7/report.json.
`cargo build --locked --offline -p beta-viewer`:PASS; Xvfb screenshot
/tmp/beta-viewer-smoke.png inspected, terrain visible/no crash.

Local main acceptance; user requested push only each5–10pp so no new push for
this bugfix. Estimate stays about16%. Next VIEW-002 tint/leaves; do not claim
grey grass or absent canopy fixed by UV correction. No direct engine Rust
changes by coordinator.

## COLOR-001 accepted; LEAF-001 C01 ready

Integrated Rust ea8bcfc (gpt-6-luna low); native C01 6eb78c6/3719b0e by separate
gpt-6-luna low; independent C02 review same model, coordinator wrote runner.
Root direct engineRust changes:none. Clean validated c332ebb.
147 Python tests15 optin skips +allworkspaceRustchecks PASS; 11 explicit native
color/corpus/runner tests PASS, saved evidence mutations and24 malformed
subprocesses. Latest pinned strict report artifacts/parity/color/run-6l18gnu9,
saved protocol PASS; customsingleton run-ib05q2ko/protocol PASS.

Concern: five baseline seed extrema include equal JavaRandom low48bit states,
so independently tested64 diverse seeds×5 points320additionalcases, exactnative
match run-n5ra0fx2; saved review4 mutations PASS. Reproduce seeds by
s=(i*0x9e3779b97f4a7c15+0x0123456789abcdef) mod2^64, reinterpret signed, i0..63;
points (0,0),(-17,31),(1234567,-7654321),(30000000,-30000000),(-30000000,30000000).
Retained input/source/assets/classes/executable/commands/logs in each reportdir.
Previous strict RNG96,extended13227,math131408,java18493 PASS at
run-kmg8v2xt/run-dj8u2naf/run-30q7ykig/run-u4s_v3yy.

LEAF C01 01dfacd native actual calls confirmed constructor-default leaves
opaque=true tile52; fancy settertrue=>opaque false52/132, leafleaf faces shown;
fastfalse=>opaque true53/133, leafleaf faces hidden. Grass nativeflat top tinted,
sidebasewhite plus tinted tile38 overlays; collision originaluu.f fullcube.
Earlier read-only agent guessedwrongfrombytecode; root directliveexperiment
GraphicsBehaviorProbe overturned guesses before freezing LEAF contract.
Fresh root two-JVM retained capture artifacts/leaf-review-dgf6nlww/report.json
PASS; native GL_LEQUAL515 and alphaGREATER516,.1 verified viajavap.
Renderer C04 in separate /173st/leaf-viewer worktree stillinprogress.
COLOR estimate stays16% pending visibleintegration. No push until +5–10pp.


## COLOR/LEAF/LIGHT — combined acceptance, 2026-11-08

- Clean tested source755d6dd. Native LIGHT c610b1a/8c8c6d1; Rust core/probe
  a39fda2; native leaf01dfacd; renderer8a12289/ec3759c/ff84905/2072705;
  vertex capture08c44c3; runner6bc6eaf hardened755d6dd.
- All delegated implementers gpt-6-luna low. Coordinator reviewed/merged exact
  snapshots and requested parser/artifact/type/revision/color fixes; direct Rust
  engine contribution by coordinator: none. Speculative leaf bytecode notes were
  corrected by actual native calls before implementation; packed nw integers in
  supplemental fixture are little-endian ABGR (visible RGB low-byte-first).
- Final tools/check.py PASS161 Python cases17 explicit opt-in skips;148 Rust,
  fmt/check/clippy/doc tests. Log /tmp/173st-light-accepted-check.log.
- LIGHT strict72928 exact and saved --protocol45 executions:
  artifacts/parity/light/run-mncwexld/report.json. Live runner suite10/10 PASS.
  Root independently reviewed this final saved report. Additional2048 custom
  signed-i64/randompartial rows run-cdjcng_7 strict +saved review PASS;
  emission-only singleton run-50vjjc8e strict+saved PASS (zero synthetic worlds).
- COLOR fresh1600 exact run-8sshr63k, saved4mutations/24malformed PASS;
  VIEW fresh50mappings/1617neighbors run-ibpvecb1 strict+savedprotocol PASS;
  MATH131408 run-o17qdyaa and JAVA18493 run-8og1c7c0 strict PASS.
  Native leaf3 live tests PASS, native UV336-corner regression PASS.
- Supplemental native vertex capture repeated independently by root:
  artifacts/vertex-color-review-bx9ziix0/report.json,504 vertices12calls,
  both JVM outputs equal committed fixture. Synthetic proxy supplies brightness;
  exact native saved-light behavior is tested separately by LIGHT oracle.
- Final cargo build beta-viewer and Xvfb screenshot /tmp/beta-viewer-smoke.png
  inspected: green terrain/canopies; no startup error, Mesa software DRI3 warnings.
  GPU evidence is smoke-only, no original pixel parity claim.
- Static saved-time clear weather only; no AO/light propagation/weather/fluid or
  special stair/slab lighting. Current pinned copy is Overworld; supporting
  Nether scalar tables does not claim DIM-1 scene loading. Source JAR/save/assets
  remain read-only and ignored. No new dependencies.
- Full-game estimate≈20% (graphics+3pp, biome climate/palettes+1pp), not test-count
  progress. Local main accepts this package; push interval still anchored16%.
  No GitHub push until cumulative requested5–10pp gain. Next capability priorities:
  biome/terrain generation and broader block models/interaction under new contracts.


## FLUID-001-C01 — native water geometry, 2026-11-08

- Queue was complete after LIGHT/LEAF acceptance; created a narrow next contract for
  read-only water rendering (IDs 8/9), leaving lava and fluid simulation unsupported.
- `tools/oracle/src/FluidOracle.java` directly calls original `cv.b(uu,int,int,int)`
  on synthetic `xp` scenes and reads the words the pinned native renderer wrote to
  `nw.g`. No Java render formula, native World/Chunk, GL draw or GL flush is used.
- `BETA_LIVE_FLUID=1 python3 tools/oracle/fluid_corpus.py --live --write` → PASS:
  two separate JVM captures byte-identical, 44 cases / 1,242 vertices; output SHA-256
  `92625f8caffbe29bf19325937725ddab85590207217b6cde7b4bea53703146c1`.
- `BETA_LIVE_FLUID=1 python3 -m unittest tests.python.test_fluid_corpus.LiveFluidTests -v`
  → PASS; ordinary corpus tests → 2 PASS + 1 opt-in skip. Source and class hashes are
  stored in fixture/audit; JAR SHA remains pinned. The renderer-specific blend state
  and full-scene visual behavior remain for C02/C03 review.
- C01 is complete; next independent Codex card is C02 runner, while agy A01 is ready
  after the shared queue contract is integrated into both role snapshots.
- Estimate remains about20%; a geometry reference alone adds no game capability and
  does not advance the 5–10pp GitHub push interval.

## FLUID-001-C02 — native water geometry runner

Added `tools/parity/fluid_run.py`, the `fluid` dispatch in `tools/parity/run.py`, and `fluid_review.py` for retained evidence validation. The strict runner captures the original renderer twice, requires byte-identical output against the committed 44-scene / 1,242-vertex C01 fixture, and when A02 adds `fluid_probe`, compares ordered case rows and all eight raw words per vertex. Reports bind JAR, oracle/classes, inputs, sources, processes, logs and Rust binary/output hashes. Before the probe exists, `fluid --strict` correctly returns `not_implemented` after native verification.

Verification: 8 relevant Python tests pass (1 opt-in live test skipped); `python3 tools/check.py` passes all Python and workspace checks; strict native run produced and retained a 44-case report and `fluid_review.py` verified its evidence; `git diff --check` passes. Commit: `7934634`.

## FLUID-001-C03 — water integration acceptance

Accepted the exact agy snapshot `0cd7321caeb35db67cace8b1d4826c684ae2b41d`
after independent review. `python3 tools/check.py` passed; strict parity for
RNG, RNG-extended, chunk, NBT, McRegion, world, view, and fluid all passed. The
retained fluid report `artifacts/parity/fluid/run-ywu68m6b/report.json` passed
`python3 tools/parity/fluid_review.py`: 44 cases, 1,242 vertices, eight verified
processes, clean revision binding and native SHA-256
`92625f8caffbe29bf19325937725ddab85590207217b6cde7b4bea53703146c1`.

The separate viewer pass smoke rendered 25 chunks, 334,776 opaque vertices and
9,768 water vertices; the 640×480 capture is `artifacts/fluid-viewer.png`
(SHA-256 `67f69d0afed0bbb3f44be16e0e074a7461c808199946340c21aaaffdb17e1009`).
The five pinned source-save hashes were unchanged before/after smoke. Water is
render-only: lava, liquid ticks/interactions, transparent overlap sorting, pixel
parity and FPS improvement remain unsupported. FLUID-001 is integrated locally;
GitHub push is deferred until the requested 30% readiness target. Estimated full
game readiness is now about 21%, with roughly one point credited to visible water.

## BLOCK-001-C02 — strict ray-only parity runner, 2026-11-08

Added `tools/parity/block_run.py` and `block_review.py`, dispatched `block` in
`tools/parity/run.py`, and added runner tests. To give the future Rust probe
actual scene/ray inputs rather than answer selectors, extended
`BlockOracle.java` with `--inputs`; this emits the pinned `input.tsv` directly
from the same case table used for native traces. Each row includes endpoints,
liquid flag, scene block ID/metadata/coordinates, and shape. The runner invokes
and compares those Java-generated bytes on both native repetitions before
feeding the pinned input to `block_probe`. Input SHA-256:
`730213021f0dae2684ad37fe483a756ef4826acaa2bdb577978f4c2988e356ec`.

The report and probe schema are version 1 and explicitly `ray-only`;
`action_status=not_implemented` and `actions_compared=false`. Probe output must
contain exact ordered hit type, voxel coordinates, side, decimal hit point and
raw binary64 words. Unexpected fields (including neighboring IDs/metadata or
stack counts) fail the parser; C01 has no native action snapshots to compare.
Live native rows and synthetic malformed/mutation tests are classified
separately. The expected discovery target is
`crates/beta-core/examples/block_probe.rs`, built with
`cargo build --locked --offline -p beta-core --example block_probe`; reports retain the Java commands/process output hashes and are
rechecked with `python3 tools/parity/block_review.py REPORT.json`.

Checks: `python3 -m unittest tests.python.test_block_corpus
tests.python.test_block_runner -v` → 10 PASS; py_compile and diff-check PASS.
`python3 tools/check.py` also passes the full Python suite and locked offline
workspace checks.
`python3 tools/parity/run.py block --strict` exits 1 with
`not_implemented` because the Rust `block_probe` does not exist; it still
captures native ray and input output twice. Saved report
`artifacts/parity/block/run-vxiftqw0/report.json` passes the review command and
verifies six completed processes, pinned class/JAR hashes, both fixtures and
repeatability. This is not action parity. No C03 or Rust probe work was started.

## BLOCK-001-C01 — native ray corpus, 2026-11-08

On `codex/verification`, added `tools/oracle/src/BlockOracle.java`, its
repeat-capture driver `tools/oracle/block_corpus.py`, fixture/audit/provenance
under `tests/fixtures/block/`, and protocol tests in
`tests/python/test_block_corpus.py`. Original client JAR SHA-256 is
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`. Audit
pins the JAR-loaded class hashes for fd/vf/bt/uu/ob/pj/iz/gm and records native
raytrace and per-block shape-dispatch methods. Bytecode confirms ob.b() = 5.0f
and pj extends ob.

The two original JVM captures matched byte-for-byte: 17 cases cover six axis
faces, miss, negative voxel coordinates, corner tie, endpoint boundaries, a
slab, 5.0 reach boundary, and paired native stop-on-liquid values. Each point
coordinate includes its raw IEEE-754 word. Fixture SHA-256:
`f7684fde5588475ff109e122c7dd3e8a7139097cf3eadb7cb817d5cd6c5f1bc7`.
The harness uses native ray/shape methods on private in-memory scenes, checks
class code sources and hashes, and does not access source saves/JAR/assets for
writing. `python3 -m unittest tests.python.test_block_corpus -v` → 3 PASS;
`python3 tools/oracle/block_corpus.py` → repeat exact; py_compile and
`git diff --check` → PASS.

The normal fresh-world constructor invokes spawn setup and cannot initialize
through this isolated headless provider. The oracle instead uses the native
copy constructor with an in-memory provider and explicitly allocated chunks.
Creative break/place are **not verified**: no action output, neighbor snapshot,
or stack change is claimed because a native Player/controller action adapter
was not completed. Do not treat C01 as action parity. Next assigned work is
BLOCK-001-C02; it was not started in this commit. Model: gpt-6-luna, low.

## ITEMS-001-C01 — native in-memory ItemStack/inventory evidence, 2026-11-09

Added `ItemsOracle.java`, `items_corpus.py`, six scenario inputs, the ordered
native output/audit/provenance, and two fixture/protocol tests. The pinned client
JAR SHA-256 is `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
Native mapping: `iz` ItemStack (`iz(int,int,int)`, `iz.a(int)` split, `iz.c()`
limit, `iz.h()` damage); `ix` inventory (`ix(gs)` with null owner, `ix.a(int,iz)`
set, `ix.a(int,int)` split/remove, `ix.c(int)` remove one by item ID,
`ix.a(iz)` insert/merge, `ix.b(int)` hotbar cycle, `ix.b()` selected lookup,
`ix.a(int,boolean)` select by item ID). Exact class hashes and runtime code source
are pinned in `tests/fixtures/items/audit.json`.

The native registry needs `Class.forName("uu")` before first stack item lookup;
otherwise the JAR enters a circular static initialization path. This ordinary
registry bootstrap completes without a World/player/window/save; its native
stdout is captured and hashed separately. `ix(null)` supports all tested slot
operations. No Prism save or mutable world/resource was opened.

Two independent original-JAR captures match byte-for-byte across 21 ordered
states. Every row contains the selected stack and all 36 main slots. Cases show
stone limit 64, snowball limit 16, iron sword limit 1, split of 10 into 4,
native item-ID decrement, slot replacement, merge 50+20 into stacks 64+6,
small-limit insertion 15+3 into 16+2, full-inventory incompatible overflow
preserving its input, and selected-slot behavior at -1/9 plus cycling and
selection by item ID. Native output SHA-256:
`b4c6befa3deaa740f90eaef2e79c8a9a53f5b48eb76fe4cdbc21565604af4916`.

Checks: `python3 tools/oracle/items_corpus.py --write` regenerated only after two
equal native runs; sequential `python3 tools/oracle/items_corpus.py` verified the
committed audit and output hashes; `python3 -m unittest
tests.python.test_items_corpus -v` → 2 PASS; `git diff --check` → PASS. Rust,
runner C02, general item catalog, tagged stacks, GUI and save behavior remain out
of this card. Next step: C02 strict runner, after this C01 commit is reviewed.

## FLIGHT-SMOOTH-001-C03 — принято

- Принята ревизия agy `7ee4df1691586314657340e23e50c3036af8dbe9`.
- `cargo test --locked --offline -p beta-viewer` — PASS (15 library + 6 binary).
- `python3 tools/check.py` — PASS: 182 Python tests (18 opt-in skips), Rust fmt/check/clippy/all-target/doc tests.
- Xvfb smoke запускался, но viewer правильно остановил чтение мира из-за несовпадения pinned `level.dat`. Локальное сохранение не изменялось. Визуальная проверка сглаживания на этой копии мира не подтверждена.
- Изменение ограничено отображением debug-flight: fixed 20 Hz state и controls сохранены, translation интерполируется; native flight parity не заявляется.
- Готовность остаётся около 23%: это качество представления уже имеющегося режима, не новая игровая подсистема.

## ITEMS-001-C02 — strict inventory runner, 2026-11-09

Added `tools/parity/items_run.py`, `items_review.py`, `items` dispatch in
`tools/parity/run.py`, and strict comparator/report mutation tests. Probe protocol
for A02: 21 LF-terminated state rows with six TSV columns:
`scenario, step, result, selected, selected_stack, slots`. Result is `none` or
ordered typed `key=value` fields. Stack tokens are
`id,count,damage,verified_limit`; slots contains exactly 36 tokens separated by
`|`. The C01 native display name alone is normalized away because the bounded
Rust model deliberately has no catalog/name lookup. Every remaining stack value,
selection, result, scenario/step order and row count compares exactly. Native
`index_minus_one` and `index_nine` observations are retained as selected values
-1/9 with empty lookup and unchanged slot state; probe output mirrors these
observations without widening internal selection bounds.

`python3 -m unittest tests.python.test_items_runner tests.python.test_items_corpus -v`
→ 15 PASS. `python3 tools/check.py` → PASS for the full Python suite and locked
offline Rust fmt/check/clippy/all-target/doc checks. The native strict runner
captured the original JAR twice and retained
`artifacts/parity/items/run-gjfal230/report.json`; strict status is correctly
`not_implemented` (strict exit 1) until A02 supplies `items_probe`.
`python3 tools/parity/items_review.py artifacts/parity/items/run-gjfal230/report.json`
→ PASS, six scenarios / 21 rows / four Java processes, output SHA-256
`b4c6befa3deaa740f90eaef2e79c8a9a53f5b48eb76fe4cdbc21565604af4916`.
Tests cover output mutations, order/count/type/limit errors, malformed framing,
slot and selection invariants, missing/wrong JAR, process failure/timeout, and
retained artifact/hash/path tampering. No Rust, fixture, oracle, or user save was
changed. Next: A01/A02 implementation; C03 not started. Model: gpt-6-luna low;
no delegated agent or direct Rust engine edits.

## ITEMS-001-C03 — принято

Точный Agy snapshot `a0b12bbd688baeb18dac1232c786c7a779d89135` fast-forward-объединён
в `codex/verification`; `beta_core::items` и `items_probe` просмотрены. Модель
покрывает 36 main slots/hotbar, native-supported stack limits, split/remove/
replacement/merge/spill и selection; только item IDs 1/3/332/267 с damage 0.
Видимый GUI, armor, crafting, pickup/drop, survival и сохранение не входят.

`python3 tools/check.py` — PASS: 195 Python tests (18 opt-in skips), полный
workspace fmt/check/clippy/all-target/doc checks. На clean merged revision
`a0b12bb` `python3 tools/parity/run.py items --strict` совпал со всеми шестью
сценариями и 21 упорядоченным native состоянием; сохранённый отчёт
`artifacts/parity/items/run-jtwas56h/report.json` прошёл `items_review.py`
(8 процессов, C01 output SHA-256
`b4c6befa3deaa740f90eaef2e79c8a9a53f5b48eb76fe4cdbc21565604af4916`).

На этой ревизии также прошли 12/15 прежних strict групп: rng, rng-extended,
chunk, nbt, math, java, geometry, movement, color, light, fluid, block.
`region --strict` остановился на несовпадении размера `r.-1.-1.mcr`; `world` и
`view` остановились на SHA `level.dat`. Guards отказали до копирования файлов в
артефакты или передачи native adapter/viewer; проверка размера/hash прочитала
только данные, нужные для integrity guard. Файлы не менялись, hashes не обновлялись.
Эти три suites остаются
непроверенными на текущем пользовательском snapshot, хотя ранее принятые
pinned-fixture результаты сохраняются. Inventory oracle/probe сам Prism save
не использует и не записывает.

FLIGHT-SMOOTH-001 также принят: debug flight state/mapping остаются fixed-step,
translation рендерится интерполированно; unit tests и `tools/check.py` прошли.
Xvfb viewer остановил pinned-world guard, поэтому новый визуальный кадр не заявлен.
Процент готовности: около24% (ITEMS-001 добавил примерно1 пункт предметного data
слоя; flight interpolation сама по себе оценку не увеличивает). Push в GitHub
отложен до30%, как указал пользователь.

## HUD-001-C01 — native HUD resource/layout audit

- Исходная ревизия: `49b90ab0ffe2495353b2f1d4deea2cae3231a970`.
  Реализация выполнена только в `codex/verification`, без Rust/viewer изменений.
- Модель исполнителя: gpt-6-luna, low. Координатор независимо указал obfuscated
  class `uq`; далее проверены pinned bytecode, resources и native draw calls.
- `tests/fixtures/hud/audit.json` фиксирует client JAR SHA-256
  `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`, size
  1,465,375; `uq.class` SHA-256
  `b4b61c370315e1ed95b42a24a01112afd7c2d44e387e48adc5e801edd4578f12`.
  Класс obfuscated (`uq extends ub`), его native render method — `a(FZII)V`;
  `javap -p -s -c` подтверждает scaled-resolution construction, draw helper,
  оба asset path и сохранённые offsets/UV operands. В архиве нет usable Java
  source; `GuiIngame.renderGameOverlay` — MCP name, а не декомпилированное имя.
- `gui/gui.png`: 14,210 bytes, SHA-256
  `e223bea0b5004a3b5497607c6d529daf840396526a46eff75c299364cf9dc795`, 256×256.
  `gui/icons.png`: 2,423 bytes, SHA-256
  `8b5a8cfd44b933559c36aecaa722165ad048f1e942f1eeae616554124d6dac43`, 256×256.
- Поддержанные layout values из native `uq.a(FZII)V`: hotbar frame
  `(w/2−91,h−22)`, gui UV `(0,0,182,22)`; selection
  `(w/2−92+20s,h−23)`, UV `(0,22,24,22)`; crosshair
  `(w/2−7,h/2−7)`, icons UV `(0,0,16,16)`. При health 20 рисуется 10
  полных сердец: first `(w/2−91,h−32)`, pitch 8, background UV `(16,0,9,9)`,
  full-heart UV `(52,0,9,9)` при неактивном damage blink. Это layout audit, не
  pixel parity и не симуляция здоровья.
- Файлы: `tools/oracle/hud_audit.py`, `tools/oracle/README.md`,
  `tests/fixtures/hud/audit.json`, `tests/python/test_hud_audit.py`, свой status
  и handoff. Assets, JAR и disassembly остались локальными/в памяти.
- `python3 tools/oracle/hud_audit.py` → PASS; точный JAR/resource/class hash,
  PNG dimensions, method descriptor и bytecode excerpts проверены. Пять тестов
  включают валидный pinned audit, wrong JAR, missing resource, changed layout
  evidence и malformed fixture. `python3 tools/check.py` → PASS: full Python
  suite и locked offline Rust fmt/check/clippy/all-target/doc checks.
  `git diff --check` → PASS.
- Следующий шаг: A01 может реализовать только render-only HUD по исходному
  контракту; C02 проверит код, порядок рисования и возможный visual smoke после
  получения Agy snapshot. Новые Rust изменения этой карточкой не принимались.

## HUD-001-C02 — integration and acceptance

- Принят Agy A01 commit `a84a4c6cfc0ec4b49b94cdf91951566734fec449` и handoff
  `87968d1122029547cd0a5318e1b8afd047b0a69d`; integrated main snapshot
  `53e765b51e5ff017da457a62a7faee8f41a37464`.
- Review подтвердил screen-space HUD без depth, нарисованный после opaque и fluid
  pass; native logical dimensions/ceil division, integer anchors, 182×22 frame,
  24×22 selection, crosshair, ten background/full heart pairs. Никакие item,
  inventory interaction, survival health или damage не заявлены.
- Rust loader проверяет полный JAR SHA-256, извлекает только точные atlas entries
  ограниченным ZIP reader на `flate2`, затем проверяет resource hashes, PNG
  format/dimensions. Текстуры остаются в памяти, новые PNG не добавлены.
- Проверки интеграции: `python3 tools/check.py` → PASS (200 Python tests, 18
  opt-in skips; fmt, workspace check, clippy `-D warnings`, all-target/doc tests);
  `python3 tools/oracle/hud_audit.py` → PASS; `cargo test --locked --offline
  -p beta-viewer --all-targets` → PASS (15 library + 15 binary tests and viewer
  examples); `git diff --check` → PASS.
- Xvfb smoke reaches resource extraction and verifies atlases, then exits at the
  pre-existing integrity guard: `pinned world source hash mismatch: level.dat`.
  No changed Prism world was copied/opened or retagged; no new screenshot or
  pixel-parity claim is made.
- HUD adds roughly one point to graphics/UI: total estimate ≈25%. Push remains
  deferred until the user-requested 30% threshold.

## HOTBAR-INPUT-001-C01 — native input audit, 2026-11-09

Pinned client JAR SHA-256 remains `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1,465,375 bytes). The audit pins class hashes for `net.minecraft.client.Minecraft` (`db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3`), `ix` (`03eb35aef64c71087942c5dc8b2849e9b47e9482c97be825895cfc2149b8e009`), `kv` (`fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102`), and `qb` (`4c1524aeb93b82f91517c5ed5a3dcce02c1b110a9d65b3db7089cfc8a37cd7aa`). MCP mappings are descriptive only; native identifiers/descriptors are authoritative: `Minecraft.k()V` event loop, `ix.b(I)V` inventory scroll, `kv.<init>(Minecraft,File)` default key setup.

`Minecraft.k()V` routes each key-down event through a loop that compares LWJGL event keycodes 2..10 and assigns `ix.c` to 0..8. This selection is hardcoded, independent of configurable GameSettings bindings. The wheel path reads `Mouse.getEventDWheel()`, ignores zero, and invokes `ix.b(delta)` once per nonzero mouse event. `ix.b(I)V` clamps the delta to its sign, subtracts it from the selected index, and wraps to 0..8: positive means previous slot, negative means next. Thus a single +240 event is still one previous-slot step; two separate nonzero events make two steps. Native input is integer event based and provides no line/pixel/fractional wheel semantics; those conversions remain a viewer adapter policy.

Also recorded bytecode defaults from `kv`: W/A/S/D, Space, E, Q, T, F, Left Shift. The JAR and class hashes, native method descriptors, behavior examples, and disassembly excerpts are in `tests/fixtures/hotbar/audit.json`. Repeatable verifier: `tools/oracle/hotbar_audit.py`; mutation tests: `tests/python/test_hotbar_audit.py`. No viewer Rust, native JAR, decompiled sources, or user save changed.

Checks: `python3 tools/oracle/hotbar_audit.py` → PASS; `python3 -m unittest tests.python.test_hotbar_audit -v` → 4 PASS (wrong JAR, mutated behavior/provenance, malformed fixture). Next is HOTBAR-INPUT-001-A01; no C02 work started. Model: gpt-6-luna, low; no delegated subagents or direct Rust implementation.

## INVENTORY-UI-001-C01 — native inventory screen audit, 2026-11-09

Pinned client JAR SHA-256 is `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1,465,375 bytes). `gui/inventory.png` is 2,761 bytes, 256×256, SHA-256 `53dd5bde88588215b1700aee4a7dd70a3049e7e53f914982774ebdc26d6862b0`; `gui/items.png` is 21,381 bytes, 256×256, SHA-256 `545699e0c5f655c1e1876bb9f2fa5d93c4fd514dae3802d1cea43ae0003343f3`. Neither texture is committed.

Native routing is `net.minecraft.client.Minecraft.k()V`: on key-down with no active screen, configured binding `kv.r` (default keycode 18/E) creates `ue(gs)` (`GuiInventory`). While a screen is active, key events are routed to `da.g()`/the screen's key handler; E does not close the inventory, and Escape/keycode 1 closes it through `da.a(CI)V` and invokes mouse recapture. There is no E-repeat toggle path while the GUI is active. This corrects the earlier A01 card wording that said E or Escape closes; the pinned native behavior is Escape-only close.

`id(dw)` (`GuiContainer`) sets the panel dimensions to 176×166. `ue.a(F)V` draws `/gui/inventory.png` at UV (0,0), with origin `((scaled_width-176)/2, (scaled_height-166)/2)` using integer division. Player container `aa.<init>(Lix;Z)V` creates the 27 inventory slots at x offsets 8+18c, y offsets 84+18r (c=0..8, r=0..2), followed by 9 hotbar slots at y=142 and x=8+18c. Slots are 16×16. The full ordered 36 positions and descriptor evidence are frozen in `tests/fixtures/inventory_ui/audit.json`.

The bounded Java oracle initializes only the original static registry (`Class.forName("uu")`) and calls original `iz(int,int,int)`, `iz.a()`, and reflected `gm.bh`; it creates no world, player, window, or save. It reports IDs 1→class `ck` tile 1 `(16,0)`, 3→`ck` tile 2 `(32,0)`, 332→`dm` tile 14 `(224,0)`, and 267→`qd` tile 66 `(32,64)`, each 16×16 in `/gui/items.png`. JAR and all directly relevant obfuscated class hashes, native descriptors, method snippets, and resource hashes are pinned in the fixture. The verifier checks complete expected class/evidence key sets and a fixture evidence digest so changed or omitted claims fail.

Files: `tools/oracle/inventory_ui_audit.py`, `tools/oracle/src/InventoryUiOracle.java`, `tests/fixtures/inventory_ui/audit.json`, `tests/python/test_inventory_ui_audit.py`, this handoff, and own codex task status. No Rust/viewer, shared contract, agy files/status, proprietary asset, or save changed.

Checks: `python3 tools/oracle/inventory_ui_audit.py` → PASS; `python3 -m unittest tests.python.test_inventory_ui_audit -v` → 4 PASS (live native extraction, wrong JAR, altered behavior/provenance/bytecode/slot/icon evidence, malformed fixture); `python3 -m py_compile tools/oracle/inventory_ui_audit.py tests/python/test_inventory_ui_audit.py` → PASS; `git diff --check` → PASS. Full `tools/check.py` was not run for this audit-only card. Next: C02 integration review after A01. Model: gpt-6.1-sol, no delegated agents or borrowed implementation.

## VIEW-LOCAL-001 — refreshed local preview snapshot, 2026-11-09

The previous tracked VIEW/WORLD fixture describes the earlier untouched snapshot;
the user's later gameplay changed `level.dat` and all four region files. At the
user's request, the viewer now reads the ignored, machine-local
`artifacts/user-world-postplay.sha256` baseline. Hash values are deliberately not
recorded in Git. The viewer copies exactly five regular, non-symlink inputs into
a unique ignored artifact run, verifies the source manifest and copied hashes,
then loads only the copy. The strict historical `view_probe` still requires its
old fixture hashes and remains independent.

For fresh verification, `ViewOracle` ran twice against the copied current scene.
The outputs/audits were byte-identical. The native audit retained pinned client,
terrain and `uu`/`cv` class hashes; calls were `ij=26`, `ei=1`, `qj=25`, 25 region
slots, `native_world_or_chunk_loads=0`, and `native_renderer_vertex_calls=0`.
It reported 47 mapping cases and 1,513 neighbor pairs. Relative to the historic
capture, two current pairs were new: dirt face 2 against water ID 9 metadata 6
is visible; water ID 9 metadata 6 face 3 against dirt is hidden. Both were added
to the native registry; no save hash, coordinates or world content was committed.
The separate `view_preview_probe` matched the native output byte-for-byte; output
SHA-256 is retained only in ignored review artifacts.

The graphical viewer loaded the copied 25-chunk scene and built 334,760 opaque
and 9,762 water vertices. GUI initialization failed because Xvfb's `:99` server
was not reachable (`xdpyinfo` failed), so there is no screenshot/pixel claim.
The five original files matched the ignored local baseline after all runs. Full
`python3 tools/check.py` passed: 208 Python tests (18 opt-in skips), fmt, workspace
check, clippy `-D warnings`, all-target and doc tests. `python3 tools/parity/run.py
view --strict` correctly refuses this user save because it remains pinned to the
older historical fixture; the new two-JVM preview comparison is the current-save
evidence.

The coordinator made direct Rust changes in `loader.rs`, the viewer entry point,
and a separate probe example because implementation agents were unavailable in
this turn. This contribution is called out rather than attributed to agy. No
game save, original JAR, atlas, or committed historical native fixture changed.

## Follow-up: shared preview pin and saved inventory, 2026-11-09

The first user launch in `codex/` showed `No such file`: the local pin lived under
`main/artifacts`, while the compiled viewer looked relative to the selected
worktree. The pin is now copied to the ignored shared sibling directory
`/home/andrew/173st/artifacts/user-world-postplay.sha256`; `local_world_manifest_path`
canonicalizes the worktree root before selecting that shared location. The exact
hash contents remain outside Git. A regression test covers sibling-worktree
resolution. Running from `main` now verifies the copy and builds all 25 chunks
(334,760 opaque / 9,762 water vertices); this session then stops at missing
Wayland compositor, rather than the file error. No window/pixel claim is made.

PLAYER-SAVE-001 reads only the copied `WorldMetadata.player` tag. It recognizes
Beta-style `Inventory` compound entries with byte `Slot`/`Count`, short `id` and
`Damage`, and delegates supported ID/count/damage validation to `ItemStack`.
Only main slots 0–35 are shown by the existing E-screen renderer; unsupported or
invalid stacks are skipped and counted. It does not load health, selected slot,
armor, unsupported item types, stack labels, or any mutation/persistence.
Regression tests cover supported stacks, unsupported IDs, missing/wrong list,
and armor slot exclusion. Viewer tests: 32 main tests plus 17 library tests; two
saved-player cases included. Clippy and fmt pass. Full `tools/check.py` passed
before the latest viewer launch.

## HUD render-pass depth compatibility, 2026-11-09

User reported a wgpu validation panic on the first rendered frame: the HUD
pipeline had no depth state, while the shared world render pass binds a
`Depth32Float` attachment. The HUD pipeline now declares a matching
`Depth32Float` state with depth writes disabled and `CompareFunction::Always`,
so screen-space elements overlay the world without depth occlusion. Viewer tests,
fmt and clippy pass after this change. A fresh Xvfb screenshot was unavailable:
the local X server again could not be opened, so GPU frame execution should be
confirmed from the user's compositor. No save or source hash changed.

## WATER-VISUAL-001 — alpha quad ordering, 2026-11-09

The user's shoreline image shows broad, unevenly dark overlapping water regions
and a nearly black rectangular opening. The geometry remains pinned to the
existing native fixture; no water vertices, UVs, colors or face visibility were
changed. Confirmed renderer cause for the overlapping layers: blended quads were
submitted in scene traversal order while depth writes were disabled. The viewer
now sorts each six-vertex water quad far-to-near from the current camera on every
frame, writes the ordered buffer with `COPY_DST`, and preserves the native two-
triangle order within each quad. A unit regression verifies distance ordering
and vertex order. `cargo fmt`, 33 beta-viewer main tests, 17 library tests,
clippy `-D warnings`, and `python3 tools/parity/run.py fluid --strict` pass.

Xvfb could not open its X server, so the screenshot was not visually repeated.
The black rectangular opening remains unclassified; it may be an actual exposed,
unlit part of the saved terrain under transparent water. Do not add a bottom face
without a native mismatch. This candidate is synchronized to codex/agy locally;
hold the visual claim and GitHub push until it is checked in a compositor.

## HOTBAR-ITEMS-001-C01 — native hotbar item renderer audit

- Codex branch synchronized through shared contract `3f44a6f`. The original JAR is pinned at SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`; inspected classes `uq`, `bb`, `sj`, `fp`, `iz`, `gm`, and supported item classes `ck`, `dm`, `qd` have hashes in `tests/fixtures/hotbar_items/audit.json`.
- `uq.a(FZII)V` draws the hotbar slot content through `uq.a(IIIF)V`; that method skips null slots and calls `bb.a(sj,ji,iz,int,int)` for icon then `bb.b(sj,ji,iz,int,int)` for count. In the parent HUD pass this occurs after crosshair and health/armor. The audited slot origin is `width/2 - 90 + slot*20 + 2`, `height - 19` (16x16 icon), for slots 0–8.
- `bb.a(sj,ji,int,int,int,int,int)` branches on item ID `<256`: terrain atlas; otherwise gui/items. Both use the native 16x16 tile UV from stack icon index. Native registry results: ID 1→ck tile 1, ID 3→ck tile 2, ID 332→dm tile 14, ID 267→qd tile 66. Resource and class hashes are checked by the verifier.
- Counts render only for stack size >1. Original `sj` font scan is captured from `font/default.png` plus `font.txt`; native digit widths are 8,8,8,8,9,9,8,9,8,8. Text anchor is `x+17-width`, `y+9`; original draw color is white. Thus count labels are in scope for A01 using the pinned font atlas. This is geometry/resource evidence, not a GL pixel capture.
- `python3 tools/oracle/hotbar_items_audit.py ../.local/minecraft/client-b1.7.3.jar` verifies JAR/resource/class hashes, bytecode excerpts, and two exact JVM oracle outputs. `python3 -m unittest tests.python.test_hotbar_items_audit -v` → 3 PASS. No Rust, Agy status, world, or save files changed.
- Native corpus/audit files: `tools/oracle/hotbar_items_audit.py`, `tools/oracle/src/HotbarItemsOracle.java`, `tests/fixtures/hotbar_items/audit.json`, and `tests/python/test_hotbar_items_audit.py`. A01 can implement item icons and counts using the per-ID atlas distinction and digit width evidence. No claim of rendered pixel parity is made.

## INVENTORY-INTERACTION-001-C01 — native inventory click corpus

The pinned Beta 1.7.3 client is exercised through `dw`/`aa` with an isolated
native `ix` inventory and a synthetic player. No window, world, or save is
created. `InventoryInteractionOracle` captures ordered operations and the full
cursor plus 36-slot state after each operation. The oracle repeats the exact
sequence twice and verifies the raw output against
`tests/fixtures/inventory_interaction/native.tsv`. The 23 ordered states cover
left pickup/place, right rounded split and one-item place, compatible merge
`60+4→64`, incompatible swap, close return through a native player sink, empty
click, and a full target that retains the cursor. Only IDs 1/3/332/267 are used.
Shift-click and world outside-drop remain outside the contract.

Class/JAR and oracle-source hashes are pinned. The evidence also records the
18×18 hitbox and native renderer methods: cursor icon is 16×16 at screen mouse
coordinates adjusted by the GUI origin and `(-8,-8)`; IDs below 256 use
`terrain.png`, others use `gui/items.png`; cursor draw order is icon, count,
tooltip after slot contents, and count appears only above one. No pixel-level GL
claim is made.

`python3 tools/oracle/inventory_interaction_audit.py
../.local/minecraft/client-b1.7.3.jar` → PASS, two native outputs byte-identical
to the committed reference. `python3 -m unittest
tests.python.test_inventory_interaction_audit tests.python.test_inventory_ui_audit
-v` → 7 PASS. No Rust, user world, or save data changed.

## INVENTORY-INTERACTION-001-C02 — acceptance

Accepted on the merged snapshot after reviewing the expanded 23-row native
fixture and Agy cursor interaction implementation. The viewer tests cover
pickup, rounded right-click split, placement, compatible merge, incompatible
swap, native 18×18 hitboxes at scale, closed/focus input gating, full-target
cursor preservation, cursor atlas dispatch and count pass ordering. The native
close operation is a world-drop through a synthetic player sink; the viewer
uses the documented safe in-memory reinsertion adaptation and keeps the screen
open when no capacity exists.

Checks: `python3 tools/oracle/inventory_interaction_audit.py
../.local/minecraft/client-b1.7.3.jar` PASS; focused Python audit/UI tests 7
PASS; `cargo test --locked --offline -p beta-viewer --all-targets` PASS (17
library and 40 viewer tests plus examples); fmt, beta-viewer clippy with
`-D warnings`, and `git diff --check` PASS. An additional fixture-driven Rust
test compares cursor and all 36 slots after each of the 14 native click states;
the native close/world-drop state is excluded because viewer intentionally uses
the safe reinsertion adaptation. `python3 tools/check.py` PASS: 214 Python tests
(18 opt-in skips), workspace fmt/check/clippy, all-target Rust tests, and docs.
No persistence, outside-drop, shift transfer, crafting, armor, item use or
survival behavior is claimed. The viewer was not opened against the user's
modified world; no world files were read or changed for this acceptance.

## HEALTH-001-C02 — acceptance

Accepted Agy `0d9fe94395de68f07e7c8d448f737df75e683ed1` after native audit
`bcabdd6c05a9c7321eae121d93de894f7a51aa88`. Saved `Player.Health` is a signed
Short; the pinned renderer uses background/full/half UV `(16,0)`, `(52,0)`,
`(61,0)` for 10 cells. Viewer displays saved values, clamps to 0..20 and uses 20
as its missing/malformed-data fallback; the native NBT reader uses 10 when the
tag is absent. This fallback difference is explicit.

Native audit and five HUD audit tests PASS. `cargo test --locked --offline
-p beta-viewer --all-targets` PASS (17 library + 44 viewer tests and examples);
viewer clippy `-D warnings` PASS. Full `python3 tools/check.py` PASS: 214 Python
tests (18 opt-in skips), workspace fmt/check/clippy, all-target Rust and doc
tests. No health simulation, save writes or screenshot/pixel-parity claim.

## FLUID-RENDER-001-C02 — acceptance

Accepted Agy implementation `5df8eb6` and overlap-test correction `ceb4e23`.
The viewer keeps packed fluid vertices static between scene rebuilds, sorts
six-index quad groups back-to-front with stable source order on ties, and
preserves the six source vertices within each quad. Candidate scene/fluid caches
and the replacement fluid GPU buffer pair are prepared before publication;
opaque-chunk GPU transactional behavior is outside this card.

Independent review confirmed per-frame fluid vertex upload is zero and each
quad uploads six `u32` indices (24 bytes). The fixture includes intersecting
projected quads with overlapping depth ranges `[4,6]` and `[4.3,5.3]`, distinct
center distances, and source-order assertions. Checked byte/count conversions
and buffer bounds are covered. `cargo test --locked --offline -p beta-viewer`
passed on merged main (17 library + 49 viewer + doc tests); Agy recorded passing
clippy, fmt, `git diff --check`, and full `python3 tools/check.py` (214 Python
tests, 18 opt-in skips, workspace Rust checks).

For the previously observed 9,768-vertex scene, the calculated dynamic payload
is 39,072 index bytes/frame versus 312,576 prior repacked vertex bytes (8x by
payload count only). No FPS or percentile claim is made. Xvfb smoke was
inconclusive: timeout after launch, black capture, and a separate X server
listener/ownership failure. No successful visual check is claimed. Overall
game estimate moves from about 33% to **34%**; GitHub push remains deferred
until the next 5–10 percentage-point batch.

## LIGHT-UPDATE-001-C01 — native block edit light oracle (accepted)

The synthetic-only oracle now drives the original `fd.a(x,y,z,id,meta)` edit,
its bounded `fd.a(eb,bounds)` queue, and `fd.j()` drain. Five scenarios record
complete bounded initial/final blocks, metadata, opacity/emission inputs,
height-map exceptions and raw block/sky nibbles using explicit domain defaults
plus sorted exception rows. They include stone removal/placement, an opaque roof
at the sky boundary, and the loaded x=31/unloaded x=32 edge. Unloaded cells are
sentinels, never interpreted as air. Native `lm.c()` initialization's sky
profile (`0` at y=0, `15` at y=1..127) is encoded in each domain. Query ordering
and combined light are captured; no callback order is inferred.

The manifest pins the original client JAR, `fd/lm/wi/uu/eb/st` classes, Java
source, inputs and output. `python3 tools/oracle/light_update_audit.py --jar
../.local/minecraft/client-b1.7.3.jar` passes two fresh native captures (2,322
rows; output SHA-256 `effa63e2c14cb76962b1023a07c60f4e9fcf6e55f4db62695f78b7013e5d02cb`).
The six focused Python tests pass, including wrong-JAR and malformed/mutated
evidence rejection. An independent review reconstructed each full domain and
matched all five initial digests.

Frozen A01 API (concrete Rust signature):

```rust
pub fn relight<F>(
    &mut self,
    changed: (i32, i32, i32),
    max_visited_cells: usize,
    material: F,
) -> Result<RelightResult, RelightError>
where
    F: Fn(u8, u8) -> (u8, u8), // (native opacity, native emission)
```

`MAX_RELIGHT_CELLS` is exactly `3 * 3 * 128 * 256 = 294_912`, the maximum
number of cells in C01's nine loaded chunks. `max_visited_cells` must be in
`1..=MAX_RELIGHT_CELLS`; it counts distinct loaded cells dequeued by the
deterministic update work queue. A smaller caller limit that is exhausted
returns `RelightError::QueueLimitExceeded` and leaves `self` byte-for-byte
unchanged; limits are never silently clamped. Invalid limits, an unloaded edit
cell, invalid material properties, or an internal chunk access failure also
return an error without publishing partial light changes. Material opacity uses
the native unsigned-byte domain `0..=255` (native stone ID 1 has opacity 255);
emission is restricted to `0..=15`. Native opacity zero is treated as
attenuation one by the update routine, while opacity `>=15` blocks propagated
light unless an emission source overrides it.

`RelightResult` contains sorted `changed_cells` entries with world `(x,y,z)` and
the final block/sky nibbles, a sorted/deduplicated `dirty_chunks` list, and a
sorted/deduplicated `unloaded_neighbors` list of world cell coordinates. Queue
expansion uses only the six cardinal cells; unloaded cells are reported and
never read as air or mutated. Viewer invokes this API on its disposable edited
candidate with `MAX_RELIGHT_CELLS`, then publishes block state, duplicate chunk
data, light, meshes and fluid caches in one transaction. Emission transitions,
fluid ticks, diagonal propagation shortcuts, chunk loading, persistence and
general world simulation remain excluded.

## WORLD-SELECT-001-C02 — review implementation notes (pending A02 integration)

Native menu audit and Python audit test pass. Review found that the A02 snapshot
on `agy/development` still exposed rows only in the titlebar, so this verification
worktree now carries a direct Codex implementation of the visible two-screen
flow: main menu with Singleplayer, a rendered list with disabled-row reasons,
mouse hit-testing aligned with rendered rows/buttons, keyboard navigation,
cancel-to-parent, and explicit activation without preselecting a world. Dynamic
selected-world loading remains guarded by the existing disposable snapshot API.

`cargo test --locked --offline -p beta-viewer --all-targets` passes (24 library,
51 viewer, and example tests); `cargo test --locked --offline -p beta-core --test
light_update_fixture` passes four tests; `python3 tools/oracle/world_select_audit.py`
and its unittest pass; full `python3 tools/check.py` passes (222 Python tests,
18 opt-in skips, workspace fmt/check/clippy/all-target/doc tests). The local
user-world manifest matches all six source files by size and SHA-256. An Xvfb
launch could not be visually confirmed because the final wrapper failed to open
its X server. No world was selected, copied, or modified.

This is a verification-branch review fix and is not yet integrated into
`agy/development`; that branch's A02 status remains `in_progress` at `05e8aec`.
Therefore C02 remains pending, the completion estimate stays at about 35%, and
no main/GitHub integration is claimed.

## User follow-up 2026-11-09 — shadow report and final native fidelity

Documentation-only request: retained the user's unmodified Rust-viewer PNG at
`docs/bug-reports/light-update-002-after-break.png` (SHA-256
`64fff96adb875c64df1198c94b8fe541b9da6084ed4129d93ff6661e183ceaa9`).
Added planned `LIGHT-UPDATE-002` with a native/Rust reproduction, light-state
capture and visual regression boundary; cause and fix remain unconfirmed.
Added planned `MENU-PARITY-001` for the temporary menu's font/resources/layout/
scaling/input deviations. Updated requirements, known issues, roadmap and
progress; corrected the obsolete claim that no edit relighting exists.
Both follow-ups remain backlog entries, with no active queue/status changes.
Validation: `git diff --check`, new document links and PNG hash checked.
No engine changes or gameplay tests; estimate remains about 35%.

## Parallel follow-up — WORLD-SELECT accepted; material light corrections

The user's new permission allows three independent workers. They ran on
`gpt-6-luna`/low after disclosure that the requested 5.6 model was unavailable.
World-selection implementation used `agy/development`; shadow/menu native
audits used their own assigned worktrees. No nested delegation was used.

Reviewed Agy `744898d` and safety amendment `6876aa5` (integrated as `5e0251b`):
catalog sorting, no auto-selection, strict pin/folder names, symlink directories,
changed-source hashes, fail-closed reads, disposable snapshots and dynamic
spawn-centered5x5 loading. Coordinator `tools/viewer_smoke.py` verified actual
Xvfb main/list/cancel/quit and selected-world-to-game paths; screenshots were
inspected and original six source files retained their manifest hashes. Xvfb's
socket needed the approved sandbox escalation; earlier failed attempts are not
counted as successful captures. WORLD-SELECT-C02 is accepted functionally;
original menu appearance and exact client input behavior remain a separate task.

Native material evidence from worker commits `a2941b3`, `7c4fa58`, `0a93e87`
pins all256 original registry entries and8159 rows of complete synthetic
pre-edit state/height exceptions plus samples. Coordinator's direct engine
contribution `1c83d2c` adds native opacity lookup, uses it in the viewer, and
requires the current cell to have opacity0 before assigning direct skylight.
The native water-place regression failed with15 vs12 before that second fix;
all19 sampled after-light states in three scenes now match, alongside the old
four light-update tests. The exact reported user scene, general native queue,
height-map propagation, and leaf metadata8 notifications are not accepted.
LIGHT-UPDATE-002 therefore remains open; no percentage is added for these fixes.

MENU-PARITY native numeric/resource evidence was integrated from `8c547cf`;
native frame capture is tracked separately in its handoff. No font live-call
claim is made for the derived metrics. The task board also rejects duplicate
JSON keys after a merged duplicate had silently reverted WORLD-SELECT-C01 to
pending, and now permits up to three active cards per role. Nine queue tests
pass, including the real duplicate-status regression and parallel activity.

Final combined workspace check:234 Python tests,18 opt-in skips, fmt/check/clippy,
Rust all-target and doc tests PASS; native material/menu/world-selector audits
also pass in their stated scopes. Read-only final viewer smoke and build pass.
WORLD-SELECT adds about1 interface point, giving **≈36%**; GitHub push remains
deferred to the next5–10 point batch (around40%).

## Full-domain light diagnostics

Coordinator added `crates/beta-core/examples/light_snapshot_probe.rs`, a bounded
stdin diagnostic over the independent V2 corpus from worker `f0dcc3e`
(integrated `8d010b7`). The native fixture contains 44806 rows /2769192 bytes;
SHA-256 `d12c5ba682813944647dbe3ac74e7d61235684d122cf40e8d9bc5440b78d8222`.
Each step starts from the preceding native snapshot and compares all294912
cells, separately counting light, ID and metadata differences. It does not
compare Rust height maps, GPU frames or accumulated Rust state across steps.

Command: `cargo run --quiet --locked --offline -p beta-core --example
light_snapshot_probe < tests/fixtures/light_material/native_edits_v2.tsv`.
The actual run exited1, with reports in
`artifacts/light-full-state-comparison.tsv` and `.log`:

| Case/phase | Light mismatches | ID | Metadata |
| --- | ---: | ---: | ---: |
| canopy place | 0 | 0 | 0 |
| canopy remove | 0 | 0 | 12 |
| water place/remove (each) | 0 | 0 | 0 |
| leaf place | 2107 | 0 | 0 |
| leaf remove | 0 | 0 | 0 |
| glowstone edge place | 6195 | 0 | 0 |
| glowstone edge remove | 3852 | 0 | 0 |

This confirms remaining propagation defects beyond the accepted probes;
it is explicitly a failing diagnostic, not a passed parity suite. Some native
glowstone differences also affect y0 beyond the submitted local scan. The
reported user camera/edit sequence is still unavailable, so no exact screenshot
fix is claimed. No readiness point is added for this investigation.

## Expanded batch integration

Accepted worker performance commit `60dd38e` as `c622882` after reviewing the
column cache and reproducing the release benchmark. Coordinator output digests
for all eight complete scenes/results match the corrected baseline. The V2
full-domain mismatch table also remains byte-identical before/after caching.
The initial benchmark missed water placement when its air target was absent
from sparse state exceptions; coordinator caught this and required unconditional
replacement plus native sample validation before accepting the corrected runs.
The three fixture medians improved from1237/1273/1286us to520/533/683us. No
general FPS, 25-chunk workload or additional readiness point is claimed.

Native synthetic menu captures and `hi` metadata reader now cover conversion
flags, corrupt-primary fallback/filtering, short-list centering, selection and
Return/Cancel/Escape in disposable runtimes. Final Return PNGs match selected
PNGs exactly at both scales. The larger-profile list unexpectedly omits the
conversion row despite unchanged metadata hashes; C01 remains open for this
reference discrepancy and final paired presentation review. No user saves or
original assets were committed/modified.

Final expanded `python3 tools/check.py`:244 Python tests,18 opt-in skips, all
workspace fmt/check/clippy -D warnings, Rust all-target and doc tests PASS.
The last capture-helper fix was additionally checked by all9 focused menu
tests. Root directly reran V2 native audit (two fresh identical captures), the
release benchmark and the full-state diagnostic (expected FAIL, not pass).
Final `cargo build --locked --offline -p beta-viewer` and approved Xvfb
`tools/viewer_smoke.py --enter-world` PASS; screenshot inspected and all six
source files still matched the original save manifest before/after the run.

Three workers completed and are idle with clean worktrees; coordinator keeps
the two native C01 investigations open. Local main integration follows this
record; GitHub is still deferred to the agreed5–10 point interval. Readiness
remains **≈36%**. Next: general light propagation/height-map and reference menu
discrepancy, then native menu implementation and fuller survival systems.

## 2026-11-09 — menu gap and water simulation contracts

Recorded the user's current 720×480 main-menu screenshot as a concrete visual
defect: flat blue background, temporary bitmap text and plain buttons instead of
the original panorama/title/gui presentation. Updated MENU-PARITY-001 criteria
to include both native reference profiles, empty/filled list, hover/press and
resize. The existing GUI-scale-3 missing conversion row remains a separate open
reference issue; it no longer blocks starting A01 on already-confirmed frames.

Added WATER-SIM-001 for native water block ticks/flow/sources and bounded 20Hz
viewer scheduling, plus WATER-MOVE-001 for the player's swimming, submersion and
water drag. Both begin with direct original-client traces; water mesh rendering
is not described as simulation. Queue and both role status files have pending
entries. No engine behavior or readiness percentage changed.

Validation: `python3 -m json.tool` accepted queue and both role status files;
`git diff --check` passed. This documentation/queue preparation did not run the
game test suite or native capture. No original assets or world saves changed.

## 2026-11-10 — overhead block lighting probe

Integrated `0d358f3` as `11acf0b`. Added a native synthetic place/remove stone
case above an illuminated cell. Two original captures are byte-identical;
native sky light is 15→14→15 and height-map column is 64→66→64. The Rust
full-domain diagnostic reports zero block/sky, ID, and metadata differences for
the new case across 294,912 cells per phase. I reran the native V2 audit and its
seven Python tests; the Rust snapshot probe matches the new case but still exits
with the pre-existing leaf/glowstone diagnostic failures. This synthetic scene
does not reproduce the user's black screenshot and does not check Rust height
maps, mesh/GPU vertex light, or cumulative engine edits. The
`LIGHT-UPDATE-002-C01` investigation remains open; readiness is unchanged.

## 2026-11-10 — BLOCK-PLACEMENT-002 C01 native action corpus

Integrated native corpus commit `52895e9` as `ac468ab` and independently reran
`python3 tools/oracle/placement_corpus.py` plus
`python3 -m unittest tests.python.test_block_placement_corpus -v`: 16 cases,
five tests pass. The live runner uses the pinned Beta 1.7.3 JAR, captures twice
per native process and verifies a second fresh JVM capture; exact fixture hash
is `a345606c7428cef80c91f1ade70f089cd08939283fd273dec2f01b8343f9d9ef`.
Native ray trace hits ID 31 on six center-axis probes; the native placement
controller removes it and consumes the item in these exact setups. Ordinary
stone placement, repeated click, occupied target, chunk edge and y=127 limit
are recorded. The minimal byte-array worlds have zero light, so this corpus
cannot explain the user's black shadow. C01 is complete for the bounded action
contract, while general light parity remains under LIGHT-UPDATE-002. The next
eligible Rust implementation follows after the in-progress menu card clears.

### BLOCK-PLACEMENT-002 C01 ray-shape extension

Integrated `903b192` as `f3f1cfe`. The separate tall-grass ray corpus keeps the
original 16 action rows untouched and adds 14 deterministic native rays with
raw hit coordinates, including interior, outside and inclusive-boundary cases.
The live runner checks pinned JAR and `fd/bt/vf/uu/ru` class/method evidence and
repeats identical captures. Exact output SHA is
`84e9e5f6f85450ba796b6dd935da529e0f7121403ddda8c101ab942ed4509e1d`; input SHA
is `a16a944c25e838449a4fc9fb7e1b83d67a98a0f72f61b6dafdfbc05969711682`.
Original registry/bytecode identifies ID31 as tallgrass (`uu.Y`, `ru`), whose
selection box is X/Z [0.1, 0.9], Y [0, 0.8] with Java f32 boundary conversion.
It is a cuboid. The coordinator reran both native corpus verifiers and seven
focused tests; all passed. Generic item placement remains separately constrained
by the 16 action rows; zero light in those minimal worlds does not settle the
reported shadow.

### BLOCK-PLACEMENT-002 C02 bounded acceptance

The fixture-driven Rust test compares all 16 native action rows on result and
target/adjacent ID+metadata, including the y=127 rejection. Native tallgrass
shape has a separate 14-ray fixture; viewer edits sync all changed cells before
lighting/mesh rebuild. Both native corpus verifiers and the exact Rust action
test passed; core/viewer all-target tests, clippy `-D warnings`, fmt and
diff-check passed on the reviewed snapshot. Scope excludes inventory decrement,
general item/survival placement, and lighting parity. Native action fixtures have
zero light, so they do not diagnose the reported shadow.

### WATER-SIM-001 C01 bounded native tick corpus

Integrated `b2bdd29` as `9dd2434`. The pinned original-client adapter invokes
the actual `fd.a(false)` due-time scheduler over synthetic byte-array chunks and
captures nine scenes, 158 ordered setup/tick events, queue snapshots and complete
100-cell state after each step. Two independent JVM processes matched byte for
byte; frozen output SHA-256 is
`cf829ee9aa63bdf2ace25104c36e9cc84eb9c6b1e92c1607573e8f18008f5276`. Fixture
audit and seven Python regressions pass. Verified cases include falling, decay,
blocked flow, two-step horizontal spread and scheduler ordering. All chunks are
loaded. Source formation and unloaded-neighbor behavior remain explicitly open;
the two-adjacent-sources row is observation-only and does not establish a rule.


## WATER-SIM-001-C01 — расширен эталон и подключён строгий runner

- Принят Agy snapshot `a41a2be` в Codex commit `6e00052`: bounded Rust transition и probe покрывают девять базовых и четыре source-formation сценария. Проверены упорядоченные edits/schedule/neighbor events, очередь и все 100 ID/meta ячеек каждого шага. Source claim ограничен зафиксированными входами.
- Добавлен `water-tick` strict parity runner. Он проверяет две воспроизводимые native captures обоих corpora, затем сравнивает Rust probe с полным native transcript/state. `python3 tools/parity/run.py water-tick --strict` → PASS на 13 сценах; отчёт `artifacts/parity/water-tick/run-scs93bp4/report.json`.
- `python3 -m unittest tests.python.test_water_tick_corpus tests.python.test_water_tick_runner -v` → PASS: 15. `cargo test --locked --offline -p beta-core --test water_tick_fixture -- --nocapture` → PASS: 3 test functions.
- Не заявлены world-wide random ticks, unloaded neighbors, lava, persistence, buckets или viewer scheduling. Следующая функциональная зависимость — WATER-SIM-001-A02.


## WATER-MOVE-001-C01 — native water movement baseline

- Integrated oracle commit `5db9d89` as `7bbf867`. Pinned native liquid travel/contact methods and captured seven synthetic scenarios over 72 ordered movement states; the live corpus repeats two JVM runs byte-identically (output SHA-256 `d5025963b822812c8f299aacc9ebf14eb959cb6c16feb101a2f7278e466ee044`).
- `python3 tools/oracle/water_movement_corpus.py` → PASS; `python3 -m unittest tests.python.test_water_movement_corpus -v` → PASS: 3 tests; `git diff --check` → PASS.
- Scope is native travel/contact on a synthetic sparse world; this is not full client input/controller parity, no Rust comparison, drowning, lava, multiplayer, or save-world claim. `MOVE-001-C03` dependency was already accepted.


## WATER-SIM-001-A02 — интегрирован промежуточный viewer adapter

- Принят reviewable Agy commit `606ce8a` как Codex `afd10ae`. Добавлен fixed 50 ms logical clock, bounded queue batch processing, candidate scene/relight/mesh publication и атомарное поведение при ошибке. Viewer меняет только in-memory snapshot.
- Это **не завершённая A02**: live-world start/edit scheduling пока не подключён, default queue пуст. Native callback/seed oracle поручен отдельно; до его приёмки A02 остаётся in progress и fluid gameplay parity не заявляется.
- Проверки на объединённой ревизии: `cargo test --locked --offline -p beta-viewer --all-targets` → PASS (34 library, 58 binary, 4 example tests); `cargo clippy --locked --offline -p beta-viewer --all-targets -- -D warnings` → PASS; `cargo fmt --all -- --check` → PASS. Core water fixture ранее PASS (3 test functions, все 13 сцен).


## WATER-SIM-001-C01 — bounded schedule seeding captured

- Integrated native fixture commit `6aae7d9` as `7db22f8`. Separate versioned `water-tick-seeding-1` corpus captures direct ID 8 placement, adjacent solid placement beside still water, and support removal beneath still water. It records native neighbor callback order, duplicate schedule requests, and the single deduplicated delay-5 queue entry. Nine loaded synthetic byte-array chunks, three scenes, no due ticks.
- Two independent JVM captures are byte-identical; native output SHA-256 `25e2b65c7b96bcbdfb5f9c8197e6e45ffb5df6142d1921a4ccb42839681d965e`. `python3 tools/oracle/water_schedule_corpus.py` → PASS. Combined water oracle/runner Python tests → 19 PASS. `python3 tools/parity/run.py water-tick --strict` → PASS for all 13 transition/source cases; schedule-trigger cases still await Rust A02 integration.
- The trigger evidence is limited to these three synthetic actions. Chunk-load initialization, arbitrary neighbor blocks, randomized ticking, lava and persistence remain unclaimed.


## WATER-MOVE-001-C02 — bounded water movement integration

- Added viewer-scene water query and connected the native bounded water-contact/travel path to `MotionController`; dry travel stays on its prior path. Fixed-step controller output is identical under 20/30/60/144 Hz frame partition.
- Pure Rust travel matches all seven native scenarios and 72 ordered states/raw float words; `python3 tools/parity/run.py movement --strict` still matches every dry native state.
- `python3 tools/check.py` → PASS: 284 Python tests (18 opt-in skipped), fmt, workspace check, clippy `-D warnings`, all Rust targets and doc tests. Focused water-query/controller tests pass.
- GUI capture was unavailable, so no visual pixel claim. This acceptance covers supplied water ID 8/9 cells and solid colliders only; it does not cover lava, drowning, multiplayer, or full keyboard/client scheduling.


## WATER-SIM-001-C02 — bounded runtime and mesh review (accepted)

- Accepted owner A02 status/handoff at clean Agy snapshot `328e629`. The runtime source matches the reviewed Codex production source; the Codex-only delta is the focused dirty-fluid-mesh regression.
- `python3 tools/parity/run.py water-tick --strict` → PASS on 13 native transition/source scenes, 16 ordered tick executions, zero mismatches; report `artifacts/parity/water-tick/run-wg746qah/report.json`.
- `python3 tools/parity/run.py water-schedule --strict` → PASS on three native edit/neighbor/schedule cases, 16 ordered events and full state; report `artifacts/parity/water-schedule/run-ept6igw9/report.json`.
- Added `native_flow_tick_changes_only_the_fluid_mesh_in_its_touched_chunk`: a captured flow-decay tick removes water from the selected chunk mesh while the unrelated loaded chunk mesh stays exactly equal.
- On Agy `328e629`: `cargo fmt --all -- --check`, core and viewer all-target tests, viewer clippy `-D warnings`, and `git diff --check` → PASS. `python3 tools/check.py` on the matching Codex production source → PASS: 284 Python tests (18 opt-in skipped), workspace fmt/check/clippy, all targets and docs.
- Agy's bounded release edit benchmark reports p50 617–628 µs on three material scenes with unchanged state/result digests; this is not an overall FPS claim.
- Supported seeding remains limited to direct flowing-water placement, one captured east-adjacent solid placement, and removal of the directly-below support. World-load seeding, general neighbors, lava, unloaded-chunk flow, persistence, and full visual parity are not claimed.

## WATER-MOVE-001 — Wayland play smoke follow-up

- On 2026-11-11 the viewer was launched in the active Wayland session and the user confirmed moving and jumping in the loaded scene. The run's stderr repeatedly reported `water travel: TooManyColliders`; the old water-motion API cap was 128, while `Scene::colliders_in` can return a denser local set.
- Raised the still-bounded cap to 512, matching `MAX_WATER_MOTION_CELLS`. Added a regression that accepts 129 colliders and retains atomic rejection at 513. Native movement fixture remains exact.
- `cargo fmt --all -- --check`, `cargo test --locked --offline -p beta-core --test water_movement_fixture`, `cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings`, and `python3 tools/check.py` → PASS (284 Python tests, 18 opt-in skips, workspace check/clippy/all-target/doc tests).
- This is a bounded error-path fix; no underwater movement screenshot or post-fix interactive retest has been captured. It does not add a completion percentage.

## LIGHT-UPDATE-002 — Wayland repro captured

- On 2026-11-11 the user reproduced the black band under a horizontal row of placed stone blocks in the Rust viewer. The 867×336 capture is `docs/bug-reports/light-update-002-wayland-repro.png`, SHA-256 `7e9766500003c6d163b08e2ae9ba3738539dce4be811e3020ab24f8d086cafb8`.
- The user confirmed the black region appeared after placing stone, not merely that the frame showed a pre-existing shadow. A second 1278×719 capture is `docs/bug-reports/light-update-002-wayland-repro-2.png`, SHA-256 `10662d68c6146af0faf6fef0b7d703676a976e492b0921b39ee81145979250cb`.
- This establishes a repeatable Rust-side visual symptom, not its cause or native mismatch. Coordinates, exact edit sequence, failing-edit light/height-map/mesh/GPU state and a matching original-client frame remain unrecorded. The diagnostic run ended before the full failing-edit trace was retained; the source world was not edited.
- Next useful interactive capture: note the targeted block coordinates before each placement, then replay the same row in a disposable copy in original Beta 1.7.3 and compare underside lighting. Keep the screenshot as the repro input; do not change the relight algorithm until that native comparison identifies a mismatch.

## Viewer grass, inventory cubes and basic crafting — bounded development

- The coordinator integrated internal-agent work on grass random callbacks and full-cube item icons. Viewer grass selection uses 80 coordinate candidates per loaded chunk and the native-tested grass callback, applies at most one edit per tick, relights and rebuilds dirty chunks. World RNG state, active chunk ordering, skipped callbacks after an edit, boundary cells and other random-ticking blocks remain incomplete; it is not full native scheduling. The original save is read only.
- The HUD draws supported block IDs 1, 3, 4, 17 and 35 as projected cubes in inventory, hotbar and cursor. The model geometry has a native fixture, but face lighting, depth and final pixels have not been compared with a matching original-client frame. The renderer has not received an interactive GPU smoke test for this change.
- The coordinator added a small 2×2 recipe subset and `BasicCraftingOracle`, which queried the pinned original client for 22 cases (logs, sticks, wooden pressure plate, crafting table and an invalid grid). `javac`/`java` output compared byte-for-byte with `tests/fixtures/basic_crafting/native.tsv`; `cargo test --locked --offline -p beta-core basic_crafting` passes. Crafting UI, item consumption, recipe registry and remaining recipes are not connected or claimed.
- Integrated checks: `cargo fmt --all`; `cargo test --locked --offline -p beta-viewer --all-targets`; `cargo clippy --locked --offline -p beta-core -p beta-viewer --all-targets -- -D warnings`; `git diff --check` — PASS. Full workspace checks and live visual review remain outstanding.
- Approximate total completion remains 50%; the next step is interactive verification, native-matched scheduling and connecting crafting slots and recipes.

## Inventory cube ordering and grass follow-up

- The user reported inverted block icons and persistent green grass beneath placed logs. Cube face ordering was reversed while retaining the model transform captured from the original client. A CPU regression checks the projected top face and submission order; an interactive GPU comparison is still required.
- Grass behaviour is not declared fixed by this investigation. The native fixture for a single opaque stone over grass records zero light inside the placed stone after relighting, and the existing native grass callback requires a random selection followed by a one-in-four decay draw. The original-client grass/light fixture checks and viewer/core selection tests pass, but the user scene and its elapsed time were not captured.
- A local selection-only simulation for 25 chunks, seed 17 and one chunk index found every cell visited in its coordinate-generator cycle, with a maximum interval of 7,781 ticks between selections for one cell; this is not a native world simulation or a bound on the complete viewer callback. Viewer chunk order, skipped callbacks and RNG state still differ from the original and need independent investigation. No accelerated or immediate grass-to-dirt transition was introduced.

## Bounded player inventory crafting

- Connected the existing native-observed 2×2 recipe subset to inventory grid/result hitboxes, rendering, cursor interaction and ingredient consumption. Added planks, crafting table and wooden pressure plate stacks; planks and crafting tables can be placed and harvested via the existing limited drop path. The original save is not written.
- Grid input and cursor stacks return to the inventory on close/focus loss; if storage is full the screen remains open. This temporary behaviour is not the original drop-on-close implementation. Output clicks return a full recipe stack for either button; independent native click parity, shift-click and crafting-grid item durability rendering remain unverified. The pressure plate is a flat icon and cannot yet be placed. The crafting table does not yet open a 3×3 interface. Only logs→planks, planks→sticks, table and wooden pressure plate recipes are supported.
- `python3 tools/check.py` passed: 293 Python tests, 18 opt-in skips, workspace fmt/check/clippy, all-target Rust tests and docs. The tests do not prove final GPU output or full native crafting interaction. Interactive Wayland verification remains outstanding.
- Two agents contributed inventory implementation and research. Mining cracks exist; block debris needs native particle capture. The inventory player model/skin is not implemented and lacks a native geometry/UV fixture. Total game completion remains approximately 50%.

## Mining edit performance and torch recipe

- Reduced copying during scene edits: chunk arrays use copy-on-write, preserving snapshot isolation, and the viewer builds replacement meshes only for dirty chunks rather than cloning both complete mesh caches. Publication still follows successful GPU preparation; ordering of fluid geometry is covered by a regression.
- An ignored debug-mode microbenchmark (100 operations, 204,800 fluid vertices per operation) measured old cache clone/replace/join at 1.342 s and the replacement path at 0.117 s on this run. This is a synthetic CPU substep, not a frame-time or end-to-end mining result. Release `relight_bench` preserved all scene/result digests; repeated medians overlapped around 0.36–0.49 ms after versus 0.38–0.44 ms before, so no independent relight speedup is claimed. Meshing, relighting and GPU upload remain synchronous; interactive performance must be checked.
- Added 2×2 torch crafting: coal or charcoal over a stick yields four torches. Seven valid and invalid grids and the item stack limit were captured from the pinned client and reproduced live. Torch icon and debug coal were added; placing or illuminating with a torch remains unsupported.
- `python3 tools/check.py` passed: 293 Python tests (18 opt-in skipped), workspace fmt/check/clippy, all-target tests and docs. The fluid microbenchmark and both fresh Java oracle comparisons passed separately. No Wayland visual or end-to-end mining latency measurement has been performed. Total completion remains approximately 50%.

## Bounded crafting-table screen and tool recipes

- Connected the placed crafting table to a 3×3 screen, reading the panel texture directly from the pinned client JAR. The screen uses native `it` slot coordinates and original `oo` panel dimensions; it accepts items, shows results and returns inventory/grid/cursor items atomically when closed. On insufficient capacity it keeps the screen open; this is a temporary safety behaviour, not the native drop-on-close contract.
- Added wooden and stone pickaxe, sword, shovel, axe and hoe recipes plus existing 2×2 recipes within 3×3. `TableCraftingOracle` reproduced 20 valid/invalid inputs from the pinned client; combined 2×2 extension fixture also matched a fresh client run. Mixed plank metadata is covered. These samples do not prove complete native recipe matching, interaction, timing or visual parity.
- `python3 tools/check.py` passed: 293 Python tests (18 opt-in skips), workspace format/check/clippy, all Rust targets and doc tests. Added a full state test crafting a pickaxe. There was no interactive GPU/Wayland test or matched original frame for the new screen. The user should verify opening/closing and inventory rendering in-game. Shift-click, complete recipes, table reach/validity and original full-inventory drop behaviour remain incomplete.
- Coordinator wrote core/oracle/GPU integration; the table state module was contributed by an internal agent. Local planning is intentionally ignored under `artifacts/`. Total completion remains approximately 50%, within the estimate's uncertainty.

## Mining edit latency and further crafting

- The user confirmed that workbench crafting works and reported that mining still hitches compared with the original. Added air-ID fast rejection before full state decoding in selected chunk meshing; traversal order and non-air handling remain unchanged. An agent's synthetic release microbenchmark reported 300 selected meshes on a sparse scene at 167.5 ms before and 104.0 ms after, with equal mesh counts and signature; dense timings were within noise. This is not a measurement of click-to-frame latency. Reproduction helper is local under ignored `artifacts/`.
- Viewer edit rebuild now avoids joining and uploading fluid buffers when all replacement meshes have identical raw float words and colors. Regressions cover unchanged meshes, removal, color and signed-zero changes. Climate samples are requested only for tinted blocks; their sampler is query-order independent. GPU execution remains asynchronous and relight/meshing still run on the main thread.
- Added optional `BETA_TRACE_EDIT_TIMING=1` CPU diagnostics for successful edits and rebuilds, including relight, mesh/fluid generation, GPU buffer preparation and total milliseconds. These measurements do not include GPU completion and need an interactive reproduction on the user's hardware.
- Added iron tools, bread, paper and bow 3×3 recipes plus a debug-only material loadout. Fresh pinned-client Java output matches the 32-case fixture, including negative cases. Existing item use, world sources and complete recipe/click parity remain incomplete.
- `python3 tools/check.py` passed: 293 Python tests (18 opt-in skips), workspace fmt/check/clippy, all Rust targets and doc tests. The workbench scenario and raw fluid equality are separately covered by Rust tests. No new GPU or end-to-end mining timing has been captured. Approximate total completion remains 50%.

## Section mesh rebuild

- Internal agents inspected the pinned Beta client bytecode (`n`, `dk`, `fd`): world rendering uses 16³ sections and queues sections intersecting the changed block with a one-block border. This inspection does not prove pixel or frame-time parity. The coordinator integrated a section mesh API and viewer-side cache; storage remains 16×128×16. Changes to block state or light invalidate nearby sections, while water retains the existing chunk-based path. GPU preparation and section meshing remain synchronous.
- `python3 tools/check.py` passed (293 Python tests, 18 skipped, workspace formatting, check, clippy, all-target and doc tests); `python3 tools/parity/run.py geometry --strict` passed. Section regressions compare indexed triangle attributes against full chunk meshes, and exercise invalidation at chunk and section boundaries and for both light channels.
- `cargo test --release --locked --offline -p beta-viewer benchmark_full_chunk_and_single_section_mesh_builds -- --ignored --nocapture`: synthetic 40 full-chunk builds 490.518 ms, single-section builds 54.756 ms. This measures only meshing on a uniform checkerboard, not edit latency, GPU completion or actual world performance. More than one section may be invalidated; initial loading and memory consumption may increase due to retaining section and combined chunk meshes. Interactive testing remains necessary. Total completion estimate remains approximately 50%.

## Parallel crafting and section GPU work

- Internal agents independently implemented per-section GPU buffers and removed the duplicate combined CPU chunk mesh, expanded crafting, and audited original metadata matching; the coordinator reviewed and integrated their changes. GPU publication remains staged, with aggregate chunk mesh limits validated. Runtime performance and interactive GPU output have not yet been measured after this change; extra section draw calls may affect frame performance.
- Added captured diamond/gold tools, bowl, chest and furnace recipes, plus ingredient metadata cases. Chest and furnace are supported as inventory stacks and use cube icons captured from the pinned client; tests cover crafting result, rendering and pickup to cursor. Their world placement and container behavior remain unsupported, as do full recipe and GUI parity.
- `python3 tools/check.py` passed: 295 Python tests (18 skipped), workspace fmt/check/clippy, all-target Rust tests and docs. Python includes two repeatable pinned-client inventory cube oracle captures; crafting fixtures include repeated original-client recipe captures. Local-only roadmap updated under ignored `artifacts/`. Overall completion remains approximately 50%.

## Gameplay cycle foundations

- Internal agents captured original client placement for log metadata 2/3 and wool metadata 14; selected log metadata 3 is now placeable and consumes the selected stack. They also connected the native seeded gravel drop callback, inventory stack and cube icon. In the actual viewer the flint outcome is still rejected because dropped-item rendering accepts cube blocks only; tests of the flint callback and pickup use an injected renderability predicate and do not prove the in-game flint path.
- Added an in-memory Player.Inventory NBT updater: it preserves opaque armor entries and unrelated fields, rejects malformed/unsupported entries and refuses to discard unknown stack fields on removal or identity change. This is not native serialization parity, disk persistence or a save-game feature; the viewer still does not save the player's changes.
- Python tests including fresh native captures passed in `python3 tools/check.py`; initial workspace run then found two Clippy style errors in the new module, which were fixed. Follow-up `cargo fmt --all -- --check`, workspace clippy with `-D warnings`, all-target Rust tests and doc tests passed. Local gameplay priorities remain under ignored `artifacts/`. No interactive GPU/playthrough verification was performed. Estimate remains approximately 50%.

## Torch interaction, dropped sprites and in-memory save foundations

- Internal agents captured native torch placement/light (17 cases) and selection geometry (16 metadata states, six rays each), and implemented placement, targeting, breaking and drop integration. Native placement on a fence is captured but not supported by the viewer because fence targeting remains unsupported. Other shapes and full gameplay behavior are not claimed. The coordinator reviewed and fixed terrain versus items atlas routing for dropped torch and flint sprites.
- Native dropped-flint sprite vertices and transforms were captured twice; the stub supplies the item icon and camera holder, so this is not complete native renderer or pixel parity. Fixture-driven Rust tests compare vertices/UV and transforms. Interactive Wayland/GPU testing is still required.
- Added in-memory NBT Player.Inventory update, chunk-array replacement, append-only McRegion update and incremental HeightMap calculation. Tests cover preservation of unmodified data and in-memory NBT/region reload, including corrupt input and limits. Original HeightMap incremental cases were captured in 13 native scenarios. These APIs are not wired to a world-saving feature: HeightMap integration, tile entities, entities, player state and safe full-world copy/publication remain open. A full snapshot draft remains ignored under `artifacts/` due to unresolved symlink races.
- `python3 tools/check.py` passed: 299 Python tests (18 skipped), workspace fmt/check/clippy, all-target Rust tests and docs. The separate `drop_sprite_corpus.py`, `torch_placement_check.py`, `torch_ray_shape_check.py` and `height_map_check.py` ran against the pinned client with repeat-identical captures. Changes were made by coordinated internal agents and the coordinator. No claim of complete native behavior or 55% milestone without interactive acceptance and functional save.

## Save staging and food route

- Added a Unix-only full-tree staging snapshot API with descriptor-relative no-follow traversal, pre/post hashes, source-overlap checks and tests in temporary directories. It is not connected to the game; Windows returns unsupported. Directory and mount-table races are not fully excluded, source must remain stable, failures can leave a partial destination, and permissions/timestamps are not preserved. This is not an atomic or complete save-game operation.
- Extended the in-memory player NBT updater for Pos, Health, Air, Fire and inventory with types checked against a repeatable pinned-client oracle. Unmodeled fields and armor are retained; this is not connected to disk or runtime save.
- The food route now distinguishes a true ray miss from unsupported/unloaded targets before using held food, and tests the native passive-block fixture. Active-block routing is not claimed as native parity.
- `python3 tools/check.py` passed: 299 Python tests (18 skipped), workspace format/check/clippy, all-target Rust tests and docs; `player_save_state_check.py` was separately run on the pinned original client. No real-world snapshot or Wayland playthrough was run. The approximately 55% requested milestone has not been established; interactive gameplay and a working complete save remain open.

## Torch support, food and game-over evidence

- Internal agent captured 6 original-client torch support-loss scenarios: five wall/floor orientations on stone and an upright torch on fence. Production player block edits now remove affected torches when a recognized support becomes air, relight the affected cells and spawn a torch drop independently of the held item. Unknown replacement states, unloaded neighbors, and support changes outside the player interaction path are not covered. Interactive testing is still needed.
- Captured 96 additional original-client food-on-torch interactions and extended the passive-target route accordingly. Captures were repeated exactly. A separate headless native capture records game-over buttons and respawn request; the Rust `game_over` UI model is not connected to the app and does not implement world/player respawn.
- Added an original `qj` compatibility check for synthetic regions written by `region_edit::replace_local`; original reader returned replacement and neighbor NBT bytes exactly in repeated runs. This does not implement or validate complete gameplay persistence.
- `python3 tools/check.py` passed: 300 Python tests (18 skipped), workspace formatting, check, clippy, all-target Rust tests and doc tests. `torch_support_check.py` and `region_edit_native_check.py` additionally ran against the pinned client. The game-over oracle is executed by the Python suite. No Wayland playthrough performed. Overall completion remains approximately 50% and the requested 55% is not yet established.

## Leaf drops and chunk save composition

- Captured 144 leaf callback and shears cases from the pinned client, with repeat-identical output. Added leaf-to-sapling random drops, shears leaf drops, corresponding item stacks, inventory icons, production item spawning and pickup. Dropped leaves currently use a flat terrain sprite: original dropped-leaf geometry and interactive GPU appearance have not been verified. This does not add sapling placement or tree growth.
- Added an isolated, conservative in-memory compositor for a single edited region chunk, with checks for matching source data, a restricted block set, unchanged metadata/light and empty tile entities. Unknown NBT and unrelated region entries are retained. It does not incorporate runtime entity changes and is not connected to filesystem writes or the game; its restrictions are not native save-parity evidence. Complete saving, death/respawn and interactive validation remain open.
- Overall completion remains approximately 50%; the 55% milestone is not established.

## Sapling interactions, material recipes and roof-light diagnosis

- Three internal agents contributed independent sapling placement/ray captures, material recipes, and the synthetic light investigation; the coordinator integrated viewer placement, targeting, stack consumption and sapling drops. The original-client placement oracle repeats 1,800 cases and the ray oracle checks 16 metadata variants across six rays. Saplings may be placed in supported loaded-air situations above grass, dirt or farmland and recovered after breaking; growth, support-loss handling, the selection outline and interactive visual verification remain open.
- Added original-observed 2×2 recipes for four string to white wool and one bone to three bone meal. Application of bone meal and obtaining all ingredients are not claimed. The material oracle was compiled and its output matched the fixture.
- `python3 tools/oracle/light_roof_hole_check.py --native-only` passed repeat captures; its default Rust comparison reports 2,405/2,145 skylight cell mismatches in the close/open phases. An experimental broader propagation was rejected after regressing earlier light tests. The synthetic case does not prove the cause of the user's screenshot. No source world was modified.
- `python3 tools/oracle/sapling_placement_check.py`, `sapling_ray_shape_check.py`, `leaf_drop_check.py`, targeted Rust tests and the workspace check passed. No GUI playthrough was performed. Completion remains approximately 50%; the 55% milestone is not established.

## Wool dyes, sapling support and light pass cost

- Added white wool dye recipes to player 2×2 crafting; all 3,072 native wool metadata, dye and slot combinations matched, and a viewer test verifies result and ingredient consumption. Colored wool is rejected, as observed in those original-client cases.
- Added native-observed sapling support loss for player edits from grass/dirt/farmland to air/stone/sand; affected saplings are removed, relit and dropped after scene publication. Other support transitions, random or world-tick edits and low-light survival are not covered. Native support oracle passed 96 cases. The isolated sapling random-tick stage matched 384 native cases, but is not wired into gameplay: tree generation and the original scheduler are absent.
- Hoisted the loaded-neighbor-chunk check out of the sky-light height loop. In an independent release benchmark (three synthetic edit scenarios, seven series of 60 samples each, ABBA run order), median series p50 changed from 338–369 µs to 225–242 µs, with identical output digests; real FPS and the user's world were not measured. Roof-hole light parity remains broken, as documented in LIGHT-UPDATE-002.
- `python3 tools/oracle/sapling_support_check.py`, `sapling_tick_check.py`, the wool-dye fixture comparison and workspace check passed. No GUI playthrough was performed. Overall completion remains approximately 50%; 55% is not established.

## Limited wheat growth, dyes and tree generator evidence

- Connected wheat age changes for a narrow loaded, lit farmland scene to the existing bounded viewer random pass. The native crop formula is covered by existing fixtures; the viewer adapter checks neighbors, hydrated farmland metadata, light and RNG. It skips dark, unloaded and unsupported cases, publishes at most one natural edit per tick, and does not reproduce native active-chunk order or persisted world RNG. Growth has not been checked interactively; farmland simulation is still incomplete.
- Added nine native 2×2 dye mixing recipes. The original-client fixture covers all 3,072 pairs and slot positions; a viewer test checks the resulting stack and consumption.
- Added isolated native-observed birch generation (384 cases of ordered writes and RNG) and sapling generator selection/restoration (1,024 cases). Neither is connected to gameplay: tree block notifications, light, other tree generators and complete scheduling remain open. An in-memory birch-scene adapter checks loaded cells and applies a batch atomically but has the same lifecycle limitations.
- Wheat selection and breaking now use a native-observed ray shape, and item spawning is connected to wheat drop decisions using a callback that consumes the position draws in native order. A viewer test matches item IDs and subsequent world RNG across 2,048 native cases; original-client render/pickup and GUI behavior are not fully verified.
- The additional `light_sparse_check.py --native-only` fixture reproduces an original-client result contradicting an old unit test's neighbor-light assumption for its artificial prestate. Its Rust comparison is a diagnostic FAIL; no light regression test was weakened. This is distinct from proving the user's visual issue.
- Workspace checks, native birch/sapling generator, dye and wheat comparisons and targeted viewer tests passed. No GUI playthrough was run. Overall completion remains approximately 50%; 55% is not established.

## Watered farmland and workbench dye recipes

- Connected native-observed farmland moisture updates only when a loaded nearby water cell is known. With unknown weather and no known water the viewer skips the callback and its RNG draw; drying, rain and complete native scheduling are not implemented. Metadata changes publish via the existing bounded natural-edit path. The scene helper tested 352 compatible native fixture cases plus unknown-water and weather guards; visual testing remains open.
- Fixed 3×3 crafting-table support for the existing shapeless wool/dye and dye/dye recipes, including input slots outside a shared 2×2 window. A new native capture covers all 36,864 material, metadata and slot-pair cases, repeated byte-for-byte; a viewer test covers crafting from opposite corners.
- Added isolated atomic composition of birch-sapling removal, generation and failure restoration in copied scenes. It is not wired into gameplay and does not perform native world callbacks, light, height-map updates or scheduler behavior; these remain necessary before enabling real tree growth. Internal agents contributed farmland, tree composition and light-queue analysis; the coordinator integrated and verified this package.
- `python3 tools/check.py` passed, along with targeted native comparisons and viewer tests. The known roof-hole and sparse-light diagnostics remain divergent and their link to the user's screenshot is unproven. Completion remains approximately 50%; 55% is not established.

## Farmland removal, additional recipes and persistence evidence

- Player interactions now allow breaking farmland and dropping dirt. When an observed support transition changes farmland to air, stone, grass, dirt or sand, the wheat above is removed, relit and its drops spawned after scene publication. The original-client crop neighbor callback and drop/RNG output matched 384 synthetic cases; unsupported transitions, world-tick edits, full player-action RNG ordering and interactive verification remain open.
- Added native-observed crafting-table arrows and fishing rod recipes. Their item use is not implemented. Independent native captures also checked 192 birch-sapling callbacks against the isolated in-memory composition; world callbacks, light, height maps and scheduling are still not established, so growth is not enabled.
- `save_compositor_native_check.py` verified that a synthetic chunk retains its entity NBT and can be read by the original `qj` region reader. It did not test native entity loading or save a real world; runtime persistence remains absent.
- Native callback comparisons, targeted Rust tests and `python3 tools/check.py` passed. No GUI playthrough was performed. The roof-light issue remains open; overall completion remains approximately 50%, with 55% not established.

## Ore drops, save preparation and light queue evidence

- Connected sand, coal ore, iron ore, gold ore and diamond ore drops to player harvesting, using native mining-tool checks and captured drop/item data. Native sand/ore item icons and stack limits were checked. A viewer test covers coal pickup and the torch recipe. Placement and falling physics for sand, ore smelting, complete world updates and a GUI playthrough remain open.
- Added a restricted in-memory transaction composing player state and edits across multiple regions. A synthetic native check read three modified chunks, two unchanged neighbors and player NBT using original client readers, including negative region coordinates. It does not publish files, load a world, preserve live entities/ticks or handle GZIP level.dat; game saving is not connected.
- Added a test-only native light queue model and traces: 1,500 queue operations match the pinned client; roof and sparse native traces reproduce. This does not implement propagation or fix either known lighting discrepancy. A standalone initial-stage birch helper is not connected to the game; complete tree growth still requires proper updates.
- A Unix-only integration test snapshots a synthetic world to a new temporary folder, writes a composed candidate there, and loads the edited block and player health in a fresh process. This test has exclusive ownership of its temporary copy; multi-file publication is not crash-atomic and remains unavailable in gameplay. A native sand/gravel scheduled-tick fixture and an isolated decision model cover entity-vs-instant-fall branches, but falling-block entities, scheduling and notifications are not connected.
- `python3 tools/check.py` and targeted original-client oracles passed. The overall estimate remains approximately 50%; the requested 55% milestone is not established.

## Ore placement and isolated sparse skylight experiment

- Connected placement of gold and iron ore blocks from the selected stack. Two pinned-client captures cover all six faces for each ore; viewer tests cover placement and consumption. Sand placement and falling physics remain unsupported.
- Connected clay block drops: four clay balls are rendered, can be picked up and stack, with original block-drop fixture coverage. Complete drop RNG/physics parity and GUI playthrough remain open.
- Added a standalone experimental sparse skylight implementation. On the artificial all-air two-chunk scene it matches native light SHA and 685 processed regions. It is not connected to production relight and does not support roof geometry, opaque blocks, edit scheduling or block light; its synthetic runtime is not a game benchmark. The existing roof and sparse production discrepancies remain open.
- Targeted ore-placement tests and `light_sparse_experimental_check.py` passed. No GUI playthrough was performed. The overall estimate remains approximately 50%, with 55% not established.

## Isolated roof propagation, falling blocks and save publication

- The roof experiment starts from the native client's post-setter block state and native initial queue, then reproduces all 294,912 sky/block-light and ID cells in each close/open phase, processing 3,408/534 regions. It handles the synthetic stone/air scene only; Rust height-map updates and creation of the initial queue, arbitrary materials and production integration remain open. The original user-visible shadow is not claimed fixed.
- A native falling-block callback fixture checks 384 synthetic scenarios; its isolated Rust model injects movement/collision and world operation outcomes, so falling entities and sand physics remain disconnected from gameplay.
- A Linux-only standalone save-copy publication prototype stages a synthetic world into a new private directory, verifies baseline bytes, fsyncs and renames without replacement. Tests cover successful copy, preexisting destination and stale inputs. It assumes a quiescent source and exclusively controlled stable parent; crash fault injection, real entity/tick completeness and game integration remain open. Do not use it on user worlds.
- `light_roof_experimental_check.py`, `falling_entity_check.py`, save-publication tests and targeted ore placement tests passed. Full workspace checks and GUI status are recorded separately when complete. Overall readiness remains approximately 50%; 55% is not established.
- A subsequent separate roof-edit experiment also matches native post-edit light/IDs/height and the initial queue for the same two stone/air phases. It and the propagation experiment remain disconnected and have not been checked as a complete cumulative player edit. Falling-block collision is additionally checked for one tick on a stone floor across 12 native cases; it is not complete physics. Save-copy fault tests cover invalid inputs, symlinks and competing no-replace renames; failure after successful rename and crash recovery remain untested.

Follow-up: the independent cumulative roof experiment now matches both phases
after carrying forward Rust state; coverage is limited to synthetic stone/air
with a native initial state and does not prove general gameplay parity. A
35-row native falling-entity capture additionally covers multiple ticks, with
flat-floor and free-fall limitations. Gameplay readiness is now estimated at
approximately 51% for the accumulated functional farming, mining and crafting
changes since the prior estimate, not for the number of test-only experiments.

- An isolated metadata-only save adapter handles log and wool variants while
  rejecting entity-bearing chunks, changed light/IDs, stale source and other
  metadata. Two synthetic native qj/NBT reads and five adversarial tests pass;
  this does not connect it to world saving, cover runtime entities or prove
  lighting reconciliation. The total estimate remains approximately 51%.
- A generalized experimental light model reproduced zero sky, block-light, ID
  and height differences in ten pinned synthetic material/roof phases; leaf
  metadata originally differed in 12 cells after log removal because neighbor
  callbacks were absent. A follow-up experiment adds the native-observed leaf
  marking callback and removes those differences in these scenes. Its queue
  order is not compared in those phases; sparse
  uses a separate experiment. This is not production relight or visual parity.

## Leaf interactions and isolated chest serialization

- Leaves can now be targeted and broken, and removing a log marks nearby leaves
  for a bounded random decay pass. Native captures cover all leaf metadata and
  six ray directions, as well as 2,048 log-removal marking cases; viewer tests
  cover marking and decay. The scheduler, drop RNG and complete neighbor update
  sequence do not yet match the original, and no interactive playthrough was run.
- A standalone single-chest NBT codec was exercised by two original-client
  round trips. It handles 27 slots and retains supported item extension fields;
  it is not wired into world saving, the chest UI or gameplay.
- Grass breaking can yield seeds; 384 native harvest scenarios verify the
  chance and spawn RNG order for this callback. Corrected RNG consumption in
  other supported block drop paths against 2,560 native full-harvest cases,
  plus 256 sheared-leaf cases. Player-level RNG calls are not covered.
- Isolated chest click and shift-transfer adapters each match eight selected
  original-client scenarios twice; neither adapter is wired into gameplay.
- In the existing player inventory screen, right-clicking a slot containing a
  different item now swaps it with the cursor stack. A repeated native player
  container capture and a viewer test cover the observed case.
- A seven-edit grass/stone reproduction finds production skylight differences
  in two phases. An isolated experimental model matches the resulting synthetic
  states, with queue parity unverified. A separate native history check shows
  that the saved height map cannot always be derived from block contents.
  The loaded NBT map is now retained as an immutable source snapshot in the
  chunk and scene; it becomes stale on edits and is not used by relighting.
- Generalized lighting experiments remain separate from production, and the
  black shadow reported by the player has not been confirmed fixed. Overall
  readiness remains approximately 51%; the 55% milestone is not established.
- Final workspace check (`python3 tools/check.py`) passed after these changes;
  the targeted native comparisons above were run separately. Interactive GUI
  verification of the new behavior remains outstanding.

## Armor recipes and neighboring leaf updates

- The workbench now supports all four pieces of leather, iron, diamond and gold
  armor. Native recipes were captured twice with placement and extra-item cases;
  the workbench interaction test crafts and consumes an iron chestplate. Armor
  equipment and the whole survival loop are not implied by these recipes.
- Removing a leaf, including natural decay, marks loaded adjacent leaves for a
  future decay check. The callback matches 2,048 original-client cases; the
  random scheduler is still bounded and does not match the complete world tick.
- A native birch-world capture exposes missing ordered callbacks and lighting
  changes in the existing isolated tree generator. Tree growth remains disabled.
  A restricted falling-block planner and single-chest UI state adapter have
  independent tests but are not connected to gameplay, rendering or world save.
- Overall completion remains approximately 51%, pending broader playable
  features and verification rather than a count of isolated prototypes.
- The workspace check and targeted native birch, leaf, falling-motion and
  armor-recipe captures passed; interactive verification is still outstanding.

## Armor equipment in the player inventory

- Connected the four player armor slots to in-memory equipment, icon and
  durability rendering, and the existing armor damage/wear model. A native
  fixture covers 192 equip, unequip and replacement scenarios across armor
  types and mouse buttons; a Rust integration test equips a chestplate, applies
  damage, then removes it with its wear intact. Unsupported saved armor keeps
  the existing safeguard and cannot be edited through these slots.
- Armor and world edits still do not persist on exit. No GUI playthrough or
  pixel-parity check was performed. Estimated overall readiness is now about
  52%, including the playable armor and recent leaf behavior; 55% remains open.
- `python3 tools/check.py` and the repeated native armor-click capture passed.

## Bone meal on wheat

- Player right-click with bone meal on wheat now advances its age to 7 and
  consumes one item even when the crop is already mature. Inventory changes
  are prepared first and committed after scene publication. The isolated native
  branch matches 1,728 repeated original-client cases covering faces, age,
  counts and client/server flag. Tests and viewer Clippy passed; the event
  route and visual effect have not been exercised interactively. Saplings,
  grass effects, native particles and world persistence are not implemented.
- The overall estimate remains about 52%; 55% is not yet established.

## Covered farmland

- Player block edits now check the farmland directly underneath the changed
  block: a solid material converts it to dirt before dependent plant support,
  relighting and mesh updates. The native neighbor callback was captured twice
  over 582 material, triggering-block and remote-world cases; the viewer
  adapter's material and loaded-scene tests pass. Other neighbor triggers,
  natural-tick edits and interactive verification remain open.
- An in-memory player NBT adapter can read and prepare armor slots alongside
  player state. Native serialization/restoration was captured twice and 15
  player-inventory tests pass. Unknown armor extensions block changes that
  could lose data. This is not connected to file publication or game saving.

## Additional cube placement and food targets

- Enabled inventory stacks, rendered icons and player placement for 12
  additional opaque full cubes: 24, 41, 42, 45, 48, 49, 56, 57, 80, 82, 87
  and 89. Two native captures cover all six placement faces, consumption and
  native stack limits. Separate repeated native GUI renderer captures confirm
  the selected face tiles; screen pixels were not compared. Glass and soul
  sand remain excluded due to transparency and non-full collision geometry.
- Food use now handles another 13 passive target block IDs. Two original-client
  captures cover 1,248 block, metadata and face combinations; a viewer test
  verifies routing. Interaction with targets outside the confirmed set remains
  restricted. No GUI playthrough was performed.
- `python3 tools/check.py` passed after implementation. This incremental
  expansion does not change the rounded overall estimate of approximately 52%.
- A separate native probe found a missing neighboring-crop callback when bone
  meal updates wheat; the affected unsupported-neighbor case remains open.
  The light investigation continues: the black-shadow cause is unconfirmed.

## Block packing recipes and crop-neighbor evidence

- Added native-observed crafting of brick, snow, clay and glowstone blocks in
  2×2 grids, metal/diamond blocks in 3×3 grids, and unpacking of metal/diamond
  blocks. The fixture covers 114 layouts and negative cases, and a workbench
  test crafts an iron block. The additional blocks' complete mining behavior
  and an interactive playthrough are still outstanding.
- A native bone-meal experiment covers the order of six neighboring callbacks,
  drops and RNG across four seeds. Its isolated Rust test consumes a supplied
  crop-survival decision; the game path is not fixed, because a native live
  sky-visibility query and atomic publication are not yet available.
- The overall estimate remains approximately 52%; neither the diagnostic test
  nor the recipe count alone establishes 55%.
- `python3 tools/check.py` passed after these additions; native fixture and GUI
  workbench tests were run separately. Interactive testing remains outstanding.

## Light queue investigation follow-up

- A separate propagation experiment starts from original-client post-setter
  state and queue. Eight phases for canopy/log, leaves, water and glowstone
  match the final native block, light and height arrays. Queue behavior is not
  fully equivalent: glowstone placement used 1,811 replay operations versus
  1,877 native. The Rust setter and initial queue creation were not tested by
  this experiment, so production relighting was not changed. The user-visible
  black shadow remains unconfirmed as fixed.
- Experimental sources and captures were kept under
  `artifacts/light-material-queue-experiment/`; these are local artifacts, not
  a completed gameplay feature or a reason to increase the completion estimate.
- Follow-up: the experimental block-light enqueue now incorporates the target
  block's emission, as in native. The prior glowstone operation-count mismatch
  disappears (1,877 each); its captured 11,097 ordered queue events also match.
  All eight experimental material phases match state and operation counts.
  This still begins after the native setter and does not prove the production
  edit-to-queue path or fix the reported black shadow.
- A separate initial-setter queue model now matches the original regions and
  ordered enqueue/mutation events in all eight material phases. It removes a
  previously unconditional sky cube absent in these native captures. The
  reproducible model and inputs are kept in the same local artifacts folder;
  its checker uses a synthetic harness, emits compiler warnings, and is not
  wired to `BlockScene` or a production fix.

## Mining the newly supported blocks

- Connected harvesting and drops for sandstone, gold and iron blocks, bricks,
  mossy cobblestone, obsidian, diamond ore/block, snow, clay, netherrack and
  glowstone. Native gates and speed were checked for 192 tool combinations;
  another 3,072 seeded callbacks match spawned items and subsequent world RNG.
  Glowstone's randomized dust count precedes the item chance draws. Snowballs
  and glowstone dust now pass the production drop-sprite gate.
- Placement, mining and packing recipes together extend the actual building
  cycle. Overall completion is estimated at approximately 53%; no GUI
  playthrough, complete world persistence or user-shadow fix is claimed.
- `python3 tools/check.py`, the original-client capture repeat, and the
  fixture-driven harvest and tool tests passed.

## Lapis block and bookshelf

- Added native-observed recipes, inventory rendering and placement for the
  lapis block and bookshelf. Lapis blocks unpack to nine lapis dye; bookshelf
  uses planks and books. Placement, item textures, limits and recipe layouts
  were captured from the original. Viewer workbench tests exercise crafting.
- Harvesting lapis blocks follows the existing native tool gates and drops the
  block; bookshelves correctly yield no item in this Beta version. A 512-seed
  test compares resulting drops and world RNG, plus 32 native tool cases.
  Interactive testing is outstanding. The rounded completion estimate remains
  approximately 53%.
- `python3 tools/check.py` passed; targeted Java captures for placement,
  harvesting and both recipe directions were independently repeated and matched.

## Shears recipe

- Two diagonally placed iron ingots now craft shears in the player grid or
  workbench. Forty-five native layouts and near-misses were captured twice;
  a viewer test exercises ingredient consumption and the output. The existing
  sheared-leaf harvesting route can use the crafted item. Interactive testing
  and a complete survival loop remain open; overall readiness remains about 53%.
- `python3 tools/check.py` and the independently repeated native capture passed.

## Native-checked weather state model

- Added a standalone Beta 1.7.3 weather-state model for native timer order,
  shared Java RNG draws, transient rain/thunder intensities, flash countdown,
  Nether no-weather behavior, and interpolated precipitation/lightning gates.
  It matches 5,185 original `fd.m()` tick cases and 3,888 interpolation/query
  cases, including raw f32 bits and the following RNG value. Both captures are
  generated by Java oracles pinned to the local client JAR.
- This model is not connected to the viewer world: the current app does not
  yet establish the original world's shared RNG state and call order, nor does
  it provide all native biome/height/rain-at-position queries. Rain visuals,
  crop hydration by rain, and lightning gameplay therefore remain unsupported.
- `python3 tools/check.py` passed: 300 Python tests (18 opt-in skips), workspace
  formatting, check, Clippy, all-target Rust tests and doc tests. The Java
  oracles reproduced both checked-in fixtures byte-for-byte. The overall
  estimate stays at approximately 53% until the model is integrated into a
  complete, native-parity gameplay path.

## PRESENT-012-C01 (C01+A01) — нативный аудит Video Settings и Controls (эта сессия)

- Задача: `PRESENT-012` целиком (C01 oracle + A01 Rust; C02 не выполнялся).
  Worktree `/home/andrew/173st/present012-a01`, ветка `agents/present012-a01`,
  база `5aa9170`. Модель SubQ Savant 1.4 Free (opencode), без делегирования.
  Чужие worktree/refs/status не трогались; `config/local.toml` присутствует.
  JAR только читался; `tests/fixtures/client_ui/` не изменялся.
- **SHA коммита с кодом/фикстурами/тестами: `27220fb6e50742a357f2288a53beff84bac02187`**
  (`PRESENT-012: native video settings and controls audit and screens`).
  Этот handoff зафиксирован следующим коммитом; его SHA выводится из HEAD.
- Прочитаны: `docs/tasks/PRESENT-012.md`, `crates/beta-viewer/src/options_screen.rs`,
  `settings.rs`, обработка `Screen::Options/Pause` в `client.rs` и один oracle-пример
  (`tools/oracle/client_ui_audit.py`).

### Что доказано (bytecode, javap по закреплённому JAR)

- JAR SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`
  (1465375 байт); SHA-256 классов `nj`, `up`, `ht`, `kv`, `qb`, `ke`, `ab`,
  `vz`, `da`, `nh`, `qq`, `do`, `Minecraft`; ресурсов `lang/en_US.lang` и
  `gui/gui.png`; значения 36 translation-ключей.
- `nj.l` = GRAPHICS, RENDER_DISTANCE, AMBIENT_OCCLUSION, FRAMERATE_LIMIT, ANAGLYPH,
  VIEW_BOBBING, GUI_SCALE, ADVANCED_OPENGL (ht-ординалы 10,4,11,8,6,5,12,7);
  все восемь — `ab`-кнопки 150x20 (ни одна не `vz`), сетка
  `x=w/2-155+(k%2)*160, y=h/6+24*(k>>1)`, Done 200 в `(w/2-100, h/6+168)` 200x20,
  заголовок в `(w/2, 20)`.
- Клик по настройке: `kv.a(ht.a(), 1)`; `kv.a(ht,int)` завершается `kv.b()`
  (сохранение), затем native заново вызывает initGui (`qq` + `da.a(mc,...)`).
  Done 200: `kv.b()`, затем `Minecraft.a(parent)`.
- `up`: 10 кнопок 70x20 по `kv.w` (forward,left,back,right,jump,sneak,drop,
  inventory,chat,fog с кодами 17,30,31,32,57,42,16,18,20,33), левый край
  `w/2-155`, `y=h/6+24*(i>>1)`; описание действия белым в
  `x=(w/2-155)+(i%2)*160+76, y=h/6+24*(i>>1)+7`; Done 200 там же.
  Клик по привязке: `l=id`, подпись `">"+kv.b(id)+" <"`; следующий keyTyped:
  `kv.a(l,keyCode)` (пишет qb.b и сохраняет), `l=-1`. Done возвращает к parent
  без сохранения. **Reset-виджета в b1.7.3 нет.**
- `kv.b()` порядок: music,sound,invertYMouse,mouseSensitivity,viewDistance,
  guiScale,bobView,anaglyph3d,advancedOpengl,fpsLimit,difficulty,fancyGraphics,
  ao,skin,lastServer + 10 строк `key_<qb.a>:<qb.b>`.

### Файлы

- `tools/oracle/video_controls_audit.py` (новый) — bytecode-аудит: JAR/классы/
  ресурсы, 41 javap-доказательство, 25 дескрипторов методов, вывод таблиц из
  дизассемблера, строгие TSV-парсеры, mutation-guard.
- `tests/fixtures/video_controls/{layout.tsv,settings.tsv,audit.json,provenance.md}` (новые).
- `tests/python/test_video_controls_audit.py` (новый) — 22 теста: pins, строгий
  разбор, мутации JAR/evidence/дескрипторов/документов/derived-таблиц.
- Rust-часть A01 перечислена в handoff `docs/handoffs/agy.md`.

### Команды и результаты

```text
python3 tools/oracle/video_controls_audit.py --jar ../.local/minecraft/client-b1.7.3.jar
  → PASS: 13 classes, 2 resources, 66 layout rows, 59 settings rows
    layout.tsv    2e4c7f4a740505e6b8e8e69c6eb99358b8f876f0984e95858f6f72256ea54523
    settings.tsv  61bba7c6e1514b005832943cb74262fc653104a79611db53c81c9c18a7771c5b
python3 -m unittest tests.python.test_video_controls_audit -v
  → OK: Ran 22 tests in 27.730s
```

### Ограничения

- Аудит только bytecode: JVM-oracle для этих подэкранов не запускался; ветки
  кликов закреплены окнами инструкций, а не исполнением. Существующий
  `client_ui` корпус не переиспользовался и не менялся.
- LWJGL отсутствует в закреплённом JAR: `Keyboard.getKeyName` не исполнить;
  имена клавиш в фикстуре и вьювере — локальное сопоставление 10 дефолтов,
  прочие коды отображаются как `KEY<code>`.
- Нет pixel parity; проверено только на Linux/amd64.

### Следующий шаг

C02: принять `27220fb6e50742a357f2288a53beff84bac02187` и этот handoff,
прогнать команды приёмки карточки и подтвердить, что `tests/fixtures/client_ui/`
не изменился.
## BLOCK-ORIENT-003-C01 native special-block placement metadata

- Task: `BLOCK-ORIENT-003-C01`, implementation commit `b7f4174`.
- Native oracle: `tools/oracle/block_orient_corpus.py` compiles
  `tests/fixtures/block_orient/BlockOrientOracle.java` against the pinned JAR
  and drives `ob.a(gs, fd, iz, x, y, z, side)` in disposable byte-array chunks
  (no world constructor, no save access). Every case also replays the native
  metadata pipeline (`world.b` + `Block.e(onBlockPlaced)` +
  `Block.a(onBlockAdded)`) in a second fresh memory world.
- Matrix: the 22 `BlockRenderClass::Special` IDs of the accepted registry
  (27, 28, 36, 44, 50, 53, 54, 59, 60, 64, 65, 66, 67, 70, 71, 72, 75, 76, 78,
  81, 85, 90), slab damages 0..2, sides 0..5, yaws 0/90/180/270, pitches
  -90/0/90, neighbours air/solid_below/sand_below/same_target. Support variants
  are not generated for side 1 because that cell is the aimed stone. Total
  2,112 cases, captured twice per JVM run and twice more by `verify()`.
- Fixture: `tests/fixtures/block_orient/native.tsv`
  (SHA-256 `2ebfd613adb759640953563f388b100fc3299fffe5c88347f1f4e31a8bee1f54`)
  and `audit.json`. The audit pins the JAR SHA-256, the class hashes
  (fd, lm, uu, gm, ck, en, iz, ob, gs, sn), the rotation fields `sn.aS` yaw /
  `sn.aT` pitch, zero world constructors, no save access, the oracle source
  hash and the untouched accepted `block`/`block-placement` fixture hashes.
- Captured rules: pitch never changes a result; stairs rotate with yaw
  (0->2, 90->1, 180->3, 270->0); torches use side 5/4/3/2/1 for
  top/south/north/west/east; slabs keep the item damage; ladders use the wall
  face 2..5; rails/plates/snow/fence need floor support; doors occupy one
  captured cell; snow stacking is an accepted no-consumption no-op.
- Checks: `python3 tools/oracle/block_orient_corpus.py --jar
  ../.local/minecraft/client-b1.7.3.jar` -> 2,112 cases, repeat identical;
  `python3 -m unittest tests.python.test_block_orient_corpus -v` -> 8 tests
  OK; `python3 tools/check.py` -> PASS (exit 0). The Rust rule match and the
  remaining targeted commands are recorded in the A01 section
  (`docs/handoffs/agy.md`).
- Limitations: the separate `ItemDoor` route (items 324/330) is not covered;
  only the block item registered at `gm.c[64]`/`gm.c[71]` is captured. The
  scene is anchored inside one chunk because raw cross-chunk chunk writes
  trigger native relight side effects in the setup itself. Unsupported
  registry IDs and post-placement block behaviour (ticks, drops, redstone)
  remain out of scope.
- Next: C02 accepts the corpus and the Rust rule match in the A01 section.
