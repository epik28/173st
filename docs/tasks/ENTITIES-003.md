# ENTITIES-003 — бой, смерть и дроп мобов в viewer

## Цель и границы

Связать уже принятые решения ENTITIES-001 (урон/смерть/дропы/AI) и SURVIVAL-001
(здоровье игрока) в живой ограниченный цикл: игрок бьёт моба, моб получает нативный
урон с cooldown, умирает и выбрасывает предметы; враждебный моб атакует игрока.

Эталонные решения уже нативно закреплены:
- `ls.a(sn,int)` порядок и cooldown, `ls.b(sn)` смерть, `ls.q()/j()` дропы —
  ENTITIES-001-C01 (64 кейса, `entities --strict` pass);
- урон/здоровье игрока, смерть/respawn игрока — SURVIVAL-001 (C02/A03,
  `death-respawn --strict` pass).

Новый нативный оракул для композиции не создаётся: это viewer-интеграция
принятых решений. Её доказательство — unit-тесты интеграции, а не новый
native-паритет. Это ограничение записано честно.

В границах:
- атака игроком: нативный reach 5.0 (принят BLOCK-001 для блоков; для сущностей
  брать `fd.a(sn,sn,float)`/`fw` радиус из байткода, а не угадывать), выбор
  ближайшего моба по AABB вдоль луча;
- урон: `entities::apply_damage` с принятыми значениями (учитывая held item из
  `attack_item`), hurt cooldown, отбрасывание не моделируется сверх нативного;
- смерть: `entities::death_drops` → создание item-сущностей через принятый
  `item_entities`; mob удаляется из сцены;
- атака мобов: `entities::ai_tick`/`target` под существующим радиусом 16 и
  атакой `<2.0` с cooldown 20 → нанесение урона игроку через принятый survival-путь
  (`UnarmoredHealth`/armor) только в пределах принятых контрактов;
- рендер: существующий mob-рендер; hurt-анимация не заявляется.

Вне границ: XP, лут-таблицы сверх нативных ID, звук/частицы, анимация, размножение,
стрелы/TNT, другие типы мобов, multiplayer.

## A01/A02 — реализация (Rust executor)

Владеет: `crates/beta-core/src/entities_combat.rs` (новый, аддитивно; не менять
принятый `entities.rs`), `crates/beta-viewer/src/mob_combat_runtime.rs` (новый),
`crates/beta-viewer/src/main.rs` (минимальные вызовы), тесты в них, handoff/status,
одна строка `pub mod entities_combat;` в lib.rs.

Требования:
- чистая детерминированная модель боя: `MobCombatState` с health/cooldown/age,
  функции `player_attack`, `mob_tick_attack`, `death_and_drops`; невалидные входы
  отклоняются атомарно; RNG явно передаётся и фиксируется.
- viewer: клик левой кнопкой по мобу в пределах reach, применение результата
  атомарно (сцена + список дропов публикуются вместе), item-дропы через принятый
  runtime, урон игроку через принятый survival-путь без ослабления.
- только in-memory disposable состояние; сохранение не пишется.
- unit-тесты: попадание/промах, cooldown, смерть ровно на 0, дропы всех ID,
  атака моба с cooldown, отсутствие урона вне радиуса, атомарность при ошибке.

## C02 — приёмка (Codex)

```bash
cargo test --locked --offline -p beta-viewer --all-targets
cargo test --locked --offline -p beta-core
cargo clippy --locked --offline -p beta-viewer -p beta-core --all-targets -- -D warnings
cargo fmt --all -- --check
python3 tools/check.py
python3 tools/parity/run.py entities --strict      # прежний контракт без регрессий
python3 tools/parity/run.py death-respawn --strict
```

Проверить точный SHA, diff, чистоту worktree; при расхождении — blocked с
конкретным input/expected/actual.

## Ограничения

Бой доказывается unit-тестами интеграции поверх нативно принятых решений, а не
новым нативным трассированием композиции. Не заявляется: hurt-анимация, звук,
XP, knockback сверх нативного, лут-таблицы, другие мобы, сеть.
