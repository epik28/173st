//! Native birch generator (`k.a`) over a supplied, stable in-memory world.
//!
//! This does not choose a tree type or schedule growth. The caller must ensure
//! the entire queried area is loaded and apply the same notification semantics
//! as the original world writes. The trait exposes separate dirt and metadata
//! writes because the original uses distinct world methods for them.
use crate::java_random::JavaRandom;

pub trait BirchWorld {
    fn block_id(&self, x: i32, y: i32, z: i32) -> u8;
    fn is_opaque_cube(&self, id: u8) -> bool;
    fn set_dirt(&mut self, x: i32, y: i32, z: i32);
    fn set_block_with_metadata(&mut self, x: i32, y: i32, z: i32, id: u8, metadata: u8);
}

/// Generate a birch tree with the native order of block writes and RNG draws.
///
/// World access must be complete and stable throughout the call, and writes
/// must be applied immediately. `true` means the native generator accepted the
/// site, not that callbacks, chunk persistence or lighting have been handled.
/// Coordinates outside the safe representable neighborhood are rejected.
pub fn generate(world: &mut impl BirchWorld, rng: &mut JavaRandom, x: i32, y: i32, z: i32) -> bool {
    let height = 5 + rng.next_int_bound(3).expect("positive bound");
    if !(1..=127).contains(&y)
        || x.checked_sub(2).is_none()
        || x.checked_add(2).is_none()
        || z.checked_sub(2).is_none()
        || z.checked_add(2).is_none()
        || y + height + 1 > 128
    {
        return false;
    }
    for yy in y..=y + 1 + height {
        let radius = if yy == y {
            0
        } else if yy >= y + height - 1 {
            2
        } else {
            1
        };
        for xx in x - radius..=x + radius {
            for zz in z - radius..=z + radius {
                let id = world.block_id(xx, yy, zz);
                if id != 0 && id != 18 {
                    return false;
                }
            }
        }
    }
    let soil = world.block_id(x, y - 1, z);
    if (soil != 2 && soil != 3) || y >= 128 - height - 1 {
        return false;
    }
    world.set_dirt(x, y - 1, z);
    for yy in y + height - 3..=y + height {
        let offset = yy - (y + height);
        // Rust and Java integer division both truncate toward zero.
        let radius = 1 - offset / 2;
        for xx in x - radius..=x + radius {
            for zz in z - radius..=z + radius {
                let dx = xx - x;
                let dz = zz - z;
                if dx.abs() == radius
                    && dz.abs() == radius
                    && (rng.next_int_bound(2).expect("positive bound") == 0 || offset == 0)
                {
                    continue;
                }
                let id = world.block_id(xx, yy, zz);
                if !world.is_opaque_cube(id) {
                    world.set_block_with_metadata(xx, yy, zz, 18, 2);
                }
            }
        }
    }
    for dy in 0..height {
        let id = world.block_id(x, y + dy, z);
        if id == 0 || id == 18 {
            world.set_block_with_metadata(x, y + dy, z, 17, 2);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct World {
        blocks: HashMap<(i32, i32, i32), u8>,
        writes: Vec<String>,
        y: i32,
        scene: i32,
    }
    impl BirchWorld for World {
        fn block_id(&self, x: i32, y: i32, z: i32) -> u8 {
            if let Some(id) = self.blocks.get(&(x, y, z)) {
                return *id;
            }
            if (x, y, z) == (0, self.y - 1, 0) {
                return if self.scene == 3 { 1 } else { 2 };
            }
            if (x, y, z) == (1, self.y + 3, 0) {
                return match self.scene {
                    1 => 1,
                    2 => 18,
                    _ => 0,
                };
            }
            0
        }
        fn is_opaque_cube(&self, id: u8) -> bool {
            id != 0
        }
        fn set_dirt(&mut self, x: i32, y: i32, z: i32) {
            self.set_block_with_metadata(x, y, z, 3, 0);
        }
        fn set_block_with_metadata(&mut self, x: i32, y: i32, z: i32, id: u8, metadata: u8) {
            self.blocks.insert((x, y, z), id);
            self.writes.push(format!("{x},{y},{z},{id},{metadata}"));
        }
    }

    #[test]
    fn birch_writes_and_random_state_match_original() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/birch_generator/native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = row.split('\t').collect();
            let seed = fields[0].parse().unwrap();
            let y = fields[1].parse().unwrap();
            let scene = fields[2].parse().unwrap();
            let mut world = World {
                blocks: HashMap::new(),
                writes: Vec::new(),
                y,
                scene,
            };
            let mut rng = JavaRandom::new(seed);
            assert_eq!(
                generate(&mut world, &mut rng, 0, y, 0),
                fields[3] == "1",
                "seed={seed} y={y} scene={scene}"
            );
            assert_eq!(
                rng.next_long(),
                fields[4].parse().unwrap(),
                "seed={seed} y={y} scene={scene}"
            );
            assert_eq!(
                world.writes.join(";"),
                fields[5],
                "seed={seed} y={y} scene={scene}"
            );
            count += 1;
        }
        assert_eq!(count, 384);
    }
}
