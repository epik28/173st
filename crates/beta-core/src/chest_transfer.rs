//! In-memory shift-transfer between a native single chest and main inventory.
//! Container slots 0..27 are chest, 27..54 player 9..36, 54..63 hotbar.
//! No GUI, outside clicks, NBT extensions, double chests or persistence.
use crate::items::ItemStack;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChestContainer {
    pub chest: [Option<ItemStack>; 27],
    pub player: [Option<ItemStack>; 36],
}
impl Default for ChestContainer {
    fn default() -> Self {
        Self {
            chest: [None; 27],
            player: [None; 36],
        }
    }
}
impl ChestContainer {
    fn get(&self, index: usize) -> Option<ItemStack> {
        match index {
            0..27 => self.chest[index],
            27..54 => self.player[index - 18],
            54..63 => self.player[index - 54],
            _ => None,
        }
    }
    fn set(&mut self, index: usize, value: Option<ItemStack>) {
        match index {
            0..27 => self.chest[index] = value,
            27..54 => self.player[index - 18] = value,
            54..63 => self.player[index - 54] = value,
            _ => unreachable!(),
        }
    }
    /// Returns false for an invalid/empty source or when no item moved.
    pub fn shift_click(&mut self, index: usize) -> bool {
        if index >= 63 {
            return false;
        }
        let Some(item) = self.get(index) else {
            return false;
        };
        let mut count = item.count();
        let mut targets: Vec<usize> = if index < 27 {
            (27..63).rev().collect()
        } else {
            (0..27).collect()
        };
        if item.max_stack() > 1 {
            for &i in &targets {
                if count == 0 {
                    break;
                }
                if let Some(to) = self.get(i)
                    && to.id() == item.id()
                    && to.damage() == item.damage()
                {
                    let moved = count.min(to.max_stack() - to.count());
                    if moved > 0 {
                        count -= moved;
                        self.set(
                            i,
                            Some(
                                ItemStack::new(to.id(), to.count() + moved, to.damage())
                                    .expect("within stack limit"),
                            ),
                        )
                    }
                }
            }
        }
        if count > 0
            && let Some(i) = targets.drain(..).find(|&i| self.get(i).is_none())
        {
            self.set(
                i,
                Some(ItemStack::new(item.id(), count, item.damage()).expect("within stack limit")),
            );
            count = 0
        }
        if count == item.count() {
            return false;
        }
        self.set(
            index,
            if count == 0 {
                None
            } else {
                Some(ItemStack::new(item.id(), count, item.damage()).expect("within stack limit"))
            },
        );
        true
    }
}
