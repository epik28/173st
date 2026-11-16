//! Experimental model of the native light-region merge queue. Test-only: this
//! does not implement world availability, fd recursion limits or propagation.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub sky: bool,
    pub min: [i32; 3],
    pub max: [i32; 3],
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
pub struct Queue(pub Vec<Region>);
impl Queue {
    pub fn enqueue(&mut self, region: Region, merge: bool) {
        if merge {
            for old in self.0.iter_mut().rev().take(5) {
                if old.sky == region.sky && old.merge(region) {
                    return;
                }
            }
        }
        self.0.push(region);
    }
    pub fn pop(&mut self) -> Option<Region> {
        self.0.pop()
    }
}
