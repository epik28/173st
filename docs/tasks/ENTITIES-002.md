# ENTITIES-002 — мобы в viewer и native-геометрия моделей Beta 1.7.3

## Цель и границы

Подключить принятый слой ENTITIES-001 к ограниченному игровому циклу viewer и
добавить native-проверенную CPU-геометрию моделей четырёх мобов. Эталон — тот же
закреплённый клиент `client-b1.7.3.jar`
(SHA-256 `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`).
Server JAR по-прежнему отсутствует и не нужен.

Границы пакета:

- типы: `Creeper` (`gb`), `Pig` (`wh`), `Sheep` (`dl`), `Zombie` (`uz`);
- C01: только model-space геометрия моделей (`il`, `eh`, `mw`, `ej`) при
  фиксированной позе `P0`; никаких сущностей и миров не создаётся;
- A01: Rust-таблица частей/квадов/UV и ограниченный transform в `beta-view`;
- A02: ровно четыре синтетических моба в загруженной сцене viewer (не из
  сохранения), гравитация/пол, bounded AI-решения ENTITIES-001, текстурированный
  рендер в существующем opaque-проходе;
- вне scope: природный спавн, path following по живому миру, бой/смерть/дропы,
  звук и частицы, анимация конечностей, шерсть/седло/броня как render-pass,
  multiplayer, пиксельный паритет.

Пиксельный паритет не заявляется ни в одном пакете: C01 даёт точные числа
геометрии, A02 — их отрисовку в viewer без сравнения кадров.

## Зависимость и что НЕ переоткрывается

ENTITIES-001 принят: `crates/beta-core/src/entities.rs`, 64 native-кейса,
`entities --strict` PASS. Его контракты, фикстуры и oracle-адаптеры не меняются.
Также не переоткрываются: `dropped_item_mesh.rs` и путь dropped-item рендера,
terrain/HUD pipeline, `motion.rs`, `falling_runtime.rs`, loader/Scene, HUD-здоровье,
save-формат. Новые API в `beta-core`/`beta-view` аддитивны.

## C01 — native oracle геометрии моделей (codex)

Владеет файлами:

- `tools/oracle/src/EntityRenderOracle.java` (новый);
- `tools/oracle/stub/org/lwjgl/opengl/GL11.java` (новый no-op stub);
- `tools/oracle/entities_render_corpus.py` (новый);
- `tests/fixtures/entities_render/{native.tsv,audit.json,provenance.md}` (новые);
- `tools/parity/entities_render_run.py`, `tools/parity/entities_render_review.py`
  (новые);
- `tools/parity/run.py` (аддитивно: группа `entities-render`);
- `tools/parity/verify_report.py` (аддитивный dispatch);
- `tests/python/test_entities_render_corpus.py` (новый);
- свои `docs/tasks/status/codex.json` и `docs/handoffs/codex.md`.

### Подтверждённые native-факты разведки

| Моб | Entity | Renderer | Model(s) |
| --- | --- | --- | --- |
| Creeper | `gb` | `m` | `il()`; заряженная аура `il(2.0f)` вне scope |
| Pig | `wh` | `me` | `eh()`; второй `eh(0.5f)` — saddle pass, вне scope |
| Sheep | `dl` | `xy` | `mw()`; `ea()` — fur pass, вне scope |
| Zombie | `uz` | `v` | `ej()` |

Классы и базы: `ko` (ModelBase), `ps` (ModelRenderer), `tz` (TexturedQuad),
`ib` (PositionTextureVertex), `bt` (Vec3), `nw` (Tessellator), `ge` (render
helper), `nn` (ModelQuadruped), `fh` (ModelBiped), `in` (MathHelper).
`bb` — это RenderItem, а не ModelBase; `bw` — Render, `th` — RenderManager,
`gv` — RenderLiving. Исправление к формулировке задачи разведки.

Точные javap-сигнатуры, которые C01 обязан записать в provenance:

```
ko: public abstract class ko
    public void a(float,float,float,float,float,float)
    public void b(float,float,float,float,float,float)
    public void a(ls,float,float,float)
    public float m; public boolean n
ps: public ps(int,int)
    public void a(float,float,float,int,int,int)
    public void a(float,float,float,int,int,int,float)
    public void a(float,float,float)
    public void a(float)
tz: public tz(ib[],int,int,int,int)
    public void a(nw,float)
ib: public ib(float,float,float,float,float)
    public ib a(float,float)
nw: public void a(); public void b()
    public void b(float,float,float)
    public void a(double,double,double,double,double)
ge: public static synchronized int a(int)
il: public il(); public il(float)
eh: public eh(); public eh(float)
mw: public mw()
ej: public ej()
gv: public gv(ko,float)
m:  public m()
me: public me(ko,ko,float)
xy: public xy(ko,ko,float)
yx: public yx()
v:  public v(fh,float)
th: public bw a(java.lang.Class); public bw a(sn)
    public void a(sn,double,double,double,float,float)
bw: public abstract void a(sn,double,double,double,float,float)
```

### Обязательно

1. Проверить SHA закреплённого JAR до и после запуска и зафиксировать SHA-256
   каждого используемого `.class` в `provenance.md`/`audit.json`. Минимальный
   набор: `ko ps tz ib bt nw ge il eh nn mw ej fh in`.
2. Вызывать реальные методы JAR, не копировать формулы:
   - `ko.a(0f,0f,0f,0f,0f,0.0625f)` — полный render, включая внутренний
     `ko.b(...)` (setRotationAngles);
   - `ps.a(float)` внутри render;
   - `tz.a(nw,float)` и квады читать через рефлексию `ps.k` → `tz.a` → `ib.a/b/c`.
3. Поза `P0` строго фиксирована: `ko.m = 0.0f`, `ko.n = false`, все шесть
   аргументов render — `0,0,0,0,0,0.0625f`. Создавать сущность нельзя.
4. `org.lwjgl.opengl.GL11` подменяется собственным no-op stub-классом (только
   методы, вызываемые из `ps`/`nw`/`ge`; stub считает `glDrawArrays` count для
   маски). Никакого LWJGL native, окна, X11, GPU или `fd`/`sn` instance в C01.
5. Для каждой модели определить, какие части реально рисует `ko.a(...)`:
   на свежем экземпляре скрыть все `ps.i`, открыть одну часть, вызвать render и
   проверить `glDrawArrays count > 0`. Это native-driven маска `rendered`, а не
   ручной список.
6. Порядок детерминирован: кейсы `Creeper, Pig, Sheep, Zombie`; части —
   лексикографически по `<объявляющий_класс>.<поле>` (например `nn.d`,
   `fh.a`); квады 0..5; углы 0..3.
7. TSV-протокол, LF, 8-hex `Float.floatToRawIntBits` для всех float (включая
   `-0.0`), boolean как `0/1`, целые десятичные. Два последовательных JVM-запуска
   обязаны дать байтово идентичный stdout. Расхождение/отсутствие JAR/stub —
   `fail`/`error`, но никогда `pass`.
8. Синтетические мутации тестируют перестановку части, одного vertex-бита, UV
   на 1 ulp, маски `rendered`, позы, порядка кейсов и усечение файла.
9. В stderr — `AUDIT`-строки: schema, jar_sha256 до/после, class_sha256,
   class_source, method_signature, case_count, part_count, vertex_count,
   row_count, pose, gl_stub_sha256, gl_context=false, world_instances=0,
   native_calls.

### Схема native.tsv (ровно 704 строки данных)

Заголовок: `#ENTITIES_RENDER_NATIVE 1 <JAR_SHA>` + 14 строк `#class_sha256` +
три `#row`.

```
#row case   mob model pose_limb_swing pose_limb_yaw pose_age pose_head_yaw pose_head_pitch pose_scale part_count vertex_count
#row part   mob model part_index field_name rotation_x rotation_y rotation_z angle_x angle_y angle_z mirror show hidden rendered
#row vertex mob model part_index quad_index corner x y z u v
```

- `case`: 4 строки, `mob` ∈ {Creeper,Pig,Sheep,Zombie}, `model` ∈ {il,eh,mw,ej},
  поза `P0`, `part_count`/`vertex_count` данной модели.
- `part`: 28 строк. `field_name` = `<declaring_class>.<field>`; `rotation_*` =
  `ps.a/b/c`, `angle_*` = `ps.d/e/f`, флаги = `ps.g/h/i`, `rendered` из п.5.
- `vertex`: 672 строки = 28 частей × 6 квадов × 4 угла. `x,y,z` из `bt.a/b/c`,
  `u,v` из `ib.b/c`.
- `tz.b == 4` и `tz.c == false` для всех квадов четырёх моделей (проверено
  разведкой). Если oracle встретит иное, он обязан упасть с диагностикой, а не
  молча отбросить flip.
- Итог: 4 + 28 + 672 = 704. Ожидаемые `rendered` части: Creeper 6/7, Pig 6/6,
  Sheep 6/6, Zombie 7/9.

### Native transform, который фиксирует C01

`ps.a(f)` делает `glTranslatef(rotationPoint*f)`, затем при ненулевых углах
`glRotatef(angleZ*57.295776f, 0,0,1)`, `glRotatef(angleY*..., 0,1,0)`,
`glRotatef(angleX*..., 1,0,0)`, затем рисует квад. С учётом post-multiplication
OpenGL вершина преобразуется как
`p = position + Ry(yaw) · (rp*f + Rz(az) · Ry(ay) · Rx(ax) · (v*f))`.
C01 фиксирует `rp`, углы и сырые `v`; вычисление `p` остаётся за A01 и не
объявляется native-пикселем.

## A01 — Rust-геометрия моделей мобов (agy)

Владеет только:

- `crates/beta-view/src/mob.rs` (новый);
- `crates/beta-view/src/lib.rs` (аддитивно `pub mod mob;`);
- `crates/beta-view/examples/mob_model_probe.rs` (новый);
- своим handoff/status.

Требования:

- `MobKind` берётся из `beta_core::entities::registry`; свои имена мобов не
  дублируются.
- Публичные типы: `MobVertex { position: [f32;3], uv: [f32;2] }`,
  `MobQuad { corners: [MobVertex;4] }`, `MobPart { field, rotation_point,
  angles, mirror, show, hidden, rendered, quads: [MobQuad;6] }`,
  `MobModel { native_class, parts: &'static [MobPart] }`;
  `pub fn model(kind: MobKind) -> &'static MobModel`.
- `pub fn append_posed_vertices(kind, position: [f32;3], yaw: f32,
  out: &mut Vec<MobVertex>) -> Result<(), MobError>` рисует только
  `rendered`-части, порядок частей/квадов фиксирован, лимит вершин 600.
- Таблица частей/квадов/UV/углов и флагов жёстко закодирована в Rust (как
  `cactus.rs`), не читается из фикстуры в production.
- `mob_model_probe` принимает на stdin ровно 4 строки
  `<Mob>\t<native_model_class>` в порядке Creeper,Pig,Sheep,Zombie, валидирует
  порядок и выдаёт полный `native.tsv`-совместимый TSV (с теми же header
  constants). Любая ошибка — пустой stdout и диагностика в stderr.
- Unit-тесты: точное совпадение raw-таблицы с
  `include_str!("../../../tests/fixtures/entities_render/native.tsv")` по битам;
  `-0.0` сохраняется; маска `rendered`; количество posed-вершин (600);
  transform-тесты: при нулевых углах `p == rp*f + v*f` точно, при 90° по Z
  `(1,0,0) → (0,1,0)` с допуском `1e-6`, вершина в rotation point не остаётся
  на месте (порядок translate-then-rotate); границы и конечность.
- `cargo test -p beta-view mob` и `cargo run -p beta-view --example
  mob_model_probe` обязаны проходить без JAR.

## A02 — viewer: runtime и рендер мобов (agy)

Владеет только:

- `crates/beta-viewer/src/mob_runtime.rs` (новый);
- `crates/beta-viewer/src/mob_render.rs` (новый);
- `crates/beta-viewer/src/hud.rs` (добавить загрузку `/mob/*.png` и
  `pub(crate)` для существующих helper-ов при необходимости);
- `crates/beta-viewer/src/main.rs` (поля `App`/`Gpu`, init, tick, draw);
- своим handoff/status.

Требования:

- `MobWorld` trait с `colliders(Aabb)`, `block(x,y,z)`, `in_bounds(x,z)`;
  локальная обёртка `ViewerWorld<'_> { scene: &Scene, blocks: &BlockScene }`
  реализует его в viewer, fake — в тестах.
- `MobEntities` / `MobState`: `kind`, `MotionState`, `health`, `hurt_cooldown`,
  `attack_cooldown`, `ai_timer`, `yaw`, `age`. Размеры берутся из native
  конструкторов: Creeper 0.6×1.8 (default `sn`), Pig 0.9×0.9, Sheep 0.9×1.3,
  Zombie 0.6×1.8 (defaults; `wh`/`dl` вызывают `b(FF)`).
- Старт: ровно один моб каждого типа, детерминированные offset-ы вокруг
  `start_position`/`safe_spawn`, поиск пола через `BlockScene` (только
  загруженные чанки), без спавна вне 5×5 bounds; при неудаче моб пропускается,
  без panic.
- Тик 20 Гц в существующем `while self.controller.ticks_due() > 0`:
  гравитация `-0.08`, `motion::move_entity` по `scene.colliders_in`, обнуление
  вертикальной скорости на земле, drag `0.98`.
- AI использует только принятые решения ENTITIES-001:
  - passive (Pig/Sheep): раз в 40 тиков `mob::wander(kind, seed, x,y,z)`,
    поворот на цель;
  - monster (Creeper/Zombie): `mob::target` только при расстоянии ≤ 16
    (native radius gate выполняется в runtime, потому что `mob::target` его не
    проверяет), поворот на игрока; при `< 2.0` и `attack_cooldown == 0` —
    `mob::ai_tick`, обновление cooldown и счётчика событий.
  - урон игроку, смерть моба и дропы НЕ применяются; возвращённые события
    только считаются/логируются.
- Горизонтальное движение — bounded `0.02` блока/тик по направлению (не
  native-паритет скорости); выход за bounds/незагруженный чанк удаляет моба.
- Рендер: `mob_render::vertices(kind, position, yaw, brightness) -> Vec<[f32;8]>`
  (pos3, uv2, color3 = brightness) поверх A01; только opaque-проход, существующий
  shader с alpha-discard, без blend. Текстуры `/mob/{creeper,pig,sheep,zombie}.png`
  грузятся из закреплённого JAR, 64×32, nearest/clamp, по одному bind group на
  тип; SHA и размеры проверяются при загрузке. UV не переворачиваются: оба
  пайплайна считают первую строку PNG значением v=0.
- Рисовать детерминированно после terrain и до dropped items.
- Unit-тесты: fake world — моб падает на пол и стабилизируется; остаётся в
  bounds; 100 тиков детерминированы; passive цель меняется раз в 40 тиков;
  monster видит цель только в 16 блоках; cooldown 20 после атаки; события
  считаются; рендер — 216/216/216/252 вершины (всего 900), UV ∈ [0,1], все
  значения конечны, brightness в color; загрузчик текстур — проверка SHA/размера
  или skip без локального JAR.
- `cargo test -p beta-viewer mob` и `cargo check -p beta-viewer` обязательны.
  Xvfb smoke `tools/viewer_smoke.py --enter-world` — опционален и не является
  pixel-parity доказательством.

## C02 — приёмка (codex)

```bash
# C01
python3 tools/oracle/entities_render_corpus.py --live --write   # два независимых JVM-запуска
python3 tools/oracle/entities_render_corpus.py                  # аудит сохранённого fixture

# A01
cargo test -p beta-view mob
python3 tools/parity/run.py entities-render --strict
python3 tools/parity/verify_report.py artifacts/parity/entities-render/run-*/report.json --protocol

# A02
cargo test -p beta-viewer mob

# общая приёмка
python3 -m unittest tests.python.test_entities_render_corpus -v
python3 tools/check.py
cargo build --workspace --all-targets --locked --offline
```

Проверить точный SHA исполнителя из очереди, diff, чистоту worktree,
неизменность JAR и исходного мира, audit native-вызовов и class hashes.
Разделять `pass/fail/skip/error/not_implemented`. При расхождении — `blocked`
с конкретным input/expected/actual и SHA; фикстуру не ослаблять. Процент
готовности менять только после реально принятой интеграции в `main`.

## Явные ограничения

- Нет native frame capture: `native_menu_capture.py` никогда не загружает мир,
  а `native_world_frame_capture.py` снимает живой кадр мира, но не умеет
  инжектировать моба, фиксировать позу/камеру и давать воспроизводимый кадр.
  Предпосылки (Xvfb, Prism Java 8, LWJGL natives) локально есть, но детерминизм
  и entity injection отсутствуют. Поэтому C01 — CPU-геометрия, не пиксели.
- Нет природного спавна, path following, боя, смерти, дропов, звуков, частиц,
  анимации, render-pass оверлеев, шерсти/седла/брони и multiplayer.
- `MobKind` в `beta-core` не расширяется размерами/текстурами; таблица A02
  локальна и документирована.
- Unit-тест компонента не доказывает интеграцию в игру или визуальный паритет.

## Предлагаемая очередь

```json
{"id":"ENTITIES-002-C01","owner":"codex","title":"Native mob model geometry corpus","card":"docs/tasks/ENTITIES-002.md","depends_on":[]}
{"id":"ENTITIES-002-A01","owner":"agy","title":"Rust mob model geometry and strict probe","card":"docs/tasks/ENTITIES-002.md","depends_on":["ENTITIES-002-C01"]}
{"id":"ENTITIES-002-A02","owner":"agy","title":"Viewer mob runtime and textured rendering","card":"docs/tasks/ENTITIES-002.md","depends_on":["ENTITIES-002-A01"]}
{"id":"ENTITIES-002-C02","owner":"codex","title":"Accept viewer mob integration","card":"docs/tasks/ENTITIES-002.md","depends_on":["ENTITIES-002-C01","ENTITIES-002-A01","ENTITIES-002-A02"]}
```
