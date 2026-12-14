# Sound-pool native fixture (PRESENT-003-C01)

Native capture of the original Beta 1.7.3 client `hr` (SoundPool), `bh`
(SoundPoolEntry) and `kv` (GameSettings) classes, driven by
`tools/oracle/src/SoundPoolOracle.java`. The oracle constructs a real `hr`
and calls its real `a(String,File)`, `a(String)` and `a()` methods; no
normalization or selection formula is re-implemented in Python.

Pinned client JAR SHA-256: `af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (size 1465375).

## Capture protocol

- A real `hr` is fed dummy `.ogg` files in this registration order:

  - `sound/mob/pig/say1.ogg` -> `sound.mob.pig.say`
  - `sound/mob/pig/say2.ogg` -> `sound.mob.pig.say`
  - `sound/mob/pig/say3.ogg` -> `sound.mob.pig.say`
  - `sound/mob/pig/death.ogg` -> `sound.mob.pig.death`
  - `sound/random/click.ogg` -> `sound.random.click`
  - `sound/ambient/cave/cave1.ogg` -> `sound.ambient.cave.cave`
  - `sound/step/grass1.ogg` -> `sound.step.grass`
  - `sound/mob/pig/say1x.ogg` -> `sound.mob.pig.say1x`
  - `sound/mob/pig/say12.ogg` -> `sound.mob.pig.say`
  - `Sound/Mob/Pig/Say1.OGG` -> `Sound.Mob.Pig.Say`
  - `foo.bar.ogg` -> `foo`
  - `a/b/c/d/e.ogg` -> `a.b.c.d.e`
  - `sound//double.ogg` -> `sound..double`
  - `sound/music/calm1.ogg` -> `sound.music.calm`

- Rejected names (the original `hr` throws before registering): `sound/mob/pig/noext`, `123.ogg`, `.ogg`.
- One file is registered with the public `hr.b` digit-stripping flag set to false:
  `sound/mob/pig/say9.ogg` -> `sound.mob.pig.say9`.
- The private `hr.c` `java.util.Random` is seeded by reflection with 0, 1, 1234.
- Per seed: 8 `hr.a(String)` calls on `sound.mob.pig.say`, then a fresh seed and 8 `hr.a()` calls.
- Every choice is cross-checked against a fresh `new Random(seed)` advanced with the
  same bounds read from the real native lists; no `--add-opens` is needed because
  `setSeed` is public and the class is in the unnamed module.

## Row order

`native.tsv` is one 7-column table (`kind input seed call output normalized ordinal`):
empty-pool probes, normalization rows in registration order, reject rows, the no-strip
row, the absent-key probe, then per seed 8 select and 8 global rows.

## Provenance hashes

```text
jar                 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c
oracle source       dbe2eee85f779d74a50a0ab2ec46bbc8c199ab703fed19390841b01b4b49abc8
native.tsv          36a144d54c05a5805b55e1a7864e4a4d0e5a17c46afe77a4847d2b15a8f3d7c4
oracle stdout       36a144d54c05a5805b55e1a7864e4a4d0e5a17c46afe77a4847d2b15a8f3d7c4
audit line          67e329112d425577250f4a49128fe4490abe66b04604e7d22cf25352aa97ca6f
```

## Limits

- Only `hr`, `bh` and `kv` are guarded; `kv` is pinned but not instantiated
  (its constructor needs a Minecraft instance).
- Seeded replay is an oracle protocol, not the game's unseeded random order.
- No audio output, mixing, streaming, distance attenuation or music is claimed;
  the pinned JAR contains no sound files.
- The client JAR is read-only; no world or save is read or written.
