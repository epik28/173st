//! Native grass decay and one-candidate spread on a random block tick.
use crate::java_random::JavaRandom;

pub trait GrassWorld {
    type Error;
    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error>;
    fn light(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error>;
    fn opacity(&self, block: u8) -> u8;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrassEdit {
    pub position: (i32, i32, i32),
    pub block: u8,
}

/// Returns a proposed edit in native order, leaving world mutation to caller.
/// RNG may advance before a failed world read; callers needing atomic retry
/// should snapshot `rng` first and restore it if this function returns an error.
pub fn tick<W: GrassWorld>(
    world: &W,
    pos: (i32, i32, i32),
    rng: &mut JavaRandom,
) -> Result<Option<GrassEdit>, W::Error> {
    let (x, y, z) = pos;
    let above_y = y.wrapping_add(1);
    let light = world.light(x, above_y, z)?;
    if light < 4 && world.opacity(world.block(x, above_y, z)?) > 2 {
        return Ok(
            (rng.next_int_bound(4).expect("positive bound") == 0).then_some(GrassEdit {
                position: pos,
                block: 3,
            }),
        );
    }
    if light < 9 {
        return Ok(None);
    }
    let tx = x.wrapping_add(rng.next_int_bound(3).expect("positive bound") - 1);
    let ty = y.wrapping_add(rng.next_int_bound(5).expect("positive bound") - 3);
    let tz = z.wrapping_add(rng.next_int_bound(3).expect("positive bound") - 1);
    let top_y = ty.wrapping_add(1);
    let top = world.block(tx, top_y, tz)?;
    if world.block(tx, ty, tz)? == 3 && world.light(tx, top_y, tz)? >= 4 && world.opacity(top) <= 2
    {
        Ok(Some(GrassEdit {
            position: (tx, ty, tz),
            block: 2,
        }))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    struct World {
        blocks: HashMap<(i32, i32, i32), u8>,
        source_light: u8,
        target_light: u8,
    }
    impl GrassWorld for World {
        type Error = ();
        fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, ()> {
            Ok(*self.blocks.get(&(x, y, z)).unwrap_or(&0))
        }
        fn light(&self, x: i32, y: i32, z: i32) -> Result<u8, ()> {
            Ok(if (x, y, z) == (0, 11, 0) {
                self.source_light
            } else {
                self.target_light
            })
        }
        fn opacity(&self, block: u8) -> u8 {
            if block == 1 {
                255
            } else if block == 2 || block == 3 {
                255
            } else {
                0
            }
        }
    }
    #[test]
    fn native_grass_tick_edits_and_random_state() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/grass_tick/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<i32> = row.split('\t').map(|v| v.parse().unwrap()).collect();
            let target = (f[6], f[7], f[8]);
            let mut blocks = HashMap::from([((0, 10, 0), 2), ((0, 11, 0), f[3] as u8)]);
            blocks.insert(target, f[4] as u8);
            blocks.insert((target.0, target.1 + 1, target.2), f[5] as u8);
            let world = World {
                blocks,
                source_light: f[1] as u8,
                target_light: f[2] as u8,
            };
            let mut rng = JavaRandom::new(f[0] as i64);
            let actual = tick(&world, (0, 10, 0), &mut rng).unwrap();
            let expected = (f[9] != 0).then_some(GrassEdit {
                position: (f[10], f[11], f[12]),
                block: f[9] as u8,
            });
            assert_eq!(actual, expected, "{row}");
            assert_eq!(rng.next_int(), f[13], "{row}");
            count += 1;
        }
        assert_eq!(count, 864);
    }
}
