# PRESENT-003 — выбор звуковых событий Beta 1.7.3

## Цель и границы

Следующий bounded-срез презентационного слоя после PRESENT-001/002: нативная
нормализация имён звуков и детерминированный выбор записи из sound pool, плюс
Rust-модель «событие → разрешённое имя, громкость, питч, случайный выбор».
Аудиовыход, микширование и потоковое воспроизведение не заявляются: звуковых
файлов в закреплённом JAR нет, а аудиоустройства в среде проверки нет.

Эталон: `client-b1.7.3.jar` SHA-256
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c`.

## Нативные символы (проверить javap)

```text
yo (SoundManager):
  public void a(kv);                                  (Lkv;)V
  public void a(String, float,float,float,float,float); (Ljava/lang/String;FFFFF)V  // streaming
  public void b(String, float,float,float,float,float); (Ljava/lang/String;FFFFF)V  // sound
  public void a(ls, float);                           (Lls;F)V
  public void a(String, java.io.File);                (Ljava/lang/String;Ljava/io/File;)V
hr (SoundPool):
  public bh a(String, java.io.File);  public bh a(String);  public bh a();
bh (SoundPoolEntry): public String a; public URL b; public bh(String, URL);
kv (GameSettings): public float a, b, c;  // music, sound, sensitivity
```

Нормализация имени: `sound/mob/pig/say1.ogg` → `sound.mob.pig.say` (проверить
точное правило по байткоду `hr`, включая суффикс `1` и цифры).

## C01 — нативный oracle (Codex)

Владеет: `tools/oracle/src/SoundPoolOracle.java`, `tests/fixtures/sound_pool/*`,
`tests/python/test_sound_pool_corpus.py`, своим status/handoff.
Захват: для закреплённого набора имён файлов (включая цифровые суффиксы,
вложенные каталоги, отсутствующие записи) вызвать реальный `hr` на
синтетическом наборе и вывести нормализованное имя и выбранную запись;
для выбора записи засеять `java.util.Random` (или `sn.bs`/`Math.random`, как
покажет байткод) фиксированным seed и записать последовательность выборов.
Опционально: записывающая заглушка SoundSystem через Unsafe-подкласс для
аргументов `newSource/setPitch/setVolume/play` (без воспроизведения).
Два независимых JVM-прогона байт-идентичны; JAR/class hashes проверяются.

## A01 — Rust (Rust executor)

Владеет: `crates/beta-viewer/src/sound_events.rs` (новый), одна строка в
`crates/beta-viewer/src/lib.rs`, тесты в нём, handoff/status.
Требования: нормализация имени точно как native; выбор записи через
`JavaRandom` с тем же seed и порядком; событие → (имя, громкость, питч);
невалидные входы отклоняются атомарно. Микшера нет.

## C02 — приёмка (Codex)

`cargo test -p beta-viewer --all-targets`, `python3 tools/check.py`,
`cargo clippy -p beta-viewer --all-targets -- -D warnings`, `cargo fmt --all -- --check`.
Проверить точный SHA, diff, чистоту worktree.

## Ограничения

Не заявляется: реальное воспроизведение звука, микширование, streaming,
затухание по расстоянию, музыка; звуковые файлы вне закреплённого JAR и не
хешируются; пиксельный/аудио-паритет. Только выбор события и нормализация имени.
