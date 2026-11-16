//! Isolated experiment: native st propagation for the artificial two-chunk
//! all-air sparse fixture. Not called by the game or generalized to block edits.
mod queue;
use queue::{Queue, Region};
use sha2::{Digest, Sha256};
use std::time::Instant;

fn loaded(x: i32, z: i32) -> bool {
    (-16..16).contains(&x) && (0..16).contains(&z)
}
fn available(x: i32, z: i32) -> bool {
    (-1..=1).all(|dx| (-1..=1).all(|dz| loaded(x + dx, z + dz)))
}
fn index(x: i32, y: i32, z: i32) -> usize {
    (((x + 16) * 128 + y) * 16 + z) as usize
}
fn enqueue(q: &mut Queue, x: i32, y: i32, z: i32) {
    if loaded(x, z) && (0..128).contains(&y) {
        q.enqueue(
            Region {
                sky: true,
                min: [x, y, z],
                max: [x, y, z],
            },
            true,
        );
    }
}
fn main() {
    let start = Instant::now();
    let mut sky = vec![0_u8; 65536];
    let mut q = Queue::default();
    q.enqueue(
        Region {
            sky: true,
            min: [-3, 0, 4],
            max: [-1, 127, 6],
        },
        true,
    );
    let mut operations = 0;
    while let Some(region) = q.pop() {
        operations += 1;
        assert!(operations <= 1_000_000, "operation limit");
        let [x0, y0, z0] = region.min;
        let [x1, y1, z1] = region.max;
        assert!((x1 - x0 + 1) * (y1 - y0 + 1) * (z1 - z0 + 1) <= 32768);
        for x in x0..=x1 {
            for z in z0..=z1 {
                if !available(x, z) {
                    continue;
                }
                for y in y0.max(0)..=y1.min(127) {
                    let idx = index(x, y, z);
                    if sky[idx] == 15 {
                        continue;
                    }
                    sky[idx] = 15;
                    // fd.a(eb, x,y,z, level) promotes direct sky to 15 before
                    // comparing, and ignores unloaded and out-of-height coordinates.
                    let mut schedule = |nx, ny, nz| {
                        if loaded(nx, nz) && (0..128).contains(&ny) && sky[index(nx, ny, nz)] != 15
                        {
                            enqueue(&mut q, nx, ny, nz);
                        }
                    };
                    schedule(x - 1, y, z);
                    schedule(x, y - 1, z);
                    schedule(x, y, z - 1);
                    if x + 1 >= x1 {
                        schedule(x + 1, y, z);
                    }
                    if y + 1 >= y1 {
                        schedule(x, y + 1, z);
                    }
                    if z + 1 >= z1 {
                        schedule(x, y, z + 1);
                    }
                }
            }
        }
    }
    let hash = format!("{:x}", Sha256::digest(&sky));
    let neg = sky[..32768].iter().filter(|&&n| n != 0).count();
    let pos = sky[32768..].iter().filter(|&&n| n != 0).count();
    println!(
        "sky_sha256={hash} negative_nonzero={neg} nonnegative_nonzero={pos} operations={operations} elapsed_us={}",
        start.elapsed().as_micros()
    );
    let expected = "23a86a48e9413e0293566a449dccec287cf82e5c05898057b6de2473e6f39e21";
    if hash != expected {
        std::process::exit(1);
    }
}
