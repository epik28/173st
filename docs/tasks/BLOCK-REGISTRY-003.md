# BLOCK-REGISTRY-003 — полный реестр отображения блоков в viewer

## Цель и границы

Сейчас диспетчеризация блоков в `crates/beta-view/src/view/scene.rs` — длинная
цепочка ветвлений, а часть уже доказанных модулей не подключена. Известные
дормантные маршруты: блок 54 (chest) не отображается; lava ID 10/11 не
подключена к fluid-пути после LAVA-RENDER-001-A01 (`fluid_mesh` обходит только
water 8/9). Нужен единый явный реестр, где каждый ID из 0..=255 классифицирован
ровно один раз, а все доказанные модели действительно рендерятся.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

В границах:
- таблица `ID -> BlockRenderClass`: air, full cube, fluid(water|lava),
  cross/plant, special(model, допустимый metadata domain), unsupported(reason);
- ровно 256 записей, нет `_ => air`/молчаливого куба по умолчанию;
- все существующие доказанные модули `beta-view` (cactus, crops, door, farmland,
  fence, ladder, plant, pressure_plate, rail, slab, snow, stairs, torch,
  redstone, portal, fluid) маршрутизируются из реестра;
- chest 54 и lava 10/11 подключаются к viewer-мешу (lava — через принятый
  `fluid::mesh`), если их native-фикстуры это подтверждают;
- `unsupported_blocks` остаётся честным счётчиком только реально
  неподдержанных состояний, с причиной в реестре;
- тест: каждый модуль, экспортированный для рендера, используется реестром
  (нет дормантных маршрутов), и каждый special-класс подтверждён существующей
  фикстурой.

Вне границ: новая геометрия блоков, поведение/взаимодействие, предметы,
redstone-динамика, light.

## A01 (Rust executor)

Владеет: `crates/beta-view/src/view/scene.rs` (диспетчеризация), новый
`crates/beta-view/src/view/block_registry.rs`, аддитивные правки
`crates/beta-view/src/lib.rs`, тесты `crates/beta-view/src/view/tests/`,
`docs/handoffs/agy.md`.

Требования:
1. Native-поведение каждого класса сохранено; перед подключением dormant-модели
   сверить её с уже принятой фикстурой (не ослаблять).
2. Реестр покрыт exhaustive-тестом 0..=255 и тестом «нет дормантных модулей».
3. Порядок отрисовки/прозрачность water/lava не меняются для уже принятых сцен;
   регрессии `cargo test -p beta-view -p beta-viewer --all-targets` и
   соответствующих strict-групп.
4. Визуальный smoke в Xvfb на сцене с набором special-блоков; скриншот и
   точные команды в handoff (если окружение позволяет).
5. Невалидные metadata вне домена модели атомарно классифицируются как
   unsupported, без паники и частичного меша.

## C02 — приёмка (координатор)

```bash
cargo test --locked --offline -p beta-view -p beta-viewer --all-targets
cargo clippy --locked --offline -p beta-view -p beta-viewer --all-targets -- -D warnings
cargo fmt --all -- --check
python3 tools/check.py
git diff --check
```

## Ограничения

Визуальный smoke не заменяет pixel parity. Реестр не добавляет поведение
блоков и не заявляет полную поддержку всех metadata-состояний: неподдержанные
остаются явными `unsupported`.
