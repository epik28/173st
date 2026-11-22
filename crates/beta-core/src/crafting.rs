//! Full table-driven Beta 1.7.3 crafting registry.
//!
//! The recipe table below is compiled in verbatim from the native reflective
//! capture in `tests/fixtures/crafting_registry/native.tsv`: 151 recipes in the
//! frozen `hk`/`ky` order, with shaped patterns before shapeless ones. Matching
//! follows the native rules: a shaped pattern is translated and horizontally
//! mirrored, a shapeless pattern is a multiset, ingredient `count` is ignored,
//! ingredient `damage == -1` is a wildcard, and the first matching recipe wins.
//! Results carry the exact native `id/count/damage`.

pub use crate::basic_crafting::Stack;

/// SHA-256 of the frozen native capture that produced [`RECIPES`].
pub const NATIVE_TSV_SHA256: &str =
    "fd43f11455c9d138fc7dadc9595485bd1fc0341ae4aae4aef87888ccf4c47c49";
pub const RECIPE_COUNT: usize = 151;
pub const SHAPED_COUNT: usize = 120;
pub const SHAPELESS_COUNT: usize = 31;
pub const DISTINCT_ITEM_IDS: usize = 143;
pub const WILDCARD_COUNT: usize = 204;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Shaped,
    Shapeless,
}

/// One recipe ingredient. `damage == -1` is the native metadata wildcard;
/// `count` is retained verbatim from the capture but ignored when matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ingredient {
    pub id: u16,
    pub count: u8,
    pub damage: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Output {
    pub id: u16,
    pub count: u8,
    pub damage: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipe {
    pub index: u16,
    pub kind: Kind,
    pub width: u8,
    pub height: u8,
    pub ingredients: &'static [Option<Ingredient>],
    pub result: Output,
}

const fn some(id: u16, count: u8, damage: i16) -> Option<Ingredient> {
    Some(Ingredient { id, count, damage })
}

const EMPTY: Option<Ingredient> = None;

const fn output(id: u16, count: u8, damage: u16) -> Output {
    Output { id, count, damage }
}

const fn recipe(
    index: u16,
    kind: Kind,
    width: u8,
    height: u8,
    ingredients: &'static [Option<Ingredient>],
    result: Output,
) -> Recipe {
    Recipe {
        index,
        kind,
        width,
        height,
        ingredients,
        result,
    }
}

/// All 151 native recipes in exact registry order (first match wins).
pub static RECIPES: [Recipe; RECIPE_COUNT] = [
    recipe(
        0,
        Kind::Shaped,
        3,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            EMPTY,
            some(280, 1, 0),
            EMPTY,
        ],
        output(270, 1, 0),
    ),
    recipe(
        1,
        Kind::Shaped,
        3,
        3,
        &[
            some(4, 1, -1),
            some(4, 1, -1),
            some(4, 1, -1),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            EMPTY,
            some(280, 1, 0),
            EMPTY,
        ],
        output(274, 1, 0),
    ),
    recipe(
        2,
        Kind::Shaped,
        3,
        3,
        &[
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            EMPTY,
            some(280, 1, 0),
            EMPTY,
        ],
        output(257, 1, 0),
    ),
    recipe(
        3,
        Kind::Shaped,
        3,
        3,
        &[
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            EMPTY,
            some(280, 1, 0),
            EMPTY,
        ],
        output(278, 1, 0),
    ),
    recipe(
        4,
        Kind::Shaped,
        3,
        3,
        &[
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            EMPTY,
            some(280, 1, 0),
            EMPTY,
        ],
        output(285, 1, 0),
    ),
    recipe(
        5,
        Kind::Shaped,
        3,
        3,
        &[
            EMPTY,
            some(280, 1, 0),
            some(287, 1, 0),
            some(280, 1, 0),
            EMPTY,
            some(287, 1, 0),
            EMPTY,
            some(280, 1, 0),
            some(287, 1, 0),
        ],
        output(261, 1, 0),
    ),
    recipe(
        6,
        Kind::Shaped,
        3,
        3,
        &[
            some(266, 9, 0),
            some(266, 9, 0),
            some(266, 9, 0),
            some(266, 9, 0),
            some(266, 9, 0),
            some(266, 9, 0),
            some(266, 9, 0),
            some(266, 9, 0),
            some(266, 9, 0),
        ],
        output(41, 1, 0),
    ),
    recipe(
        7,
        Kind::Shaped,
        3,
        3,
        &[
            some(265, 9, 0),
            some(265, 9, 0),
            some(265, 9, 0),
            some(265, 9, 0),
            some(265, 9, 0),
            some(265, 9, 0),
            some(265, 9, 0),
            some(265, 9, 0),
            some(265, 9, 0),
        ],
        output(42, 1, 0),
    ),
    recipe(
        8,
        Kind::Shaped,
        3,
        3,
        &[
            some(264, 9, 0),
            some(264, 9, 0),
            some(264, 9, 0),
            some(264, 9, 0),
            some(264, 9, 0),
            some(264, 9, 0),
            some(264, 9, 0),
            some(264, 9, 0),
            some(264, 9, 0),
        ],
        output(57, 1, 0),
    ),
    recipe(
        9,
        Kind::Shaped,
        3,
        3,
        &[
            some(351, 9, 4),
            some(351, 9, 4),
            some(351, 9, 4),
            some(351, 9, 4),
            some(351, 9, 4),
            some(351, 9, 4),
            some(351, 9, 4),
            some(351, 9, 4),
            some(351, 9, 4),
        ],
        output(22, 1, 0),
    ),
    recipe(
        10,
        Kind::Shaped,
        3,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            EMPTY,
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(54, 1, 0),
    ),
    recipe(
        11,
        Kind::Shaped,
        3,
        3,
        &[
            some(4, 1, -1),
            some(4, 1, -1),
            some(4, 1, -1),
            some(4, 1, -1),
            EMPTY,
            some(4, 1, -1),
            some(4, 1, -1),
            some(4, 1, -1),
            some(4, 1, -1),
        ],
        output(61, 1, 0),
    ),
    recipe(
        12,
        Kind::Shaped,
        3,
        3,
        &[
            some(334, 1, 0),
            EMPTY,
            some(334, 1, 0),
            some(334, 1, 0),
            some(334, 1, 0),
            some(334, 1, 0),
            some(334, 1, 0),
            some(334, 1, 0),
            some(334, 1, 0),
        ],
        output(299, 1, 0),
    ),
    recipe(
        13,
        Kind::Shaped,
        3,
        3,
        &[
            some(334, 1, 0),
            some(334, 1, 0),
            some(334, 1, 0),
            some(334, 1, 0),
            EMPTY,
            some(334, 1, 0),
            some(334, 1, 0),
            EMPTY,
            some(334, 1, 0),
        ],
        output(300, 1, 0),
    ),
    recipe(
        14,
        Kind::Shaped,
        3,
        3,
        &[
            some(51, 1, -1),
            EMPTY,
            some(51, 1, -1),
            some(51, 1, -1),
            some(51, 1, -1),
            some(51, 1, -1),
            some(51, 1, -1),
            some(51, 1, -1),
            some(51, 1, -1),
        ],
        output(303, 1, 0),
    ),
    recipe(
        15,
        Kind::Shaped,
        3,
        3,
        &[
            some(51, 1, -1),
            some(51, 1, -1),
            some(51, 1, -1),
            some(51, 1, -1),
            EMPTY,
            some(51, 1, -1),
            some(51, 1, -1),
            EMPTY,
            some(51, 1, -1),
        ],
        output(304, 1, 0),
    ),
    recipe(
        16,
        Kind::Shaped,
        3,
        3,
        &[
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
        ],
        output(307, 1, 0),
    ),
    recipe(
        17,
        Kind::Shaped,
        3,
        3,
        &[
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
        ],
        output(308, 1, 0),
    ),
    recipe(
        18,
        Kind::Shaped,
        3,
        3,
        &[
            some(264, 1, 0),
            EMPTY,
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
        ],
        output(311, 1, 0),
    ),
    recipe(
        19,
        Kind::Shaped,
        3,
        3,
        &[
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            EMPTY,
            some(264, 1, 0),
            some(264, 1, 0),
            EMPTY,
            some(264, 1, 0),
        ],
        output(312, 1, 0),
    ),
    recipe(
        20,
        Kind::Shaped,
        3,
        3,
        &[
            some(266, 1, 0),
            EMPTY,
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
        ],
        output(315, 1, 0),
    ),
    recipe(
        21,
        Kind::Shaped,
        3,
        3,
        &[
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            EMPTY,
            some(266, 1, 0),
            some(266, 1, 0),
            EMPTY,
            some(266, 1, 0),
        ],
        output(316, 1, 0),
    ),
    recipe(
        22,
        Kind::Shaped,
        3,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(264, 1, 0),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(84, 1, 0),
    ),
    recipe(
        23,
        Kind::Shaped,
        3,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(331, 1, 0),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(25, 1, 0),
    ),
    recipe(
        24,
        Kind::Shaped,
        3,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(340, 1, 0),
            some(340, 1, 0),
            some(340, 1, 0),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(47, 1, 0),
    ),
    recipe(
        25,
        Kind::Shaped,
        3,
        3,
        &[
            some(289, 1, 0),
            some(12, 1, -1),
            some(289, 1, 0),
            some(12, 1, -1),
            some(289, 1, 0),
            some(12, 1, -1),
            some(289, 1, 0),
            some(12, 1, -1),
            some(289, 1, 0),
        ],
        output(46, 1, 0),
    ),
    recipe(
        26,
        Kind::Shaped,
        3,
        3,
        &[
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(65, 2, 0),
    ),
    recipe(
        27,
        Kind::Shaped,
        3,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
        ],
        output(323, 1, 0),
    ),
    recipe(
        28,
        Kind::Shaped,
        3,
        3,
        &[
            some(335, 1, 0),
            some(335, 1, 0),
            some(335, 1, 0),
            some(353, 1, 0),
            some(344, 1, 0),
            some(353, 1, 0),
            some(296, 1, 0),
            some(296, 1, 0),
            some(296, 1, 0),
        ],
        output(354, 1, 0),
    ),
    recipe(
        29,
        Kind::Shaped,
        3,
        3,
        &[
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            some(265, 1, 0),
            some(280, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
        ],
        output(66, 16, 0),
    ),
    recipe(
        30,
        Kind::Shaped,
        3,
        3,
        &[
            some(266, 1, 0),
            EMPTY,
            some(266, 1, 0),
            some(266, 1, 0),
            some(280, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            some(331, 1, 0),
            some(266, 1, 0),
        ],
        output(27, 6, 0),
    ),
    recipe(
        31,
        Kind::Shaped,
        3,
        3,
        &[
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            some(265, 1, 0),
            some(70, 1, -1),
            some(265, 1, 0),
            some(265, 1, 0),
            some(331, 1, 0),
            some(265, 1, 0),
        ],
        output(28, 6, 0),
    ),
    recipe(
        32,
        Kind::Shaped,
        3,
        3,
        &[
            some(5, 1, -1),
            EMPTY,
            EMPTY,
            some(5, 1, -1),
            some(5, 1, -1),
            EMPTY,
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(53, 4, 0),
    ),
    recipe(
        33,
        Kind::Shaped,
        3,
        3,
        &[
            EMPTY,
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
            some(287, 1, 0),
            some(280, 1, 0),
            EMPTY,
            some(287, 1, 0),
        ],
        output(346, 1, 0),
    ),
    recipe(
        34,
        Kind::Shaped,
        3,
        3,
        &[
            some(4, 1, -1),
            EMPTY,
            EMPTY,
            some(4, 1, -1),
            some(4, 1, -1),
            EMPTY,
            some(4, 1, -1),
            some(4, 1, -1),
            some(4, 1, -1),
        ],
        output(67, 4, 0),
    ),
    recipe(
        35,
        Kind::Shaped,
        3,
        3,
        &[
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
            some(35, 1, -1),
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
        ],
        output(321, 1, 0),
    ),
    recipe(
        36,
        Kind::Shaped,
        3,
        3,
        &[
            some(41, 1, -1),
            some(41, 1, -1),
            some(41, 1, -1),
            some(41, 1, -1),
            some(260, 1, 0),
            some(41, 1, -1),
            some(41, 1, -1),
            some(41, 1, -1),
            some(41, 1, -1),
        ],
        output(322, 1, 0),
    ),
    recipe(
        37,
        Kind::Shaped,
        3,
        3,
        &[
            EMPTY,
            some(266, 1, 0),
            EMPTY,
            some(266, 1, 0),
            some(331, 1, 0),
            some(266, 1, 0),
            EMPTY,
            some(266, 1, 0),
            EMPTY,
        ],
        output(347, 1, 0),
    ),
    recipe(
        38,
        Kind::Shaped,
        3,
        3,
        &[
            EMPTY,
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            some(331, 1, 0),
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            EMPTY,
        ],
        output(345, 1, 0),
    ),
    recipe(
        39,
        Kind::Shaped,
        3,
        3,
        &[
            some(339, 1, 0),
            some(339, 1, 0),
            some(339, 1, 0),
            some(339, 1, 0),
            some(345, 1, 0),
            some(339, 1, 0),
            some(339, 1, 0),
            some(339, 1, 0),
            some(339, 1, 0),
        ],
        output(358, 1, 0),
    ),
    recipe(
        40,
        Kind::Shaped,
        3,
        3,
        &[
            some(4, 1, -1),
            some(4, 1, -1),
            some(4, 1, -1),
            some(4, 1, -1),
            some(261, 1, 0),
            some(4, 1, -1),
            some(4, 1, -1),
            some(331, 1, 0),
            some(4, 1, -1),
        ],
        output(23, 1, 0),
    ),
    recipe(
        41,
        Kind::Shaped,
        3,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(4, 1, -1),
            some(265, 1, 0),
            some(4, 1, -1),
            some(4, 1, -1),
            some(331, 1, 0),
            some(4, 1, -1),
        ],
        output(33, 1, 0),
    ),
    recipe(
        42,
        Kind::Shaped,
        2,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(271, 1, 0),
    ),
    recipe(
        43,
        Kind::Shaped,
        2,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(290, 1, 0),
    ),
    recipe(
        44,
        Kind::Shaped,
        2,
        3,
        &[
            some(4, 1, -1),
            some(4, 1, -1),
            some(4, 1, -1),
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(275, 1, 0),
    ),
    recipe(
        45,
        Kind::Shaped,
        2,
        3,
        &[
            some(4, 1, -1),
            some(4, 1, -1),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(291, 1, 0),
    ),
    recipe(
        46,
        Kind::Shaped,
        2,
        3,
        &[
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(258, 1, 0),
    ),
    recipe(
        47,
        Kind::Shaped,
        2,
        3,
        &[
            some(265, 1, 0),
            some(265, 1, 0),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(292, 1, 0),
    ),
    recipe(
        48,
        Kind::Shaped,
        2,
        3,
        &[
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(279, 1, 0),
    ),
    recipe(
        49,
        Kind::Shaped,
        2,
        3,
        &[
            some(264, 1, 0),
            some(264, 1, 0),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(293, 1, 0),
    ),
    recipe(
        50,
        Kind::Shaped,
        2,
        3,
        &[
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(286, 1, 0),
    ),
    recipe(
        51,
        Kind::Shaped,
        2,
        3,
        &[
            some(266, 1, 0),
            some(266, 1, 0),
            EMPTY,
            some(280, 1, 0),
            EMPTY,
            some(280, 1, 0),
        ],
        output(294, 1, 0),
    ),
    recipe(
        52,
        Kind::Shaped,
        3,
        2,
        &[
            some(334, 1, 0),
            some(334, 1, 0),
            some(334, 1, 0),
            some(334, 1, 0),
            EMPTY,
            some(334, 1, 0),
        ],
        output(298, 1, 0),
    ),
    recipe(
        53,
        Kind::Shaped,
        3,
        2,
        &[
            some(334, 1, 0),
            EMPTY,
            some(334, 1, 0),
            some(334, 1, 0),
            EMPTY,
            some(334, 1, 0),
        ],
        output(301, 1, 0),
    ),
    recipe(
        54,
        Kind::Shaped,
        3,
        2,
        &[
            some(51, 1, -1),
            some(51, 1, -1),
            some(51, 1, -1),
            some(51, 1, -1),
            EMPTY,
            some(51, 1, -1),
        ],
        output(302, 1, 0),
    ),
    recipe(
        55,
        Kind::Shaped,
        3,
        2,
        &[
            some(51, 1, -1),
            EMPTY,
            some(51, 1, -1),
            some(51, 1, -1),
            EMPTY,
            some(51, 1, -1),
        ],
        output(305, 1, 0),
    ),
    recipe(
        56,
        Kind::Shaped,
        3,
        2,
        &[
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
        ],
        output(306, 1, 0),
    ),
    recipe(
        57,
        Kind::Shaped,
        3,
        2,
        &[
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
        ],
        output(309, 1, 0),
    ),
    recipe(
        58,
        Kind::Shaped,
        3,
        2,
        &[
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            some(264, 1, 0),
            EMPTY,
            some(264, 1, 0),
        ],
        output(310, 1, 0),
    ),
    recipe(
        59,
        Kind::Shaped,
        3,
        2,
        &[
            some(264, 1, 0),
            EMPTY,
            some(264, 1, 0),
            some(264, 1, 0),
            EMPTY,
            some(264, 1, 0),
        ],
        output(313, 1, 0),
    ),
    recipe(
        60,
        Kind::Shaped,
        3,
        2,
        &[
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            some(266, 1, 0),
            EMPTY,
            some(266, 1, 0),
        ],
        output(314, 1, 0),
    ),
    recipe(
        61,
        Kind::Shaped,
        3,
        2,
        &[
            some(266, 1, 0),
            EMPTY,
            some(266, 1, 0),
            some(266, 1, 0),
            EMPTY,
            some(266, 1, 0),
        ],
        output(317, 1, 0),
    ),
    recipe(
        62,
        Kind::Shaped,
        3,
        2,
        &[
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
            some(280, 1, 0),
        ],
        output(85, 2, 0),
    ),
    recipe(
        63,
        Kind::Shaped,
        2,
        3,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(324, 1, 0),
    ),
    recipe(
        64,
        Kind::Shaped,
        3,
        2,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(96, 2, 0),
    ),
    recipe(
        65,
        Kind::Shaped,
        2,
        3,
        &[
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
        ],
        output(330, 1, 0),
    ),
    recipe(
        66,
        Kind::Shaped,
        3,
        2,
        &[
            some(5, 1, -1),
            EMPTY,
            some(5, 1, -1),
            EMPTY,
            some(5, 1, -1),
            EMPTY,
        ],
        output(281, 4, 0),
    ),
    recipe(
        67,
        Kind::Shaped,
        3,
        2,
        &[
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
            some(265, 1, 0),
        ],
        output(328, 1, 0),
    ),
    recipe(
        68,
        Kind::Shaped,
        3,
        2,
        &[
            some(5, 1, -1),
            EMPTY,
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(333, 1, 0),
    ),
    recipe(
        69,
        Kind::Shaped,
        3,
        2,
        &[
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            EMPTY,
            some(265, 1, 0),
            EMPTY,
        ],
        output(325, 1, 0),
    ),
    recipe(
        70,
        Kind::Shaped,
        3,
        2,
        &[
            some(76, 1, -1),
            some(331, 1, 0),
            some(76, 1, -1),
            some(1, 1, -1),
            some(1, 1, -1),
            some(1, 1, -1),
        ],
        output(356, 1, 0),
    ),
    recipe(
        71,
        Kind::Shaped,
        3,
        2,
        &[
            some(35, 1, -1),
            some(35, 1, -1),
            some(35, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(355, 1, 0),
    ),
    recipe(
        72,
        Kind::Shaped,
        2,
        2,
        &[EMPTY, some(265, 1, 0), some(265, 1, 0), EMPTY],
        output(359, 1, 0),
    ),
    recipe(
        73,
        Kind::Shaped,
        2,
        2,
        &[
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
            some(5, 1, -1),
        ],
        output(58, 1, 0),
    ),
    recipe(
        74,
        Kind::Shaped,
        2,
        2,
        &[
            some(12, 1, -1),
            some(12, 1, -1),
            some(12, 1, -1),
            some(12, 1, -1),
        ],
        output(24, 1, 0),
    ),
    recipe(
        75,
        Kind::Shaped,
        2,
        2,
        &[
            some(332, 1, 0),
            some(332, 1, 0),
            some(332, 1, 0),
            some(332, 1, 0),
        ],
        output(80, 1, 0),
    ),
    recipe(
        76,
        Kind::Shaped,
        2,
        2,
        &[
            some(337, 1, 0),
            some(337, 1, 0),
            some(337, 1, 0),
            some(337, 1, 0),
        ],
        output(82, 1, 0),
    ),
    recipe(
        77,
        Kind::Shaped,
        2,
        2,
        &[
            some(336, 1, 0),
            some(336, 1, 0),
            some(336, 1, 0),
            some(336, 1, 0),
        ],
        output(45, 1, 0),
    ),
    recipe(
        78,
        Kind::Shaped,
        2,
        2,
        &[
            some(348, 1, 0),
            some(348, 1, 0),
            some(348, 1, 0),
            some(348, 1, 0),
        ],
        output(89, 1, 0),
    ),
    recipe(
        79,
        Kind::Shaped,
        2,
        2,
        &[
            some(287, 1, 0),
            some(287, 1, 0),
            some(287, 1, 0),
            some(287, 1, 0),
        ],
        output(35, 1, 0),
    ),
    recipe(
        80,
        Kind::Shaped,
        2,
        2,
        &[some(265, 1, 0), EMPTY, EMPTY, some(318, 1, 0)],
        output(259, 1, 0),
    ),
    recipe(
        81,
        Kind::Shaped,
        1,
        3,
        &[some(5, 1, -1), some(280, 1, 0), some(280, 1, 0)],
        output(269, 1, 0),
    ),
    recipe(
        82,
        Kind::Shaped,
        1,
        3,
        &[some(4, 1, -1), some(280, 1, 0), some(280, 1, 0)],
        output(273, 1, 0),
    ),
    recipe(
        83,
        Kind::Shaped,
        1,
        3,
        &[some(265, 1, 0), some(280, 1, 0), some(280, 1, 0)],
        output(256, 1, 0),
    ),
    recipe(
        84,
        Kind::Shaped,
        1,
        3,
        &[some(264, 1, 0), some(280, 1, 0), some(280, 1, 0)],
        output(277, 1, 0),
    ),
    recipe(
        85,
        Kind::Shaped,
        1,
        3,
        &[some(266, 1, 0), some(280, 1, 0), some(280, 1, 0)],
        output(284, 1, 0),
    ),
    recipe(
        86,
        Kind::Shaped,
        1,
        3,
        &[some(5, 1, -1), some(5, 1, -1), some(280, 1, 0)],
        output(268, 1, 0),
    ),
    recipe(
        87,
        Kind::Shaped,
        1,
        3,
        &[some(4, 1, -1), some(4, 1, -1), some(280, 1, 0)],
        output(272, 1, 0),
    ),
    recipe(
        88,
        Kind::Shaped,
        1,
        3,
        &[some(265, 1, 0), some(265, 1, 0), some(280, 1, 0)],
        output(267, 1, 0),
    ),
    recipe(
        89,
        Kind::Shaped,
        1,
        3,
        &[some(264, 1, 0), some(264, 1, 0), some(280, 1, 0)],
        output(276, 1, 0),
    ),
    recipe(
        90,
        Kind::Shaped,
        1,
        3,
        &[some(266, 1, 0), some(266, 1, 0), some(280, 1, 0)],
        output(283, 1, 0),
    ),
    recipe(
        91,
        Kind::Shaped,
        1,
        3,
        &[some(318, 1, 0), some(280, 1, 0), some(288, 1, 0)],
        output(262, 4, 0),
    ),
    recipe(
        92,
        Kind::Shaped,
        1,
        3,
        &[some(40, 1, -1), some(39, 1, -1), some(281, 1, 0)],
        output(282, 1, 0),
    ),
    recipe(
        93,
        Kind::Shaped,
        1,
        3,
        &[some(39, 1, -1), some(40, 1, -1), some(281, 1, 0)],
        output(282, 1, 0),
    ),
    recipe(
        94,
        Kind::Shaped,
        3,
        1,
        &[some(296, 1, 0), some(351, 1, 3), some(296, 1, 0)],
        output(357, 8, 0),
    ),
    recipe(
        95,
        Kind::Shaped,
        3,
        1,
        &[some(338, 1, 0), some(338, 1, 0), some(338, 1, 0)],
        output(339, 3, 0),
    ),
    recipe(
        96,
        Kind::Shaped,
        1,
        3,
        &[some(339, 1, 0), some(339, 1, 0), some(339, 1, 0)],
        output(340, 1, 0),
    ),
    recipe(
        97,
        Kind::Shaped,
        3,
        1,
        &[some(4, 1, -1), some(4, 1, -1), some(4, 1, -1)],
        output(44, 3, 3),
    ),
    recipe(
        98,
        Kind::Shaped,
        3,
        1,
        &[some(1, 1, -1), some(1, 1, -1), some(1, 1, -1)],
        output(44, 3, 0),
    ),
    recipe(
        99,
        Kind::Shaped,
        3,
        1,
        &[some(24, 1, -1), some(24, 1, -1), some(24, 1, -1)],
        output(44, 3, 1),
    ),
    recipe(
        100,
        Kind::Shaped,
        3,
        1,
        &[some(5, 1, -1), some(5, 1, -1), some(5, 1, -1)],
        output(44, 3, 2),
    ),
    recipe(
        101,
        Kind::Shaped,
        3,
        1,
        &[some(296, 1, 0), some(296, 1, 0), some(296, 1, 0)],
        output(297, 1, 0),
    ),
    recipe(
        102,
        Kind::Shaped,
        1,
        2,
        &[some(5, 1, -1), some(5, 1, -1)],
        output(280, 4, 0),
    ),
    recipe(
        103,
        Kind::Shaped,
        1,
        2,
        &[some(263, 1, 0), some(280, 1, 0)],
        output(50, 4, 0),
    ),
    recipe(
        104,
        Kind::Shaped,
        1,
        2,
        &[some(263, 1, 1), some(280, 1, 0)],
        output(50, 4, 0),
    ),
    recipe(
        105,
        Kind::Shaped,
        1,
        2,
        &[some(86, 1, -1), some(50, 1, -1)],
        output(91, 1, 0),
    ),
    recipe(
        106,
        Kind::Shaped,
        1,
        2,
        &[some(54, 1, -1), some(328, 1, 0)],
        output(342, 1, 0),
    ),
    recipe(
        107,
        Kind::Shaped,
        1,
        2,
        &[some(61, 1, -1), some(328, 1, 0)],
        output(343, 1, 0),
    ),
    recipe(
        108,
        Kind::Shaped,
        1,
        2,
        &[some(280, 1, 0), some(4, 1, -1)],
        output(69, 1, 0),
    ),
    recipe(
        109,
        Kind::Shaped,
        1,
        2,
        &[some(331, 1, 0), some(280, 1, 0)],
        output(76, 1, 0),
    ),
    recipe(
        110,
        Kind::Shaped,
        1,
        2,
        &[some(1, 1, -1), some(1, 1, -1)],
        output(77, 1, 0),
    ),
    recipe(
        111,
        Kind::Shaped,
        2,
        1,
        &[some(1, 1, -1), some(1, 1, -1)],
        output(70, 1, 0),
    ),
    recipe(
        112,
        Kind::Shaped,
        2,
        1,
        &[some(5, 1, -1), some(5, 1, -1)],
        output(72, 1, 0),
    ),
    recipe(
        113,
        Kind::Shaped,
        1,
        2,
        &[some(341, 1, 0), some(33, 1, -1)],
        output(29, 1, 0),
    ),
    recipe(
        114,
        Kind::Shaped,
        1,
        1,
        &[some(41, 1, -1)],
        output(266, 9, 0),
    ),
    recipe(
        115,
        Kind::Shaped,
        1,
        1,
        &[some(42, 1, -1)],
        output(265, 9, 0),
    ),
    recipe(
        116,
        Kind::Shaped,
        1,
        1,
        &[some(57, 1, -1)],
        output(264, 9, 0),
    ),
    recipe(
        117,
        Kind::Shaped,
        1,
        1,
        &[some(22, 1, -1)],
        output(351, 9, 4),
    ),
    recipe(
        118,
        Kind::Shaped,
        1,
        1,
        &[some(338, 1, 0)],
        output(353, 1, 0),
    ),
    recipe(119, Kind::Shaped, 1, 1, &[some(17, 1, -1)], output(5, 4, 0)),
    recipe(
        120,
        Kind::Shapeless,
        0,
        0,
        &[
            some(351, 1, 4),
            some(351, 1, 1),
            some(351, 1, 1),
            some(351, 1, 15),
        ],
        output(351, 4, 13),
    ),
    recipe(
        121,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 0), some(351, 1, 15), some(351, 1, 15)],
        output(351, 3, 7),
    ),
    recipe(
        122,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 4), some(351, 1, 1), some(351, 1, 9)],
        output(351, 3, 13),
    ),
    recipe(
        123,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 0), some(35, 1, 0)],
        output(35, 1, 15),
    ),
    recipe(
        124,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 1), some(35, 1, 0)],
        output(35, 1, 14),
    ),
    recipe(
        125,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 2), some(35, 1, 0)],
        output(35, 1, 13),
    ),
    recipe(
        126,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 3), some(35, 1, 0)],
        output(35, 1, 12),
    ),
    recipe(
        127,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 4), some(35, 1, 0)],
        output(35, 1, 11),
    ),
    recipe(
        128,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 5), some(35, 1, 0)],
        output(35, 1, 10),
    ),
    recipe(
        129,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 6), some(35, 1, 0)],
        output(35, 1, 9),
    ),
    recipe(
        130,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 7), some(35, 1, 0)],
        output(35, 1, 8),
    ),
    recipe(
        131,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 8), some(35, 1, 0)],
        output(35, 1, 7),
    ),
    recipe(
        132,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 9), some(35, 1, 0)],
        output(35, 1, 6),
    ),
    recipe(
        133,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 10), some(35, 1, 0)],
        output(35, 1, 5),
    ),
    recipe(
        134,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 11), some(35, 1, 0)],
        output(35, 1, 4),
    ),
    recipe(
        135,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 12), some(35, 1, 0)],
        output(35, 1, 3),
    ),
    recipe(
        136,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 13), some(35, 1, 0)],
        output(35, 1, 2),
    ),
    recipe(
        137,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 14), some(35, 1, 0)],
        output(35, 1, 1),
    ),
    recipe(
        138,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 15), some(35, 1, 0)],
        output(35, 1, 0),
    ),
    recipe(
        139,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 1), some(351, 1, 15)],
        output(351, 2, 9),
    ),
    recipe(
        140,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 1), some(351, 1, 11)],
        output(351, 2, 14),
    ),
    recipe(
        141,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 2), some(351, 1, 15)],
        output(351, 2, 10),
    ),
    recipe(
        142,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 0), some(351, 1, 15)],
        output(351, 2, 8),
    ),
    recipe(
        143,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 8), some(351, 1, 15)],
        output(351, 2, 7),
    ),
    recipe(
        144,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 4), some(351, 1, 15)],
        output(351, 2, 12),
    ),
    recipe(
        145,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 4), some(351, 1, 2)],
        output(351, 2, 6),
    ),
    recipe(
        146,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 4), some(351, 1, 1)],
        output(351, 2, 5),
    ),
    recipe(
        147,
        Kind::Shapeless,
        0,
        0,
        &[some(351, 1, 5), some(351, 1, 9)],
        output(351, 2, 13),
    ),
    recipe(
        148,
        Kind::Shapeless,
        0,
        0,
        &[some(37, 1, 0)],
        output(351, 2, 11),
    ),
    recipe(
        149,
        Kind::Shapeless,
        0,
        0,
        &[some(38, 1, 0)],
        output(351, 2, 1),
    ),
    recipe(
        150,
        Kind::Shapeless,
        0,
        0,
        &[some(352, 1, 0)],
        output(351, 3, 15),
    ),
];

/// Exact native predicate for one recipe over a row-major `width × height` grid.
#[must_use]
pub fn matches(recipe: &Recipe, width: usize, height: usize, cells: &[Option<Stack>]) -> bool {
    if width == 0 || height == 0 || width > 3 || height > 3 || cells.len() != width * height {
        return false;
    }
    match recipe.kind {
        Kind::Shaped => matches_shaped(recipe, width, height, cells),
        Kind::Shapeless => matches_shapeless(recipe, cells),
    }
}

fn matches_shaped(recipe: &Recipe, width: usize, height: usize, cells: &[Option<Stack>]) -> bool {
    let pattern_width = usize::from(recipe.width);
    let pattern_height = usize::from(recipe.height);
    if pattern_width == 0 || pattern_height == 0 {
        return false;
    }
    if pattern_width > width || pattern_height > height {
        return false;
    }
    for y in 0..=(height - pattern_height) {
        for x in 0..=(width - pattern_width) {
            for mirrored in [false, true] {
                let mut all = true;
                'grid: for row in 0..height {
                    for column in 0..width {
                        let expected = if (y..y + pattern_height).contains(&row)
                            && (x..x + pattern_width).contains(&column)
                        {
                            let local = column - x;
                            let mirrored_column = if mirrored {
                                pattern_width - 1 - local
                            } else {
                                local
                            };
                            recipe
                                .ingredients
                                .get((row - y) * pattern_width + mirrored_column)
                                .copied()
                                .flatten()
                        } else {
                            None
                        };
                        let actual = cells[row * width + column];
                        match (actual, expected) {
                            (None, None) => {}
                            (Some(_), None) | (None, Some(_)) => {
                                all = false;
                                break 'grid;
                            }
                            (Some(found), Some(wanted)) => {
                                if found.id != wanted.id
                                    || (wanted.damage != -1
                                        && i32::from(found.damage) != i32::from(wanted.damage))
                                {
                                    all = false;
                                    break 'grid;
                                }
                            }
                        }
                    }
                }
                if all {
                    return true;
                }
            }
        }
    }
    false
}

fn matches_shapeless(recipe: &Recipe, cells: &[Option<Stack>]) -> bool {
    let wanted: Vec<Ingredient> = recipe.ingredients.iter().flatten().copied().collect();
    let available: Vec<Stack> = cells.iter().flatten().copied().collect();
    if wanted.len() != available.len() {
        return false;
    }
    let mut consumed = vec![false; available.len()];
    for need in wanted {
        let found = available.iter().enumerate().find_map(|(slot, have)| {
            (!consumed[slot]
                && have.id == need.id
                && (need.damage == -1 || i32::from(need.damage) == i32::from(have.damage)))
            .then_some(slot)
        });
        match found {
            Some(slot) => consumed[slot] = true,
            None => return false,
        }
    }
    true
}

/// First-match lookup over the whole frozen registry for an arbitrary small grid.
#[must_use]
pub fn result_in(width: usize, height: usize, cells: &[Option<Stack>]) -> Option<Stack> {
    if width == 0 || height == 0 || width > 3 || height > 3 || cells.len() != width * height {
        return None;
    }
    if cells.iter().flatten().any(|stack| stack.count == 0) {
        return None;
    }
    for recipe in &RECIPES {
        if matches(recipe, width, height, cells) {
            return Some(Stack {
                id: recipe.result.id,
                count: recipe.result.count,
                damage: recipe.result.damage,
            });
        }
    }
    None
}

/// Full-registry lookup for the player inventory's 2×2 crafting grid.
#[must_use]
pub fn result_2x2(slots: [Option<Stack>; 4]) -> Option<Stack> {
    result_in(2, 2, &slots)
}

/// Full-registry lookup for the 3×3 workbench grid.
#[must_use]
pub fn result_3x3(grid: [Option<Stack>; 9]) -> Option<Stack> {
    result_in(3, 3, &grid)
}

#[must_use]
pub fn recipe_at(index: usize) -> Option<&'static Recipe> {
    RECIPES.get(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[derive(Debug, PartialEq, Eq)]
    struct ParsedRecipe {
        index: u16,
        kind: Kind,
        width: u8,
        height: u8,
        ingredients: Vec<Option<Ingredient>>,
        result: Output,
    }

    fn parse_native(text: &str) -> Vec<ParsedRecipe> {
        text.lines()
            .skip(12)
            .map(|line| {
                let fields: Vec<_> = line.split('\t').collect();
                assert_eq!(fields.len(), 8, "bad row {line}");
                let ingredients = fields[4]
                    .split(',')
                    .map(|cell| {
                        if cell == "-" {
                            None
                        } else {
                            let parts: Vec<_> = cell.split(':').collect();
                            assert_eq!(parts.len(), 3, "bad cell {cell}");
                            Some(Ingredient {
                                id: parts[0].parse().unwrap(),
                                count: parts[1].parse().unwrap(),
                                damage: parts[2].parse().unwrap(),
                            })
                        }
                    })
                    .collect();
                ParsedRecipe {
                    index: fields[0].parse().unwrap(),
                    kind: match fields[1] {
                        "is" => Kind::Shaped,
                        "tt" => Kind::Shapeless,
                        other => panic!("bad kind {other}"),
                    },
                    width: fields[2].parse().unwrap(),
                    height: fields[3].parse().unwrap(),
                    ingredients,
                    result: Output {
                        id: fields[5].parse().unwrap(),
                        count: fields[6].parse().unwrap(),
                        damage: fields[7].parse().unwrap(),
                    },
                }
            })
            .collect()
    }

    fn parsed(embedded: &Recipe) -> ParsedRecipe {
        ParsedRecipe {
            index: embedded.index,
            kind: embedded.kind,
            width: embedded.width,
            height: embedded.height,
            ingredients: embedded.ingredients.to_vec(),
            result: embedded.result,
        }
    }

    /// Materialise a positive input grid. Wildcard damages become zero and all
    /// other ingredient fields are copied verbatim from the frozen capture.
    fn positive_grid(recipe: &Recipe) -> (usize, usize, Vec<Option<Stack>>) {
        let (width, height) = if recipe.width <= 2 && recipe.height <= 2 {
            (2, 2)
        } else {
            (3, 3)
        };
        let mut cells = vec![None; width * height];
        let stack = |ingredient: Ingredient| Stack {
            id: ingredient.id,
            count: ingredient.count,
            damage: if ingredient.damage == -1 {
                0
            } else {
                u16::try_from(ingredient.damage).unwrap()
            },
        };
        match recipe.kind {
            Kind::Shaped => {
                let pattern_width = usize::from(recipe.width);
                for row in 0..usize::from(recipe.height) {
                    for column in 0..pattern_width {
                        if let Some(ingredient) = recipe.ingredients[row * pattern_width + column] {
                            cells[row * width + column] = Some(stack(ingredient));
                        }
                    }
                }
            }
            Kind::Shapeless => {
                for (slot, ingredient) in recipe.ingredients.iter().flatten().enumerate() {
                    cells[slot] = Some(stack(*ingredient));
                }
            }
        }
        (width, height, cells)
    }

    #[test]
    fn embedded_table_matches_frozen_native_tsv_exactly() {
        let native = parse_native(include_str!(
            "../../../tests/fixtures/crafting_registry/native.tsv"
        ));
        assert_eq!(native.len(), RECIPE_COUNT);
        assert_eq!(RECIPES.len(), RECIPE_COUNT);
        for (embedded, expected) in RECIPES.iter().zip(&native) {
            assert_eq!(&parsed(embedded), expected, "recipe {}", embedded.index);
            assert_eq!(usize::from(embedded.index), expected.index as usize);
        }
        assert_eq!(
            RECIPES
                .iter()
                .filter(|recipe| recipe.kind == Kind::Shaped)
                .count(),
            SHAPED_COUNT
        );
        assert_eq!(
            RECIPES
                .iter()
                .filter(|recipe| recipe.kind == Kind::Shapeless)
                .count(),
            SHAPELESS_COUNT
        );
        let wildcards: usize = RECIPES
            .iter()
            .flat_map(|recipe| recipe.ingredients.iter().flatten())
            .filter(|ingredient| ingredient.damage == -1)
            .count();
        assert_eq!(wildcards, WILDCARD_COUNT);
        let ids: BTreeSet<u16> = RECIPES
            .iter()
            .flat_map(|recipe| {
                recipe
                    .ingredients
                    .iter()
                    .flatten()
                    .map(|ingredient| ingredient.id)
                    .chain([recipe.result.id])
            })
            .collect();
        assert_eq!(ids.len(), DISTINCT_ITEM_IDS);
    }

    #[test]
    fn every_frozen_positive_case_produces_its_exact_result() {
        for recipe in &RECIPES {
            let (width, height, cells) = positive_grid(recipe);
            let expected = Stack {
                id: recipe.result.id,
                count: recipe.result.count,
                damage: recipe.result.damage,
            };
            assert_eq!(
                result_in(width, height, &cells),
                Some(expected),
                "recipe {}",
                recipe.index
            );
            if width == 2 {
                let mut table_cells = vec![None; 9];
                for row in 0..2 {
                    for column in 0..2 {
                        table_cells[row * 3 + column] = cells[row * 2 + column];
                    }
                }
                assert_eq!(
                    result_3x3(table_cells.try_into().unwrap()),
                    Some(expected),
                    "table recipe {}",
                    recipe.index
                );
            }
        }
    }

    #[test]
    fn wildcard_metadata_accepts_any_damage_and_exact_metadata_rejects_mismatch() {
        let plank = |damage| {
            Some(Stack {
                id: 5,
                count: 1,
                damage,
            })
        };
        let stick = Some(Stack {
            id: 280,
            count: 1,
            damage: 0,
        });
        let cobble = Some(Stack {
            id: 4,
            count: 1,
            damage: 1,
        });
        assert_eq!(
            result_3x3([
                plank(3),
                plank(1),
                plank(2),
                None,
                stick,
                None,
                None,
                stick,
                None,
            ]),
            Some(Stack {
                id: 270,
                count: 1,
                damage: 0
            })
        );
        assert_eq!(
            result_2x2([
                Some(Stack {
                    id: 17,
                    count: 1,
                    damage: 2
                }),
                None,
                None,
                None
            ]),
            Some(Stack {
                id: 5,
                count: 4,
                damage: 0
            })
        );
        assert_eq!(
            result_3x3([cobble, cobble, cobble, None, stick, None, None, stick, None,]),
            Some(Stack {
                id: 274,
                count: 1,
                damage: 0
            })
        );
        assert_eq!(
            result_2x2([
                Some(Stack {
                    id: 263,
                    count: 1,
                    damage: 1
                }),
                None,
                Some(Stack {
                    id: 280,
                    count: 1,
                    damage: 0
                }),
                None,
            ]),
            Some(Stack {
                id: 50,
                count: 4,
                damage: 0
            })
        );
        // Exact metadata is still enforced.
        assert_eq!(
            result_3x3([
                Some(Stack {
                    id: 265,
                    count: 1,
                    damage: 1
                }),
                Some(Stack {
                    id: 265,
                    count: 1,
                    damage: 1
                }),
                Some(Stack {
                    id: 265,
                    count: 1,
                    damage: 1
                }),
                None,
                None,
                None,
                None,
                None,
                None,
            ]),
            None
        );
        assert_eq!(
            result_2x2([
                Some(Stack {
                    id: 263,
                    count: 1,
                    damage: 2
                }),
                None,
                Some(Stack {
                    id: 280,
                    count: 1,
                    damage: 0
                }),
                None,
            ]),
            None
        );
        assert_eq!(
            result_3x3([
                None,
                None,
                None,
                None,
                Some(Stack {
                    id: 280,
                    count: 1,
                    damage: 1
                }),
                None,
                None,
                Some(Stack {
                    id: 287,
                    count: 1,
                    damage: 0
                }),
                None,
            ]),
            None
        );
    }

    #[test]
    fn ingredient_counts_are_ignored_when_matching() {
        let ingot = |count| {
            Some(Stack {
                id: 265,
                count,
                damage: 0,
            })
        };
        assert_eq!(
            result_3x3([
                ingot(1),
                ingot(1),
                ingot(1),
                ingot(1),
                ingot(1),
                ingot(1),
                ingot(1),
                ingot(1),
                ingot(1)
            ]),
            Some(Stack {
                id: 42,
                count: 1,
                damage: 0
            })
        );
        let plank = |count| {
            Some(Stack {
                id: 5,
                count,
                damage: 0,
            })
        };
        assert_eq!(
            result_2x2([plank(1), plank(1), None, None]),
            Some(Stack {
                id: 72,
                count: 1,
                damage: 0
            })
        );
    }

    #[test]
    fn extra_items_wrong_positions_and_wrong_metadata_are_near_misses() {
        assert_eq!(
            result_2x2([
                Some(Stack {
                    id: 5,
                    count: 1,
                    damage: 0
                }),
                None,
                Some(Stack {
                    id: 280,
                    count: 1,
                    damage: 0
                }),
                Some(Stack {
                    id: 1,
                    count: 1,
                    damage: 0
                })
            ]),
            None,
            "extra item prevents a shaped match"
        );
        assert_eq!(
            result_3x3([
                Some(Stack {
                    id: 280,
                    count: 1,
                    damage: 0
                }),
                None,
                None,
                Some(Stack {
                    id: 5,
                    count: 1,
                    damage: 0
                }),
                None,
                None,
                None,
                Some(Stack {
                    id: 5,
                    count: 1,
                    damage: 0
                }),
                None
            ]),
            None,
            "wrong position breaks the pattern"
        );
        assert_eq!(
            result_2x2([
                Some(Stack {
                    id: 351,
                    count: 1,
                    damage: 4
                }),
                Some(Stack {
                    id: 35,
                    count: 1,
                    damage: 1
                }),
                None,
                None
            ]),
            None,
            "wrong wool metadata prevents a shapeless match"
        );
        assert_eq!(
            result_2x2([
                Some(Stack {
                    id: 351,
                    count: 1,
                    damage: 4
                }),
                Some(Stack {
                    id: 351,
                    count: 1,
                    damage: 1
                }),
                Some(Stack {
                    id: 1,
                    count: 1,
                    damage: 0
                }),
                None
            ]),
            None,
            "extra item prevents a shapeless match"
        );
    }

    #[test]
    fn registry_order_is_stable_shaped_first_then_shapeless() {
        for (position, recipe) in RECIPES.iter().enumerate() {
            assert_eq!(usize::from(recipe.index), position);
        }
        assert!(
            RECIPES[..SHAPED_COUNT]
                .iter()
                .all(|recipe| recipe.kind == Kind::Shaped)
        );
        assert!(
            RECIPES[SHAPED_COUNT..]
                .iter()
                .all(|recipe| recipe.kind == Kind::Shapeless)
        );
    }
}
