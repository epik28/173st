//! Roof-only native edit/queue experiment from independent native prestate.
mod queue;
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
    sky: Vec<u8>,
    block: Vec<u8>,
    height: Vec<i32>,
}
impl World {
    fn new() -> Self {
        let mut w = Self {
            id: vec![0; N],
            sky: vec![15; N],
            block: vec![0; N],
            height: vec![0; 48 * 48],
        };
        for x in -16..32 {
            for z in -16..32 {
                w.sky[i(x, 0, z)] = 0;
            }
        }
        w
    }
}
struct Case {
    name: String,
    before: World,
    queued: World,
    expected: Queue,
    mode: String,
}
fn push(q: &mut Queue, sky: bool, min: [i32; 3], max: [i32; 3]) {
    q.enqueue(Region { sky, min, max }, true)
}
fn experiment(mut c: Case) {
    let start = Instant::now();
    let x = 8;
    let y = 65;
    let z = 8;
    let mut q = Queue::default();
    let old = c.before.height[col(x, z)];
    let new_id = if c.name == "close-hole" { 1 } else { 0 };
    c.before.id[i(x, y, z)] = new_id;
    // Roof-only height scan and column sky rewrite from lm.g.
    let mut new_height = if new_id != 0 && y >= old {
        y + 1
    } else if new_id == 0 && y + 1 == old {
        y
    } else {
        old
    };
    while new_height > 0 && c.before.id[i(x, new_height - 1, z)] == 0 {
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
            let opacity = if c.before.id[i(x, sy, z)] == 0 { 1 } else { 15 };
            light = light.saturating_sub(opacity);
            c.before.sky[i(x, sy, z)] = light;
        }
        while sy > 0 && c.before.id[i(x, sy - 1, z)] == 0 {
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
    let mut sky = 0;
    let mut block = 0;
    let mut ids = 0;
    for k in 0..N {
        sky += usize::from(c.before.sky[k] != c.queued.sky[k]);
        block += usize::from(c.before.block[k] != c.queued.block[k]);
        ids += usize::from(c.before.id[k] != c.queued.id[k]);
    }
    let heights = c
        .before
        .height
        .iter()
        .zip(&c.queued.height)
        .filter(|(a, b)| a != b)
        .count();
    let queue_ok = q.0 == c.expected.0;
    println!(
        "phase={} sky_mismatches={sky} block_mismatches={block} id_mismatches={ids} height_mismatches={heights} queue_match={queue_ok} elapsed_us={}",
        c.name,
        start.elapsed().as_micros()
    );
    if !queue_ok {
        eprintln!("actual={:?} native={:?}", q.0, c.expected.0);
    }
}
fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut c: Option<Case> = None;
    for line in text.lines() {
        let f: Vec<_> = line.split('\t').collect();
        match f[0] {
            "phase" => {
                if let Some(c) = c.take() {
                    experiment(c)
                }
                c = Some(Case {
                    name: f[1].into(),
                    before: World::new(),
                    queued: World::new(),
                    expected: Queue::default(),
                    mode: String::new(),
                });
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
                if c.mode == "settled" {
                    continue;
                }
                let w = if c.mode == "before" {
                    &mut c.before
                } else {
                    &mut c.queued
                };
                let n = |i: usize| f[i].parse::<i32>().unwrap();
                let k = i(n(3), n(4), n(5));
                w.id[k] = n(6) as u8;
                w.block[k] = n(8) as u8;
                w.sky[k] = n(9) as u8;
            }
            "height" => {
                let c = c.as_mut().unwrap();
                if c.mode == "settled" {
                    continue;
                }
                let w = if c.mode == "before" {
                    &mut c.before
                } else {
                    &mut c.queued
                };
                let n = |i: usize| f[i].parse::<i32>().unwrap();
                w.height[col(n(3), n(4))] = n(5);
            }
            _ => panic!("unexpected"),
        }
    }
    if let Some(c) = c {
        experiment(c)
    }
}
