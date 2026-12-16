# Независимое ревью: нативная очередь света в relight

Ревью выполнено отдельным агентом (read-only) по закреплённому JAR `af1fa04b…db4c` (`javap` по `st`, `fd`, `lm`, `eb`, `xa`, `wi`, `uu`) и по `crates/beta-core/src/block/relight.rs`, `light_queue_model.rs`, тестам `light_batch.rs`, `block/tests/relight.rs`, `light_update_fixture.rs`, `light_material_fixture.rs`.

**Критических находок нет.** Merge-правило, LIFO/499, пропуск колонки без обнуления света и ядро `st.a` совпадают с байткодом; атомарность обеспечена структурно (мутации на клоне, публикация в конце).

## Major

1. **`height_without_cell` ≠ native `h_old`** (`block/relight.rs:542-545`). Native `lm.a(IIIII)` читает height-map ДО правки и вызывает `lm.g` только при `y >= h_old`. Порт считает высоту по пост-edit сцене, поэтому при замене верхнего непрозрачного блока вызывает `lm.g` там, где native не вызывает, и может перезаписать сохранённый свет в колонке. Исправление: хранить height-map инкрементально и брать `h_old` из состояния до правки.
2. **Эквивалентность `apply_edits_and_relight` последовательным правкам не доказана и, вероятно, нарушается** (`block/relight.rs:120-244`, тест `light_batch.rs:241-266`). В пакете «old» свет берётся до пакета, а все блоки применяются заранее; base-sweep дедуплицируется построчно. Контрпример: пакет `[glowstone, stone]` в all-air. При этом batch может быть ближе к native, чем последовательность (native ставит обе правки в очередь до `fd.j`). Исправление: зафиксировать native same-tick эталон, добавить property-сравнение batch ↔ последовательность ↔ native на многоправочных пакетах или явно задокументировать эмпиричность.

## Minor

3. Начальный height-scan учитывает y=127, а native `lm.b`/`lm.c` — нет (`relight.rs:309-322`).
4. Не смоделированы проверки границ мира ±32 000 000 из `fd` (`relight.rs:326-416`, `591-598`).
5. `light()` для незагруженного чанка возвращает 0, native для sky — `eb.c = 15` (`relight.rs:330-331`); сейчас недостижимо, но станет тихой ошибкой.
6. `unloaded_neighbors` не покрывает пропуски из-за диагонального чанка (`relight.rs:713-751`).
7. Дополнительный base-sweep 3×3×128 не является частью native edit-пути (`relight.rs:463-471`).
8. Неточность документации окна merge (`light_queue_model.rs:5-6`, `71-73`): окно из 5 записей любого типа, слияние только совпадающих.
9. Общий `visited`-бюджет пакета против per-edit `MAX_RELIGHT_CELLS`.
10. Пробелы тестов: `light_update_fixture` и `light_material_fixture` сравнивают только сэмплы; `light_batch` не покрывает несколько правок в колонке, 499 регионов, исчерпание бюджета.

## Совпадает с native (проверено)

`Region::merge` (containment, ±1, difference-объёмы без +1, wrapping, порог >2), `Queue::enqueue/pop` (окно 5, LIFO, 499), `process_cell` (3×3 footprint, y-кламп, direct-sky только для sky, emission только для block, max-attenuation), `lm.h()` всегда false, атомарность обоих путей.
