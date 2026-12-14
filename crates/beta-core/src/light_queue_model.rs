//! Native light-region merge queue shared by the relight engine and its
//! fixture tests.
//!
//! This models `fd.C`/`st`: `fd.a(eb, bounds, merge)` merges a submitted
//! region into one of the five most recent same-type regions when
//! `st.a(IIIIII)` accepts it, and `fd.j()` removes regions from the end
//! (LIFO), 499 per call. World availability, recursion limits and light
//! propagation live in the relight engine.

/// Inclusive light region queued by `fd.a`, matching `st`'s six bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    /// Sky-light region (`eb.a`) when true, block-light (`eb.b`) otherwise.
    pub sky: bool,
    pub min: [i32; 3],
    pub max: [i32; 3],
}

impl Region {
    #[must_use]
    pub fn new(sky: bool, min: [i32; 3], max: [i32; 3]) -> Self {
        Self { sky, min, max }
    }

    /// `st.a(IIIIII)`: tries to absorb `other` into this region.
    ///
    /// A contained region is accepted without changing the bounds. Otherwise
    /// the union must stay within one cell per axis and grow the difference
    /// volume by at most two. Coordinates and volumes use Java `int`
    /// arithmetic, including wrapping overflow.
    pub fn merge(&mut self, other: Self) -> bool {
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

/// `fd.C`: the pending region list. New regions are appended and processed
/// from the end, so the native order is LIFO.
#[derive(Clone, Debug, Default)]
pub struct Queue(Vec<Region>);

impl Queue {
    /// Appends `region`, first offering it to the five most recent same-type
    /// entries when `merge` is set (native `fd.a`). Returns true when the
    /// region was pushed instead of merged.
    pub fn enqueue(&mut self, region: Region, merge: bool) -> bool {
        if merge {
            for old in self.0.iter_mut().rev().take(5) {
                if old.sky == region.sky && old.merge(region) {
                    return false;
                }
            }
        }
        self.0.push(region);
        true
    }

    /// `fd.j()`: removes the most recently queued region.
    pub fn pop(&mut self) -> Option<Region> {
        self.0.pop()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[cfg(test)]
    #[must_use]
    pub fn as_slice(&self) -> &[Region] {
        &self.0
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
                "add" => {
                    queue.enqueue(r, fields[8] == "1");
                }
                "pop" => assert_eq!(queue.pop(), Some(r), "line {}", index + 1),
                _ => panic!("invalid fixture"),
            }
            let state = queue
                .as_slice()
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

    #[test]
    fn merge_accepts_containment_and_small_growth_only() {
        let mut region = Region::new(true, [8, 64, 8], [8, 64, 8]);
        assert!(region.merge(Region::new(true, [8, 64, 8], [8, 64, 8])));
        assert_eq!(region, Region::new(true, [8, 64, 8], [8, 64, 8]));
        // Each accepted step grows the difference volume by at most two:
        // 0 -> 0 -> 0 -> 1 -> 2 -> 4 (rejected).
        assert!(region.merge(Region::new(true, [7, 64, 8], [8, 64, 8])));
        assert!(region.merge(Region::new(true, [7, 63, 8], [8, 64, 8])));
        assert!(region.merge(Region::new(true, [7, 63, 7], [8, 64, 8])));
        assert_eq!(region, Region::new(true, [7, 63, 7], [8, 64, 8]));
        assert!(region.merge(Region::new(true, [6, 63, 7], [8, 64, 8])));
        assert!(region.merge(Region::new(true, [6, 62, 7], [8, 64, 8])));
        assert!(!region.merge(Region::new(true, [5, 61, 6], [8, 64, 8])));
        // Outside the one-cell expansion is rejected before the volume rule.
        assert!(!region.merge(Region::new(true, [4, 62, 7], [8, 64, 8])));
    }

    #[test]
    fn merge_uses_wrapping_java_int_arithmetic() {
        let mut region = Region::new(false, [i32::MAX, 0, 0], [i32::MAX, 0, 0]);
        // The expanded upper bound is i32::MAX.wrapping_add(1) == i32::MIN,
        // so a region ending at the minimum passes the Java bound test and its
        // wrapped difference volume stays zero.
        assert!(region.merge(Region::new(false, [i32::MAX, 0, 0], [i32::MIN, 0, 0])));
        assert_eq!(
            region,
            Region::new(false, [i32::MAX, 0, 0], [i32::MAX, 0, 0])
        );
        // Without wrapping the minimum would be outside the expanded bound.
        assert!(!region.merge(Region::new(false, [i32::MIN, 0, 0], [i32::MIN, 0, 0])));
    }

    #[test]
    fn enqueue_merges_only_the_five_most_recent_same_type_regions() {
        let mut queue = Queue::default();
        for index in 0..6 {
            let at = index * 10;
            assert!(queue.enqueue(Region::new(false, [at, 0, 0], [at, 0, 0]), true));
        }
        // The oldest block region is now sixth from the end and is no longer
        // offered the merge.
        assert!(queue.enqueue(Region::new(false, [0, 0, 0], [0, 0, 0]), true));
        assert_eq!(queue.len(), 7);
        // The most recent one still is.
        assert!(!queue.enqueue(Region::new(false, [50, 0, 0], [50, 0, 0]), true));
        assert_eq!(queue.len(), 7);
        assert_eq!(queue.pop(), Some(Region::new(false, [0, 0, 0], [0, 0, 0])));
    }
}
