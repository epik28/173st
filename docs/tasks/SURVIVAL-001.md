# SURVIVAL-001 (DRAFT) — survival Beta 1.7.3: furnace, durability, food, damage/death/respawn

> Статус: **DRAFT** для review координатора. Не является принятым контрактом,
> не меняет `docs/tasks/queue.json` и не отменяет уже принятые карточки.
> Дата подготовки: 2026-12-13.

## 1. Цель и эталон

Довести до native-verified состояния четыре связанные группы поведения
Beta 1.7.3:

1. furnace: smelting-рецепты, топливо, тик печи, container/GUI;
2. item durability: wear, break, damage state;
3. food/healing: использование еды и лечение;
4. health/damage/death/respawn: урон, смерть, выброс предметов, respawn.

Первый исполняемый пакет — **C01: furnace + durability**. Death/respawn
проектируется отдельным C02 после приёмки C01, чтобы не смешивать два больших
нативных контракта.

Эталон — только pinned client JAR:

```
/home/andrew/173st/.local/minecraft/client-b1.7.3.jar
SHA-256 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
```

Server JAR отсутствует (`manifest.json`: `server_jar_prepared=false`). Все
проверки этой карточки client-only; multiplayer/server behavior не заявляется.
Каждый native-результат получается вызовом оригинальных Java-классов из JAR;
переписывание формул в Java или Rust запрещено.

## 2. Что уже принято и НЕ переоткрывается

Следующее зафиксировано принятыми карточками и не подлежит изменению без
отдельного решения координатора. SURVIVAL-001 обязан переиспользовать эти API
и fixtures, а не дублировать их.

| Область | Rust | Native fixtures | Граница |
| --- | --- | --- | --- |
| Food/healing | `beta_core::food::use_food` | `tests/fixtures/food/**`, `food_passive/**`, `food_additional_passive/**` | Только `yw` ItemFood, health/hurt timer/returned stack; hunger не существует |
| Fall damage | `beta_core::fall_damage` | `tests/fixtures/fall_damage/**` | Landing damage, accumulator, cooldown health |
| Armor | `beta_core::armor_damage`, `armor_equipment`, viewer `armor_runtime` | `tests/fixtures/armor_damage/**`, `armor_click/**`, `armor_save/**` | Reduction, score, wear, saved armor |
| Drowning/air | `beta_core::drowning`, viewer `player_air`, `drowning_runtime` | `tests/fixtures/drowning/**`, `player_air/**` | Air tick, eye query, saved Air NBT |
| Fire | `beta_core::fire_tick`, viewer `fire_runtime` | `tests/fixtures/fire_tick/**`, `fire_move/**`, `fire_contact/**` | Counter, lava contact, movement contact |
| Peaceful regen | `beta_core::peaceful_regen` | `tests/fixtures/peaceful_regen/**` | `gs.o()` peaceful prefix |
| Attack wear | `beta_core::attack_item` | `tests/fixtures/attack_item/native.tsv` (104) | Melee damage/wear |
| Block wear | `beta_core::block_wear` | `tests/fixtures/block_wear/native.tsv` (9984) | `ItemStack.onBlockDestroyed` |
| Mining | `beta_core::mining` | `tests/fixtures/mining/**`, `mining_overlay/**` | Hardness/speed/harvest/progress |
| Item registry/limits | `beta_core::items` | `tests/fixtures/inventory_damage/**`, `inventory_registry/**`, `inventory_variants/**` | Max damage, stack limits, supported IDs |
| Saved health | viewer `player_health_nbt` | `tests/fixtures/player_health_nbt/**` | Read-only `Health/HurtTime/DeathTime/AttackTime` |
| Game-over buttons | viewer `game_over` | `tests/fixtures/game_over/native.tsv` | Только layout и `dc.p_() -> Minecraft.a(false,0)` dispatch |
| Suffocation | viewer `suffocation_runtime` | `tests/fixtures/suffocation/**` | Head-in-block query |

Нельзя менять перечисленные fixtures, oracle-адаптеры и их тесты ради удобства
новой карточки. Расширение возможно только вперёд, отдельным fixture-каталогом.

## 3. Native facts (javap pinned JAR)

### 3.1 Furnace

Классы и поля:

```
sk extends ow implements lw        // TileEntityFurnace
  private iz[] i;                  // 3 slots: input, fuel, output
  public int a;                    // burnTime
  public int b;                    // currentItemBurnTime
  public int c;                    // cookTime
ow                                   // TileEntity base
  public fd d; public int e, f, g; protected boolean h;
ey                                   // CraftingManager (crafting + smelting map)
  private static final ey a; private java.util.Map b;
iz                                   // ItemStack
  public int a;                    // count
  public int b;                    // animation ticks
  public int c;                    // item ID
  private int d;                   // damage
gm                                   // Item
  public final int bf;              // item ID
uu                                   // Block
  public final int bn;              // block ID
fd                                   // World
  public boolean B;                // isRemote
tc                                   // BlockFurnace
bm extends dw                        // ContainerFurnace
ov extends id                        // GuiFurnace
```

Точные методы:

```
sk.n_()V
sk.l()Z
sk.k()V
sk.a(Liz;)I
sk.d()I
sk.b(I)I
sk.c(I)I
sk.b()Z
sk.a(Lnu;)V
sk.b(Lnu;)V
sk.c()Ljava/lang/String;              // "Furnace"
ey.a()Ley;
ey.b()Ljava/util/Map;
ey.a(I)Liz;
ey.a(ILiz;)V
tc.a(ZLfd;III)V
bm.<init>(Lix;Lsk;)V
ov.<init>(Lix;Lsk;)V
ov.k()V
ov.a(F)V
```

NBT-поля печи (persistence вне C01): `BurnTime:Short`, `CookTime:Short`,
`Items:List`, у каждого item compound `Slot:Byte` плюс стандартные `id/Count/Damage`.
GUI texture: `/gui/furnace.png`.

Точный порядок `sk.n_()` из bytecode:

1. `wasBurning = burnTime > 0`; `changed = false`.
2. Если `burnTime > 0`, уменьшить на 1.
3. Если `world.B` (remote), пропустить локальную часть.
4. Локально:
   - если `burnTime == 0 && canSmelt()`: `currentItemBurnTime = fuelTicks(slot1)`;
     `burnTime = currentItemBurnTime`; если топливо сгорело, `changed = true`,
     `slot1.count--`, при нуле `slot1 = null`;
   - если `burnTime > 0 && canSmelt()`: `cookTime++`; при `cookTime == 200`
     `cookTime = 0; smeltItem(); changed = true`; иначе `cookTime = 0`;
   - если `wasBurning != (burnTime > 0)`: `tc.a(burnTime > 0, world, x, y, z)`;
   - если `changed`: `y_()` (mark dirty).

`canSmelt()` (`sk.l()`):

```
slot0 == null                                  -> false
recipe = ey.a().a(slot0.c)                      -> null => false
slot2 == null                                  -> true
!slot2.a(recipe)                               -> false   // same ID and damage
slot2.count < sk.d() && slot2.count < slot2.j() -> true
slot2.count < recipe.count                     -> true
иначе                                          -> false
```

`smeltItem()` (`sk.k()`): повторно проверяет `canSmelt()`; если выход null —
кладёт `recipe.k()`, иначе при совпадении ID увеличивает count на 1; уменьшает
`slot0.count`; при нуле `slot0 = null`.

`fuelTicks(iz)` (`sk.a(Liz;)I`) точно:

```
null -> 0
id = stack.a().bf
id < 256 && uu.m[id].bA == ln.d (wood) -> 300
id == gm.B.bf (stick 280)               -> 100
id == gm.k.bf (coal 263)                -> 1600
id == gm.aw.bf (lava bucket 327)        -> 20000
id == uu.z.bn (sapling 6)               -> 100
иначе                                   -> 0
```

Native smelting table `ey.a().b()` (только Integer-ключи; `input -> result`):

```
4   -> 1   x1 d0     // cobblestone -> stone
12  -> 20  x1 d0     // sand -> glass
14  -> 266 x1 d0     // gold ore -> gold ingot
15  -> 265 x1 d0     // iron ore -> iron ingot
17  -> 263 x1 d1     // log -> charcoal (damage 1)
56  -> 264 x1 d0     // diamond ore -> diamond
81  -> 351 x1 d2     // cactus -> green dye
319 -> 320 x1 d0     // raw porkchop -> cooked porkchop
337 -> 336 x1 d0     // clay -> brick
349 -> 350 x1 d0     // raw fish -> cooked fish
```

Native fuel rows: `263 -> 1600`, `280 -> 100`, `327 -> 20000`,
`6 -> 100`, `5 -> 300`, и все wood-material item/block IDs
`5,17,25,47,53,54,58,63,64,68,72,84,85,95,96 -> 300` (item и block ID
совпадают для block items). Точный список сохраняется в `registry.tsv`.

### 3.2 Durability

```
iz.h()I                       // damage
iz.i()I                       // damage (alias)
iz.j()I                       // max damage = gm.c[c].f()
iz.b(I)V                      // set damage
iz.a(ILsn;)V                  // damageItem
iz.e()Z                       // isDamageable: max damage > 0
iz.g()Z                       // isDamaged: damageable && damage > 0
iz.k()Liz;                    // copy
iz.c()I                       // max stack
iz.a(Liz;)Z                   // same ID and damage
gm.f()I                       // max damage
```

Точная семантика `iz.a(int amount, sn entity)`:

```
if (!e()) return;             // non-damageable: полный no-op
d += amount;                  // без clamp; отрицательный amount уменьшает damage
if (d > j()) {
    if (entity instanceof gs) ((gs) entity).a(jl.F[c], 1);  // stat
    a--;                      // расходуется ОДИН предмет из стека
    if (a < 0) a = 0;
    d = 0;                    // damage сбрасывается, стек не становится null
}
```

Важно: native не обнуляет `iz`, а уменьшает count и сбрасывает damage. Caller
(инвентарь) удаляет стек при `count <= 0`. Пример на pinned JAR:
`267 count2 damage249`, amount 1 -> `count2 damage250`; ещё 1 -> `count1 damage0`;
ещё 1 -> `count1 damage1`.

Уже покрыто: max damage для всех ID (`inventory_damage`), attack wear
(`attack_item`), block wear (`block_wear`), armor wear (`armor_equipment`),
durability overlay (`inventory_durability`). Не покрыто: общий damage/break
state machine и точная семантика `count--/damage=0` для произвольного стека.

### 3.3 Food и отсутствие hunger

```
yw extends gm                 // ItemFood
yw.a(Liz;Lfd;Lgs;)Liz;        // use
yw.l()I                       // heal amount
yw.m()Z                       // wolf food flag
gs.Y:I                        // health
gs.E:I                        // max health
gs.by:I                       // hurtResistantTime
gs.aa:I                       // hurtTime
```

**Beta 1.7.3 не имеет hunger.** В pinned JAR нет класса FoodStats и нет полей
foodLevel/saturation/exhaustion; в `gs`/`ls` нет соответствующих полей; поиск
строк `food`, `hunger`, `exhaustion`, `saturation` по class-файлам не находит
семантики. `yw` напрямую лечит `gs.Y` и выставляет hurt timer. Поэтому
«hunger/food» в SURVIVAL-001 означает только уже принятое healing-поведение
`food.rs`; hunger/exhaustion/saturation **не реализуются и не считаются
пропущенной native-механикой**. Это не карточка на Beta 1.8+.

### 3.4 Health, damage, death, respawn

```
ls extends sn                 // EntityLiving
  public int Y;               // health
  public int Z;               // previous health
  public int E;               // max health
  public int by;              // hurtResistantTime
  public int aa;              // hurtTime
  public int ad;              // deathTime
  public int ae;              // attackTime
  protected boolean ah;       // dead
ls.a(Lsn;I)Z                  // damage
ls.b(Lsn;)V                   // onDeath base
ls.U()V                       // living tick: timers + deathTime
gs extends ls                 // EntityPlayer
gs.a(Lsn;I)Z                  // player damage override
gs.b(Lsn;)V                   // player onDeath
gs.b(I)V                      // armor reduction, then super
gs.K()V                       // drop armor/equipment
net.minecraft.client.Minecraft.a(ZI)V   // respawn(keepBed, dimension)
net.minecraft.client.Minecraft.a(Lda;)V // display screen; opens ch when dc.Y <= 0
dc extends gs
dc.p_()V                      // Respawn button -> Minecraft.a(false, 0)
ch extends da                 // GuiGameOver
ch.a(Lke;)V                   // button dispatch
```

Наблюдённый flow:

1. `ls.a(attacker, amount)` применяет cooldown/knockback, затем вызывает
   виртуальный `gs.b(int)`; `gs.b(int)` считает armor reduction/remainder/wear
   и вызывает `ls.b(int)`, который уменьшает health.
2. Если health <= 0, `ls.a` вызывает `b(attacker)`; `gs.b(sn)` бросает
   inventory, задаёт motion/rotation/fallDistance и `ah=true`.
3. `ls.U()` каждый тик уменьшает `ae`, `aa`, `by`; при health <= 0 увеличивает
   `ad`; при `ad > 20` вызывает `aa()` и `K()` (armor/equipment drop).
4. `Minecraft.a(GuiScreen)` открывает `ch`, если `dc.Y <= 0`.
5. Respawn button (`ke.f == 1`) вызывает `dc.p_()`, то есть
   `Minecraft.a(false, 0)`; полный respawn создаёт нового `dc`, переносит
   spawn/dimension, очищает inventory и закрывает game-over screen.

Уже покрыто: armor reduction, fall health, peaceful regen, saved Health/HurtTime/
DeathTime/AttackTime, game-over buttons и respawn dispatch. Не покрыто:
unified damage ordering, onDeath drops, deathTime lifecycle, actual respawn
state reset/spawn-point/bed/dimension, и связь с viewer runtime.

## 4. Gap list

| Gap | Native entry | Текущее состояние | Пакет |
| --- | --- | --- | --- |
| Furnace recipes | `ey.a().b()`, `ey.a(I)Liz;` | Отсутствует; CRAFTS-001 явно исключает smelting | C01 |
| Furnace fuel | `sk.a(Liz;)I` | Отсутствует | C01 |
| Furnace tick | `sk.n_()V`, `sk.l()Z`, `sk.k()V` | Отсутствует | C01/A01 |
| Furnace container/GUI | `bm`, `ov`, `/gui/furnace.png` | Отсутствует | A04 |
| Generic durability | `iz.a(ILsn;)V`, `iz.b(I)V` | Есть только attack/block/armor wear | C01/A02 |
| Hunger/exhaustion | нет в Beta 1.7.3 | Не применимо | нет |
| Death drops | `gs.b(Lsn;)V`, `gs.K()V` | Нет | C02/A03 |
| Death timers | `ls.U()V`, `ls.ad/ae/aa/ah` | Нет | C02/A03 |
| Respawn | `Minecraft.a(ZI)V`, `dc.p_()V` | Только dispatch из game_over | C02/A03 |
| Unified damage | `ls.a(Lsn;I)Z`, `gs.a(Lsn;I)Z` | Разрозненные части | C02 (границы) |

## 5. C01 — furnace + durability native oracle (Codex)

### 5.1 Границы

C01 создаёт **только native oracle, fixtures, runner-группы и Python-проверки**.
Он не меняет Rust-код `crates/`, не реализует furnace GUI и не переоткрывает
принятые fixtures из §2.

### 5.2 Файлы

```
tools/oracle/src/FurnaceOracle.java
tools/oracle/src/DurabilityOracle.java
tools/oracle/furnace_corpus.py
tools/oracle/durability_corpus.py
tests/fixtures/furnace/{input.tsv,native.tsv,registry.tsv,audit.json,provenance.md}
tests/fixtures/durability/{input.tsv,native.tsv,audit.json,provenance.md}
tests/python/test_furnace_corpus.py
tests/python/test_durability_corpus.py
tools/parity/furnace_run.py
tools/parity/furnace_review.py
tools/parity/durability_run.py
tools/parity/durability_review.py
tools/parity/run.py            // добавить группы furnace и durability
```

### 5.3 Java oracle: только реальные вызовы

`FurnaceOracle`:

- проверяет SHA-256 JAR из §1 и code source классов `sk,ow,ey,iz,gm,uu,tc,fd`;
- инициализирует реестры (`uu`, `gm`, `jl`) как существующие oracles;
- читает `ey.a().b()` и печатает recipe/fuel rows, вызывая реальные
  `ey`/`sk.a(Liz;)I` (private через reflection с `setAccessible(true)`);
- для tick cases создаёт настоящий `sk`, привязывает `TrackedWorld extends fd`
  (allocate через Unsafe, без native World constructor), задаёт `d,e,f,g`,
  поля `a,b,c` и slots через `sk.a(int, iz)`;
- каждый тик вызывает настоящий `sk.n_()` и пишет состояние после него;
- `TrackedWorld` переопределяет только `e(III)I`, `b(III)Low`, `f(IIII)Z`,
  `d(IIII)V`, `a(IIILow)V` и `b(IIILow)V`, записывая упорядоченные события
  (`set_block`, `set_meta`, `set_te`, `mark_dirty`), без подмены логики.

`DurabilityOracle`:

- проверяет JAR и code source `iz,gm,gs`;
- для каждого расширенного случая создаёт настоящий `iz`, вызывает настоящий
  `iz.a(ILsn;)V` (holder `gs` — Unsafe-allocated subclass с recording
  `a(Lvr;I)V`; non-player holder — `null`);
- печатает поля до/после, `j()`, `e()`, `g()`, `stat_event`;
- `repeat_until_break` вызывает damage 1 до `count == 0`, с bounded лимитом.

### 5.4 Input: furnace

`tests/fixtures/furnace/input.tsv` (header + строки; stack = `id,count,damage`
или `-`). Draft input SHA-256:
`3f55cc589ffff2d96677f8e899a3970a50b2c983e2f21ee9a8ee04b8828960e6`.

```
case	burn	cook	current_burn	slot0	slot1	slot2	remote	ticks
empty_100	0	0	0	-	-	-	0	100
fuel_only_coal	0	0	0	-	263,1,0	-	0	1605
iron_one_coal	0	0	0	15,1,0	263,1,0	-	0	205
iron_three_coal	0	0	0	15,3,0	263,1,0	-	0	605
partial_fuel_out	1	100	1600	15,1,0	-	-	0	1
partial_refuel	0	100	0	15,1,0	263,1,0	-	0	1
cook_complete	100	199	1600	15,1,0	-	-	0	1
output_full	0	0	0	15,1,0	263,1,0	265,64,0	0	205
output_different	0	0	0	15,1,0	263,1,0	266,1,0	0	205
output_same_damage	0	0	0	15,1,0	263,1,0	265,1,1	0	205
input_stack_one	0	0	0	15,1,0	263,1,0	-	0	200
input_stack_multi	0	0	0	15,3,0	263,1,0	-	0	600
remote_world	10	199	1600	15,1,0	263,1,0	-	1	1
lit_on	0	0	0	15,1,0	263,1,0	-	0	1
lit_off	1	0	0	-	-	-	0	1
lit_stays	2	0	1600	15,1,0	263,1,0	-	0	1
refuel_while_burning	1	0	100	15,1,0	263,1,0	-	0	1
```

`native.tsv` header (одна строка на тик, порядок case/тик как в input):

```
case	tick	burn_before	burn_after	cook_before	cook_after	current_before	current_after	slot0_before	slot0_after	slot1_before	slot1_after	slot2_before	slot2_after	can_before	can_after	events
```

`events` — `-` или упорядоченные через `;` события TrackedWorld, например
`set_block=62;set_meta=2;set_te;mark_dirty`.

`registry.tsv` header (recipes отсортированы по key, затем fuel по ID):

```
kind	key	result_id	result_count	result_damage	ticks
recipe	15	265	1	0	-
...
fuel	263	-	-	-	1600
...
```

### 5.5 Input: durability

`tests/fixtures/durability/input.tsv` — параметрическая матрица. Draft input
SHA-256: `bd64fdc7a0587e6e68726bfff42d7f5132fdabdcecda9f633c64ab4072ce25df`.

```
schema	durability-v1
jar_sha256	af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
ids	256,267,276,359
counts	1,2
damages	0,max-1,max
amounts	-1,0,1,2,max,max+1
holders	none,player
repeat_until_break	1
```

`native.tsv` header:

```
case	id	event	count_before	damage_before	count_after	damage_after	max_damage	damageable	stat_event
```

Порядок: ids × counts × damages × amounts × holders, затем для каждого ID
`repeat_until_break` до `count == 0`. `stat_event` — `-` или item ID, если
holder player и произошёл break.

### 5.6 Детерминизм и audit

- Два независимых JVM-запуска обязаны дать byte-identical stdout; иначе `error`.
- Любой шум stdout/stderr, отсутствие JAR/class provenance или расхождение — `error`.
- `audit.json` обязан содержать: JAR SHA/size, Java runtime, platform,
  class SHA-256 для `sk,ow,ey,iz,gm,uu,tc,fd` (furnace) и `iz,gm,gs`
  (durability), descriptors вызванных методов, счётчики вызовов
  (`n_`, `l`, `k`, `a(Liz;)I`, `ey.a`, `iz.a(ILsn;)V`), `native_world_constructors`,
  `input_sha256`, `native_tsv_sha256`, `registry_tsv_sha256` (furnace),
  `jvm_runs=2`, `outputs_identical=true`.
- `provenance.md` фиксирует команды javac/java и явно перечисляет, что не
  проверено.

### 5.7 Приёмка C01

```
python3 tools/oracle/furnace_corpus.py
python3 tools/oracle/furnace_corpus.py --live
python3 -m unittest tests.python.test_furnace_corpus -v
python3 tools/oracle/durability_corpus.py
python3 tools/oracle/durability_corpus.py --live
python3 -m unittest tests.python.test_durability_corpus -v
python3 tools/parity/run.py furnace        # native PASS, Rust not_implemented допустим
python3 tools/parity/run.py durability     # native PASS, Rust not_implemented допустим
```

C01 не требует `--strict` PASS: до A01/A02 статус `not_implemented` честен.
`--live` запускает оригинал дважды и сравнивает с сохранённым fixture; `--write`
разрешён только для одноразовой фиксации после review.

## 6. A01 — pure furnace state machine (Rust executor)

Цель: `beta_core::furnace` с точной семантикой §3.1, без world/UI/NBT I/O.

Предлагаемый API (финальные имена согласуются в C01/A01):

```rust
pub struct FurnaceState {
    pub slots: [Option<ItemStack>; 3],
    pub burn_time: i32,
    pub current_item_burn_time: i32,
    pub cook_time: i32,
}
pub struct FurnaceWorld { pub remote: bool, /* coords для событий */ }
pub enum FurnaceEvent { Lit(bool), MarkDirty }
pub struct FurnaceTick { pub state: FurnaceState, pub events: Vec<FurnaceEvent> }
pub fn tick(state: &mut FurnaceState, world: FurnaceWorld) -> FurnaceTick;
pub fn can_smelt(state: &FurnaceState) -> bool;
pub fn smelting_result(input_id: u16) -> Option<ItemStack>;
pub fn fuel_ticks(stack: Option<&ItemStack>) -> i32;
```

Инварианты:

- `slots` только из `beta_core::items::ItemStack`; unsupported ID/damage
  отклоняются атомарно, без частичного изменения.
- `burn_time`, `cook_time`, counts ограничены; отрицательные значения и
  переполнения отклоняются (native int32 semantics фиксируются fixture).
- `remote = true` не меняет slots/cook и не эмитит Lit; burn уменьшается как native.
- Регистры recipe/fuel должны совпадать с `registry.tsv` полностью.
- Никакой записи в мир/сохранение, никакого GUI.

Файлы: `crates/beta-core/src/furnace.rs`,
`crates/beta-core/examples/furnace_probe.rs`,
`crates/beta-core/tests/furnace_fixture.rs`, `lib.rs` (только `pub mod furnace;`),
`docs/handoffs/agy.md`, `docs/tasks/status/agy.json`.

Приёмка:

```
cargo test --locked --offline -p beta-core --test furnace_fixture -- --nocapture
cargo test --locked --offline -p beta-core furnace:: -- --nocapture
python3 tools/parity/run.py furnace --strict
python3 tools/parity/furnace_review.py artifacts/parity/furnace/run-*/report.json
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
```

## 7. A02 — durability state machine (Rust executor)

Цель: расширить `beta_core::items` точной native-семантикой damage/break из §3.2.
Новый отдельный module не вводится, чтобы не конфликтовать с `lib.rs` в A01.

Предлагаемый API:

```rust
impl ItemStack {
    pub fn damageable(self) -> bool;
    pub fn damaged(self) -> bool;
    pub fn max_damage(self) -> u16;       // уже есть через ItemKind
    pub fn apply_damage(&mut self, amount: i32, holder: DamageHolder) -> DamageOutcome;
}
pub enum DamageHolder { None, Player }
pub struct DamageOutcome { pub broke_item: bool, pub stat_item: Option<u16> }
```

Инварианты:

- `apply_damage` полностью повторяет §3.2, включая `count--`, `damage=0` и
  отсутствие clamp для отрицательного amount.
- Non-damageable stack — no-op.
- `count == 0` не представляется как валидный `ItemStack`; результат
  возвращает `broke_item`/empty и caller удаляет слот.
- Не менять `attack_item`, `block_wear`, `armor_equipment` и их fixtures.

Файлы: `crates/beta-core/src/items.rs` (extension + tests),
`crates/beta-core/examples/durability_probe.rs`,
`crates/beta-core/tests/durability_fixture.rs`,
`docs/handoffs/agy.md`, `docs/tasks/status/agy.json`. `lib.rs` не менять.

Приёмка:

```
cargo test --locked --offline -p beta-core --test durability_fixture -- --nocapture
cargo test --locked --offline -p beta-core items:: -- --nocapture
python3 tools/parity/run.py durability --strict
python3 tools/parity/durability_review.py artifacts/parity/durability/run-*/report.json
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-core --all-targets -- -D warnings
```

## 8. C02 — death/respawn native oracle (Codex, следующая фаза)

C02 не начинать до приёмки C01. Точный контракт фиксируется отдельным коммитом;
здесь закрепляются только границы.

- `tools/oracle/src/DeathRespawnOracle.java` + `death_respawn_corpus.py`.
- Scenarios: death tick (`ls.U()` при health 0, deathTime 0..22), onDeath drops
  (`gs.b(sn)`, `gs.K()`), respawn (`Minecraft.a(false,0)` через SpyMinecraft),
  bed/spawn resolution (`Minecraft.a(true,0)` / `gs.a(fd,br)`), screen opening
  (`Minecraft.a(da)` при `dc.Y <= 0`).
- Ordered trace: calls к world/player/controller/screen и итоговые поля
  `dc` (health, dimension, position, spawn, inventory, screen).
- Fixture: `tests/fixtures/death_respawn/{input.tsv,native.tsv,audit.json,provenance.md}`.
- Приёмка: `python3 tools/oracle/death_respawn_corpus.py [--live]`,
  `python3 -m unittest tests.python.test_death_respawn_corpus -v`,
  `python3 tools/parity/run.py death-respawn` (Rust not_implemented допустим).
- Не переоткрывать `game_over/native.tsv` и `death_input/native.tsv`; они уже
  фиксируют button dispatch и dead-player input gating.

## 9. A03 — death/respawn state machine (Rust executor, после C02/A01)

- `beta_core::death` (или расширение `fall_damage`/`armor_runtime` по C02
  контракту): чистая модель `health <= 0 -> dead -> deathTime -> drop -> respawn`.
- Вход: bounded player state (health, hurt/death/attack timers, inventory, armor,
  spawn point, dimension, bed validity).
- Выход: упорядоченные события drop/respawn и новое состояние игрока.
- Файлы: `crates/beta-core/src/death.rs`, `lib.rs` (после A01),
  `crates/beta-core/examples/death_probe.rs`, `tests/death_fixture.rs`,
  handoff/status.
- Зависит от C02 и A01; не параллелен A01 в одном worktree.

## 10. A04 — viewer furnace screen/runtime (Rust executor, отдельный worktree)

- `crates/beta-viewer/src/furnace_screen.rs`, `furnace_runtime.rs`,
  минимальные правки `main.rs` и `inventory_screen.rs`.
- Render-only furnace GUI из pinned `/gui/furnace.png`, 3 furnace slots +
  36 player slots по native `bm` layout, progress/flame indicators по
  `sk.b(I)`/`sk.c(I)`; в памяти, без записи сохранения.
- Depends A01/A02; C01 не заявляет GUI.
- Не менять world hash guard и source save.

## 11. C03 — acceptance

После C01/A01/A02 (и опционально C02/A03/A04):

```
python3 tools/check.py
python3 tools/parity/run.py furnace --strict
python3 tools/parity/run.py durability --strict
python3 tools/parity/run.py crafting --strict
python3 tools/parity/run.py items --strict
cargo test --locked --offline -p beta-core --all-targets
cargo test --locked --offline -p beta-viewer --all-targets
cargo fmt --all -- --check
cargo clippy --locked --offline -p beta-core -p beta-viewer --all-targets -- -D warnings
```

Дополнительно: source/JAR hashes до и после; mutation tests (изменённый burn,
удалённый тик, переставленный events, неверный recipe/fuel, damage boundary)
обязаны проваливать сравнение; в отчёте указать конкретный SHA и что не
проверено.

## 12. Владение файлами и worktrees

| Card | Owner | Worktree | Depends | Owns |
| --- | --- | --- | --- | --- |
| SURVIVAL-001-C01 | Codex | `agents/survival-c01` | — | `tools/oracle/**` (furnace/durability), `tests/fixtures/furnace/**`, `tests/fixtures/durability/**`, `tests/python/test_{furnace,durability}_corpus.py`, `tools/parity/{furnace,durability}_*.py`, `tools/parity/run.py`, contract docs |
| SURVIVAL-001-A01 | agy | `agents/survival-a01` | C01 | `crates/beta-core/src/furnace.rs`, `lib.rs` (только furnace export), `examples/furnace_probe.rs`, `tests/furnace_fixture.rs`, handoff/status |
| SURVIVAL-001-A02 | agy | `agents/survival-a02` | C01 | `crates/beta-core/src/items.rs` (durability extension), `examples/durability_probe.rs`, `tests/durability_fixture.rs`, handoff/status; **не** `lib.rs` |
| SURVIVAL-001-C02 | Codex | `agents/survival-c02` | C01 (conventions) | death/respawn oracle, fixtures, Python tests, runner files, contract docs |
| SURVIVAL-001-A03 | agy | `agents/survival-a03` | C02, A01 | `crates/beta-core/src/death.rs`, `lib.rs` (после A01), `examples/death_probe.rs`, `tests/death_fixture.rs`, handoff/status |
| SURVIVAL-001-A04 | agy | отдельный worktree по назначению | A01, A02 | `crates/beta-viewer/src/furnace_*.rs`, `main.rs`, `inventory_screen.rs`, handoff/status |
| SURVIVAL-001-C03 | Codex | `codex/verification` | все принятые | `docs/progress.md`, `docs/roadmap.md`, `docs/completion-estimate.md`, `docs/tasks/queue.json`, `docs/tasks/status/codex.json`, `docs/handoffs/codex.md`, интеграция в `main` |

A01 и A02 можно вести параллельно: A01 владеет `lib.rs`, A02 добавляет только
API в `items.rs`. A03 не параллелен A01. A04 зависит от обоих.

## 13. Явные ограничения

Карточка **не заявляет**:

- hunger, saturation, exhaustion, FoodStats или любые механики Beta 1.8+
  (в Beta 1.7.3 их нет);
- полный survival playthrough, GUI parity, pixel parity или FPS;
- multiplayer, server-side поведение или server JAR (его нет в `.local/`);
- запись в исходное сохранение или изменение world hash guard;
- переоткрытие принятых food/armor/fall/fire/drowning/mining/attack/block-wear/
  health-NBT/game-over fixtures;
- NBT persistence печи (отдельный SAVE-контракт, если понадобится);
- полный unified damage pipeline до отдельного C02.

Критерий готовности SURVIVAL-001: можно добыть ресурс, приготовить предмет в
печи, потратить/сломать инструмент, получить урон и восстановить игру — только
на покрытых native-сценариях и без заявлений за их пределами.
