//! Bounded material-fixture diagnostic. Native queue, neighbor callbacks and general edits are not reproduced.
mod queue;
fn loaded(x: i32, z: i32) -> bool {
    (-16..32).contains(&x) && (-16..32).contains(&z)
}
fn available(x: i32, z: i32) -> bool {
    (-1..=1).all(|dx| (-1..=1).all(|dz| loaded(x + dx, z + dz)))
}

use queue::{Queue, Region};
use std::io::{self, Read};
use std::time::Instant;
const N: usize = 48 * 48 * 128;
fn i(x: i32, y: i32, z: i32) -> usize {
    (((x + 16) * 128 + y) * 48 + z + 16) as usize
}
fn col(x: i32, z: i32) -> usize {
    ((x + 16) * 48 + z + 16) as usize
}
#[derive(Clone)]
struct World {
    id: Vec<u8>,
    metadata: Vec<u8>,
    sky: Vec<u8>,
    block: Vec<u8>,
    height: Vec<i32>,
}
impl World {
    fn new(roof: bool) -> Self {
        let mut w = Self {
            id: vec![0; N],
            metadata: vec![0; N],
            sky: vec![15; N],
            block: vec![0; N],
            height: vec![0; 48 * 48],
        };
        if roof {
            for x in -16..32 {
                for z in -16..32 {
                    w.sky[i(x, 0, z)] = 0;
                }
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
            expected = 15;
        }
        if !sky {
            expected = expected.max(emission(self.id[i(x, y, z)]));
        }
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
fn opacity(id: u8) -> u8 {
    match id {
        0 => 0,
        18 => 1,
        8 | 9 => 3,
        _ => 15,
    }
}
fn emission(id: u8) -> u8 {
    if id == 89 { 15 } else { 0 }
}
struct Case {
    name: String,
    edit: [i32; 4],
    before: World,
    queued: World,
    settled: World,
    expected: Queue,
    mode: String,
}
fn push(q: &mut Queue, sky: bool, min: [i32; 3], max: [i32; 3]) {
    q.enqueue(Region { sky, min, max }, true)
}
fn experiment(mut c: Case, carried: &mut Option<World>) {
    if c.name.ends_with("/after-place") || c.name == "roof/close-hole" {
        *carried = None;
    }
    if let Some(previous) = carried.take() {
        c.before = previous;
    }
    let start = Instant::now();
    let [x, y, z, id] = c.edit;
    let mut q = Queue::default();
    let old = c.before.height[col(x, z)];
    let new_id = id as u8;
    assert!(
        matches!(new_id, 0 | 1 | 9 | 17 | 18 | 89),
        "only fixture materials supported"
    );
    let old_id = c.before.id[i(x, y, z)];
    c.before.id[i(x, y, z)] = new_id;
    if old_id == 17 && new_id == 0 {
        let marks = beta_core::log_leaf_mark::plan((x, y, z), true, |(bx, by, bz)| {
            if !loaded(bx, bz) || !(0..128).contains(&by) {
                return None;
            }
            let idx = i(bx, by, bz);
            Some((c.before.id[idx], c.before.metadata[idx]))
        })
        .expect("fully loaded fixture");
        for ((bx, by, bz), metadata) in marks {
            c.before.metadata[i(bx, by, bz)] = metadata;
        }
    }
    // Roof-only height scan and column sky rewrite from lm.g.
    let mut new_height = if opacity(new_id) != 0 && y >= old {
        y + 1
    } else if opacity(new_id) == 0 && y + 1 == old {
        y
    } else {
        old
    };
    while new_height > 0 && opacity(c.before.id[i(x, new_height - 1, z)]) == 0 {
        new_height -= 1;
    }
    if new_height != old {
        c.before.height[col(x, z)] = new_height;
        if new_height < old {
            for sy in new_height..old {
                c.before.sky[i(x, sy, z)] = 15;
            }
        } else {
            push(&mut q, true, [x, old, z], [x, new_height, z]);
            for sy in old..new_height {
                c.before.sky[i(x, sy, z)] = 0;
            }
        }
        let mut light = 15_u8;
        let mut sy = new_height;
        while sy > 0 && light > 0 {
            sy -= 1;
            let opacity = opacity(c.before.id[i(x, sy, z)]).max(1);
            light = light.saturating_sub(opacity);
            c.before.sky[i(x, sy, z)] = light;
        }
        while sy > 0 && opacity(c.before.id[i(x, sy - 1, z)]) == 0 {
            sy -= 1;
        }
        if sy != new_height {
            push(&mut q, true, [x - 1, sy, z - 1], [x + 1, new_height, z + 1]);
        }
    }
    push(&mut q, true, [x, y, z], [x, y, z]);
    push(&mut q, false, [x, y, z], [x, y, z]);
    for (nx, nz) in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
        let neighbor = c.before.height[col(nx, nz)];
        if neighbor != new_height {
            push(
                &mut q,
                true,
                [nx, neighbor.min(new_height), nz],
                [nx, neighbor.max(new_height), nz],
            );
        }
    }
    push(&mut q, true, [x - 1, y - 1, z - 1], [x + 1, y + 1, z + 1]);
    let queue_ok = "unverified";
    let edit_us = start.elapsed().as_micros();
    let mut ops = 0;
    while let Some(r) = q.pop() {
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
                    let attenuation = opacity(c.before.id[idx]).max(1);
                    let direct = r.sky && c.before.direct(x, y, z);
                    let mut value = if direct {
                        15
                    } else if r.sky {
                        0
                    } else {
                        emission(c.before.id[idx])
                    };
                    if attenuation < 15 || value != 0 {
                        for (nx, ny, nz) in [
                            (x - 1, y, z),
                            (x + 1, y, z),
                            (x, y - 1, z),
                            (x, y + 1, z),
                            (x, y, z - 1),
                            (x, y, z + 1),
                        ] {
                            value = value
                                .max(c.before.get(r.sky, nx, ny, nz).saturating_sub(attenuation));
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
                    c.before.request(&mut q, r.sky, x - 1, y, z, next);
                    c.before.request(&mut q, r.sky, x, y - 1, z, next);
                    c.before.request(&mut q, r.sky, x, y, z - 1, next);
                    if x + 1 >= x1 {
                        c.before.request(&mut q, r.sky, x + 1, y, z, next)
                    }
                    if y + 1 >= y1 {
                        c.before.request(&mut q, r.sky, x, y + 1, z, next)
                    }
                    if z + 1 >= z1 {
                        c.before.request(&mut q, r.sky, x, y, z + 1, next)
                    }
                }
            }
        }
    }
    let propagate_us = start.elapsed().as_micros() - edit_us;
    let mut sky = 0;
    let mut block = 0;
    let mut ids = 0;
    let mut meta = 0;
    for k in 0..N {
        sky += usize::from(c.before.sky[k] != c.settled.sky[k]);
        block += usize::from(c.before.block[k] != c.settled.block[k]);
        ids += usize::from(c.before.id[k] != c.settled.id[k]);
        meta += usize::from(c.before.metadata[k] != c.settled.metadata[k]);
    }
    let heights = c
        .before
        .height
        .iter()
        .zip(&c.settled.height)
        .filter(|(a, b)| a != b)
        .count();
    println!(
        "phase={} sky_mismatches={sky} block_mismatches={block} id_mismatches={ids} metadata_mismatches={meta} height_mismatches={heights} queue_match={queue_ok} operations={ops} edit_us={edit_us} propagate_us={propagate_us}",
        c.name
    );
    *carried = Some(c.before);
}
fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut c: Option<Case> = None;
    let mut carried: Option<World> = None;
    for line in text.lines() {
        let f: Vec<_> = line.split('\t').collect();
        match f[0] {
            "phase" => {
                if let Some(c) = c.take() {
                    experiment(c, &mut carried)
                }
                c = Some(Case {
                    name: f[1].into(),
                    edit: [0; 4],
                    before: World::new(f[1].starts_with("roof/")),
                    queued: World::new(f[1].starts_with("roof/")),
                    settled: World::new(f[1].starts_with("roof/")),
                    expected: Queue::default(),
                    mode: String::new(),
                });
            }
            "edit" => {
                let c = c.as_mut().unwrap();
                for i in 0..4 {
                    c.edit[i] = f[i + 1].parse().unwrap();
                }
            }
            "queue" => {
                let c = c.as_mut().unwrap();
                let n = |i: usize| f[i].parse::<i32>().unwrap();
                c.expected.0.push(Region {
                    sky: f[1] == "s",
                    min: [n(2), n(3), n(4)],
                    max: [n(5), n(6), n(7)],
                });
            }
            "snapshot" => c.as_mut().unwrap().mode = f[2].into(),
            "state" => {
                let c = c.as_mut().unwrap();
                let w = match c.mode.as_str() {
                    "before" => &mut c.before,
                    "queued" => &mut c.queued,
                    "settled" => &mut c.settled,
                    _ => panic!("bad phase"),
                };
                let n = |i: usize| f[i].parse::<i32>().unwrap();
                let k = i(n(3), n(4), n(5));
                w.id[k] = n(6) as u8;
                w.metadata[k] = n(7) as u8;
                w.block[k] = n(8) as u8;
                w.sky[k] = n(9) as u8;
            }
            "height" => {
                let c = c.as_mut().unwrap();
                let w = match c.mode.as_str() {
                    "before" => &mut c.before,
                    "queued" => &mut c.queued,
                    "settled" => &mut c.settled,
                    _ => panic!("bad phase"),
                };
                let n = |i: usize| f[i].parse::<i32>().unwrap();
                w.height[col(n(3), n(4))] = n(5);
            }
            _ => panic!("unexpected"),
        }
    }
    if let Some(c) = c {
        experiment(c, &mut carried)
    }
}
