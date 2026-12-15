# SAVE-002 full loaded-world save corpus

Origin: the pinned Beta 1.7.3 client JAR
`af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c` (1465375 bytes) executed against a marked disposable
copy of the Prism world `New World` (level.dat, level.dat_old and four region
files pinned by the ignored local manifest `artifacts/user-world-postplay.sha256`).
The source world is only stat/read/hash/copied; no native save class ever sees it.

Scene: spawn chunk (-1,-1), 25 chunks cx,cz in [-3..1], overworld only.
Source manifest (size, sha256):

```
{
  "level.dat": {
    "sha256": "8c243f2e32d9147995e10e43adb0c4592e44871ee67aa691e1764bcb94ca8139",
    "size": 411
  },
  "level.dat_old": {
    "sha256": "082f3cb1ce182c39466fff0fa633ab46789d386979c50737a7d721966002e8a3",
    "size": 410
  },
  "region/r.-1.-1.mcr": {
    "sha256": "8671b7d88e2ddf74bfa6d11f315733ae4f01346fe1707dc18c331dab4073e714",
    "size": 851968
  },
  "region/r.-1.0.mcr": {
    "sha256": "ffbf3720e547aed1f121af927778573ab0a85580a57723bb39e2c93503c3bf3d",
    "size": 843776
  },
  "region/r.0.-1.mcr": {
    "sha256": "953007924891856823cb51d89ecaa8f0f763cc975c8e0d5d09665c4170ca0ae7",
    "size": 1060864
  },
  "region/r.0.0.mcr": {
    "sha256": "f48c1f9016a841bd3b1b7bd9e086fa577305800757e63d1a2584d68ec8d208d9",
    "size": 995328
  }
}
```

Native classes pinned by SHA-256 (and each one's CodeSource must be the supplied JAR):
`mx fm ld to qj hz rj as ij nu ei sn ls gs lm fd xa uu kx cl bf ow ix iz hc yb sp xp rh vi gm jc wi dl js p sz eb in`.

Corpus `full.tsv` sha256 `7e68d9690e1ffe259b7276c23964e9af07f48891b961dd05ceeedf40ba9ffc87`; canonical rows `native.tsv`
sha256 `37610e92f18729dc4c18c5366bd2a7ec4e1cb55d4be306971063a031a5f0a319`. Oracle source `f370dc923784b3183da43fb90c284dfc755e0edd213a76a16e3bc044d63492ee`,
verifier source `fc31e5af926a78c8c32246e73e1e6e229121e61732236100df90fd1539266968`.

Cases, in order: all25, cross-region, entity, player, both, no-edit, metadata, new-region, tile-entity, second-save. Each case runs on its own
disposable copy under `artifacts/parity/save-full/run-*/`; the pristine input
copy is marked `SAVE-002 copied inputs` and is re-hashed after every run.

Tile-entity mutations (applied to the disposable copy before the native save):

- `tile-entity`: fixture `3cfc4b53cb324c2c6f7b3aff72d90a2672aef47788932c3bafff72b17ce0db71`, injected chunk record `6f851ba97d42830284df3079369198d554de6c7d87263b9aa02357f5dcd77490` -> `a6caaf15247fdc4381ead4e12cf3be963f87b5b9699a4647d9ef4fe8c237040b` (slot 33, 12:2 -> 243:2 sectors)

## Protocol

`native.tsv` has one 11-column row per case:

```
case_id level_known_sha256 player_nbt_sha256 chunks_sha256 regions_sha256
        last_played_status size_on_disk_status level_dat_old_status
        new_region_status reload_native reload_rust
```

- `level_known_sha256`: canonical typed `Data` without `Player`, `LastPlayed`,
  `SizeOnDisk`.
- `player_nbt_sha256`: exact decompressed `Data.Player` tag bytes (type, name and
  payload in the native writer's order), `-` when no player was written.
- `chunks_sha256`: SHA-256 of the sorted `cx,cz:<projection>` lines for all 25
  chunks. A present chunk is `exact:<sha256 of the exact Level tag bytes>`, or
  for a chunk with entities `normalized:<sha of Level with empty Entities/
  TileEntities>:e=<entity multiset>:t=<tile multiset>`; a chunk lost by a
  documented region recreation is `absent`.
- `regions_sha256`: SHA-256 of the sorted `rx,rz:slot:payload_sha256;...` lines
  for all occupied slots of all four regions. Offsets, sector counts and
  timestamps are excluded.
- `last_played_status`: `updated` (native wall clock inside the run window),
  `unchanged` (equal to the source value) or `violated`.
- `size_on_disk_status`: `first_save_unchanged` when the first quit loop wrote
  the source SizeOnDisk (D() runs before the chunks), `second_save_accumulated`
  when the second save wrote source + allocation delta of the first save, or
  `violated`. Each side is evaluated with its own recorded deltas.
- `level_dat_old_status`: `source` when level.dat_old is the original level.dat
  after the first save, `first-save` after the second save of `second-save`,
  `absent` or `violated`.
- `new_region_status`: `created` when the dropped region file was recreated,
  `absent` when no region file appeared, `violated`.
- `reload_native`/`reload_rust`: `ok` only after the written copy was read back
  through the original read path (player and all affected chunks verified) and,
  except for `second-save`, another edit+save+reload succeeded.

Comparison policy: exact canonical rows. Compressed zlib/gzip bytes, region
offsets, sector counts and timestamps are never compared between sides;
allocation policy is checked per side from the native header audit
(`file_length`, occupied `slot:offset:sectors`, changed timestamp slots).
`session.lock`, empty `data/`/`players/` directories, file modes and mtimes are
not compared. Two independent native JVM runs must be canonically identical.

`second-save` does not re-read `ei` between its two quit loops, so the second
`level.dat` carries the first save's accumulated SizeOnDisk; the per-case
allocation deltas are pinned in `audit.json` and the status formula plus the
report mutations reject any wrong value. `new-region` documents the loss of the
unloaded chunks of the recreated region: it is not a continuation of the whole
world.
