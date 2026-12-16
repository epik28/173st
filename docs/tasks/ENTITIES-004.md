# ENTITIES-004 — расширение мобов: ещё четыре типа Beta 1.7.3

## Цель и границы

После ENTITIES-001/002/003 (4 типа, бой, рендер) расширить покрытие до ещё четырёх
нативных типов: `Cow` (`bx`, 92), `Chicken` (`ww`, 93), `Spider` (`cn`, 52),
`Skeleton` (`fr`, 51). Остальные типы реестра остаются `in_scope=false`.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- AI/поведение каждого нового типа через настоящие native методы:
  `EntityAnimal` (`bg`) wander/panic, `EntityMob` (`gz`) target/attack,
  `EntitySpider` (`cn`) climbing/leap, `EntitySkeleton` (`fr`) arrow decision
  (только решение о выстреле; полёт стрелы вне scope).
- Повторное использование принятой схемы ENTITIES-001: Unsafe-экземпляры,
  синтетический `fd`, фиксированный RNG, точный порядок событий.
- Реестр: обновить `in_scope` для четырёх типов, размеры/health/дропы из native.
- Viewer: mob-рендер новых типов через принятую геометрию, если модель
  доступна native; иначе честно `not_rendered`.

Вне границ: все 24 типа, размножение, стрелы, звук, частицы, multiplayer,
полный AI-цикл мира.

## C01 — native oracle extension (Codex)

Владеет: `tools/oracle/src/EntityMobOracle.java` (аддитивные сценарии),
`tests/fixtures/entities/native_v2.tsv` (новый файл; старый не меняется),
`tools/oracle/entities_corpus.py` (аддитивный режим v2),
`tools/parity/entities_run.py` (аддитивный v2),
`tests/python/test_entities_corpus.py` (новые тесты), handoff/status.

Требования: те же guard'ы JAR/классов; для Cow/Chicken/Spider/Skeleton снять
детерминированные трассы (wander, target, attack, spider leap/climb, skeleton
arrow decision) с фиксированным RNG; два идентичных JVM-прогона; старые
фикстуры и группа `entities` не меняются.

## A01 — Rust core (Rust executor)

Владеет: `crates/beta-core/src/entities.rs` (аддитивно: новые MobKind и
решения), `crates/beta-core/examples/entities_probe.rs` (режим v2),
`crates/beta-core/tests/entities_v2.rs` (новый), handoff/status.

Требование: побитовое сравнение с `native_v2.tsv`; ошибки типизированы.

## A02 — viewer render (Rust executor)

Владеет: `crates/beta-viewer/src/mob_runtime.rs`, `mob_render.rs`, `hud.rs`
(только модели новых типов), handoff/status. Если нативная модель нового моба
недоступна для геометрического захвата, пакет помечает его `not_rendered` и
не придумывает модель.

## C02 — приёмка (координатор)

`python3 tools/oracle/entities_corpus.py --live` (v2), `python3 tools/parity/run.py entities --strict`
(старая группа без регрессий), `entities-v2 --strict` (новая), `cargo test -p beta-core -p beta-viewer --all-targets`, `python3 tools/check.py`, clippy, fmt.

## Ограничения

Не заявляется полный AI всех мобов, стрелы и бой на расстоянии, звук/частицы,
размножение, multiplayer. Unit-тесты не заменяют native-паритет.
