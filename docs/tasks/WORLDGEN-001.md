# WORLDGEN-001 — детерминированная генерация террейна Beta 1.7.3

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.
Цель: воспроизвести в чистом Rust базовую генерацию чанка нормального мира
(noise, климат/биомы, высоты, block IDs/metadata, пещеры) и доказать совпадение
с настоящим клиентом. Population, сохранение мира, потоковая загрузка и
viewer-интеграция в эту карточку НЕ входят.

## Владение и границы

- Codex (C01/C02/C03): `tools/oracle/src/WorldGenOracle.java`,
  `tools/oracle/worldgen_corpus.py`, `tests/fixtures/worldgen/`,
  `tools/parity/worldgen_run.py`, `tools/parity/worldgen_review.py`,
  `tests/python/test_worldgen_corpus.py`, `docs/handoffs/codex.md`,
  `docs/tasks/status/codex.json`. Не трогать `crates/**`.
- Rust executor (A01): `crates/beta-core/src/noise.rs`,
  `crates/beta-core/src/worldgen.rs` (или `worldgen/*`),
  `crates/beta-core/examples/worldgen_probe.rs`, `docs/handoffs/agy.md`,
  `docs/tasks/status/agy.json`. Не трогать oracle, fixtures, parity runner, viewer.
- Координатор: карточка/очередь, общие API и fixtures, workspace/lockfile,
  интеграция в `main` и итоговый процент.
- Один агент = одна карточка = отдельный worktree `agents/<id>`. C01 фиксируется
  до A01. Приёмка только по точному SHA из очереди.

## Bounded fixed-seed scope

Тип мира `rh` (`xa.a(0)`, chunk provider `yf`); seed’ы
`0, 1, -1, -(1<<63), (1<<63)-1, 12345`; чанки
`(0,0), (-1,0), (0,-1), (-1,-1), (7,-3)`. Seed и координаты — канонические
десятичные числа, `|coord| <= 2^31-1`.

Нативный capture на чанк:
- `byte[32768]` ID блоков и 16384 metadata nibbles из `lm.b`/`lm.h`;
- `byte[256]` height map;
- для каждой из 256 колонок: `kd.r` (biome id), `kd.n` (имя),
  raw f64 temperature/rainfall/mixing из `xv.a/b/c`;
- выбранные intermediate `double[]` октав `uf` в raw hex (не формулы в Java);
- SHA-256 каждого массива и всего capture.

Fixture: один LF-терминированный ASCII TSV, колонки
`id seed cx cz block_ids_hex metadata_hex height_hex biome_ids_hex temp_hex rain_hex mix_hex sha256`,
плюс отдельные строки `noise` с raw f64; лимит 100000 строк / 8 MiB,
уникальные ID `[A-Za-z0-9_.:-]{1,96}`, полный разбор до выдачи stdout.

## C01 — Native oracle (Codex)

Вызывать ТОЛЬКО настоящие классы закреплённого JAR:
`fd` (Unsafe-аллоцированный подкласс с override `s()` и `a()`),
`xv(fd)`, `xv.a(kd[],int,int,int,int)`, `xv.a(double[],int,int,int,int)`,
`uf(Random,int)`, `yf(fd,long)`, `yf.a(int,int,byte[],kd[],double[])`,
`yf.a(int,int,byte[],kd[])`, `fv.a(cl,fd,int,int,byte[])` / `sq`,
`lm(fd,byte[],int,int)` + `lm.c()`, `xa.a(int)` / `cl`-stub.
Запрещено портировать формулы шума в Java и читать исходное сохранение.
Stub `cl` возвращает пустые `lm` со ссылкой на synthetic world; генератор
не подставляется в `fd.v`, чтобы избежать рекурсии `lm.c()`.

Обязательно:
- два независимых JVM capture побайтово идентичны и равны fixture;
- проверка `CodeSource` всех задействованных классов и их class SHA
  (`cl,xa,rh,ay,wd,xv,uf,ug,am,cc,kd,fv,sq,lm,yf,jd`);
- аудит: JAR SHA, invocation counts, `world_constructors=0`, `save_access=false`;
- в Git только expectation TSV/audit, не JAR и не декомпиляция.

## A01 — Rust scope (Rust executor)

Заморозить API в `beta_core`:

```rust
pub enum WorldType { Normal }              // только rh/yf на первом шаге
pub struct GeneratedChunk {
    pub blocks: Box<[u8; 32_768]>,
    pub metadata: Box<[u8; 16_384]>,
    pub height_map: [u8; 256],
    pub biomes: [u8; 256],
    pub temperature: [f64; 256],
    pub rainfall: [f64; 256],
    pub mixing: [f64; 256],
}
pub fn generate_chunk(seed: i64, cx: i32, cz: i32, kind: WorldType)
    -> Result<GeneratedChunk, WorldGenError>;
```

Требования: Java RNG-порядок, wrapping i64 seed multiplication, f64 operation
order, нативные octave/simplex permutation, корректные отрицательные чанки;
никаких lookup-table вместо вычисления. `worldgen_probe` читает тот же TSV,
строго проверяет arity/лимиты/duplicate ID/финальный LF и печатает результат
только после полного успешного разбора. Viewer в A01 не меняется.

## C02 — Runner и приёмка (Codex)

Группа `worldgen` в `tools/parity/run.py` и `tools/parity/worldgen_run.py` по
образцу `color_run.py`: exact ordered TSV, raw IEEE bits, сохранение
input/source/adapter/JAR/report hashes, проверки timeout, missing/wrong JAR,
malformed/extra/reordered rows, мутаций одного поля, отсутствие probe →
`error`/`not_implemented`, никогда не `pass`.

Команды приёмки:

```sh
python3 tools/oracle/worldgen_check.py
python3 tools/parity/worldgen_run.py --input tests/fixtures/worldgen/input.tsv --strict
python3 tools/parity/verify_report.py <retained-report.json> --protocol
cargo test --locked --offline -p beta-core worldgen::
cargo test --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo fmt --all -- --check
python3 tools/check.py
git diff --check
```

C03 (координатор): взять точный `snapshots.agy.commit`, проверить diff,
интегрировать только этот SHA, повторить все команды и прежние strict suites,
обновить progress/estimate.

## Ограничения

Нет population, руд, деревьев, структур, сущностей, полного сохранения,
потоковой загрузки, динамического света, Nether/flat/large-biomes в A01,
визуального паритета и спавна мобов. Отсутствие JAR/оракула или probe — честный
`error`/`not_implemented`, а не успех. Побайтовое совпадение core-чанков не
доказывает корректность viewer-сцены.
