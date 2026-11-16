//! Experimental model of the native light-region merge queue. Test-only: this
//! does not implement world availability, fd recursion limits or propagation.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Region {
    sky: bool,
    min: [i32; 3],
    max: [i32; 3],
}

impl Region {
    // st.a uses Java int arithmetic, including overflow, and its volume is
    // based on coordinate differences, not inclusive cell counts.
    fn merge(&mut self, other: Self) -> bool {
        if (0..3).all(|i| other.min[i] >= self.min[i] && other.max[i] <= self.max[i]) {
            return true;
        }
        if !(0..3).all(|i| {
            other.min[i] >= self.min[i].wrapping_sub(1)
                && other.max[i] <= self.max[i].wrapping_add(1)
        }) {
            return false;
        }
        let old = self.max.map_with(self.min, i32::wrapping_sub);
        let min = std::array::from_fn(|i| self.min[i].min(other.min[i]));
        let max = std::array::from_fn(|i| self.max[i].max(other.max[i]));
        let expanded = max.map_with(min, i32::wrapping_sub);
        let volume = |v: [i32; 3]| v[0].wrapping_mul(v[1]).wrapping_mul(v[2]);
        if volume(expanded).wrapping_sub(volume(old)) > 2 {
            return false;
        }
        self.min = min;
        self.max = max;
        true
    }
}

// map_with is spelt out to work on the workspace's minimum Rust version.
trait MapWith {
    fn map_with(self, rhs: Self, f: fn(i32, i32) -> i32) -> Self;
}
impl MapWith for [i32; 3] {
    fn map_with(self, rhs: Self, f: fn(i32, i32) -> i32) -> Self {
        std::array::from_fn(|i| f(self[i], rhs[i]))
    }
}

#[derive(Default)]
struct Queue(Vec<Region>);
impl Queue {
    fn enqueue(&mut self, region: Region, merge: bool) {
        if merge {
            for old in self.0.iter_mut().rev().take(5) {
                if old.sky == region.sky && old.merge(region) {
                    return;
                }
            }
        }
        self.0.push(region);
    }
    fn pop(&mut self) -> Option<Region> {
        self.0.pop()
    }
}

#[cfg(test)]
mod tests {
    use super::{Queue, Region};
    use sha2::{Digest, Sha256};

    #[test]
    fn native_enqueue_and_lifo_sequence() {
        let fixture = include_str!("../../../tests/fixtures/light_queue_model/native.tsv");
        let mut queue = Queue::default();
        for (index, line) in fixture.lines().enumerate() {
            let fields: Vec<_> = line.split('\t').collect();
            assert_eq!(fields.len(), 10, "line {}", index + 1);
            let number = |n: usize| fields[n].parse::<i32>().unwrap();
            let r = Region {
                sky: fields[1] == "s",
                min: [number(2), number(3), number(4)],
                max: [number(5), number(6), number(7)],
            };
            match fields[0] {
                "add" => queue.enqueue(r, fields[8] == "1"),
                "pop" => assert_eq!(queue.pop(), Some(r), "line {}", index + 1),
                _ => panic!("invalid fixture"),
            }
            let state = queue
                .0
                .iter()
                .map(|v| {
                    format!(
                        "{},{},{},{},{},{},{}",
                        if v.sky { "s" } else { "b" },
                        v.min[0],
                        v.min[1],
                        v.min[2],
                        v.max[0],
                        v.max[1],
                        v.max[2]
                    )
                })
                .collect::<Vec<_>>()
                .join("|");
            assert_eq!(
                format!("{:x}", Sha256::digest(state.as_bytes())),
                fields[9],
                "line {}",
                index + 1
            );
        }
    }
}
