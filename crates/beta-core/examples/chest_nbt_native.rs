mod items {
    pub use beta_core::items::*;
}
mod nbt {
    pub use beta_core::nbt::*;
}
#[path = "../src/chest_nbt.rs"]
mod chest_nbt;
use beta_core::{
    items::ItemStack,
    nbt::{self as nbt2, Limits},
};
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let input = std::fs::read(&args[1]).unwrap();
    let (root, n) = nbt2::read_named(&input, Limits::default()).unwrap();
    assert_eq!(n, input.len());
    let mut chest = chest_nbt::read(&root.value).unwrap();
    assert_eq!(chest.pos, [12, 64, -3]);
    assert_eq!(chest.slots[0].unwrap().count(), 5);
    chest.slots[0] = Some(ItemStack::new(1, 7, 0).unwrap());
    chest.slots[13] = Some(ItemStack::new(35, 3, 14).unwrap());
    let updated = chest_nbt::with_items(&root.value, &chest).unwrap();
    let mut root = root;
    root.value = updated;
    std::fs::write(
        &args[2],
        nbt2::write_named(&root, Limits::default()).unwrap(),
    )
    .unwrap();
}
