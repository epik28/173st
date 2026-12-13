//! Bounded Beta 1.7.3 redstone signal core (`REDSTONE-001-A01`).
//!
//! [`RedstoneRuntime`] mirrors the native `fd`/`uu` methods one-to-one for
//! the signal blocks: wire (`sm`, 55), redstone torch (`db`, 75/76),
//! repeater (`wo`, 93/94), lever (`xr`, 69), button (`oi`, 77), pressure
//! plates (`bv`, 70/72) and doors (`le`, 64/71). Scheduling goes through the
//! accepted [`crate::tick_queue::TickQueue`] without changing its contract.
//! Piston (`jq`/`h`/`ut`/`uk`) and dispenser (`xq`/`az`) behaviour
//! (`REDSTONE-001-A02`) lives in the [`redstone_piston`] and
//! [`redstone_dispenser`] child modules, dispatched from here.
//!
//! The runtime records every native `TrackedWorld` event in call order into
//! its own log ([`RedstoneRuntime::take_events`]); the [`RedstoneWorld`]
//! trait carries storage plus the world side effects (spawn/sound/fx/light)
//! that a concrete world (probe or viewer) performs. Wire notification uses
//! an exact JDK 17 `HashMap` bucket-order simulation for `wf` cells
//! (`hash = x*8976890 + y*981131 + z`, spread `h ^ (h >>> 16)`), never a
//! cosmetic sort.

use std::error::Error;
use std::fmt;

use crate::tick_queue::{PumpOutcome, QueueError, ScheduleContext, TickQueue};

pub type Cell = (i32, i32, i32);

pub const WIRE_ID: u8 = 55;
pub const TORCH_OFF_ID: u8 = 75;
pub const TORCH_ON_ID: u8 = 76;
pub const TORCH_ID: u8 = 50;
pub const REPEATER_OFF_ID: u8 = 93;
pub const REPEATER_ON_ID: u8 = 94;
pub const LEVER_ID: u8 = 69;
pub const BUTTON_ID: u8 = 77;
pub const PLATE_STONE_ID: u8 = 70;
pub const PLATE_WOOD_ID: u8 = 72;
pub const DOOR_WOOD_ID: u8 = 64;
pub const DOOR_IRON_ID: u8 = 71;
pub const DISPENSER_ID: u8 = 23;
pub const PISTON_ID: u8 = 33;
pub const STICKY_PISTON_ID: u8 = 29;
pub const MOVING_PISTON_ID: u8 = 34;
pub const PISTON_HEAD_ID: u8 = 36;
pub const OBSIDIAN_ID: u8 = 49;

#[path = "redstone_dispenser.rs"]
pub mod redstone_dispenser;
#[path = "redstone_piston.rs"]
pub mod redstone_piston;

/// Native `db.e()` torch delay.
pub const TORCH_DELAY: i32 = 2;
/// Native repeater delays `b[] = {1,2,3,4}` doubled: `{2,4,6,8}`.
pub const REPEATER_DELAYS: [i32; 4] = [2, 4, 6, 8];
/// Native `oi.e()` / `bv.e()` pulse length.
pub const PULSE_TICKS: i32 = 20;
/// Torch burnout threshold (entries inside the window).
pub const BURNOUT_LIMIT: usize = 8;
/// Torch burnout window; expiry is strict: `time - entry_time > 100`.
pub const BURNOUT_WINDOW: i64 = 100;

/// Which pressure-plate entity query a plate performs (`bv` field `a`:
/// wood = `rt.a` everything, stone = `rt.b` mobs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlateKind {
    Wood,
    Stone,
}

/// Minimal item stack carried by dispenser tiles and spawn records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemStackCore {
    pub id: i32,
    pub count: i32,
    pub damage: i32,
}

impl ItemStackCore {
    #[must_use]
    pub const fn new(id: i32, count: i32, damage: i32) -> Self {
        Self { id, count, damage }
    }
}

/// One `fd.b(sn)` spawn observation: entity class, position and, for item
/// entities (`hl`), the carried stack. Motion is deliberately excluded,
/// matching the frozen oracle protocol.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnRecord {
    pub class_name: String,
    pub position: (f64, f64, f64),
    pub item: Option<ItemStackCore>,
}

/// Piston tile payload (`uk`), as data. Progress fields stay zero until the
/// A02 tile tick drives them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PistonTile {
    pub block_id: u8,
    pub block_meta: u8,
    pub dir: u8,
    pub extending: bool,
    pub sticky: bool,
    pub progress_prev: f32,
    pub progress: f32,
}

impl PistonTile {
    #[must_use]
    pub const fn new(block_id: u8, block_meta: u8, dir: u8, extending: bool, sticky: bool) -> Self {
        Self {
            block_id,
            block_meta,
            dir,
            extending,
            sticky,
            progress_prev: 0.0,
            progress: 0.0,
        }
    }
}

/// Player argument of a native `playevent` (`fd.a(gs,IIIII)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayEventPlayer {
    Null,
    DummyPlayer,
}

impl PlayEventPlayer {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::DummyPlayer => "DummyPlayer",
        }
    }
}

/// World surface the runtime drives. Storage reads/writes mirror `fd.a/e`
/// raw access; `record_*` are the native world side effects a concrete
/// world performs (probe records them, viewer applies them).
pub trait RedstoneWorld {
    type Error;
    fn block_id(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error>;
    fn block_meta(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error>;
    fn write_id(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), Self::Error>;
    fn write_meta_raw(&mut self, x: i32, y: i32, z: i32, meta: u8) -> Result<(), Self::Error>;
    fn area_loaded(&self, x: i32, y: i32, z: i32, radius: i32) -> Result<bool, Self::Error>;
    fn is_normal_cube(&self, x: i32, y: i32, z: i32) -> Result<bool, Self::Error>;
    fn notify_light(&mut self, x: i32, y: i32, z: i32) -> Result<(), Self::Error>;
    fn entity_present(&self, kind: PlateKind, x: i32, y: i32, z: i32) -> Result<bool, Self::Error>;
    fn record_spawn(&mut self, rec: &SpawnRecord) -> Result<(), Self::Error>;
    fn record_sound(
        &mut self,
        name: &str,
        volume: f32,
        pitch_bits: u32,
        pos: (f64, f64, f64),
    ) -> Result<(), Self::Error>;
    fn record_fx(&mut self, name: &str, args: [f64; 6]) -> Result<(), Self::Error>;
    fn record_area_update(
        &mut self,
        x0: i32,
        y0: i32,
        z0: i32,
        x1: i32,
        y1: i32,
        z1: i32,
    ) -> Result<(), Self::Error>;
    fn piston_tile(&self, x: i32, y: i32, z: i32) -> Result<Option<PistonTile>, Self::Error>;
    fn set_piston_tile(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        t: Option<PistonTile>,
    ) -> Result<(), Self::Error>;
    fn dispenser_items(
        &self,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<[Option<ItemStackCore>; 9], Self::Error>;
    fn set_dispenser_items(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        items: [Option<ItemStackCore>; 9],
    ) -> Result<(), Self::Error>;
}

/// Errors of the bounded runtime. World errors propagate unchanged; queue
/// overflow and A02-owned behaviour are explicit, never silent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedstoneError<E> {
    World(E),
    Queue(QueueError),
    Unsupported(&'static str),
    Invalid(&'static str),
}

impl<E: fmt::Display> fmt::Display for RedstoneError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::World(error) => write!(formatter, "world: {error}"),
            Self::Queue(error) => write!(formatter, "tick queue: {error}"),
            Self::Unsupported(what) => write!(formatter, "unsupported: {what}"),
            Self::Invalid(what) => write!(formatter, "invalid: {what}"),
        }
    }
}

impl<E: Error + 'static> Error for RedstoneError<E> {}

impl<E> From<E> for RedstoneError<E> {
    fn from(value: E) -> Self {
        Self::World(value)
    }
}

pub type RedstoneResult<T, E> = Result<T, RedstoneError<E>>;

/// One entry of the native torch burnout list `db.b` (`xu`): position and
/// the world time of the off-transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BurnoutEntry {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub time: i64,
}

/// Ordered native interaction recorded by the runtime, mirroring exactly
/// the `TrackedWorld` event kinds of the frozen oracle protocol.
#[derive(Debug, Clone, PartialEq)]
pub enum RedstoneEvent {
    Schedule {
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        delay: i32,
    },
    SetBlock {
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        meta: u8,
    },
    SetMeta {
        x: i32,
        y: i32,
        z: i32,
        meta: u8,
    },
    RawMeta {
        x: i32,
        y: i32,
        z: i32,
        meta: u8,
    },
    Notify {
        x: i32,
        y: i32,
        z: i32,
        id: u8,
    },
    BlockEvent {
        x: i32,
        y: i32,
        z: i32,
        a: i32,
        b: i32,
    },
    PlayEvent {
        player: PlayEventPlayer,
        id: i32,
        x: i32,
        y: i32,
        z: i32,
        param: i32,
    },
    BlockFx {
        id: i32,
        x: i32,
        y: i32,
        z: i32,
        param: i32,
    },
    Sound {
        x: f64,
        y: f64,
        z: f64,
        name: String,
        volume: f32,
        pitch: f32,
    },
    Fx {
        name: String,
        args: [f64; 6],
    },
    Spawn {
        record: SpawnRecord,
    },
    TileSet {
        x: i32,
        y: i32,
        z: i32,
        class_name: String,
        tile: TilePayload,
    },
    RemoveTile {
        x: i32,
        y: i32,
        z: i32,
        class_name: String,
    },
    EntityQuery {
        method: &'static str,
        arg: String,
        present: bool,
        bounds: [f64; 6],
    },
    Draw {
        bits: u32,
        value: i32,
    },
}

/// Payload of a `tileset` event / `tiles` snapshot row.
#[derive(Debug, Clone, PartialEq)]
pub enum TilePayload {
    Uk(PistonTile),
    Az([Option<ItemStackCore>; 9]),
}

/// JDK 17 `HashMap` bucket-order simulation for the wire notify set
/// (`HashSet<wf>` in `sm.b`). Capacity starts at 16 and doubles past the
/// 0.75 load factor during a single accumulation; `clear` keeps the table,
/// exactly like `java.util.HashMap.clear`.
#[derive(Debug, Clone)]
pub struct WireNotifySet {
    buckets: Vec<Vec<Cell>>,
    len: usize,
}

impl Default for WireNotifySet {
    fn default() -> Self {
        Self::new()
    }
}

impl WireNotifySet {
    #[must_use]
    pub fn new() -> Self {
        Self {
            buckets: vec![Vec::new(); 16],
            len: 0,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// `wf.hashCode()`: `x * 8976890 + y * 981131 + z` with Java wrapping.
    #[must_use]
    pub const fn wire_hash(x: i32, y: i32, z: i32) -> i32 {
        x.wrapping_mul(8_976_890)
            .wrapping_add(y.wrapping_mul(981_131))
            .wrapping_add(z)
    }

    /// JDK `HashMap.hash` spread: `h ^ (h >>> 16)`.
    #[must_use]
    pub const fn spread(hash: i32) -> u32 {
        (hash as u32) ^ ((hash as u32) >> 16)
    }

    fn bucket_index(&self, cell: Cell) -> usize {
        let hash = Self::spread(Self::wire_hash(cell.0, cell.1, cell.2));
        (hash as usize) & (self.buckets.len() - 1)
    }

    pub fn add(&mut self, cell: Cell) {
        if self.buckets.iter().flatten().any(|&c| c == cell) {
            return;
        }
        let index = self.bucket_index(cell);
        self.buckets[index].push(cell);
        self.len += 1;
        // Java 8+ resizes instead of treeifying while the table is < 64.
        while (self.buckets[index].len() >= 8 && self.buckets.len() < 64)
            || self.len > self.buckets.len() * 3 / 4
        {
            self.resize();
            if self.len <= self.buckets.len() * 3 / 4
                && self.buckets[self.bucket_index(cell)].len() < 8
            {
                break;
            }
        }
    }

    fn resize(&mut self) {
        let old_cap = self.buckets.len();
        let mut grown: Vec<Vec<Cell>> = vec![Vec::new(); old_cap * 2];
        for (index, bucket) in self.buckets.iter().enumerate() {
            for &cell in bucket {
                let hash = Self::spread(Self::wire_hash(cell.0, cell.1, cell.2));
                let target = if (hash as usize) & old_cap == 0 {
                    index
                } else {
                    index + old_cap
                };
                grown[target].push(cell);
            }
        }
        self.buckets = grown;
    }

    /// Cells in JDK bucket iteration order (bucket ascending, insertion
    /// order inside a bucket). Does not clear the set.
    #[must_use]
    pub fn ordered_cells(&self) -> Vec<Cell> {
        self.buckets.iter().flatten().copied().collect()
    }

    /// `HashMap.clear()`: empties every bucket, keeps the table capacity.
    pub fn clear(&mut self) {
        for bucket in &mut self.buckets {
            bucket.clear();
        }
        self.len = 0;
    }

    /// Snapshot the iteration order and clear, like `sm.h` flush.
    pub fn take_ordered(&mut self) -> Vec<Cell> {
        let cells = self.ordered_cells();
        self.clear();
        cells
    }
}

/// Neighbour cells in native `fd.i` order: `-x,+x,-y,+y,-z,+z`.
const NOTIFY_OFFSETS: [Cell; 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

/// Neighbour cells in `fd.r`/`fd.s` any-power order with their side ids:
/// below(0), above(1), north(2), south(3), west(4), east(5).
const ANY_POWER_NEIGHBOURS: [(Cell, i32); 6] = [
    ((0, -1, 0), 0),
    ((0, 1, 0), 1),
    ((0, 0, -1), 2),
    ((0, 0, 1), 3),
    ((-1, 0, 0), 4),
    ((1, 0, 0), 5),
];

/// `jj.a`: repeater direction bits to output side.
const REPEATER_OUTPUT_SIDES: [i32; 4] = [3, 4, 2, 5];
/// `jj.b`: repeater direction bits to the side `sm.e` tests.
const REPEATER_INPUT_SIDES: [i32; 4] = [2, 3, 0, 1];

fn shifted(x: i32, y: i32, z: i32, offset: Cell) -> Cell {
    (
        x.wrapping_add(offset.0),
        y.wrapping_add(offset.1),
        z.wrapping_add(offset.2),
    )
}

/// Redstone runtime over a [`RedstoneWorld`]: native `fd` write/notify/
/// schedule/pump semantics plus the signal-block callbacks. `B` (the
/// native generation flag) is always false in this bounded runtime.
pub struct RedstoneRuntime<W: RedstoneWorld> {
    world: W,
    queue: TickQueue,
    time: i64,
    /// Native `fd.o`: suppresses neighbour callbacks while a wire writes
    /// its meta (`fd.d` itself still records the notify event).
    suppress_callbacks: bool,
    /// Native `db.b` torch burnout list.
    burnout: Vec<BurnoutEntry>,
    /// Native `sm.a` wire providing flag (false only while a wire asks
    /// `fd.s` about itself during recomputation).
    wire_providing: bool,
    /// Native `sm.b` wire notify set with JDK bucket order.
    wire_notify: WireNotifySet,
    /// Tracked world random state (`fd.r`); every `next(bits)` is logged.
    rng_state: u64,
    /// Cached spare from `Random.nextGaussian()` (dispenser item path).
    gaussian_spare: Option<f64>,
    /// Native `jq.b` busy flags, per piston instance (33 / 29).
    piston_busy_normal: bool,
    piston_busy_sticky: bool,
    /// Ordered native events since the last [`Self::take_events`].
    events: Vec<RedstoneEvent>,
}

const RNG_MULTIPLIER: u64 = 0x5_DEEC_E66D;
const RNG_MASK: u64 = (1 << 48) - 1;

impl<W: RedstoneWorld> RedstoneRuntime<W> {
    #[must_use]
    pub fn new(world: W) -> Self {
        Self {
            world,
            queue: TickQueue::new(),
            time: 0,
            suppress_callbacks: false,
            burnout: Vec::new(),
            wire_providing: true,
            wire_notify: WireNotifySet::new(),
            rng_state: 0,
            gaussian_spare: None,
            piston_busy_normal: false,
            piston_busy_sticky: false,
            events: Vec::new(),
        }
    }

    #[must_use]
    pub fn world(&self) -> &W {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut W {
        &mut self.world
    }

    #[must_use]
    pub fn queue(&self) -> &TickQueue {
        &self.queue
    }

    #[must_use]
    pub const fn time(&self) -> i64 {
        self.time
    }

    pub fn set_time(&mut self, time: i64) {
        self.time = time;
    }

    #[must_use]
    pub const fn suppress_callbacks(&self) -> bool {
        self.suppress_callbacks
    }

    #[must_use]
    pub fn burnout(&self) -> &[BurnoutEntry] {
        &self.burnout
    }

    /// Drain the ordered native events recorded since the last drain.
    pub fn take_events(&mut self) -> Vec<RedstoneEvent> {
        std::mem::take(&mut self.events)
    }

    /// Reseed the tracked world random (per frozen case seed).
    pub fn set_seed(&mut self, seed: i64) {
        self.rng_state = ((seed as u64) ^ RNG_MULTIPLIER) & RNG_MASK;
        self.gaussian_spare = None;
    }

    fn next_bits(&mut self, bits: u32) -> i32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(RNG_MULTIPLIER)
            .wrapping_add(0xB)
            & RNG_MASK;
        let value = (self.rng_state >> (48 - bits)) as i32;
        self.events.push(RedstoneEvent::Draw { bits, value });
        value
    }

    fn rng_next_float(&mut self) -> f32 {
        (self.next_bits(24) as f32) / ((1u32 << 24) as f32)
    }

    fn rng_next_double(&mut self) -> f64 {
        let hi = (i64::from(self.next_bits(26))) << 27;
        let lo = i64::from(self.next_bits(27));
        ((hi + lo) as f64) / ((1u64 << 53) as f64)
    }

    #[allow(dead_code)] // A02 dispenser slot selection uses this.
    fn rng_next_int_bound(&mut self, bound: i32) -> i32 {
        debug_assert!(bound > 0);
        let mut r = self.next_bits(31);
        let m = bound - 1;
        if bound & m == 0 {
            r = ((i64::from(bound) * i64::from(r)) >> 31) as i32;
        } else {
            let mut u = r;
            r = u % bound;
            while u.wrapping_sub(r).wrapping_add(m) < 0 {
                u = self.next_bits(31);
                r = u % bound;
            }
        }
        r
    }

    fn id_at(&self, x: i32, y: i32, z: i32) -> RedstoneResult<u8, W::Error> {
        Ok(self.world.block_id(x, y, z)?)
    }

    fn meta_at(&self, x: i32, y: i32, z: i32) -> RedstoneResult<u8, W::Error> {
        Ok(self.world.block_meta(x, y, z)?)
    }

    fn normal_at(&self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        Ok(self.world.is_normal_cube(x, y, z)?)
    }

    fn sound(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        name: &str,
        volume: f32,
        pitch: f32,
    ) -> RedstoneResult<(), W::Error> {
        self.events.push(RedstoneEvent::Sound {
            x,
            y,
            z,
            name: name.to_string(),
            volume,
            pitch,
        });
        self.world
            .record_sound(name, volume, pitch.to_bits(), (x, y, z))?;
        Ok(())
    }

    fn click_sound(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        y_offset: f64,
        pitch: f32,
    ) -> RedstoneResult<(), W::Error> {
        self.sound(
            f64::from(x) + 0.5,
            f64::from(y) + y_offset,
            f64::from(z) + 0.5,
            "random.click",
            0.3,
            pitch,
        )
    }

    fn fx(&mut self, name: &str, args: [f64; 6]) -> RedstoneResult<(), W::Error> {
        self.events.push(RedstoneEvent::Fx {
            name: name.to_string(),
            args,
        });
        self.world.record_fx(name, args)?;
        Ok(())
    }

    fn area_update(
        &mut self,
        x0: i32,
        y0: i32,
        z0: i32,
        x1: i32,
        y1: i32,
        z1: i32,
    ) -> RedstoneResult<(), W::Error> {
        self.world.record_area_update(x0, y0, z0, x1, y1, z1)?;
        Ok(())
    }

    fn play_event(&mut self, player: PlayEventPlayer, id: i32, x: i32, y: i32, z: i32, param: i32) {
        self.events.push(RedstoneEvent::PlayEvent {
            player,
            id,
            x,
            y,
            z,
            param,
        });
    }

    #[allow(dead_code)]
    fn record_tileset(&mut self, x: i32, y: i32, z: i32, class_name: &str, tile: TilePayload) {
        self.events.push(RedstoneEvent::TileSet {
            x,
            y,
            z,
            class_name: class_name.to_string(),
            tile,
        });
    }

    #[allow(dead_code)]
    fn record_removetile(&mut self, x: i32, y: i32, z: i32, class_name: &str) {
        self.events.push(RedstoneEvent::RemoveTile {
            x,
            y,
            z,
            class_name: class_name.to_string(),
        });
    }

    /// Native `fd.d(IIII)` set-meta + notify (record-before-super):
    /// `setmeta` event, raw write (`rawmeta` event), then `fd.g` (light +
    /// notify) for blocks with `uu.t[id]`, else plain `fd.i` notify.
    pub fn set_meta_notify(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        meta: u8,
    ) -> RedstoneResult<(), W::Error> {
        self.events.push(RedstoneEvent::SetMeta { x, y, z, meta });
        self.set_meta_raw(x, y, z, meta)?;
        let id = self.id_at(x, y, z)?;
        if light_on_meta_notify(id) {
            self.world.notify_light(x, y, z)?;
        }
        self.notify_neighbors(x, y, z, id)
    }

    /// Native `fd.e(IIII)` raw meta write.
    pub fn set_meta_raw(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        meta: u8,
    ) -> RedstoneResult<(), W::Error> {
        self.events.push(RedstoneEvent::RawMeta { x, y, z, meta });
        self.world.write_meta_raw(x, y, z, meta)?;
        Ok(())
    }

    /// Native `fd.i(IIII)`: record the notify, then call each neighbour's
    /// `uu.b` in `-x,+x,-y,+y,-z,+z` order unless callbacks are suppressed
    /// by `fd.o` (`fd.l` early-out).
    pub fn notify_neighbors(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        changed_id: u8,
    ) -> RedstoneResult<(), W::Error> {
        self.events.push(RedstoneEvent::Notify {
            x,
            y,
            z,
            id: changed_id,
        });
        for offset in NOTIFY_OFFSETS {
            let (nx, ny, nz) = shifted(x, y, z, offset);
            self.neighbor_changed(nx, ny, nz, changed_id)?;
        }
        Ok(())
    }

    fn neighbor_changed(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        changed_id: u8,
    ) -> RedstoneResult<(), W::Error> {
        if self.suppress_callbacks {
            return Ok(());
        }
        let id = self.id_at(x, y, z)?;
        if id == 0 {
            return Ok(());
        }
        self.neighbor_change(id, x, y, z, changed_id)
    }

    /// Native `uu.b(fd,IIII)` neighbour-change dispatch by the block id
    /// currently at the cell.
    fn neighbor_change(
        &mut self,
        id: u8,
        x: i32,
        y: i32,
        z: i32,
        changed_id: u8,
    ) -> RedstoneResult<(), W::Error> {
        match id {
            WIRE_ID => self.wire_neighbor(x, y, z),
            TORCH_OFF_ID | TORCH_ON_ID => {
                self.torch_neighbor(x, y, z)?;
                self.schedule(x, y, z, id, TORCH_DELAY).map(|_| ())
            }
            TORCH_ID => self.torch_neighbor(x, y, z),
            REPEATER_OFF_ID | REPEATER_ON_ID => self.repeater_neighbor(x, y, z),
            LEVER_ID => self.lever_neighbor(x, y, z),
            BUTTON_ID => self.button_neighbor(x, y, z),
            PLATE_WOOD_ID | PLATE_STONE_ID => {
                if !self.normal_at(x, y.wrapping_sub(1), z)? {
                    let meta = self.meta_at(x, y, z)?;
                    self.drop_block(x, y, z, meta, id)?;
                    self.set_block_fd_f(x, y, z, 0)?;
                }
                Ok(())
            }
            DOOR_WOOD_ID | DOOR_IRON_ID => self.door_neighbor(x, y, z, changed_id),
            DISPENSER_ID => self.dispenser_neighbor(x, y, z, changed_id),
            PISTON_ID | STICKY_PISTON_ID => self.piston_neighbor(x, y, z),
            MOVING_PISTON_ID => self.moving_block_neighbor(x, y, z, changed_id),
            // `ut.b(fd,IIII)` always returns without action.
            _ => Ok(()),
        }
    }

    /// Native `fd.b(IIIII)` -> `lm.a(IIIII)` -> `fd.g`: write the new id,
    /// run the old block's `onRemoved` while its meta is still stored,
    /// write the new meta, run `onAdded`, then light + neighbour notify.
    /// Returns false without any event when id and meta are unchanged.
    pub fn set_block(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        meta: u8,
    ) -> RedstoneResult<bool, W::Error> {
        if meta > 15 {
            return Err(RedstoneError::Invalid("meta outside nibble range"));
        }
        let old_id = self.id_at(x, y, z)?;
        let old_meta = self.meta_at(x, y, z)?;
        if old_id == id && old_meta == meta {
            return Ok(false);
        }
        self.events
            .push(RedstoneEvent::SetBlock { x, y, z, id, meta });
        self.world.write_id(x, y, z, id)?;
        if old_id != 0 {
            self.on_removed(old_id, x, y, z)?;
        }
        self.world.write_meta_raw(x, y, z, meta)?;
        if id != 0 {
            self.on_added(id, x, y, z)?;
        }
        self.world.notify_light(x, y, z)?;
        self.notify_neighbors(x, y, z, id)?;
        Ok(true)
    }

    /// Native `fd.f(IIII)` -> `lm.a(IIII)`: same write sequence with meta
    /// reset to 0; no-op when the id is unchanged.
    fn set_block_fd_f(&mut self, x: i32, y: i32, z: i32, id: u8) -> RedstoneResult<bool, W::Error> {
        let old_id = self.id_at(x, y, z)?;
        if old_id == id {
            return Ok(false);
        }
        self.events.push(RedstoneEvent::SetBlock {
            x,
            y,
            z,
            id,
            meta: 0,
        });
        self.world.write_id(x, y, z, id)?;
        if old_id != 0 {
            self.on_removed(old_id, x, y, z)?;
        }
        self.world.write_meta_raw(x, y, z, 0)?;
        if id != 0 {
            self.on_added(id, x, y, z)?;
        }
        self.world.notify_light(x, y, z)?;
        self.notify_neighbors(x, y, z, id)?;
        Ok(true)
    }

    /// Native `fd.c(IIIII)`: record the schedule, then queue through the
    /// accepted `TickQueue` with radius-8 area and non-remote context.
    pub fn schedule(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        delay: i32,
    ) -> RedstoneResult<crate::tick_queue::ScheduleOutcome, W::Error> {
        self.events
            .push(RedstoneEvent::Schedule { x, y, z, id, delay });
        let loaded = self.world.area_loaded(x, y, z, 8)?;
        let world_block = self.id_at(x, y, z)?;
        let outcome = self
            .queue
            .schedule(
                x,
                y,
                z,
                id,
                delay,
                ScheduleContext::new(self.time, loaded, false, world_block),
            )
            .map_err(RedstoneError::Queue)?;
        Ok(outcome)
    }

    /// Native `fd.a(Z)` pump: at most `min(pending, 1000)` entries taken
    /// once (so callbacks' schedules run next pass), each removed from the
    /// queue before its `updateTick` runs, gated by the area check and by
    /// the block at the cell still matching the queued id.
    pub fn pump(&mut self, force: bool) -> RedstoneResult<PumpOutcome, W::Error> {
        let limit = self
            .queue
            .pending()
            .min(crate::tick_queue::MAX_NATIVE_PER_PASS);
        let mut processed = 0;
        for _ in 0..limit {
            let Some(tick) = self.queue.pop_due(self.time, force) else {
                break;
            };
            processed += 1;
            if tick.id == 0 {
                continue;
            }
            if !self.world.area_loaded(tick.x, tick.y, tick.z, 8)? {
                continue;
            }
            if self.id_at(tick.x, tick.y, tick.z)? != tick.id {
                continue;
            }
            self.update_tick_dispatch(tick.id, tick.x, tick.y, tick.z)?;
        }
        Ok(PumpOutcome {
            processed,
            remaining: !self.queue.is_empty(),
        })
    }

    /// Native `fd.d(IIIII)` block event: record, then dispatch. Piston
    /// block events are A02 territory.
    pub fn block_event(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        a: i32,
        b: i32,
    ) -> RedstoneResult<(), W::Error> {
        self.events
            .push(RedstoneEvent::BlockEvent { x, y, z, a, b });
        match self.id_at(x, y, z)? {
            PISTON_ID | STICKY_PISTON_ID => self.piston_block_event(x, y, z, a, b),
            _ => Ok(()),
        }
    }

    /// Native `uu.a(fd,III,gs)` activation dispatch by current block id.
    pub fn activate(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        match self.id_at(x, y, z)? {
            LEVER_ID => self.lever_activate(x, y, z),
            BUTTON_ID => self.button_activate(x, y, z),
            REPEATER_OFF_ID | REPEATER_ON_ID => self.repeater_activate(x, y, z),
            DOOR_WOOD_ID => self.door_activate(x, y, z),
            DOOR_IRON_ID => Ok(true),
            DISPENSER_ID => self.dispenser_activate(x, y, z),
            PISTON_HEAD_ID => self.piston_head_activate(x, y, z),
            _ => Ok(false),
        }
    }

    /// Native `uu.a(fd,III,sn)` stepped-on dispatch (pressure plates).
    pub fn stepped_on(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        match self.id_at(x, y, z)? {
            PLATE_WOOD_ID | PLATE_STONE_ID => {
                if self.meta_at(x, y, z)? == 1 {
                    return Ok(());
                }
                self.plate_h(x, y, z)
            }
            _ => Ok(()),
        }
    }

    /// Native `uu.a(fd,III,Random)` scheduled/`tickblock` dispatch.
    pub fn tick_block(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let id = self.id_at(x, y, z)?;
        if id == 0 {
            return Err(RedstoneError::Invalid("tickblock on air"));
        }
        self.update_tick_dispatch(id, x, y, z)
    }

    fn update_tick_dispatch(
        &mut self,
        id: u8,
        x: i32,
        y: i32,
        z: i32,
    ) -> RedstoneResult<(), W::Error> {
        match id {
            TORCH_OFF_ID | TORCH_ON_ID => self.torch_update(x, y, z),
            TORCH_ID => {
                if self.meta_at(x, y, z)? == 0 {
                    self.torch_orient(x, y, z)?;
                }
                Ok(())
            }
            REPEATER_OFF_ID | REPEATER_ON_ID => self.repeater_update(x, y, z),
            BUTTON_ID => self.button_update(x, y, z),
            PLATE_WOOD_ID | PLATE_STONE_ID => {
                if self.meta_at(x, y, z)? == 0 {
                    return Ok(());
                }
                self.plate_h(x, y, z)
            }
            DISPENSER_ID => self.dispenser_update_tick(x, y, z),
            _ => Ok(()),
        }
    }

    // -- power queries (fd.j/k/r/s) -------------------------------------

    /// Native `fd.j`: direct power `uu.d` of the block at the cell.
    pub fn direct_power_to_world(
        &self,
        x: i32,
        y: i32,
        z: i32,
        side: i32,
    ) -> RedstoneResult<bool, W::Error> {
        let id = self.id_at(x, y, z)?;
        if id == 0 {
            return Ok(false);
        }
        self.block_direct_power(id, x, y, z, side)
    }

    /// Native `fd.k`: access power; normal cubes answer with any-direct.
    pub fn powering_access(
        &self,
        x: i32,
        y: i32,
        z: i32,
        side: i32,
    ) -> RedstoneResult<bool, W::Error> {
        if self.normal_at(x, y, z)? {
            return self.any_direct_power(x, y, z);
        }
        let id = self.id_at(x, y, z)?;
        if id == 0 {
            return Ok(false);
        }
        self.block_access_power(id, x, y, z, side)
    }

    /// Native `fd.r`: any direct power from the six neighbours.
    pub fn any_direct_power(&self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        for (offset, side) in ANY_POWER_NEIGHBOURS {
            let (nx, ny, nz) = shifted(x, y, z, offset);
            if self.direct_power_to_world(nx, ny, nz, side)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Native `fd.s`: any access power from the six neighbours.
    pub fn any_access_power(&self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        for (offset, side) in ANY_POWER_NEIGHBOURS {
            let (nx, ny, nz) = shifted(x, y, z, offset);
            if self.powering_access(nx, ny, nz, side)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Native `uu.d(fd,IIII)` direct power per block instance.
    fn block_direct_power(
        &self,
        id: u8,
        x: i32,
        y: i32,
        z: i32,
        side: i32,
    ) -> RedstoneResult<bool, W::Error> {
        match id {
            WIRE_ID => {
                if !self.wire_providing {
                    Ok(false)
                } else {
                    self.block_access_power(id, x, y, z, side)
                }
            }
            TORCH_OFF_ID | TORCH_ON_ID => {
                Ok(side == 0 && self.block_access_power(id, x, y, z, side)?)
            }
            LEVER_ID => Ok(self.lever_direct(x, y, z, side)?),
            BUTTON_ID => Ok(self.button_direct(x, y, z, side)?),
            PLATE_WOOD_ID | PLATE_STONE_ID => Ok(self.meta_at(x, y, z)? != 0 && side == 1),
            _ => self.block_access_power(id, x, y, z, side),
        }
    }

    /// Native `uu.c(xp,IIII)` access power per block instance.
    fn block_access_power(
        &self,
        id: u8,
        x: i32,
        y: i32,
        z: i32,
        side: i32,
    ) -> RedstoneResult<bool, W::Error> {
        match id {
            WIRE_ID => self.wire_access(x, y, z, side),
            TORCH_ON_ID => self.torch_access(x, y, z, side),
            TORCH_OFF_ID => Ok(false),
            TORCH_ID => self.vm_torch_access(x, y, z, side),
            REPEATER_ON_ID => self.repeater_access(x, y, z, side),
            LEVER_ID => Ok(self.meta_at(x, y, z)? & 8 != 0),
            BUTTON_ID => Ok(self.meta_at(x, y, z)? & 8 != 0),
            PLATE_WOOD_ID | PLATE_STONE_ID => Ok(self.meta_at(x, y, z)? > 0),
            _ => Ok(false),
        }
    }

    /// Native `uu.f()` "can provide power" for a changed block id.
    fn can_provide(&self, id: u8) -> bool {
        match id {
            WIRE_ID => self.wire_providing,
            TORCH_OFF_ID | TORCH_ON_ID | LEVER_ID | BUTTON_ID | PLATE_WOOD_ID | PLATE_STONE_ID => {
                true
            }
            _ => false,
        }
    }

    // -- wire (`sm`) ------------------------------------------------------

    fn wire_access(&self, x: i32, y: i32, z: i32, side: i32) -> RedstoneResult<bool, W::Error> {
        if !self.wire_providing {
            return Ok(false);
        }
        if self.meta_at(x, y, z)? == 0 {
            return Ok(false);
        }
        if side == 1 {
            return Ok(true);
        }
        let west = self.wire_dir(
            (x.wrapping_sub(1), y, z),
            1,
            (x.wrapping_sub(1), y.wrapping_sub(1), z),
        )?;
        let east = self.wire_dir(
            (x.wrapping_add(1), y, z),
            3,
            (x.wrapping_add(1), y.wrapping_sub(1), z),
        )?;
        let north = self.wire_dir(
            (x, y, z.wrapping_sub(1)),
            2,
            (x, y.wrapping_sub(1), z.wrapping_sub(1)),
        )?;
        let south = self.wire_dir(
            (x, y, z.wrapping_add(1)),
            0,
            (x, y.wrapping_sub(1), z.wrapping_add(1)),
        )?;
        let (mut west, mut east, mut north, mut south) = (west, east, north, south);
        if !self.normal_at(x, y.wrapping_add(1), z)? {
            if self.normal_at(x.wrapping_sub(1), y, z)?
                && self.wire_supply(x.wrapping_sub(1), y.wrapping_add(1), z, -1)?
            {
                west = true;
            }
            if self.normal_at(x.wrapping_add(1), y, z)?
                && self.wire_supply(x.wrapping_add(1), y.wrapping_add(1), z, -1)?
            {
                east = true;
            }
            if self.normal_at(x, y, z.wrapping_sub(1))?
                && self.wire_supply(x, y.wrapping_add(1), z.wrapping_sub(1), -1)?
            {
                north = true;
            }
            if self.normal_at(x, y, z.wrapping_add(1))?
                && self.wire_supply(x, y.wrapping_add(1), z.wrapping_add(1), -1)?
            {
                south = true;
            }
        }
        if !west && !east && !north && !south {
            return Ok((2..=5).contains(&side));
        }
        Ok(match side {
            2 => north && !west && !east,
            3 => south && !west && !east,
            4 => west && !north && !south,
            5 => east && !north && !south,
            _ => false,
        })
    }

    fn wire_dir(&self, cell: Cell, side: i32, below: Cell) -> RedstoneResult<bool, W::Error> {
        if self.wire_supply(cell.0, cell.1, cell.2, side)? {
            return Ok(true);
        }
        Ok(!self.normal_at(cell.0, cell.1, cell.2)?
            && self.wire_supply(below.0, below.1, below.2, -1)?)
    }

    /// Native static `sm.e(xp,IIII)`.
    fn wire_supply(&self, x: i32, y: i32, z: i32, side: i32) -> RedstoneResult<bool, W::Error> {
        let id = self.id_at(x, y, z)?;
        if id == WIRE_ID {
            return Ok(true);
        }
        if id == 0 {
            return Ok(false);
        }
        if self.can_provide(id) {
            return Ok(true);
        }
        if id == REPEATER_OFF_ID || id == REPEATER_ON_ID {
            let dir = (self.meta_at(x, y, z)? & 3) as usize;
            return Ok(side == REPEATER_INPUT_SIDES[dir]);
        }
        Ok(false)
    }

    /// Native `sm.f`: wire meta at a cell, floored at the running value.
    fn wire_f(&self, x: i32, y: i32, z: i32, current: i32) -> RedstoneResult<i32, W::Error> {
        if self.id_at(x, y, z)? != WIRE_ID {
            return Ok(current);
        }
        let meta = i32::from(self.meta_at(x, y, z)?);
        Ok(if meta > current { meta } else { current })
    }

    fn wire_neighbor(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let old_meta = self.meta_at(x, y, z)?;
        if !self.normal_at(x, y.wrapping_sub(1), z)? {
            self.drop_block(x, y, z, old_meta, WIRE_ID)?;
            self.set_block_fd_f(x, y, z, 0)?;
            return Ok(());
        }
        self.wire_h(x, y, z)
    }

    fn wire_h(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        self.wire_recompute(x, y, z, (x, y, z))?;
        let cells = self.wire_notify.take_ordered();
        for (cx, cy, cz) in cells {
            self.notify_neighbors(cx, cy, cz, WIRE_ID)?;
        }
        Ok(())
    }

    #[allow(unused_assignments)] // mirrors native variable reuse in sm.a
    fn wire_recompute(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        origin: Cell,
    ) -> RedstoneResult<(), W::Error> {
        let old_meta = i32::from(self.meta_at(x, y, z)?);
        self.wire_providing = false;
        let powered = self.any_access_power(x, y, z)?;
        self.wire_providing = true;
        let mut power: i32 = 0;
        if powered {
            power = 15;
        } else {
            let dirs: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
            for (dx, dz) in dirs {
                let nx = x.wrapping_add(dx);
                let nz = z.wrapping_add(dz);
                if (nx, y, nz) != origin {
                    power = self.wire_f(nx, y, nz, power)?;
                }
                if self.normal_at(nx, y, nz)? {
                    if !self.normal_at(x, y.wrapping_add(1), z)?
                        && (nx, y.wrapping_add(1), nz) != origin
                    {
                        power = self.wire_f(nx, y.wrapping_add(1), nz, power)?;
                    }
                } else if (nx, y.wrapping_sub(1), nz) != origin {
                    power = self.wire_f(nx, y.wrapping_sub(1), nz, power)?;
                }
            }
            power = if power > 0 { power - 1 } else { 0 };
        }
        if old_meta == power {
            return Ok(());
        }
        self.suppress_callbacks = true;
        let written = self.set_meta_notify(x, y, z, power as u8);
        let area = self.area_update(x, y, z, x, y, z);
        self.suppress_callbacks = false;
        written?;
        area?;
        let mut last_meta = power;
        let dirs: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        for (dx, dz) in dirs {
            let nx = x.wrapping_add(dx);
            let nz = z.wrapping_add(dz);
            let mut y2 = y.wrapping_sub(1);
            if self.normal_at(nx, y, nz)? {
                y2 = y2.wrapping_add(2);
            }
            let neighbour_power = self.wire_f(nx, y, nz, -1)?;
            let current = i32::from(self.meta_at(x, y, z)?);
            last_meta = current;
            let adjusted = if current > 0 { current - 1 } else { current };
            if neighbour_power >= 0 && neighbour_power != adjusted {
                self.wire_recompute(nx, y, nz, (x, y, z))?;
            }
            let slope_power = self.wire_f(nx, y2, nz, -1)?;
            let current = i32::from(self.meta_at(x, y, z)?);
            last_meta = current;
            let adjusted = if current > 0 { current - 1 } else { current };
            if slope_power >= 0 && slope_power != adjusted {
                self.wire_recompute(nx, y2, nz, (x, y, z))?;
            }
        }
        if old_meta == 0 || last_meta == 0 {
            for cell in [
                (x, y, z),
                (x, y.wrapping_sub(1), z),
                (x, y.wrapping_add(1), z),
                (x.wrapping_sub(1), y, z),
                (x.wrapping_add(1), y, z),
                (x, y, z.wrapping_sub(1)),
                (x, y, z.wrapping_add(1)),
            ] {
                self.wire_notify.add(cell);
            }
        }
        Ok(())
    }

    /// Native private `sm.i`: notify a wire cell and its six neighbours
    /// (each as its own `fd.i(...,55)`), when the cell holds wire.
    fn wire_i(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        if self.id_at(x, y, z)? != WIRE_ID {
            return Ok(());
        }
        for (cx, cy, cz) in [
            (x, y, z),
            (x.wrapping_sub(1), y, z),
            (x.wrapping_add(1), y, z),
            (x, y.wrapping_sub(1), z),
            (x, y.wrapping_add(1), z),
            (x, y, z.wrapping_sub(1)),
            (x, y, z.wrapping_add(1)),
        ] {
            self.notify_neighbors(cx, cy, cz, WIRE_ID)?;
        }
        Ok(())
    }

    fn wire_slopes(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        for (nx, nz) in [
            (x.wrapping_sub(1), z),
            (x.wrapping_add(1), z),
            (x, z.wrapping_sub(1)),
            (x, z.wrapping_add(1)),
        ] {
            if self.normal_at(nx, y, nz)? {
                self.wire_i(nx, y.wrapping_add(1), nz)?;
            } else {
                self.wire_i(nx, y.wrapping_sub(1), nz)?;
            }
        }
        Ok(())
    }

    // -- torch (`db`/`vm`) ------------------------------------------------

    fn torch_access(&self, x: i32, y: i32, z: i32, side: i32) -> RedstoneResult<bool, W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let blocked = (meta == 5 && side == 1)
            || (meta == 3 && side == 3)
            || (meta == 4 && side == 2)
            || (meta == 1 && side == 5)
            || (meta == 2 && side == 4);
        Ok(!blocked)
    }

    fn vm_torch_access(&self, x: i32, y: i32, z: i32, side: i32) -> RedstoneResult<bool, W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let blocked = (meta == 5 && side == 1)
            || (meta == 3 && side == 3)
            || (meta == 4 && side == 2)
            || (meta == 1 && side == 5)
            || (meta == 2 && side == 4);
        Ok(!blocked)
    }

    /// `db.h`: is the torch's support powered through its face?
    fn torch_powered(&self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let result = match meta {
            5 => self.powering_access(x, y.wrapping_sub(1), z, 0)?,
            3 => self.powering_access(x, y, z.wrapping_sub(1), 2)?,
            4 => self.powering_access(x, y, z.wrapping_add(1), 3)?,
            1 => self.powering_access(x.wrapping_sub(1), y, z, 4)?,
            2 => self.powering_access(x.wrapping_add(1), y, z, 5)?,
            _ => false,
        };
        Ok(result)
    }

    /// `db.a(fd,III,add)`: optionally append an entry, then report whether
    /// at least 8 entries for this position are in the list.
    fn burnout_check(&mut self, x: i32, y: i32, z: i32, add: bool) -> bool {
        if add {
            self.burnout.push(BurnoutEntry {
                x,
                y,
                z,
                time: self.time,
            });
        }
        let mut count = 0;
        for entry in &self.burnout {
            if entry.x == x && entry.y == y && entry.z == z {
                count += 1;
                if count >= BURNOUT_LIMIT {
                    return true;
                }
            }
        }
        false
    }

    fn torch_update(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let id = self.id_at(x, y, z)?;
        let on = id == TORCH_ON_ID;
        let powered = self.torch_powered(x, y, z)?;
        // Strict window expiry from the front of the list.
        while !self.burnout.is_empty() {
            let front_time = self.burnout[0].time;
            if self.time.wrapping_sub(front_time) > BURNOUT_WINDOW {
                self.burnout.remove(0);
            } else {
                break;
            }
        }
        if on {
            if powered {
                let meta = self.meta_at(x, y, z)?;
                self.set_block(x, y, z, TORCH_OFF_ID, meta)?;
                if self.burnout_check(x, y, z, true) {
                    let pitch_a = self.rng_next_float();
                    let pitch_b = self.rng_next_float();
                    let pitch = 2.6_f32 + (pitch_a - pitch_b) * 0.8_f32;
                    self.sound(
                        f64::from((x as f32) + 0.5),
                        f64::from((y as f32) + 0.5),
                        f64::from((z as f32) + 0.5),
                        "random.fizz",
                        0.5,
                        pitch,
                    )?;
                    for _ in 0..5 {
                        let sx = f64::from(x) + self.rng_next_double() * 0.6 + 0.2;
                        let sy = f64::from(y) + self.rng_next_double() * 0.6 + 0.2;
                        let sz = f64::from(z) + self.rng_next_double() * 0.6 + 0.2;
                        self.fx("smoke", [sx, sy, sz, 0.0, 0.0, 0.0])?;
                    }
                }
            }
        } else if !powered && !self.burnout_check(x, y, z, false) {
            let meta = self.meta_at(x, y, z)?;
            self.set_block(x, y, z, TORCH_ON_ID, meta)?;
        }
        Ok(())
    }

    /// `vm.h`: normal cube or fence (85) at the cell.
    fn torch_support_at(&self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        Ok(self.normal_at(x, y, z)? || self.id_at(x, y, z)? == 85)
    }

    /// `vm.a`: any support in the four horizontal neighbours or below.
    fn torch_any_support(&self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        for (nx, ny, nz) in [
            (x.wrapping_sub(1), y, z),
            (x.wrapping_add(1), y, z),
            (x, y, z.wrapping_sub(1)),
            (x, y, z.wrapping_add(1)),
        ] {
            if self.normal_at(nx, ny, nz)? {
                return Ok(true);
            }
        }
        self.torch_support_at(x, y.wrapping_sub(1), z)
    }

    /// `vm.i`: support check with removal when unsupported.
    fn torch_check_support(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        if !self.torch_any_support(x, y, z)? {
            let meta = self.meta_at(x, y, z)?;
            let id = self.id_at(x, y, z)?;
            self.drop_block(x, y, z, meta, id)?;
            self.set_block_fd_f(x, y, z, 0)?;
            return Ok(false);
        }
        Ok(true)
    }

    /// `vm.b` neighbour-change support logic (without the db schedule).
    fn torch_neighbor(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        if !self.torch_check_support(x, y, z)? {
            return Ok(());
        }
        let meta = self.meta_at(x, y, z)?;
        let mut lost = false;
        if !self.normal_at(x.wrapping_sub(1), y, z)? && meta == 1 {
            lost = true;
        }
        if !self.normal_at(x.wrapping_add(1), y, z)? && meta == 2 {
            lost = true;
        }
        if !self.normal_at(x, y, z.wrapping_sub(1))? && meta == 3 {
            lost = true;
        }
        if !self.normal_at(x, y, z.wrapping_add(1))? && meta == 4 {
            lost = true;
        }
        if !self.torch_support_at(x, y.wrapping_sub(1), z)? && meta == 5 {
            lost = true;
        }
        if lost {
            let id = self.id_at(x, y, z)?;
            self.drop_block(x, y, z, meta, id)?;
            self.set_block_fd_f(x, y, z, 0)?;
        }
        Ok(())
    }

    /// `vm.c` placement orientation, used when a torch is added at meta 0.
    fn torch_orient(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        if self.normal_at(x, y.wrapping_sub(1), z)? {
            self.set_meta_notify(x, y, z, 1)?;
        } else if self.normal_at(x, y.wrapping_add(1), z)? {
            self.set_meta_notify(x, y, z, 2)?;
        } else if self.normal_at(x.wrapping_sub(1), y, z)? {
            self.set_meta_notify(x, y, z, 3)?;
        } else if self.normal_at(x.wrapping_add(1), y, z)? {
            self.set_meta_notify(x, y, z, 4)?;
        } else if self.torch_support_at(x, y.wrapping_sub(1), z)? {
            self.set_meta_notify(x, y, z, 5)?;
        }
        self.torch_check_support(x, y, z)?;
        Ok(())
    }

    fn torch_notify_six(&mut self, x: i32, y: i32, z: i32, id: u8) -> RedstoneResult<(), W::Error> {
        for (nx, ny, nz) in [
            (x, y.wrapping_sub(1), z),
            (x, y.wrapping_add(1), z),
            (x.wrapping_sub(1), y, z),
            (x.wrapping_add(1), y, z),
            (x, y, z.wrapping_sub(1)),
            (x, y, z.wrapping_add(1)),
        ] {
            self.notify_neighbors(nx, ny, nz, id)?;
        }
        Ok(())
    }

    // -- repeater (`wo`) --------------------------------------------------

    fn repeater_delay(&self, meta: u8) -> i32 {
        REPEATER_DELAYS[((meta >> 2) & 3) as usize]
    }

    fn repeater_input(&self, x: i32, y: i32, z: i32, meta: u8) -> RedstoneResult<bool, W::Error> {
        let (cx, cy, cz, side) = match meta & 3 {
            0 => (x, y, z.wrapping_add(1), 3),
            1 => (x.wrapping_sub(1), y, z, 4),
            2 => (x, y, z.wrapping_sub(1), 2),
            _ => (x.wrapping_add(1), y, z, 5),
        };
        Ok(self.powering_access(cx, cy, cz, side)?
            || (self.id_at(cx, cy, cz)? == WIRE_ID && self.meta_at(cx, cy, cz)? > 0))
    }

    fn repeater_access(&self, x: i32, y: i32, z: i32, side: i32) -> RedstoneResult<bool, W::Error> {
        let dir = (self.meta_at(x, y, z)? & 3) as usize;
        Ok(side == REPEATER_OUTPUT_SIDES[dir])
    }

    fn repeater_neighbor(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        if !self.normal_at(x, y.wrapping_sub(1), z)? {
            let meta = self.meta_at(x, y, z)?;
            let id = self.id_at(x, y, z)?;
            self.drop_block(x, y, z, meta, id)?;
            self.set_block_fd_f(x, y, z, 0)?;
            return Ok(());
        }
        let id = self.id_at(x, y, z)?;
        let meta = self.meta_at(x, y, z)?;
        let input = self.repeater_input(x, y, z, meta)?;
        let delay = self.repeater_delay(meta);
        if id == REPEATER_ON_ID {
            if !input {
                self.schedule(x, y, z, id, delay)?;
            }
        } else if input {
            self.schedule(x, y, z, id, delay)?;
        }
        Ok(())
    }

    fn repeater_update(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let id = self.id_at(x, y, z)?;
        let meta = self.meta_at(x, y, z)?;
        let input = self.repeater_input(x, y, z, meta)?;
        if id == REPEATER_ON_ID {
            if !input {
                self.set_block(x, y, z, REPEATER_OFF_ID, meta)?;
            }
        } else {
            self.set_block(x, y, z, REPEATER_ON_ID, meta)?;
            if !input {
                self.schedule(x, y, z, REPEATER_ON_ID, self.repeater_delay(meta))?;
            }
        }
        Ok(())
    }

    fn repeater_activate(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let index = ((meta & 12) >> 2) + 1;
        let bits = (index << 2) & 12;
        self.set_meta_notify(x, y, z, (meta & 3) | bits)?;
        Ok(true)
    }

    // -- lever / button (`xr`/`oi`) ---------------------------------------

    /// Support cell for lever/button meta low bits in activate/update:
    /// 1 west, 2 east, 3 north, 4 south, else (floor) below.
    fn mount_support_cell(x: i32, y: i32, z: i32, low: u8) -> Cell {
        match low & 7 {
            1 => (x.wrapping_sub(1), y, z),
            2 => (x.wrapping_add(1), y, z),
            3 => (x, y, z.wrapping_sub(1)),
            4 => (x, y, z.wrapping_add(1)),
            _ => (x, y.wrapping_sub(1), z),
        }
    }

    fn lever_activate(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let low = meta & 7;
        let bit = 8u8.wrapping_sub(meta & 8);
        self.set_meta_notify(x, y, z, low.wrapping_add(bit))?;
        self.area_update(x, y, z, x, y, z)?;
        let pitch = if bit > 0 { 0.6 } else { 0.5 };
        self.click_sound(x, y, z, 0.5, pitch)?;
        self.notify_neighbors(x, y, z, LEVER_ID)?;
        let (sx, sy, sz) = Self::mount_support_cell(x, y, z, low);
        self.notify_neighbors(sx, sy, sz, LEVER_ID)?;
        Ok(true)
    }

    fn lever_direct(&self, x: i32, y: i32, z: i32, side: i32) -> RedstoneResult<bool, W::Error> {
        let meta = self.meta_at(x, y, z)?;
        if meta & 8 == 0 {
            return Ok(false);
        }
        let low = meta & 7;
        Ok(((low == 5 || low == 6) && side == 1)
            || (low == 4 && side == 2)
            || (low == 3 && side == 3)
            || (low == 2 && side == 4)
            || (low == 1 && side == 5))
    }

    fn lever_neighbor(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        if !self.lever_any_support(x, y, z)? {
            let meta = self.meta_at(x, y, z)?;
            self.drop_block(x, y, z, meta, LEVER_ID)?;
            self.set_block_fd_f(x, y, z, 0)?;
            return Ok(());
        }
        let meta = self.meta_at(x, y, z)?;
        let low = meta & 7;
        let mut lost = false;
        if !self.normal_at(x.wrapping_sub(1), y, z)? && low == 1 {
            lost = true;
        }
        if !self.normal_at(x.wrapping_add(1), y, z)? && low == 2 {
            lost = true;
        }
        if !self.normal_at(x, y, z.wrapping_sub(1))? && low == 3 {
            lost = true;
        }
        if !self.normal_at(x, y, z.wrapping_add(1))? && low == 4 {
            lost = true;
        }
        if !self.normal_at(x, y.wrapping_sub(1), z)? && low == 5 {
            lost = true;
        }
        if !self.normal_at(x, y.wrapping_sub(1), z)? && low == 6 {
            lost = true;
        }
        if lost {
            self.drop_block(x, y, z, meta, LEVER_ID)?;
            self.set_block_fd_f(x, y, z, 0)?;
        }
        Ok(())
    }

    fn lever_any_support(&self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        for (nx, ny, nz) in [
            (x.wrapping_sub(1), y, z),
            (x.wrapping_add(1), y, z),
            (x, y, z.wrapping_sub(1)),
            (x, y, z.wrapping_add(1)),
            (x, y.wrapping_sub(1), z),
        ] {
            if self.normal_at(nx, ny, nz)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn button_activate(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let low = meta & 7;
        let bit = 8u8.wrapping_sub(meta & 8);
        if bit == 0 {
            return Ok(true);
        }
        self.set_meta_notify(x, y, z, low.wrapping_add(bit))?;
        self.area_update(x, y, z, x, y, z)?;
        self.click_sound(x, y, z, 0.5, 0.6)?;
        self.notify_neighbors(x, y, z, BUTTON_ID)?;
        let (sx, sy, sz) = Self::mount_support_cell(x, y, z, low);
        self.notify_neighbors(sx, sy, sz, BUTTON_ID)?;
        self.schedule(x, y, z, BUTTON_ID, PULSE_TICKS)?;
        Ok(true)
    }

    fn button_direct(&self, x: i32, y: i32, z: i32, side: i32) -> RedstoneResult<bool, W::Error> {
        let meta = self.meta_at(x, y, z)?;
        if meta & 8 == 0 {
            return Ok(false);
        }
        let low = meta & 7;
        Ok((low == 5 && side == 1)
            || (low == 4 && side == 2)
            || (low == 3 && side == 3)
            || (low == 2 && side == 4)
            || (low == 1 && side == 5))
    }

    fn button_neighbor(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        if !self.button_any_support(x, y, z)? {
            let meta = self.meta_at(x, y, z)?;
            self.drop_block(x, y, z, meta, BUTTON_ID)?;
            self.set_block_fd_f(x, y, z, 0)?;
            return Ok(());
        }
        let meta = self.meta_at(x, y, z)?;
        let low = meta & 7;
        let mut lost = false;
        if !self.normal_at(x.wrapping_sub(1), y, z)? && low == 1 {
            lost = true;
        }
        if !self.normal_at(x.wrapping_add(1), y, z)? && low == 2 {
            lost = true;
        }
        if !self.normal_at(x, y, z.wrapping_sub(1))? && low == 3 {
            lost = true;
        }
        if !self.normal_at(x, y, z.wrapping_add(1))? && low == 4 {
            lost = true;
        }
        if lost {
            self.drop_block(x, y, z, meta, BUTTON_ID)?;
            self.set_block_fd_f(x, y, z, 0)?;
        }
        Ok(())
    }

    fn button_any_support(&self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        for (nx, ny, nz) in [
            (x.wrapping_sub(1), y, z),
            (x.wrapping_add(1), y, z),
            (x, y, z.wrapping_sub(1)),
            (x, y, z.wrapping_add(1)),
        ] {
            if self.normal_at(nx, ny, nz)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn button_update(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let meta = self.meta_at(x, y, z)?;
        if meta & 8 == 0 {
            return Ok(());
        }
        let low = meta & 7;
        self.set_meta_notify(x, y, z, low)?;
        self.notify_neighbors(x, y, z, BUTTON_ID)?;
        let (sx, sy, sz) = Self::mount_support_cell(x, y, z, low);
        self.notify_neighbors(sx, sy, sz, BUTTON_ID)?;
        self.click_sound(x, y, z, 0.5, 0.5)?;
        self.area_update(x, y, z, x, y, z)?;
        Ok(())
    }

    // -- pressure plates (`bv`) -------------------------------------------

    fn plate_h(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let id = self.id_at(x, y, z)?;
        let kind = if id == PLATE_WOOD_ID {
            PlateKind::Wood
        } else {
            PlateKind::Stone
        };
        let meta = self.meta_at(x, y, z)?;
        let pressed = meta == 1;
        let eighth = 0.125_f32;
        let bounds = [
            f64::from((x as f32) + eighth),
            f64::from(y),
            f64::from((z as f32) + eighth),
            f64::from(((x + 1) as f32) - eighth),
            f64::from(y) + 0.25,
            f64::from(((z + 1) as f32) - eighth),
        ];
        let present = self.world.entity_present(kind, x, y, z)?;
        let (method, arg) = match kind {
            PlateKind::Wood => ("b", "null"),
            PlateKind::Stone => ("a", "ls"),
        };
        self.events.push(RedstoneEvent::EntityQuery {
            method,
            arg: arg.to_string(),
            present,
            bounds,
        });
        if present && !pressed {
            self.set_meta_notify(x, y, z, 1)?;
            self.notify_neighbors(x, y, z, id)?;
            self.notify_neighbors(x, y.wrapping_sub(1), z, id)?;
            self.area_update(x, y, z, x, y, z)?;
            self.click_sound(x, y, z, 0.1, 0.6)?;
        }
        if !present && pressed {
            self.set_meta_notify(x, y, z, 0)?;
            self.notify_neighbors(x, y, z, id)?;
            self.notify_neighbors(x, y.wrapping_sub(1), z, id)?;
            self.area_update(x, y, z, x, y, z)?;
            self.click_sound(x, y, z, 0.1, 0.5)?;
        }
        if present {
            self.schedule(x, y, z, id, PULSE_TICKS)?;
        }
        Ok(())
    }

    // -- doors (`le`) ------------------------------------------------------

    fn door_activate(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<bool, W::Error> {
        let self_id = self.id_at(x, y, z)?;
        let meta = self.meta_at(x, y, z)?;
        if meta & 8 != 0 {
            if self.id_at(x, y.wrapping_sub(1), z)? == self_id {
                self.door_activate(x, y.wrapping_sub(1), z)?;
            }
            return Ok(true);
        }
        if self.id_at(x, y.wrapping_add(1), z)? == self_id {
            self.set_meta_notify(x, y.wrapping_add(1), z, (meta ^ 4).wrapping_add(8))?;
        }
        self.set_meta_notify(x, y, z, meta ^ 4)?;
        self.area_update(x, y.wrapping_sub(1), z, x, y, z)?;
        self.play_event(PlayEventPlayer::DummyPlayer, 1003, x, y, z, 0);
        Ok(true)
    }

    fn door_set_open(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        powered: bool,
    ) -> RedstoneResult<(), W::Error> {
        let self_id = self.id_at(x, y, z)?;
        let meta = self.meta_at(x, y, z)?;
        if meta & 8 != 0 {
            if self.id_at(x, y.wrapping_sub(1), z)? == self_id {
                self.door_set_open(x, y.wrapping_sub(1), z, powered)?;
            }
            return Ok(());
        }
        let open_now = meta & 4 != 0;
        if open_now == powered {
            return Ok(());
        }
        if self.id_at(x, y.wrapping_add(1), z)? == self_id {
            self.set_meta_notify(x, y.wrapping_add(1), z, (meta ^ 4).wrapping_add(8))?;
        }
        self.set_meta_notify(x, y, z, meta ^ 4)?;
        self.area_update(x, y.wrapping_sub(1), z, x, y, z)?;
        self.play_event(PlayEventPlayer::Null, 1003, x, y, z, 0);
        Ok(())
    }

    fn door_neighbor(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        changed_id: u8,
    ) -> RedstoneResult<(), W::Error> {
        let self_id = self.id_at(x, y, z)?;
        let meta = self.meta_at(x, y, z)?;
        if meta & 8 != 0 {
            if self.id_at(x, y.wrapping_sub(1), z)? != self_id {
                self.set_block_fd_f(x, y, z, 0)?;
            }
            if changed_id > 0 && self.can_provide(changed_id) {
                self.neighbor_changed(x, y.wrapping_sub(1), z, changed_id)?;
            }
            return Ok(());
        }
        let mut broken = false;
        if self.id_at(x, y.wrapping_add(1), z)? != self_id {
            self.set_block_fd_f(x, y, z, 0)?;
            broken = true;
        }
        if !self.normal_at(x, y.wrapping_sub(1), z)? {
            self.set_block_fd_f(x, y, z, 0)?;
            broken = true;
            if self.id_at(x, y.wrapping_add(1), z)? == self_id {
                self.set_block_fd_f(x, y.wrapping_add(1), z, 0)?;
            }
        }
        if broken {
            self.drop_block(x, y, z, meta, self_id)?;
            return Ok(());
        }
        if changed_id > 0 && self.can_provide(changed_id) {
            let powered = self.any_access_power(x, y, z)?
                || self.any_access_power(x, y.wrapping_add(1), z)?;
            self.door_set_open(x, y, z, powered)?;
        }
        Ok(())
    }

    // -- block lifecycle dispatch -----------------------------------------

    fn on_added(&mut self, id: u8, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        match id {
            WIRE_ID => {
                self.wire_h(x, y, z)?;
                self.notify_neighbors(x, y.wrapping_add(1), z, WIRE_ID)?;
                self.notify_neighbors(x, y.wrapping_sub(1), z, WIRE_ID)?;
                self.wire_i(x.wrapping_sub(1), y, z)?;
                self.wire_i(x.wrapping_add(1), y, z)?;
                self.wire_i(x, y.wrapping_sub(1), z)?;
                self.wire_i(x, y.wrapping_add(1), z)?;
                self.wire_slopes(x, y, z)
            }
            TORCH_ON_ID | TORCH_OFF_ID => {
                if self.meta_at(x, y, z)? == 0 {
                    self.torch_orient(x, y, z)?;
                }
                if id == TORCH_ON_ID {
                    self.torch_notify_six(x, y, z, id)?;
                }
                Ok(())
            }
            TORCH_ID => self.torch_orient(x, y, z),
            REPEATER_OFF_ID | REPEATER_ON_ID => {
                for (nx, ny, nz) in [
                    (x.wrapping_add(1), y, z),
                    (x.wrapping_sub(1), y, z),
                    (x, y, z.wrapping_add(1)),
                    (x, y, z.wrapping_sub(1)),
                    (x, y.wrapping_sub(1), z),
                    (x, y.wrapping_add(1), z),
                ] {
                    self.notify_neighbors(nx, ny, nz, id)?;
                }
                Ok(())
            }
            DISPENSER_ID => self.dispenser_on_added(x, y, z),
            PISTON_ID | STICKY_PISTON_ID => self.piston_on_added(x, y, z),
            _ => Ok(()),
        }
    }

    fn on_removed(&mut self, id: u8, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        match id {
            WIRE_ID => {
                self.notify_neighbors(x, y.wrapping_add(1), z, WIRE_ID)?;
                self.notify_neighbors(x, y.wrapping_sub(1), z, WIRE_ID)?;
                self.wire_h(x, y, z)?;
                self.wire_i(x.wrapping_sub(1), y, z)?;
                self.wire_i(x.wrapping_add(1), y, z)?;
                self.wire_i(x, y.wrapping_sub(1), z)?;
                self.wire_i(x, y.wrapping_add(1), z)?;
                self.wire_slopes(x, y, z)
            }
            TORCH_ON_ID => self.torch_notify_six(x, y, z, id),
            TORCH_OFF_ID | TORCH_ID => Ok(()),
            LEVER_ID | BUTTON_ID => {
                let meta = self.meta_at(x, y, z)?;
                if meta & 8 != 0 {
                    self.notify_neighbors(x, y, z, id)?;
                    let (sx, sy, sz) = Self::mount_support_cell(x, y, z, meta & 7);
                    self.notify_neighbors(sx, sy, sz, id)?;
                }
                Ok(())
            }
            PLATE_WOOD_ID | PLATE_STONE_ID => {
                if self.meta_at(x, y, z)? > 0 {
                    self.notify_neighbors(x, y, z, id)?;
                    self.notify_neighbors(x, y.wrapping_sub(1), z, id)?;
                }
                Ok(())
            }
            DISPENSER_ID => self.dispenser_on_removed(x, y, z),
            MOVING_PISTON_ID => self.moving_block_on_removed(x, y, z),
            PISTON_HEAD_ID => self.piston_head_on_removed(x, y, z),
            _ => Ok(()),
        }
    }

    /// Native `uu.g(fd,IIIIF)` drop path for support-lost removals:
    /// quantity 1, one probability draw, three spawn-offset draws, then a
    /// `hl` spawn record. All draws come from the tracked world random.
    fn drop_block(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        meta: u8,
        source_id: u8,
    ) -> RedstoneResult<(), W::Error> {
        if self.rng_next_float() > 1.0 {
            return Ok(());
        }
        let item_id = drop_item_id(source_id, meta);
        let spawn_offset = |rng: &mut Self| {
            let f = rng.rng_next_float();
            let scaled = f * 0.7_f32;
            // Native: (rf*0.7f) + (1-0.7f)*0.5, with the 0.5 multiply
            // applying to the second operand only (stack order in uu.a).
            f64::from(scaled) + f64::from(1.0_f32 - 0.7_f32) * 0.5
        };
        let ox = spawn_offset(self);
        let oy = spawn_offset(self);
        let oz = spawn_offset(self);
        let record = SpawnRecord {
            class_name: "hl".to_string(),
            position: (f64::from(x) + ox, f64::from(y) + oy, f64::from(z) + oz),
            item: Some(ItemStackCore::new(i32::from(item_id), 1, 0)),
        };
        self.events.push(RedstoneEvent::Spawn {
            record: record.clone(),
        });
        self.world.record_spawn(&record)?;
        Ok(())
    }
}

/// Native `uu.a(int,Random)` drop item ids for the signal blocks.
fn drop_item_id(source_id: u8, _meta: u8) -> u16 {
    match source_id {
        WIRE_ID => 331,
        TORCH_OFF_ID | TORCH_ON_ID | TORCH_ID => 50,
        REPEATER_OFF_ID | REPEATER_ON_ID => 356,
        DOOR_IRON_ID => 330,
        DOOR_WOOD_ID => 324,
        _ => u16::from(source_id),
    }
}

/// `uu.t[id]`: meta writes to this block also notify light (`fd.g` path).
fn light_on_meta_notify(id: u8) -> bool {
    matches!(
        id,
        23 | 29 | 33 | 34 | 50 | 55 | 64 | 69 | 70 | 71 | 72 | 75 | 76 | 77 | 93 | 94
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Debug, Default)]
    struct MemWorld {
        cells: BTreeMap<Cell, (u8, u8)>,
    }

    impl MemWorld {
        fn put(&mut self, cell: Cell, id: u8, meta: u8) {
            self.cells.insert(cell, (id, meta));
        }
    }

    impl RedstoneWorld for MemWorld {
        type Error = String;
        fn block_id(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
            Ok(self.cells.get(&(x, y, z)).map_or(0, |(id, _)| *id))
        }
        fn block_meta(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
            Ok(self.cells.get(&(x, y, z)).map_or(0, |(_, meta)| *meta))
        }
        fn write_id(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), String> {
            let entry = self.cells.entry((x, y, z)).or_insert((0, 0));
            entry.0 = id;
            Ok(())
        }
        fn write_meta_raw(&mut self, x: i32, y: i32, z: i32, meta: u8) -> Result<(), String> {
            let entry = self.cells.entry((x, y, z)).or_insert((0, 0));
            entry.1 = meta;
            Ok(())
        }
        fn area_loaded(&self, _x: i32, _y: i32, _z: i32, _radius: i32) -> Result<bool, String> {
            Ok(true)
        }
        fn is_normal_cube(&self, x: i32, y: i32, z: i32) -> Result<bool, String> {
            Ok(matches!(self.block_id(x, y, z)?, 1 | 23 | 49))
        }
        fn notify_light(&mut self, _x: i32, _y: i32, _z: i32) -> Result<(), String> {
            Ok(())
        }
        fn entity_present(
            &self,
            _kind: PlateKind,
            _x: i32,
            _y: i32,
            _z: i32,
        ) -> Result<bool, String> {
            Ok(false)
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
            let _ = (x, y, z);
            Ok(None)
        }
        fn set_piston_tile(
            &mut self,
            _x: i32,
            _y: i32,
            _z: i32,
            _t: Option<PistonTile>,
        ) -> Result<(), String> {
            Ok(())
        }
        fn dispenser_items(
            &self,
            _x: i32,
            _y: i32,
            _z: i32,
        ) -> Result<[Option<ItemStackCore>; 9], String> {
            Ok([None; 9])
        }
        fn set_dispenser_items(
            &mut self,
            _x: i32,
            _y: i32,
            _z: i32,
            _items: [Option<ItemStackCore>; 9],
        ) -> Result<(), String> {
            Ok(())
        }
    }

    /// The `sm.a` seven-cell addition for wire (1,64,0) in `button-pulse`
    /// must flush in the exact JDK bucket order frozen in the C01 fixture:
    /// notify (1,65,0), (2,64,0), (1,63,0), (1,64,1), (1,64,0), (0,64,0),
    /// (1,64,-1) — all with id 55.
    #[test]
    fn wire_notify_bucket_order_matches_c01_fixture() {
        let mut set = WireNotifySet::new();
        for cell in [
            (1, 64, 0),
            (1, 63, 0),
            (1, 65, 0),
            (0, 64, 0),
            (2, 64, 0),
            (1, 64, -1),
            (1, 64, 1),
        ] {
            set.add(cell);
        }
        assert_eq!(
            set.ordered_cells(),
            vec![
                (1, 65, 0),
                (2, 64, 0),
                (1, 63, 0),
                (1, 64, 1),
                (1, 64, 0),
                (0, 64, 0),
                (1, 64, -1),
            ]
        );
        // Duplicate additions keep the original bucket position.
        set.add((1, 64, 0));
        assert_eq!(set.len(), 7);
    }

    #[test]
    fn tracked_rng_matches_java_random_sequence() {
        let mut runtime = RedstoneRuntime::new(MemWorld::default());
        runtime.set_seed(7);
        let mut reference = crate::java_random::JavaRandom::new(7);
        for _ in 0..8 {
            assert_eq!(
                runtime.rng_next_float().to_bits(),
                reference.next_float().to_bits()
            );
        }
        for _ in 0..8 {
            assert_eq!(
                runtime.rng_next_double().to_bits(),
                reference.next_double().to_bits()
            );
        }
        for _ in 0..8 {
            assert_eq!(
                runtime.rng_next_int_bound(1000),
                reference.next_int_bound(1000).unwrap()
            );
        }
    }

    #[test]
    fn lever_and_wire_power_through_stone() {
        let mut world = MemWorld::default();
        for cell in [(-1, 63, 0), (1, 63, 0)] {
            world.put(cell, 1, 0);
        }
        world.put((-1, 64, 0), LEVER_ID, 2);
        world.put((0, 64, 0), 1, 0);
        world.put((1, 64, 0), WIRE_ID, 0);
        let mut runtime = RedstoneRuntime::new(world);
        runtime.activate(-1, 64, 0).unwrap();
        assert_eq!(runtime.world().block_meta(1, 64, 0).unwrap(), 15);
        runtime.activate(-1, 64, 0).unwrap();
        assert_eq!(runtime.world().block_meta(1, 64, 0).unwrap(), 0);
    }

    #[test]
    fn torch_inverts_with_delay_two() {
        let mut world = MemWorld::default();
        world.put((0, 64, 0), 1, 0);
        world.put((1, 64, 0), TORCH_ON_ID, 1);
        world.put((0, 64, -1), LEVER_ID, 4);
        let mut runtime = RedstoneRuntime::new(world);
        runtime.activate(0, 64, -1).unwrap();
        let queued: Vec<_> = runtime.queue().entries().copied().collect();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].due, runtime.time() + 2);
        runtime.set_time(1);
        runtime.pump(false).unwrap();
        assert_eq!(runtime.world().block_id(1, 64, 0).unwrap(), TORCH_ON_ID);
        runtime.set_time(2);
        runtime.pump(false).unwrap();
        assert_eq!(runtime.world().block_id(1, 64, 0).unwrap(), TORCH_OFF_ID);
    }

    #[test]
    fn burnout_expiry_is_strictly_over_100() {
        let mut world = MemWorld::default();
        world.put((1, 64, 0), TORCH_ON_ID, 1);
        world.put((0, 64, 0), 1, 0);
        let mut runtime = RedstoneRuntime::new(world);
        runtime.burnout.push(BurnoutEntry {
            x: 9,
            y: 64,
            z: 0,
            time: 0,
        });
        runtime.set_time(100);
        // Not expired at exactly 100: the torch update prune keeps it.
        runtime.torch_update(1, 64, 0).unwrap();
        assert_eq!(runtime.burnout().len(), 1);
        runtime.set_time(101);
        runtime.torch_update(1, 64, 0).unwrap();
        assert!(runtime.burnout().is_empty());
    }
}
