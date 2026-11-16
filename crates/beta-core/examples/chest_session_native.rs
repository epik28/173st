mod items {
    pub use beta_core::items::*;
}
#[path = "../src/chest_session.rs"]
mod chest_session;
use chest_session::ChestSession;
use items::{Inventory, ItemStack};
fn s(id: u16, count: u8, damage: u16) -> Option<ItemStack> {
    Some(ItemStack::new(id, count, damage).unwrap())
}
fn show(v: Option<ItemStack>) -> String {
    v.map(|x| format!("{}:{}:{}", x.id(), x.count(), x.damage()))
        .unwrap_or_else(|| "-".into())
}
fn main() {
    for (case, name) in [
        "left_move",
        "right_split",
        "merge",
        "left_swap",
        "right_swap",
        "full_stack",
        "wool_swap",
        "tool_move",
    ]
    .iter()
    .enumerate()
    {
        let mut c = ChestSession::default();
        let mut p = Inventory::new();
        let ops: Vec<(usize, bool)> = match case {
            0 => {
                c.chest[0] = s(1, 9, 0);
                vec![(0, false), (54, false)]
            }
            1 => {
                c.chest[0] = s(1, 9, 0);
                vec![(0, true), (54, true)]
            }
            2 => {
                c.chest[0] = s(1, 20, 0);
                p.set_slot(0, s(1, 60, 0)).unwrap();
                vec![(0, false), (54, false)]
            }
            3 => {
                c.chest[0] = s(1, 20, 0);
                p.set_slot(0, s(3, 4, 0)).unwrap();
                vec![(0, false), (54, false)]
            }
            4 => {
                c.chest[0] = s(1, 20, 0);
                p.set_slot(0, s(3, 4, 0)).unwrap();
                vec![(0, false), (54, true)]
            }
            5 => {
                c.chest[0] = s(1, 20, 0);
                p.set_slot(0, s(1, 64, 0)).unwrap();
                vec![(0, false), (54, true)]
            }
            6 => {
                c.chest[0] = s(35, 2, 1);
                p.set_slot(0, s(35, 2, 2)).unwrap();
                vec![(0, false), (54, false)]
            }
            7 => {
                p.set_slot(9, s(267, 1, 0)).unwrap();
                vec![(27, true), (26, true)]
            }
            _ => unreachable!(),
        };
        for (i, r) in ops {
            c.click(&mut p, i, r);
        }
        println!(
            "{}\t{}\t{}\t{}",
            name,
            show(c.cursor),
            c.chest.into_iter().map(show).collect::<Vec<_>>().join(","),
            (0..36)
                .map(|i| show(p.stack_at(i).unwrap()))
                .collect::<Vec<_>>()
                .join(",")
        );
    }
}
