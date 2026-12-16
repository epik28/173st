# WORLD-REBASELINE-001 — обновить локальный baseline живой группы под текущий мир

## Цель и границы

Пользователь указал реальный Prism-инстанс:
`/home/andrew/.local/share/PrismLauncher/instances/b1.7.3` (уже в
`config/local.toml`). Мир `minecraft/saves/New World` существует и содержит
`level.dat` + 4 region-файла, но он вырос с момента закрепления baseline:
region-хеши и present-счётчики не совпадают с
`tests/fixtures/region/sources.json` и `tests/fixtures/world/sources.json`,
поэтому группы `region`/`world`/`view` дают защитный `error`.

Нужно перегенерировать локальный baseline под текущий мир, НЕ изменяя сам мир.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- обновить `sources.json` (size/SHA-256/present) для region и world по
  фактическому миру; хешировать дважды с интервалом и требовать стабильности;
- прогнать штатные `tools/oracle/region_corpus.py --write` и
  `tools/oracle/world_corpus.py --write` (они снапшотят мир в `artifacts/` и
  сверяют исходные хеши до/после; `--write` не пишет байты мира);
- обновить зависимые audit/manifest-файлы так, как их печатает oracle;
- найти и, если есть штатный режим, обновить локальный pin группы `view`
  (только в `tests/fixtures/`, без широкого поиска по коду);
- после обновления прогнать `region` и `world --strict`, `view`, если он
  локальный; честно записать pass/fail/error.

Вне границ:
- `save`/`save-full` на живом Prism-инстансе. Их можно трогать только если
  сначала сделан полный одноразовый клон инстанса в `artifacts/` и конфиг для
  прогона указывает на клон; иначе — задокументировать как не запускавшиеся;
- изменения production-кода парсинга мира: если обнаружится реальный баг
  кода, остановиться и описать его в handoff, а не чинить в этой карточке;
- ослабление сравнений или удаление старых guard-тестов.

## A01 (executor)

Владеет: `tests/fixtures/region/**`, `tests/fixtures/world/**`,
`tests/fixtures/view_local/**` (только pin, если штатно),
`docs/handoffs/codex.md`.

Требования:
1. Перед записью и после неё сверить SHA-256 всех четырёх region-файлов и
   `level.dat`; мир обязан остаться байт-идентичным.
2. Не трогать `docs/tasks/queue.json` и чужие status/handoff.
3. Все прогоны — только через штатные скрипты; никаких ручных правок native
   вывода.
4. В handoff: точные команды, старые и новые хеши, present-счётчики, статусы
   каждой группы, что осталось невозможным.

## C02 — приёмка (координатор)

```bash
python3 tools/parity/run.py region --strict --timeout 900
python3 tools/parity/run.py world --strict --timeout 900
python3 tools/parity/run.py view --strict --timeout 900
python3 -m unittest tests.python.test_region_corpus tests.python.test_world_corpus -v
python3 tools/check.py
git diff --check
```

## Ограничения

Только локальный baseline пользователя; фикстуры остаются native-derived.
`save`/`save-full` без одноразового клона инстанса не заявляются.
