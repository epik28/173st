# CLIENT-UI-001 — Options, создание мира и одно окно клиента (Beta 1.7.3)

Статус: DRAFT, контракт не принят. Требования пользователя (2026-12-15):
(a) экран настроек как в оригинале, (b) экран создания мира, (c) при входе
в мир не открывается новое окно.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
Поведение закреплённого оригинала — источник истины.

## Цель

Довести клиентский UI до трёх сценариев: Options из главного меню и из pause,
Create New World с реальным входом в созданный одноразовый мир и единое OS-окно
на всю сессию (как единственный `java.awt.Frame` в native).

## Область

- **A01:** одно событийное кольцо и одно OS-окно на menu → world; страница
  Options (`co`) из главного меню и из pause (`oz`), пять настроек и Done;
  чтение/запись настроек без записи в Prism-инстанс.
- **A02:** страница Create World (`fj`) с полями name/seed и превью папки,
  создание одноразового мира в `artifacts/viewer/` (level.dat + 5×5 spawn
  chunks) и вход через существующий snapshot/loader.
- Общее: `wgpu` device может быть пересоздан один раз при входе в мир; окно
  и `EventLoop` не пересоздаются.

## Вне области

- Video Settings (`nj`), Controls (`up`), переназначение клавиш, achievements,
  stats, multiplayer (`lq`), mods (`ft`).
- Реальный аудиомикшер: music/sound только сохраняются.
- Полная генерация мира (population, structures, ores, trees), entities,
  tile entities, player NBT, полный light engine.
- Сохранение созданных миров после выхода и запись в Prism `saves/`.
- Пиксельный паритет: приёмка по числовой геометрии/состоянию и smoke.
- Полное слияние игрового и менюшного кода в один App-тип сверх нужного
  для единого окна.

## Native reference

| class | роль | SHA-256 (C01 обязан перепроверить) |
| --- | --- | --- |
| `Minecraft` | окно/Display, вход в мир | `db99df969e5f30d01ad4424a4d63d3b1f4a11832055dd291e65d476cfa4c38b3` |
| `co` | GuiOptions | `fbed2b85003f6657636b82d7c38b288fbe9905d33876f72e4e40c7da5b1b9edf` |
| `kv` | GameSettings/options.txt | `fd62ebcc36e2f2a1428cb41b2f1f8ebd86fee9855ec1b7f7055ba307d6577102` |
| `ht` | enum настроек | `9ec64f7211d02d1add19a93f12dcd8a0d7927a4c0e67918acaf345ddd8a6ee9d` |
| `fj` | GuiCreateWorld | `08f5fdc97bd5ea61ad89e7c4555f84ef2e65f51e974300a870bada283b99b4e7` |
| `ro` | GuiTextField | `a2116d3ef14a01fe4c8f0244906e191419b4d526bd99cdb41afb005c463dbe67` |
| `ke`/`ab`/`vz` | button/option button/slider | `579a6c6f…ef8d9` / `b4b91aad…7ced` / `52eb7589…72f6b` |
| `oz`/`nj`/`up` | pause/video/controls | `cc8f7789…ca7e` / `5ce44117…6bf1` / `481e40e5…b2d` |
| `hi`/`mx`/`fm`/`ei`/`fd` | save format/handler/level.dat/world | `f4a89d42…43cf` / `a0b3d564…5417` / `82f84859…b529` / `5d01d1dd…7fef` / `b91d4726…4100` |

### Ключевые сигнатуры

```text
co extends da:  co(da,kv) (Lda;Lkv;)V;  b()V;  a(ke)V;  a(IIF)V;  static ht[] l
ht: a()Z slider; b()Z toggle; c()I ordinal==widget id; d()Ljava/lang/String;
kv: kv(Minecraft,File); a()V load; b()V save; a(ht,I); a(ht,F); a(ht)F; b(ht)Z; c(ht)String
fj extends da:  fj(da);  static a(nl,String) folder;  h();  a(ke); a(CI); a(III); a(IIF);  j()
ro extends ub:  ro(da,sj,IIII,String);  a(I) max length;  a(CI);  a()String
Minecraft:      a(String worldFolder, String name, long seed);  a(fd)
mx extends fm:  mx(File,String,boolean);  a(ei,List)
ei:             ei(long,String);  a(List)Lnu;
```

### Options

- `k = 0..4`: `x = w/2-155+(k%2)*160`, `y = h/6+24*(k>>1)`, `150x20`, id = ordinal:
  MUSIC slider (0), SOUND slider (1), INVERT_MOUSE button (2), SENSITIVITY slider (3),
  DIFFICULTY button (4).
- `ht` ordinals: 0 MUSIC, 1 SOUND, 2 INVERT_MOUSE, 3 SENSITIVITY, 4 RENDER_DISTANCE,
  5 VIEW_BOBBING, 6 ANAGLYPH, 7 ADVANCED_OPENGL, 8 FRAMERATE_LIMIT, 9 DIFFICULTY,
  10 GRAPHICS, 11 AMBIENT_OCCLUSION, 12 GUI_SCALE.
- Click `ab` id < 100: `kv.a(ht,1)`, затем label `kv.c(ht)`.
- Slider: `i = clamp((mouseX-(x+4))/(width-8), 0, 1)`, `kv.a(ht,i)`, label `kv.c(ht)`.
- id 101: `kv.b()` и открыть `nj`; id 100: `kv.b()` и открыть `up`;
  id 200: `kv.b()` и вернуться к родителю.
- `kv.a()/b()`: строки `key:value`, `String.split(":")`. Rust сохраняет неизвестные
  ключи и НЕ пишет в Prism-инстанс.

### Create World

- Title `Create New World` по центру `(w/2, h/4-40)`; name label `(w/2-100,47)`;
  name field `(w/2-100,60,200,20)` max 32; folder label `(w/2-100,85)`;
  seed label `(w/2-100,104)`; seed field `(w/2-100,116,200,20)`;
  seed info `(w/2-100,140)`; Create id 0 `(w/2-100,h/4+108)`;
  Cancel id 1 `(w/2-100,h/4+132)`.
- Папка: trim, замена 15 символов `fp.b` (`/ \n \r \t 0 \f ` ? * \ < > | " :`) на `_`,
  пустое → `World`, затем `-`, пока папка существует. Rust дополнительно отвергает
  `.`, `..`, пустое и слишком длинное имя.
- Seed: пусто → `JavaRandom::next_long`; иначе parse; 0 → random; не число →
  `(long) string_hash_code`. Game mode в Beta 1.7.3 отсутствует.

### level.dat

- `hi.a(folder,false)` → `mx(saves,folder,false)` → `fm`: `mkdirs` папки мира и
  `data/`, `session.lock`.
- `fd(wt,name,seed)`: если `level.dat` нет → `ei(seed,name)`, поиск spawn.
  `mx` ставит `version=19132`, `fm.a` пишет gzip-корень `{Data:{...}}` атомарно
  через `level.dat_new` → `level.dat_old` → `level.dat`.
- `Data`: `RandomSeed` long, `SpawnX/Y/Z` int, `Time` long, `SizeOnDisk` long,
  `LastPlayed` long, `LevelName` string, `version` int (19132), `rainTime` int,
  `raining` byte, `thunderTime` int, `thundering` byte, `Player` compound
  (опционален для Rust-загрузчика).

### Окно

- Native: один `java.awt.Frame` в `Minecraft.a(String,String,String)`,
  `Display.setParent` + `Display.create`; `Minecraft.a(fd)` не создаёт окно.
- Rust сейчас: 2 окна, 2 `wgpu::Instance`, 2 device, 2 surface последовательно
  (`Chooser` в `main.rs:1353/1366`, затем `App::init` в `main.rs:5290/5305`).
  winit 0.30.13 прямо запрещает перенос `Window` между запусками
  `run_app_on_demand`, значит нужно одно кольцо и один `ApplicationHandler`.

## План одного окна

1. `enum Screen { MainMenu, WorldList, Options(OptionsReturn), CreateWorld, Loading, InGame }`
   и `struct Client`, реализующий `ApplicationHandler`.
2. `Client` владеет `Option<Arc<Window>>`, меню-рендерером и `MenuState`;
   `run()` заканчивается **одним** `event.run_app_on_demand(&mut client)`.
3. `resumed`: создать окно и меню-GPU один раз.
4. Меню-ввод перенести из локального `Chooser` в `Client::menu_event`;
   `ChooserGpu::render` остаётся рендерером меню.
5. `Play`: синхронно выполнить загрузку, создать `App` с тем же `Arc<Window>`,
   переключить `Screen::InGame`; перед блокирующей загрузкой нарисовать кадр.
6. `App` перестаёт реализовывать `ApplicationHandler`: `Client` вызывает его
   `handle_window_event`/`handle_device_event`/`frame`.
7. GPU: минимум переиспользовать окно и `wgpu::Instance`, пересоздать
   `Surface`/device один раз; максимум разделить `Gpu` на `GpuCore` и `WorldGpu`.
8. Размер окна при входе в мир не менять.
9. `viewer_smoke.py --enter-world`: зафиксировать X11 window id до Play и
   требовать тот же id и ровно одно окно после входа.

## Текущее состояние Rust

- `main.rs:106` один `EventLoop`; `1353/1366` окно+GPU меню; `1556` первый запуск;
  `416` второй запуск; `5290/5305` окно+GPU игры; `7250` `App::resumed`.
- `1032-1040` `ChooserGpu` и `1826-1890` `Gpu` — независимые
  instance/surface/device/queue/config.
- `menu.rs:498-501` `Page` только `MainMenu`/`WorldList`; Options рисуется,
  но без hit-test. Нет pause-экрана: Escape в игре не открывает меню.
- `options.txt`: читаются только `difficulty` и `guiScale`; `hud::gui_scale`
  игнорирует настройку в игре; `invertYMouse`/`mouseSensitivity` не читаются,
  чувствительность захардкожена `0.15` в `controller.rs:119-123`.
- Есть: `save.rs`, `region_edit`, `worldgen`, `java_compat::string_hash_code`,
  `JavaRandom::next_long`, `world_select::discover/snapshot`, `loader` 5×5.
- `world_select::snapshot` требует 25 spawn-центрированных чанков, поэтому
  «только level.dat» нельзя открыть сразу: нужен стаб 5×5 чанков и маркеры.
- `save_disposable_copy_inner` требует snapshot `world-select-*`; для созданного
  мира нужен origin `Created`.

## Work packages

| id | owner | files | result |
| --- | --- | --- | --- |
| `CLIENT-UI-001-C01` | Codex | `tools/oracle/client_ui_audit.py`, `tests/fixtures/client_ui/`, `tests/python/test_client_ui_audit.py`, handoff/status | JAR/class pins; `co/fj/ht/kv/ro/ke/ab/vz/da/oz/nj/up` layout+ids+labels; options.txt corpus; окно и level.dat path; два одинаковых прогона |
| `CLIENT-UI-001-A01` | Rust executor | `crates/beta-viewer/src/settings.rs`, `options_screen.rs`, `menu.rs`, `hud.rs`, `controller.rs`, `main.rs`, `lib.rs`, `tests/client_ui_options.rs`, `tools/viewer_smoke.py` | одно окно; Options из main menu и pause; 5 настроек+Done; invert/difficulty подключены; sensitivity только по C01-формуле; запись только в viewer-owned путь; smoke одного окна |
| `CLIENT-UI-001-A02` | Rust executor | `create_world_screen.rs`, `world_create.rs`, `main.rs`, `menu.rs`, save origin, `tests/world_create.rs` | Create World; staging level.dat+5×5 чанков; вход через loader; без записи в Prism; сохранение из created snapshot |

Зависимости: `C01 -> A01 -> A02`. Один агент = одна карточка = один worktree.

## Владение и worktrees

| package | owner | branch | worktree | depends on |
| --- | --- | --- | --- | --- |
| `CLIENT-UI-001-C01` | Codex | `codex/verification` | `/home/andrew/173st/codex` | — |
| `CLIENT-UI-001-A01` | Rust executor | `agents/client-ui-a01` | `/home/andrew/173st/client-ui-a01` | C01 |
| `CLIENT-UI-001-A02` | Rust executor | `agents/client-ui-a02` | `/home/andrew/173st/client-ui-a02` | C01, A01 |

## Пересечения и владение

| карточка | что пересекается | как разделить |
| --- | --- | --- |
| `MENU-PARITY-001` | главное меню, chooser, guiScale, title | CLIENT-UI-001 не переписывает закреплённую раскладку; включает уже нарисованную кнопку Options; C02/pixel parity остаются там |
| `MENU-ACTIONS-001` | Options (`co`) | CLIENT-UI-001-A01 владеет `co`; Multiplayer (`lq`) и Mods (`ft`) остаются там |
| `WORLD-ACTIONS-001` | Create (`fj`) | CLIENT-UI-001-A02 владеет `fj`; Rename (`jk`)/Delete (`qt`) остаются там |
| `PRESENT-005` F02 | pause + options | CLIENT-UI-001-A01 реализует pause→options; F02 сужается, контейнерные экраны не трогаются |
| `WORLD-SELECT-001` | каталог/snapshot | переиспользовать как есть; созданный мир даёт те же markers/manifest/pins |
| `SAVE-001` | сохранение | переиспользовать примитивы; добавить только origin `Created` |
| `WORLDGEN-001` | генерация | только вызов `generate_chunk`; изменения генератора — в его карточке |

## Acceptance commands

```bash
cargo fmt --check
cargo test --all-targets --locked --offline
cargo test -p beta-viewer --test client_ui_options --test world_create --locked --offline
python3 tools/check.py
python3 tools/oracle/client_ui_audit.py
python3 -m unittest tests.python.test_client_ui_audit
xvfb-run -a python3 tools/viewer_smoke.py \
  --binary target/debug/beta-viewer --enter-world --single-window \
  --output artifacts/viewer-smoke-client-ui
# Prism остаётся неизменным:
sha256sum "$PRISM/minecraft/options.txt"
```

C01 обязан дважды повторить audit и сравнить JSON побайтово. A01 доказывает
один X11 window id через `--single-window` и отсутствие записи в Prism
(хеш before/after). A02 доказывает, что созданный snapshot проходит
`validate_selected_world_copy` и открывается загрузчиком.

## Ограничения

- Video/Controls-экраны и rebinding не реализуются; кнопки 101/100 рисуются по
  native-раскладке, но клик даёт явный статус «не реализовано».
- music/sound сохраняются без звука: микшера нет.
- sensitivity применяется к камере только если C01 закрепит точную native-формулу;
  иначе слайдер только сохраняется (явно документируется).
- guiScale в игре не меняется: HUD по-прежнему auto-scale.
- Одно OS-окно обязательно; переиспользование одного `wgpu::Device` желательно,
  но не является условием приёмки A01, если device пересоздаётся один раз.
- Создание мира ограничено 5×5 spawn-чанков террейна без population, структур,
  руд, деревьев, entities, tile entities и player NBT; spawn не native-поиск;
  lighting bounded column pass, явно не native parity.
- Созданный мир живёт только в `artifacts/` и не появляется в списке Prism после
  перезапуска; запись в Prism `saves/` и `options.txt` запрещена.
- Нет streaming, DIM-1, multiplayer и pixel parity.
