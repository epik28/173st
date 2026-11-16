//! Experimental native st processing from native prequeued snapshots; not game code.
mod queue;
use queue::{Queue, Region};
use std::io::{self, Read};
use std::time::Instant;

const SIDE: usize = 48;
const CELLS: usize = SIDE * SIDE * 128;
fn loaded(x: i32, z: i32) -> bool {
    (-16..32).contains(&x) && (-16..32).contains(&z)
}
fn i(x: i32, y: i32, z: i32) -> usize {
    (((x + 16) * 128 + y) * 48 + z + 16) as usize
}
fn col(x: i32, z: i32) -> usize {
    ((x + 16) * 48 + z + 16) as usize
}
fn available(x: i32, z: i32) -> bool {
    (-1..=1).all(|dx| (-1..=1).all(|dz| loaded(x + dx, z + dz)))
}
#[derive(Clone)]
struct World {
    id: Vec<u8>,
    sky: Vec<u8>,
    block: Vec<u8>,
    height: Vec<i32>,
}
impl World {
    fn new() -> Self {
        let mut w = Self {
            id: vec![0; CELLS],
            sky: vec![15; CELLS],
            block: vec![0; CELLS],
            height: vec![0; SIDE * SIDE],
        };
        for x in -16..32 {
            for z in -16..32 {
                w.sky[i(x, 0, z)] = 0;
            }
        }
        w
    }
    fn get(&self, sky: bool, x: i32, y: i32, z: i32) -> u8 {
        if !loaded(x, z) {
            return 0;
        };
        let idx = i(x, y.clamp(0, 127), z);
        if sky { self.sky[idx] } else { self.block[idx] }
    }
    fn direct(&self, x: i32, y: i32, z: i32) -> bool {
        loaded(x, z) && y >= self.height[col(x, z)]
    }
    fn request(&self, q: &mut Queue, sky: bool, x: i32, y: i32, z: i32, mut expected: u8) {
        if !loaded(x, z) || !(0..128).contains(&y) {
            return;
        }
        if sky && self.direct(x, y, z) {
            expected = 15
        };
        if self.get(sky, x, y, z) != expected {
            q.enqueue(
                Region {
                    sky,
                    min: [x, y, z],
                    max: [x, y, z],
                },
                true,
            )
        }
    }
}
struct Case {
    name: String,
    queue: Queue,
    before: World,
    after: World,
    mode: String,
}
fn run(mut c: Case) {
    let start = Instant::now();
    let mut ops = 0;
    while let Some(r) = c.queue.pop() {
        ops += 1;
        assert!(ops <= 1_000_000, "limit");
        let [x0, y0, z0] = r.min;
        let [x1, y1, z1] = r.max;
        if (x1 - x0 + 1) * (y1 - y0 + 1) * (z1 - z0 + 1) > 32768 {
            continue;
        }
        for x in x0..=x1 {
            for z in z0..=z1 {
                if !available(x, z) {
                    continue;
                }
                for y in y0.max(0)..=y1.min(127) {
                    let idx = i(x, y, z);
                    let old = c.before.get(r.sky, x, y, z);
                    let opacity = if c.before.id[idx] == 0 { 1 } else { 15 };
                    let direct = r.sky && c.before.direct(x, y, z);
                    let mut value = if direct { 15 } else { 0 };
                    if opacity < 15 {
                        for (nx, ny, nz) in [
                            (x - 1, y, z),
                            (x + 1, y, z),
                            (x, y - 1, z),
                            (x, y + 1, z),
                            (x, y, z - 1),
                            (x, y, z + 1),
                        ] {
                            value =
                                value.max(c.before.get(r.sky, nx, ny, nz).saturating_sub(opacity));
                        }
                    }
                    if old == value {
                        continue;
                    }
                    if r.sky {
                        c.before.sky[idx] = value
                    } else {
                        c.before.block[idx] = value
                    };
                    let next = value.saturating_sub(1);
                    c.before.request(&mut c.queue, r.sky, x - 1, y, z, next);
                    c.before.request(&mut c.queue, r.sky, x, y - 1, z, next);
                    c.before.request(&mut c.queue, r.sky, x, y, z - 1, next);
                    if x + 1 >= x1 {
                        c.before.request(&mut c.queue, r.sky, x + 1, y, z, next)
                    }
                    if y + 1 >= y1 {
                        c.before.request(&mut c.queue, r.sky, x, y + 1, z, next)
                    }
                    if z + 1 >= z1 {
                        c.before.request(&mut c.queue, r.sky, x, y, z + 1, next)
                    }
                }
            }
        }
    }
    let mut skies = 0;
    let mut blocks = 0;
    let mut ids = 0;
    let mut first = 0;
    for x in -16..32 {
        for z in -16..32 {
            for y in 0..128 {
                let idx = i(x, y, z);
                if c.before.sky[idx] != c.after.sky[idx] {
                    skies += 1;
                    if first < 8 {
                        eprintln!(
                            "{} mismatch ({x},{y},{z}) native={} rust={}",
                            c.name, c.after.sky[idx], c.before.sky[idx]
                        );
                        first += 1;
                    }
                }
                blocks += usize::from(c.before.block[idx] != c.after.block[idx]);
                ids += usize::from(c.before.id[idx] != c.after.id[idx]);
            }
        }
    }
    println!(
        "phase={} sky_mismatches={skies} block_mismatches={blocks} id_mismatches={ids} operations={ops} elapsed_us={}",
        c.name,
        start.elapsed().as_micros()
    );
}
fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut case: Option<Case> = None;
    for line in text.lines() {
        let f: Vec<_> = line.split('\t').collect();
        match f[0] {
            "phase" => {
                if let Some(c) = case.take() {
                    run(c)
                }
                case = Some(Case {
                    name: f[1].into(),
                    queue: Queue::default(),
                    before: World::new(),
                    after: World::new(),
                    mode: String::new(),
                });
            }
            "queue" => {
                let c = case.as_mut().unwrap();
                let n = |i: usize| f[i].parse::<i32>().unwrap();
                c.queue.0.push(Region {
                    sky: f[1] == "s",
                    min: [n(2), n(3), n(4)],
                    max: [n(5), n(6), n(7)],
                });
            }
            "snapshot" => case.as_mut().unwrap().mode = f[2].into(),
            "state" => {
                let c = case.as_mut().unwrap();
                let w = if c.mode == "queued" {
                    &mut c.before
                } else {
                    &mut c.after
                };
                let n = |i: usize| f[i].parse::<i32>().unwrap();
                let idx = i(n(3), n(4), n(5));
                w.id[idx] = n(6) as u8;
                w.block[idx] = n(8) as u8;
                w.sky[idx] = n(9) as u8;
            }
            "height" => {
                let c = case.as_mut().unwrap();
                let w = if c.mode == "queued" {
                    &mut c.before
                } else {
                    &mut c.after
                };
                let n = |i: usize| f[i].parse::<i32>().unwrap();
                w.height[col(n(3), n(4))] = n(5);
            }
            _ => panic!("unexpected row {}", f[0]),
        }
    }
    if let Some(c) = case {
        run(c)
    }
}
