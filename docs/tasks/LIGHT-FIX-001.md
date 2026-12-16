# LIGHT-FIX-001 — исправления по независимому ревью нативной очереди света

## Цель и границы

Независимое ревью LIGHT-UPDATE-002-A01 (`docs/reviews/LIGHT-UPDATE-002-A01-independent-review.md`)
не нашло критических дефектов, но выявило два major и несколько minor. Эта карточка
закрывает major (1, 2) и три наиболее значимых minor (3, 4, 5), не меняя
наблюдаемое поведение света на принятых фикстурах.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

## A01 (Rust executor)

Владеет: `crates/beta-core/src/block/relight.rs`, `crates/beta-core/src/light_queue_model.rs`,
тесты `crates/beta-core/tests/light_batch.rs`, `crates/beta-core/src/block/tests/relight.rs`,
handoff/status.

Требования:
1. **Major 1:** хранить native height-map инкрементально; `h_old` берётся из состояния
   ДО правки (в batch правки применяются в порядке входа, как последовательные `lm.a`).
   Добавить тест-контрпример из ревью: колонка с верхним камнем и сохранённым sky 12
   ниже; замена камня 1→3 не должна вызывать `lm.g` и не должна перезаписывать колонку.
2. **Major 2:** зафиксировать эталон для `apply_edits_and_relight`. Сначала снять
   native same-tick захват для пакета из двух правок (`[glowstone, stone]` в all-air)
   тем же oracle-методом, что принятые light-фикстуры. Затем:
   - либо доказать побитовую эквивалентность batch последовательным и native,
   - либо явно задокументировать, где batch ближе к native, а где нет, и ввести
     свойство (`batch == native` на захваченных пакетах) вместо ложного `batch == sequential`.
   Добавить property-тесты на многоправочные пакеты.
3. **Minor 3:** начальный height-scan повторяет `lm.b`/`lm.c`: учитывать только y<127,
   результат ≤127; 128 допускается только после `lm.g`.
4. **Minor 4:** добавить предикат границ мира ±32 000 000 в чтение/запись/direct-sky/
   point-enqueue/neighbor height.
5. **Minor 5:** при отсутствии чанка sky читается как `eb.c = 15`, block как 0
   (или `debug_assert` недостижимости с комментарием).
6. Не ослаблять принятые фикстуры: roof-hole, sparse, replay, queue-model, queue-trace,
   light_update, light_material.

## C02 — приёмка (координатор)

```bash
python3 tools/oracle/light_queue_model_check.py
python3 tools/oracle/light_queue_trace_check.py
python3 tools/oracle/light_roof_hole_check.py
python3 tools/oracle/light_sparse_check.py
python3 tools/oracle/light_replay_check.py
cargo test --locked --offline -p beta-core --all-targets
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
python3 tools/check.py
```

## Ограничения

Minor 6-10 остаются открытыми (документированы в ревью): unloaded_neighbors для
диагональных чанков, лишний base-sweep, документация окна merge, бюджет пакета,
пробелы тестов. Пиксельный/визуальный паритет не заявляется.
