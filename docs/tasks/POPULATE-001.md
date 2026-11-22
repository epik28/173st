# POPULATE-001 — детерминированное заполнение чанка Beta 1.7.3

Зависит от принятого WORLDGEN-001-C03 и точного agy SHA из очереди.
Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
Цель: воспроизвести в Rust порядок и результат native population уже
сгенерированного чанка: руды, подземелья, линзы, деревья, растения,
тыквы/кактусы/тростник, а также порядок обращения к соседним чанкам и RNG-поток.
Standalone генерация террейна, сохранение мира, тики и спавн мобов не входят.

## Владение и границы

- Codex (C01/C02/C03): `tools/oracle/src/PopulateOracle.java`,
  `tools/oracle/populate_corpus.py`, `tests/fixtures/populate/`,
  `tools/parity/populate_run.py`, `tools/parity/populate_review.py`,
  `tests/python/test_populate_corpus.py`, свой status/handoff.
- Rust executor (A01): `crates/beta-core/src/populate.rs` (или `populate/*`),
  `crates/beta-core/examples/populate_probe.rs`, свой status/handoff.
- Координатор: общий API `GeneratedChunk`/`WorldType`, fixtures, очередь,
  workspace/lockfile, интеграция и процент.
- Отдельный worktree `agents/<id>`, один агент = одна карточка. C01 фиксируется
  раньше A01; приёмка по точному SHA. Переиспользование `cl`-stub из
  WORLDGEN-001-C01 согласуется с координатором, а не копируется вслепую.

## Bounded fixed-seed scope

Тот же набор seed’ов и чанков, что в WORLDGEN-001, но с предварительно
сгенерированным базовым чанком и двумя загруженными соседями (строго
зафиксировать порядок `cl.b(int,int)` через stub). Нативный capture:
- упорядоченный список feature attempts: class (`dj/er/ms/fl/ap/kt/be/ir/wx/fx/xo`),
  конструктор и аргументы, `(x,y,z)`, `success`;
- RNG trace: `nextInt/nextDouble/nextLong`, bound, value, caller class, индекс;
- для каждого изменённого блока: `(x,y,z)`, `before_id:meta`, `after_id:meta`;
- финальные `byte[32768]`/`metadata`/height SHA и список созданных маркеров
  (только ID/координаты, без полного NBT).

Fixture: ASCII TSV, `id seed cx cz kind ...`, уникальные ID, LF, лимит
100000 строк / 8 MiB; отдельная строка `chunk_sha256` на каждый случай.

## C01 — Native oracle (Codex)

Вызывать настоящие `yf.a(cl,int,int)` / `jd.a(cl,int,int)`, реальные
`pg`-подклассы `dj(int)`, `er()`, `ms(int)`, `fl(int,int)`, `ap(int,int)`,
`kt(int)`, `be(int)`, `ir()`, `wx()`, `fx()`, `xo(int)`, block registry `uu`,
`lm`, а для деревьев саженцев — `he/k/ws/yh/ih`. Мировой stub и трассируемый
`Random` устроены по образцу `SaplingGeneratorOracle.java`; Java не вычисляет
expected-результаты формулой и не читает сохранения пользователя.

Обязательно: два независимых JVM capture, побайтовое равенство, fixture-сравнение,
аудит JAR/class hashes и invocation counts, `world_constructors=0`,
`save_access=false`, подавление GUI/stdout во время bootstrap, никаких JAR или
файлов исходников в Git.

## A01 — Rust scope (Rust executor)

Заморозить API:

```rust
pub struct Neighborhood { pub chunks: Vec<(i32, i32, GeneratedChunk)> }
pub struct PopulateTrace {
    pub blocks: Box<[u8; 32_768]>,
    pub metadata: Box<[u8; 16_384]>,
    pub feature_order: Vec<FeatureAttempt>,
    pub rng_draws: Vec<RngDraw>,
    pub changed_cells: Vec<CellDiff>,
    pub markers: Vec<Marker>,
}
pub fn populate_chunk(
    seed: i64, cx: i32, cz: i32, kind: WorldType, neighbors: &Neighborhood,
) -> Result<PopulateTrace, PopulateError>;
```

Требования: точный порядок RNG и feature attempts, порядок обращения к
neighbors, native write order, повторное использование `GeneratedChunk` из
WORLDGEN-001 без изменения его контракта. `populate_probe` читает тот же
протокол и не печатает частичный результат при поздней ошибке. Viewer в A01
не меняется; подключение берёзового саженца из `beta-core` допускается только
внутри core и только если этого требует fixture.

## C02 — Runner и приёмка (Codex)

Группа `populate` в `tools/parity/run.py` + `populate_run.py`: exact ordered
comparison, raw bits/decimals, retained report, проверки mutation, timeout,
wrong/missing JAR, malformed protocol, missing probe → `error`/`not_implemented`.

Команды приёмки:

```sh
python3 tools/oracle/populate_check.py
python3 tools/parity/populate_run.py --input tests/fixtures/populate/input.tsv --strict
python3 tools/parity/verify_report.py <retained-report.json> --protocol
cargo test --locked --offline -p beta-core populate::
cargo test --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo fmt --all -- --check
python3 tools/check.py
git diff --check
```

C03 (координатор): интеграция точного SHA, повтор предыдущих strict suites
(`worldgen`, `color`, `rng`, `math` и др.), обновление progress/estimate.

## Ограничения

Не доказываются спавн мобов (нужен server JAR, его в окружении нет), полный NBT
сущностей/сундуков, сохранение мира, жидкости/тики, свет, потоковая загрузка,
визуальный паритет и Nether/flat/large-biomes, если они не включены в явный
scope карточки. Отсутствие JAR/probe — не pass. Unit-тест порядка сам по себе
не доказывает native parity.
