mod items {
    pub use beta_core::items::*;
}
#[path = "../src/chest_transfer.rs"]
mod chest_transfer;
use chest_transfer::ChestContainer;
use items::ItemStack;
fn s(id: u16, count: u8, damage: u16) -> Option<ItemStack> {
    Some(ItemStack::new(id, count, damage).unwrap())
}
fn show(v: Option<ItemStack>) -> String {
    v.map(|x| format!("{}:{}:{}", x.id(), x.count(), x.damage()))
        .unwrap_or_else(|| "-".into())
}
fn main() {
    for (case, name) in [
        "chest_empty",
        "player_empty",
        "chest_merge",
        "player_merge",
        "player_full",
        "tool",
        "wool_variant",
        "log_variant",
    ]
    .iter()
    .enumerate()
    {
        let mut c = ChestContainer::default();
        let source = match case {
            0 => {
                c.chest[0] = s(1, 20, 0);
                0
            }
            1 => {
                c.player[0] = s(1, 20, 0);
                54
            }
            2 => {
                c.chest[0] = s(1, 20, 0);
                c.player[8] = s(1, 60, 0);
                0
            }
            3 => {
                c.player[0] = s(1, 20, 0);
                c.chest[0] = s(1, 60, 0);
                54
            }
            4 => {
                c.chest[0] = s(1, 20, 0);
                c.player.fill(s(3, 64, 0));
                0
            }
            5 => {
                c.chest[0] = s(267, 1, 0);
                0
            }
            6 => {
                c.chest[0] = s(35, 2, 1);
                c.player[8] = s(35, 2, 2);
                0
            }
            7 => {
                c.player[0] = s(17, 3, 1);
                c.chest[0] = s(17, 2, 2);
                54
            }
            _ => unreachable!(),
        };
        c.shift_click(source);
        println!(
            "{}\t{}\t{}",
            name,
            c.chest.into_iter().map(show).collect::<Vec<_>>().join(","),
            c.player.into_iter().map(show).collect::<Vec<_>>().join(",")
        );
    }
}
