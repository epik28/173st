//! Strict native redstone probe for the frozen REDSTONE-001-C01 core corpus.
//!
//! Reads the frozen `input.tsv` from stdin and emits exactly the native
//! TSV (`event`/`power`/`state`/`tiles`/`queue`/`identities`/`summary`
//! rows in native order). All output is staged in memory: any error,
//! including a late one, produces empty stdout and a nonzero exit.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Write};

use beta_core::redstone::{
    ItemStackCore, PistonTile, PlateKind, RedstoneEvent, RedstoneRuntime, RedstoneWorld,
    SpawnRecord, TilePayload,
};

const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;
const MAX_CASES: usize = 4096;
const MAX_PLACES: usize = 64;
const MAX_STEPS: usize = 40;
const MAX_EVENTS_PER_STEP: usize = 512;

const HEADER: &str = "#REDSTONE_NATIVE\t1\tjar=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c\tfd=b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100\tlm=ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2\tuu=caeaf354357d66fc168c7f03bf62bb6c6a1fe459e9be6b537d4d5d1efabd0845\tsm=8aab533178604f8388735bbb00b74bf2afaf2eeb49c98edd6822293e2dc0e903\tdb=3b8f2276ad485fe183685621090a5fbe2e1faf23ac51655021fe7596d8acf417\two=fb6b2b888537451419659e59f4db5b4c2f0dd7b63a9f7f3ceb78a28e7e69c30f\tjq=3f7ab2c288ea884e9aab49119a85e630d4f7638d45d8a84f0db2d397a3ef3c61\txr=bcc892e1884051f86d4d53fd3448c74bb0ce286fae025eb379e94230d470ca28\toi=72ef2ce5d99dd36f5326c7177ba8b01dba585d34a84a978add8908d4890e72c1\tbv=a74a0ec39d7dd2457dd0aac07474a81f9dc6bd216b91bc0b2545a71e1bc0903e\tle=ccddbb67a75c041502940fd5b6ec6d470705b36822877824059c8d245f1da730\txq=8b01667ccb849354193a77967360d08df120f79fed979dc23efdce6a98fc03cf\taz=9422f2c0dd54fb29b1052f1d048426296a634fa051bc4a8bd750ce5815420eb5\tuk=6a1223b99c74a75255f8569321d1ebcfe841b334bcee2c3f0c6c6e30f10c6269\tut=ac595f9c5f91e535adcd68dac164adcd0b9fad5b42c32135206580b0e92dcc6f\th=f2b289075389d12865e889f8ba07e6a929cbe5bca536617bc9c5b750926d268c";
const SETUP_LINE: &str = "#setup\tUnsafe TrackedWorld extends fd; synthetic cl provider; lm(fd,cx,cz) chunks x,z=-1..1 init via lm.c()+fd.j() drain; watched cells from place/tileinv/setblock/tileset plus non-air in x,z=-7..7 y=60..68; db.b and sm.b cleared per case; az.b=world Random; no save/disk/gl";
const METHODS_LINE: &str = "#methods\tfd.c(IIIII); fd.f/b setblock-on-change; fd.d(IIII) setmeta; fd.e(IIII) rawmeta; fd.i(IIII) notify; fd.d(IIIII) blockevent; fd.a(gs,IIIII) playevent; fd.e(IIIII) blockfx; fd.a(DDDStringFF) sound; fd.a(String,DDDDDD) fx; fd.b(sn) spawn-record; fd.a(III,ow)/fd.p(III) tileset/removetile; fd.b(sn,eq)/fd.a(Class,eq) entityquery; uu.a activate/tickblock; fd.a(Z) pump; TrackedRandom.next(bits)";
const BOUNDS_LINE: &str = "#bounds\tplace<=64 steps<=40 events/step<=512 queue<=1005 chunks=-1..1 cells x,z=-7..7 y=60..68";

type Cell = (i32, i32, i32);

fn known_id(id: u8) -> bool {
    matches!(
        id,
        0 | 1
            | 23
            | 29
            | 33
            | 34
            | 36
            | 49
            | 50
            | 55
            | 64
            | 69
            | 70
            | 71
            | 72
            | 75
            | 76
            | 77
            | 85
            | 93
            | 94
    )
}

#[derive(Debug, Clone)]
enum ProbeTile {
    Uk(PistonTile),
    Az([Option<ItemStackCore>; 9]),
}

/// In-memory probe world: chunks -1..1, scripted plate token, tile maps.
#[derive(Debug, Default)]
struct ProbeWorld {
    cells: BTreeMap<Cell, (u8, u8)>,
    token: String,
    tiles: BTreeMap<Cell, ProbeTile>,
}

impl ProbeWorld {
    fn new() -> Self {
        Self {
            cells: BTreeMap::new(),
            token: "none".to_string(),
            tiles: BTreeMap::new(),
        }
    }

    fn loaded(x: i32, y: i32, z: i32) -> bool {
        (0..128).contains(&y) && (-1..=1).contains(&(x >> 4)) && (-1..=1).contains(&(z >> 4))
    }

    fn raw_id(&self, cell: Cell) -> u8 {
        self.cells.get(&cell).map_or(0, |(id, _)| *id)
    }
}

impl RedstoneWorld for ProbeWorld {
    type Error = String;

    fn block_id(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
        if !Self::loaded(x, y, z) {
            return Err(format!("unloaded cell {x},{y},{z}"));
        }
        Ok(self.cells.get(&(x, y, z)).map_or(0, |(id, _)| *id))
    }

    fn block_meta(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
        if !Self::loaded(x, y, z) {
            return Err(format!("unloaded cell {x},{y},{z}"));
        }
        Ok(self.cells.get(&(x, y, z)).map_or(0, |(_, meta)| *meta))
    }

    fn write_id(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), String> {
        if !Self::loaded(x, y, z) {
            return Err(format!("unloaded cell {x},{y},{z}"));
        }
        self.cells.entry((x, y, z)).or_insert((0, 0)).0 = id;
        Ok(())
    }

    fn write_meta_raw(&mut self, x: i32, y: i32, z: i32, meta: u8) -> Result<(), String> {
        if !Self::loaded(x, y, z) {
            return Err(format!("unloaded cell {x},{y},{z}"));
        }
        self.cells.entry((x, y, z)).or_insert((0, 0)).1 = meta;
        Ok(())
    }

    fn area_loaded(&self, x: i32, y: i32, z: i32, radius: i32) -> Result<bool, String> {
        if y - radius < 0 || y + radius >= 128 {
            return Ok(false);
        }
        for cx in (x - radius) >> 4..=((x + radius) >> 4) {
            for cz in (z - radius) >> 4..=((z + radius) >> 4) {
                if !(-1..=1).contains(&cx) || !(-1..=1).contains(&cz) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn is_normal_cube(&self, x: i32, y: i32, z: i32) -> Result<bool, String> {
        let id = self.block_id(x, y, z)?;
        if !known_id(id) {
            return Err(format!("unknown block id {id}"));
        }
        Ok(matches!(id, 1 | 23 | 49))
    }

    fn notify_light(&mut self, _x: i32, _y: i32, _z: i32) -> Result<(), String> {
        Ok(())
    }

    fn entity_present(&self, kind: PlateKind, _x: i32, _y: i32, _z: i32) -> Result<bool, String> {
        Ok(match kind {
            PlateKind::Wood => self.token != "none",
            PlateKind::Stone => self.token == "mob" || self.token == "any",
        })
    }

    fn record_spawn(&mut self, _rec: &SpawnRecord) -> Result<(), String> {
        Ok(())
    }

    fn record_sound(
        &mut self,
        _name: &str,
        _volume: f32,
        _pitch_bits: u32,
        _pos: (f64, f64, f64),
    ) -> Result<(), String> {
        Ok(())
    }

    fn record_fx(&mut self, _name: &str, _args: [f64; 6]) -> Result<(), String> {
        Ok(())
    }

    fn record_area_update(
        &mut self,
        _x0: i32,
        _y0: i32,
        _z0: i32,
        _x1: i32,
        _y1: i32,
        _z1: i32,
    ) -> Result<(), String> {
        Ok(())
    }

    fn piston_tile(&self, x: i32, y: i32, z: i32) -> Result<Option<PistonTile>, String> {
        Ok(match self.tiles.get(&(x, y, z)) {
            Some(ProbeTile::Uk(tile)) => Some(*tile),
            _ => None,
        })
    }

    fn set_piston_tile(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        tile: Option<PistonTile>,
    ) -> Result<(), String> {
        match tile {
            Some(tile) => {
                self.tiles.insert((x, y, z), ProbeTile::Uk(tile));
            }
            None => {
                if matches!(self.tiles.get(&(x, y, z)), Some(ProbeTile::Uk(_))) {
                    self.tiles.remove(&(x, y, z));
                }
            }
        }
        Ok(())
    }

    fn dispenser_items(
        &self,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<[Option<ItemStackCore>; 9], String> {
        Ok(match self.tiles.get(&(x, y, z)) {
            Some(ProbeTile::Az(items)) => *items,
            _ => [None; 9],
        })
    }

    fn set_dispenser_items(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        items: [Option<ItemStackCore>; 9],
    ) -> Result<(), String> {
        self.tiles.insert((x, y, z), ProbeTile::Az(items));
        Ok(())
    }
}

fn canonical_decimal(text: &str) -> bool {
    if text == "0" {
        return true;
    }
    let digits = text.strip_prefix('-').unwrap_or(text);
    !(digits.is_empty() || (digits.starts_with('0') && digits.len() > 1))
        && digits.bytes().all(|b| b.is_ascii_digit())
}

fn decimal(text: &str, low: i64, high: i64, context: &str) -> Result<i64, String> {
    if !canonical_decimal(text) {
        return Err(format!("{context}: noncanonical decimal {text:?}"));
    }
    let value: i64 = text
        .parse()
        .map_err(|_| format!("{context}: decimal {text:?} is out of range"))?;
    if !(low..=high).contains(&value) {
        return Err(format!("{context}: decimal {value} outside {low}..={high}"));
    }
    Ok(value)
}

fn dec_i32(text: &str, low: i32, high: i32, context: &str) -> Result<i32, String> {
    Ok(decimal(text, i64::from(low), i64::from(high), context)? as i32)
}

fn dec_u8(text: &str, high: i64, context: &str) -> Result<u8, String> {
    Ok(decimal(text, 0, high, context)? as u8)
}

fn valid_name(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit() => {}
        _ => return false,
    }
    text.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn domain_cell(x: i32, y: i32, z: i32, context: &str) -> Result<Cell, String> {
    if (-7..=7).contains(&x) && (60..=68).contains(&y) && (-7..=7).contains(&z) {
        Ok((x, y, z))
    } else {
        Err(format!("{context}: cell {x},{y},{z} outside domain"))
    }
}

fn known_or_err(id: u8, context: &str) -> Result<u8, String> {
    if known_id(id) {
        Ok(id)
    } else {
        Err(format!("{context}: unknown block id {id}"))
    }
}

#[derive(Debug, Clone)]
enum TileInv {
    Az {
        cell: Cell,
        slot: usize,
        item: ItemStackCore,
    },
    Uk {
        cell: Cell,
        tile: PistonTile,
    },
}

#[derive(Debug, Clone)]
enum Act {
    Activate(Cell),
    TickBlock(Cell),
    SetBlock { cell: Cell, id: u8, meta: u8 },
    SetMeta { cell: Cell, meta: u8 },
    Entity { cell: Cell, token: String },
    Pump { force: bool },
}

impl Act {
    fn row(&self) -> String {
        match self {
            Self::Activate((x, y, z)) => format!("act\tactivate\t{x}\t{y}\t{z}"),
            Self::TickBlock((x, y, z)) => format!("act\ttickblock\t{x}\t{y}\t{z}"),
            Self::SetBlock { cell, id, meta } => {
                format!(
                    "act\tsetblock\t{}\t{}\t{}\t{id}\t{meta}",
                    cell.0, cell.1, cell.2
                )
            }
            Self::SetMeta { cell, meta } => {
                format!("act\tsetmeta\t{}\t{}\t{}\t{meta}", cell.0, cell.1, cell.2)
            }
            Self::Entity { cell, token } => {
                format!("act\tentity\t{}\t{}\t{}\t{token}", cell.0, cell.1, cell.2)
            }
            Self::Pump { force } => {
                if *force {
                    "act\tpump_force".to_string()
                } else {
                    "act\tpump".to_string()
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
struct Step {
    label: String,
    time: i64,
    acts: Vec<Act>,
}

#[derive(Debug, Clone)]
struct Case {
    name: String,
    seed: i64,
    places: Vec<(Cell, u8, u8)>,
    tileinvs: Vec<TileInv>,
    steps: Vec<Step>,
}

struct Parser<'a> {
    lines: Vec<&'a str>,
    cursor: usize,
}

impl<'a> Parser<'a> {
    fn next_line(&mut self) -> Option<&'a str> {
        let line = self.lines.get(self.cursor).copied();
        if line.is_some() {
            self.cursor += 1;
        }
        line
    }

    fn peek(&self) -> Option<&'a str> {
        self.lines.get(self.cursor).copied()
    }
}

fn parse_cases(text: &str) -> Result<Vec<Case>, String> {
    if !text.ends_with('\n') {
        return Err("input must end with a final LF".to_string());
    }
    if text.contains('\r') {
        return Err("input must use LF line endings only".to_string());
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    if lines.len() > MAX_ROWS {
        return Err("input exceeds row limit".to_string());
    }
    let mut parser = Parser { lines, cursor: 0 };
    let mut cases = Vec::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    while let Some(line) = parser.peek() {
        if cases.len() >= MAX_CASES {
            return Err("input exceeds case limit".to_string());
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 3 || fields[0] != "case" || !valid_name(fields[1]) {
            return Err(format!(
                "malformed case header at row {}",
                parser.cursor + 1
            ));
        }
        let name = fields[1].to_string();
        if !names.insert(name.clone()) {
            return Err(format!("duplicate case {name}"));
        }
        let seed_text = fields[2]
            .strip_prefix("seed=")
            .ok_or_else(|| format!("case {name}: missing seed="))?;
        let seed = decimal(seed_text, i64::MIN, i64::MAX, "seed")?;
        parser.next_line();

        let mut places = Vec::new();
        while let Some(next) = parser.peek() {
            if !next.starts_with("place\t") {
                break;
            }
            let f: Vec<&str> = next.split('\t').collect();
            if f.len() != 6 {
                return Err(format!("case {name}: malformed place row"));
            }
            let x = dec_i32(f[1], i32::MIN, i32::MAX, "place x")?;
            let y = dec_i32(f[2], i32::MIN, i32::MAX, "place y")?;
            let z = dec_i32(f[3], i32::MIN, i32::MAX, "place z")?;
            let cell = domain_cell(x, y, z, "place")?;
            let id = known_or_err(dec_u8(f[4], 255, "place id")?, "place")?;
            let meta = dec_u8(f[5], 15, "place meta")?;
            places.push((cell, id, meta));
            parser.next_line();
        }
        if places.is_empty() {
            return Err(format!("case {name}: case without places"));
        }
        if places.len() > MAX_PLACES {
            return Err(format!("case {name}: exceeds 64 places"));
        }

        let mut tileinvs = Vec::new();
        while let Some(next) = parser.peek() {
            if !next.starts_with("tileinv\t") {
                break;
            }
            let f: Vec<&str> = next.split('\t').collect();
            let x = dec_i32(f[1], i32::MIN, i32::MAX, "tileinv x")?;
            let y = dec_i32(f[2], i32::MIN, i32::MAX, "tileinv y")?;
            let z = dec_i32(f[3], i32::MIN, i32::MAX, "tileinv z")?;
            let cell = domain_cell(x, y, z, "tileinv")?;
            if f.len() == 8 && f[4] != "uk" {
                let slot = decimal(f[4], 0, 8, "tileinv slot")? as usize;
                let item = ItemStackCore::new(
                    dec_i32(f[5], 0, 32000, "tileinv item id")?,
                    dec_i32(f[6], 1, 64, "tileinv count")?,
                    dec_i32(f[7], 0, 32767, "tileinv damage")?,
                );
                tileinvs.push(TileInv::Az { cell, slot, item });
            } else if f.len() == 10 && f[4] == "uk" {
                let tile = PistonTile::new(
                    dec_u8(f[5], 255, "tileinv uk block id")?,
                    dec_u8(f[6], 15, "tileinv uk meta")?,
                    dec_u8(f[7], 5, "tileinv uk dir")?,
                    flag(f[8], "tileinv uk extending")?,
                    flag(f[9], "tileinv uk sticky")?,
                );
                tileinvs.push(TileInv::Uk { cell, tile });
            } else {
                return Err(format!("case {name}: malformed tileinv row"));
            }
            parser.next_line();
        }

        let mut steps = Vec::new();
        let mut labels: BTreeSet<String> = BTreeSet::new();
        let mut prev_time: Option<i64> = None;
        while let Some(next) = parser.peek() {
            if !next.starts_with("step\t") {
                break;
            }
            let f: Vec<&str> = next.split('\t').collect();
            if f.len() != 3 || !valid_name(f[1]) {
                return Err(format!("case {name}: malformed step header"));
            }
            let label = f[1].to_string();
            if !labels.insert(label.clone()) {
                return Err(format!("case {name}: duplicate step label {label}"));
            }
            let time_text = f[2]
                .strip_prefix("time=")
                .ok_or_else(|| format!("case {name}/{label}: missing time="))?;
            let time = decimal(time_text, i64::MIN, i64::MAX, "step time")?;
            if let Some(prev) = prev_time
                && time < prev
            {
                return Err(format!("case {name}: step time goes backwards"));
            }
            prev_time = Some(time);
            parser.next_line();

            let mut acts = Vec::new();
            while let Some(next) = parser.peek() {
                if !next.starts_with("act\t") {
                    break;
                }
                let f: Vec<&str> = next.split('\t').collect();
                let kind = f.get(1).copied().unwrap_or("");
                let act = match kind {
                    "activate" | "tickblock" if f.len() == 5 => {
                        let cell = domain_cell(
                            dec_i32(f[2], i32::MIN, i32::MAX, "act x")?,
                            dec_i32(f[3], i32::MIN, i32::MAX, "act y")?,
                            dec_i32(f[4], i32::MIN, i32::MAX, "act z")?,
                            kind,
                        )?;
                        if kind == "activate" {
                            Act::Activate(cell)
                        } else {
                            Act::TickBlock(cell)
                        }
                    }
                    "setblock" if f.len() == 7 => Act::SetBlock {
                        cell: domain_cell(
                            dec_i32(f[2], i32::MIN, i32::MAX, "act x")?,
                            dec_i32(f[3], i32::MIN, i32::MAX, "act y")?,
                            dec_i32(f[4], i32::MIN, i32::MAX, "act z")?,
                            kind,
                        )?,
                        id: known_or_err(dec_u8(f[5], 255, "setblock id")?, "setblock")?,
                        meta: dec_u8(f[6], 15, "setblock meta")?,
                    },
                    "setmeta" if f.len() == 6 => Act::SetMeta {
                        cell: domain_cell(
                            dec_i32(f[2], i32::MIN, i32::MAX, "act x")?,
                            dec_i32(f[3], i32::MIN, i32::MAX, "act y")?,
                            dec_i32(f[4], i32::MIN, i32::MAX, "act z")?,
                            kind,
                        )?,
                        meta: dec_u8(f[5], 15, "setmeta meta")?,
                    },
                    "entity" if f.len() == 6 => {
                        if !matches!(f[5], "none" | "mob" | "player" | "any") {
                            return Err(format!(
                                "case {name}/{label}: entity token outside contract"
                            ));
                        }
                        Act::Entity {
                            cell: domain_cell(
                                dec_i32(f[2], i32::MIN, i32::MAX, "act x")?,
                                dec_i32(f[3], i32::MIN, i32::MAX, "act y")?,
                                dec_i32(f[4], i32::MIN, i32::MAX, "act z")?,
                                kind,
                            )?,
                            token: f[5].to_string(),
                        }
                    }
                    "pump" if f.len() == 2 => Act::Pump { force: false },
                    "pump_force" if f.len() == 2 => Act::Pump { force: true },
                    _ => {
                        return Err(format!("case {name}/{label}: malformed or unknown act row"));
                    }
                };
                acts.push(act);
                parser.next_line();
            }
            steps.push(Step { label, time, acts });
        }
        if steps.is_empty() {
            return Err(format!("case {name}: case without steps"));
        }
        if steps.len() > MAX_STEPS {
            return Err(format!("case {name}: exceeds 40 steps"));
        }
        match parser.next_line() {
            Some(end) if end == format!("#case_end\t{name}") => {}
            _ => {
                return Err(format!(
                    "case {name}: case terminator missing or mismatched"
                ));
            }
        }
        cases.push(Case {
            name,
            seed,
            places,
            tileinvs,
            steps,
        });
    }
    if cases.is_empty() {
        return Err("input contains no cases".to_string());
    }
    Ok(cases)
}

fn flag(text: &str, context: &str) -> Result<bool, String> {
    match text {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(format!("{context}: flag outside contract")),
    }
}

fn hex64(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn hex32(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

fn slots_text(items: &[Option<ItemStackCore>; 9]) -> String {
    items
        .iter()
        .map(|slot| match slot {
            None => "-".to_string(),
            Some(item) => format!("{}:{}:{}", item.id, item.count, item.damage),
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn event_row(event: &RedstoneEvent, token: &str, totals: &mut BTreeMap<String, i64>) -> String {
    let kind = match event {
        RedstoneEvent::Schedule { .. } => "schedule",
        RedstoneEvent::SetBlock { .. } => "setblock",
        RedstoneEvent::SetMeta { .. } => "setmeta",
        RedstoneEvent::RawMeta { .. } => "rawmeta",
        RedstoneEvent::Notify { .. } => "notify",
        RedstoneEvent::BlockEvent { .. } => "blockevent",
        RedstoneEvent::PlayEvent { .. } => "playevent",
        RedstoneEvent::BlockFx { .. } => "blockfx",
        RedstoneEvent::Sound { .. } => "sound",
        RedstoneEvent::Fx { .. } => "fx",
        RedstoneEvent::Spawn { .. } => "spawn",
        RedstoneEvent::TileSet { .. } => "tileset",
        RedstoneEvent::RemoveTile { .. } => "removetile",
        RedstoneEvent::EntityQuery { .. } => "entityquery",
        RedstoneEvent::Draw { .. } => "draw",
    };
    *totals.entry(kind.to_string()).or_insert(0) += 1;
    match event {
        RedstoneEvent::Schedule { x, y, z, id, delay } => {
            format!("event\tschedule\t{x}\t{y}\t{z}\t{id}\t{delay}")
        }
        RedstoneEvent::SetBlock { x, y, z, id, meta } => {
            format!("event\tsetblock\t{x}\t{y}\t{z}\t{id}\t{meta}")
        }
        RedstoneEvent::SetMeta { x, y, z, meta } => {
            format!("event\tsetmeta\t{x}\t{y}\t{z}\t{meta}")
        }
        RedstoneEvent::RawMeta { x, y, z, meta } => {
            format!("event\trawmeta\t{x}\t{y}\t{z}\t{meta}")
        }
        RedstoneEvent::Notify { x, y, z, id } => {
            format!("event\tnotify\t{x}\t{y}\t{z}\t{id}")
        }
        RedstoneEvent::BlockEvent { x, y, z, a, b } => {
            format!("event\tblockevent\t{x}\t{y}\t{z}\t{a}\t{b}")
        }
        RedstoneEvent::PlayEvent {
            player,
            id,
            x,
            y,
            z,
            param,
        } => {
            format!(
                "event\tplayevent\t{}\t{id}\t{x}\t{y}\t{z}\t{param}",
                player.as_str()
            )
        }
        RedstoneEvent::BlockFx { id, x, y, z, param } => {
            format!("event\tblockfx\t{id}\t{x}\t{y}\t{z}\t{param}")
        }
        RedstoneEvent::Sound {
            x,
            y,
            z,
            name,
            volume,
            pitch,
        } => {
            format!(
                "event\tsound\t{name}\t{}\t{}\t{}\t{}\t{}",
                hex64(*x),
                hex64(*y),
                hex64(*z),
                hex32(*volume),
                hex32(*pitch)
            )
        }
        RedstoneEvent::Fx { name, args } => {
            let mut row = format!("event\tfx\t{name}");
            for arg in args {
                row.push_str(&format!("\t{}", hex64(*arg)));
            }
            row
        }
        RedstoneEvent::Spawn { record } => {
            let mut row = format!(
                "event\tspawn\t{}\t{}\t{}\t{}",
                record.class_name,
                hex64(record.position.0),
                hex64(record.position.1),
                hex64(record.position.2)
            );
            if let Some(item) = record.item {
                row.push_str(&format!("\t{}\t{}\t{}", item.id, item.count, item.damage));
            }
            row
        }
        RedstoneEvent::TileSet {
            x,
            y,
            z,
            class_name,
            tile,
        } => match tile {
            TilePayload::Uk(tile) => format!(
                "event\ttileset\t{x}\t{y}\t{z}\t{class_name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                tile.block_id,
                tile.block_meta,
                tile.dir,
                tile.extending as u8,
                tile.sticky as u8,
                hex32(tile.progress_prev),
                hex32(tile.progress)
            ),
            TilePayload::Az(items) => {
                format!(
                    "event\ttileset\t{x}\t{y}\t{z}\t{class_name}\t{}",
                    slots_text(items)
                )
            }
        },
        RedstoneEvent::RemoveTile {
            x,
            y,
            z,
            class_name,
        } => {
            format!("event\tremovetile\t{x}\t{y}\t{z}\t{class_name}")
        }
        RedstoneEvent::EntityQuery {
            method,
            arg,
            present,
            bounds,
        } => {
            let mut row = format!(
                "event\tentityquery\t{method}\t{arg}\t{token}\t{}",
                u8::from(*present)
            );
            for bound in bounds {
                row.push_str(&format!("\t{}", hex64(*bound)));
            }
            row
        }
        RedstoneEvent::Draw { bits, value } => {
            format!("event\tdraw\t{bits}\t{value}")
        }
    }
}

fn tiles_text(world: &ProbeWorld) -> String {
    world
        .tiles
        .iter()
        .map(|((x, y, z), tile)| match tile {
            ProbeTile::Uk(tile) => format!(
                "{x},{y},{z}:uk:{}:{}:{}:{}:{}:{}:{}",
                tile.block_id,
                tile.block_meta,
                tile.dir,
                tile.extending as u8,
                tile.sticky as u8,
                hex32(tile.progress_prev),
                hex32(tile.progress)
            ),
            ProbeTile::Az(items) => format!("{x},{y},{z}:az:{}", slots_text(items)),
        })
        .collect::<Vec<_>>()
        .join(";")
}

pub fn run(input: &[u8]) -> Result<String, String> {
    if input.len() > MAX_INPUT_BYTES {
        return Err("input exceeds byte limit".to_string());
    }
    if !input.is_ascii() {
        return Err("input is not ASCII".to_string());
    }
    let text = std::str::from_utf8(input).map_err(|_| "input is not UTF-8".to_string())?;
    let cases = parse_cases(text)?;

    let mut out = String::new();
    out.push_str(HEADER);
    out.push('\n');
    out.push_str(SETUP_LINE);
    out.push('\n');
    out.push_str(METHODS_LINE);
    out.push('\n');
    out.push_str(BOUNDS_LINE);
    out.push('\n');

    let mut totals: BTreeMap<String, i64> = BTreeMap::new();

    for case in &cases {
        let mut world = ProbeWorld::new();
        let mut watched: BTreeSet<Cell> = BTreeSet::new();
        for (cell, id, meta) in &case.places {
            world.cells.insert(*cell, (*id, *meta));
            watched.insert(*cell);
            if *id == 23 {
                world.tiles.insert(*cell, ProbeTile::Az([None; 9]));
            }
        }
        for inv in &case.tileinvs {
            match inv {
                TileInv::Uk { cell, tile } => {
                    world.tiles.insert(*cell, ProbeTile::Uk(*tile));
                    watched.insert(*cell);
                }
                TileInv::Az { cell, slot, item } => {
                    match world.tiles.get_mut(cell) {
                        Some(ProbeTile::Az(items)) => {
                            items[*slot] = Some(*item);
                        }
                        _ => {
                            return Err(format!(
                                "case {}: tileinv without dispenser tile at {cell:?}",
                                case.name
                            ));
                        }
                    }
                    watched.insert(*cell);
                }
            }
        }

        let mut runtime = RedstoneRuntime::new(world);
        runtime.set_seed(case.seed);
        out.push_str(&format!("case\t{}\tseed={}\n", case.name, case.seed));
        for (cell, id, meta) in &case.places {
            out.push_str(&format!(
                "place\t{}\t{}\t{}\t{id}\t{meta}\n",
                cell.0, cell.1, cell.2
            ));
        }
        for inv in &case.tileinvs {
            match inv {
                TileInv::Az { cell, slot, item } => {
                    out.push_str(&format!(
                        "tileinv\t{}\t{}\t{}\t{slot}\t{}\t{}\t{}\n",
                        cell.0, cell.1, cell.2, item.id, item.count, item.damage
                    ));
                }
                TileInv::Uk { cell, tile } => {
                    out.push_str(&format!(
                        "tileinv\t{}\t{}\t{}\tuk\t{}\t{}\t{}\t{}\t{}\n",
                        cell.0,
                        cell.1,
                        cell.2,
                        tile.block_id,
                        tile.block_meta,
                        tile.dir,
                        tile.extending as u8,
                        tile.sticky as u8
                    ));
                }
            }
        }

        for step in &case.steps {
            runtime.set_time(step.time);
            out.push_str(&format!("step\t{}\ttime={}\n", step.label, step.time));
            let mut step_draws: i64 = 0;
            let mut step_events = 0_usize;
            for act in &step.acts {
                out.push_str(&act.row());
                out.push('\n');
            }
            for act in &step.acts {
                match act {
                    Act::Activate(cell) => {
                        if runtime.world().raw_id(*cell) == 0 {
                            return Err(format!(
                                "case {}/{}: activate on empty cell {cell:?}",
                                case.name, step.label
                            ));
                        }
                        *totals.entry("activate_calls".to_string()).or_insert(0) += 1;
                        runtime
                            .activate(cell.0, cell.1, cell.2)
                            .map_err(|e| format!("case {}/{}: {e}", case.name, step.label))?;
                    }
                    Act::TickBlock(cell) => {
                        if runtime.world().raw_id(*cell) == 0 {
                            return Err(format!(
                                "case {}/{}: tickblock on empty cell {cell:?}",
                                case.name, step.label
                            ));
                        }
                        *totals.entry("tickblock_calls".to_string()).or_insert(0) += 1;
                        runtime
                            .tick_block(cell.0, cell.1, cell.2)
                            .map_err(|e| format!("case {}/{}: {e}", case.name, step.label))?;
                    }
                    Act::SetBlock { cell, id, meta } => {
                        watched.insert(*cell);
                        runtime
                            .set_block(cell.0, cell.1, cell.2, *id, *meta)
                            .map_err(|e| format!("case {}/{}: {e}", case.name, step.label))?;
                    }
                    Act::SetMeta { cell, meta } => {
                        runtime
                            .set_meta_notify(cell.0, cell.1, cell.2, *meta)
                            .map_err(|e| format!("case {}/{}: {e}", case.name, step.label))?;
                    }
                    Act::Entity { cell, token } => {
                        runtime.world_mut().token = token.clone();
                        if runtime.world().raw_id(*cell) == 0 {
                            return Err(format!(
                                "case {}/{}: entity on empty cell {cell:?}",
                                case.name, step.label
                            ));
                        }
                        *totals.entry("entity_calls".to_string()).or_insert(0) += 1;
                        runtime
                            .stepped_on(cell.0, cell.1, cell.2)
                            .map_err(|e| format!("case {}/{}: {e}", case.name, step.label))?;
                    }
                    Act::Pump { force } => {
                        *totals.entry("pump_calls".to_string()).or_insert(0) += 1;
                        runtime
                            .pump(*force)
                            .map_err(|e| format!("case {}/{}: {e}", case.name, step.label))?;
                    }
                }
                let token = runtime.world().token.clone();
                for event in runtime.take_events() {
                    match &event {
                        RedstoneEvent::SetBlock { x, y, z, .. } => {
                            watched.insert((*x, *y, *z));
                        }
                        RedstoneEvent::TileSet { x, y, z, .. } => {
                            watched.insert((*x, *y, *z));
                        }
                        RedstoneEvent::Draw { .. } => {
                            step_draws += 1;
                        }
                        _ => {}
                    }
                    step_events += 1;
                    if step_events > MAX_EVENTS_PER_STEP {
                        return Err(format!(
                            "case {}/{}: step exceeds 512 events",
                            case.name, step.label
                        ));
                    }
                    out.push_str(&event_row(&event, &token, &mut totals));
                    out.push('\n');
                }
            }

            // Snapshot cells: watched union non-air inside the domain.
            let mut cells: BTreeSet<Cell> = watched.clone();
            for (cell, (id, _)) in &runtime.world().cells {
                if *id != 0
                    && (-7..=7).contains(&cell.0)
                    && (60..=68).contains(&cell.1)
                    && (-7..=7).contains(&cell.2)
                {
                    cells.insert(*cell);
                }
            }
            let mut power = String::new();
            let mut state = String::new();
            for &(cx, cy, cz) in &cells {
                if !power.is_empty() {
                    power.push(';');
                    state.push(';');
                }
                let any_access = runtime
                    .any_access_power(cx, cy, cz)
                    .map_err(|e| format!("case {}/{}: power: {e}", case.name, step.label))?;
                let any_direct = runtime
                    .any_direct_power(cx, cy, cz)
                    .map_err(|e| format!("case {}/{}: power: {e}", case.name, step.label))?;
                power.push_str(&format!(
                    "{cx},{cy},{cz}={}:{}",
                    u8::from(any_access),
                    u8::from(any_direct)
                ));
                let id = runtime
                    .world()
                    .block_id(cx, cy, cz)
                    .map_err(|e| format!("case {}/{}: state: {e}", case.name, step.label))?;
                let meta = runtime
                    .world()
                    .block_meta(cx, cy, cz)
                    .map_err(|e| format!("case {}/{}: state: {e}", case.name, step.label))?;
                state.push_str(&format!("{cx},{cy},{cz}={id}:{meta}"));
            }
            out.push_str(&format!("power\t{power}\n"));
            out.push_str(&format!("state\t{state}\n"));
            out.push_str(&format!("tiles\t{}\n", tiles_text(runtime.world())));
            let queue_entries: Vec<String> = runtime
                .queue()
                .entries()
                .map(|tick| {
                    format!(
                        "{}:{}:{}:{}:{}:{}",
                        tick.x, tick.y, tick.z, tick.id, tick.due, tick.sequence
                    )
                })
                .collect();
            if queue_entries.len() > 1005 {
                return Err(format!(
                    "case {}/{}: queue exceeds 1005 entries",
                    case.name, step.label
                ));
            }
            let identities: Vec<String> = runtime
                .queue()
                .identities()
                .map(|id| format!("{}:{}:{}:{}", id.x, id.y, id.z, id.id))
                .collect();
            out.push_str(&format!("queue\t{}\n", queue_entries.join(",")));
            out.push_str(&format!("identities\t{}\n", identities.join(";")));
            let pending = runtime.queue().pending();
            out.push_str(&format!(
                "summary\ttime={}\tremaining={}\tqy_f={}\te_size={}\tf_size={}\tdraws={}\ttoken={}\n",
                step.time,
                u8::from(pending > 0),
                runtime.queue().next_sequence(),
                pending,
                identities.len(),
                step_draws,
                runtime.world().token
            ));
        }
        out.push_str(&format!("#case_end\t{}\n", case.name));
    }

    let totals_text = totals
        .iter()
        .map(|(kind, count)| format!("{kind}={count}"))
        .collect::<Vec<_>>()
        .join(";");
    out.push_str(&format!("#totals\t{totals_text}\n"));
    Ok(out)
}

fn main() {
    if std::env::args_os().len() > 1 {
        eprintln!("redstone_probe: unexpected arguments");
        std::process::exit(2);
    }
    let mut input = Vec::new();
    if let Err(error) = io::stdin().read_to_end(&mut input) {
        eprintln!("redstone_probe: failed to read stdin: {error}");
        std::process::exit(2);
    }
    match run(&input) {
        Ok(output) => {
            let mut stdout = io::stdout().lock();
            if let Err(error) = stdout.write_all(output.as_bytes()) {
                eprintln!("redstone_probe: failed to write stdout: {error}");
                std::process::exit(2);
            }
        }
        Err(error) => {
            eprintln!("redstone_probe: {error}");
            std::process::exit(2);
        }
    }
}
