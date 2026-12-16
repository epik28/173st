//! Explicit ID -> render class table for every Beta block ID byte.
//!
//! Beta 1.7.3 stores a block ID as one byte, so all 256 possible values are
//! classified here exactly once. [`crate::Scene::mesh`] and
//! [`crate::Scene::fluid_mesh`] dispatch from this table: there is no wildcard
//! arm that turns an unknown ID into air or into a cube. IDs the pinned client
//! does not register are [`UnsupportedReason::NotInBetaRegistry`], never air.
//!
//! A class records the native render model, not a promise that the model is
//! fully implemented:
//!
//! - [`BlockRenderClass::FullCube`] is the standard render-type-0 cube path.
//!   It stays driven by the caller-provided [`crate::BlockMapping`], so a
//!   full cube with no accepted mapping is still counted in
//!   [`crate::Mesh::unsupported_blocks`] instead of being invented.
//! - [`BlockRenderClass::Special`] names a proven `beta-view` model and the
//!   exact metadata nibble values that model was pinned for. Metadata outside
//!   that domain is unsupported as a whole: no vertices are emitted.
//! - [`BlockRenderClass::Unsupported`] carries the reason the ID is not drawn.
//!
//! Native evidence for the models lives under `tests/fixtures/`; the registry
//! only records which accepted model owns an ID and which metadata values it
//! was proven for.

/// Number of distinct block IDs one Beta block byte can hold.
pub const BLOCK_ID_COUNT: usize = 256;

/// Liquid family. Both are meshed by [`crate::fluid`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FluidKind {
    /// IDs 8 (flowing) and 9 (still).
    Water,
    /// IDs 10 (flowing) and 11 (still).
    Lava,
}

/// Proven non-cube `beta-view` models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BlockModel {
    Cactus,
    Crops,
    Door,
    Farmland,
    Fence,
    Ladder,
    PressurePlate,
    Rail,
    Redstone,
    Slab,
    Snow,
    Stairs,
    Torch,
    Portal,
}

/// Inclusive set of metadata nibble values an accepted model was proven for.
///
/// Stored as a 16-bit mask, so sparse native domains are exact and cheap.
/// Metadata is a nibble, so values above 15 are never in any domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MetadataDomain(u16);

impl MetadataDomain {
    /// Every value a metadata nibble can hold.
    pub const ALL: Self = Self(0xffff);

    /// No value at all.
    pub const NONE: Self = Self(0);

    /// Contiguous inclusive range `first..=last`.
    ///
    /// # Panics
    ///
    /// Panics in const context when `first > last` or `last > 15`.
    pub const fn range(first: u8, last: u8) -> Self {
        assert!(first <= last);
        assert!(last < 16);
        let mut mask = 0_u16;
        let mut value = first;
        while value <= last {
            mask |= 1 << value;
            value += 1;
        }
        Self(mask)
    }

    /// Whether `metadata` is a proven value of the model.
    #[must_use]
    pub const fn contains(self, metadata: u8) -> bool {
        metadata < 16 && self.0 & (1 << metadata) != 0
    }

    /// Raw 16-bit mask, bit `n` set when metadata `n` is accepted.
    #[must_use]
    pub const fn mask(self) -> u16 {
        self.0
    }

    /// Sparse domain from a raw 16-bit mask (bit `n` = metadata `n`).
    pub const fn from_mask(mask: u16) -> Self {
        Self(mask)
    }

    /// Union of two proven domains.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Why an ID has no accepted render model. Every reason is a statement about
/// the pinned native client, not a temporary build error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnsupportedReason {
    /// `uu.m[id]` is null: Beta 1.7.3 has no block at this ID.
    NotInBetaRegistry,
    /// The native renderer draws it in a separate render type/pass that
    /// `beta-view` does not implement (bed, fire, signs).
    RenderTypeNotIntegrated,
    /// Native render type 0 but a partial model; no `beta-view` model is
    /// proven for it (cake, trapdoor).
    PartialModelNotProven,
    /// Geometry depends on neighbour context that the accepted native corpus
    /// does not pin (redstone wire connections).
    NeighborContextRequired,
    /// A native model is proven in isolation but not integrated into the
    /// scene pass (lever, button, repeater, pistons, piston head).
    ModelNotIntegrated,
}

impl UnsupportedReason {
    /// One-line human-readable reason for counters and diagnostics.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotInBetaRegistry => "no block is registered at this ID in Beta 1.7.3",
            Self::RenderTypeNotIntegrated => {
                "native render type uses a separate pass beta-view does not implement"
            }
            Self::PartialModelNotProven => "native partial model has no proven beta-view model",
            Self::NeighborContextRequired => {
                "geometry needs neighbour context the accepted corpus does not pin"
            }
            Self::ModelNotIntegrated => {
                "native model is proven in isolation but not integrated into the scene"
            }
        }
    }
}

/// What `beta-view` does with one block ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BlockRenderClass {
    /// Nothing exists at the ID; never drawn.
    Air,
    /// Standard render-type-0 full cube through the accepted mapping path.
    FullCube,
    /// Water or lava, meshed by [`crate::fluid`].
    Fluid(FluidKind),
    /// Cross-shaped plant geometry (flowers, saplings, web, tall grass, reed).
    CrossPlant,
    /// A proven model and the metadata values it was pinned for.
    Special(BlockModel, MetadataDomain),
    /// No accepted model, with the reason.
    Unsupported(UnsupportedReason),
}

impl BlockRenderClass {
    /// Metadata values this class accepts.
    ///
    /// Only [`Self::Special`] carries a narrowed domain; every other class is
    /// defined for all 16 nibble values (or ignores metadata entirely).
    #[must_use]
    pub const fn metadata_domain(self) -> MetadataDomain {
        match self {
            Self::Special(_, domain) => domain,
            Self::Air
            | Self::FullCube
            | Self::Fluid(_)
            | Self::CrossPlant
            | Self::Unsupported(_) => MetadataDomain::ALL,
        }
    }

    /// Whether `metadata` is inside this class's proven domain.
    #[must_use]
    pub const fn accepts_metadata(self, metadata: u8) -> bool {
        self.metadata_domain().contains(metadata)
    }

    /// Whether the ID is explicitly unsupported.
    #[must_use]
    pub const fn is_unsupported(self) -> bool {
        matches!(self, Self::Unsupported(_))
    }
}

/// Complete table, indexed by block ID.
pub const REGISTRY: [BlockRenderClass; BLOCK_ID_COUNT] = registry_table();

/// Class of one block ID (`0..=255`; a `u8` cannot be out of range).
#[must_use]
pub const fn classify(id: u8) -> BlockRenderClass {
    REGISTRY[id as usize]
}

// Every ID the pinned client registers (0..=96) is assigned explicitly. The
// default initialiser is reached only by 97..=255, which `uu.m` leaves null;
// `tests::every_block_id_is_classified_exactly_once` fails if an ID below 97
// is ever left at that default. `block-registry-meta0.tsv` pins the native IDs.
const fn registry_table() -> [BlockRenderClass; BLOCK_ID_COUNT] {
    use BlockModel as Model;
    use BlockRenderClass::{Air, CrossPlant, Fluid, FullCube, Special, Unsupported};
    use FluidKind::{Lava, Water};
    use MetadataDomain as Domain;
    use UnsupportedReason::{NotInBetaRegistry, PartialModelNotProven, RenderTypeNotIntegrated};

    let mut table = [Unsupported(NotInBetaRegistry); BLOCK_ID_COUNT];

    table[0] = Air;

    // Standard render-type-0 full cubes (opaque or texture-transparent).
    table[1] = FullCube; // stone
    table[2] = FullCube; // grass
    table[3] = FullCube; // dirt
    table[4] = FullCube; // cobblestone
    table[5] = FullCube; // planks
    table[7] = FullCube; // bedrock
    table[12] = FullCube; // sand
    table[13] = FullCube; // gravel
    table[14] = FullCube; // gold ore
    table[15] = FullCube; // iron ore
    table[16] = FullCube; // coal ore
    table[17] = FullCube; // log
    table[18] = FullCube; // leaves
    table[19] = FullCube; // sponge
    table[20] = FullCube; // glass
    table[21] = FullCube; // lapis ore
    table[22] = FullCube; // lapis block
    table[23] = FullCube; // dispenser
    table[24] = FullCube; // sandstone
    table[25] = FullCube; // note block
    table[35] = FullCube; // wool
    table[41] = FullCube; // gold block
    table[42] = FullCube; // iron block
    table[43] = FullCube; // double slab
    table[45] = FullCube; // bricks
    table[46] = FullCube; // TNT
    table[47] = FullCube; // bookshelf
    table[48] = FullCube; // mossy cobblestone
    table[49] = FullCube; // obsidian
    table[52] = FullCube; // mob spawner
    table[56] = FullCube; // diamond ore
    table[57] = FullCube; // diamond block
    table[58] = FullCube; // crafting table
    table[61] = FullCube; // furnace
    table[62] = FullCube; // burning furnace
    table[73] = FullCube; // redstone ore
    table[74] = FullCube; // glowing redstone ore
    table[79] = FullCube; // ice
    table[80] = FullCube; // snow block
    table[82] = FullCube; // clay
    table[84] = FullCube; // jukebox
    table[86] = FullCube; // pumpkin
    table[87] = FullCube; // netherrack
    table[88] = FullCube; // soul sand
    table[89] = FullCube; // glowstone
    table[91] = FullCube; // jack-o-lantern
    table[95] = FullCube; // locked chest

    // Cross-shaped plants: sapling, web, tall grass, dead bush, flowers,
    // mushrooms, reed.
    table[6] = CrossPlant;
    table[30] = CrossPlant;
    table[31] = CrossPlant;
    table[32] = CrossPlant;
    table[37] = CrossPlant;
    table[38] = CrossPlant;
    table[39] = CrossPlant;
    table[40] = CrossPlant;
    table[83] = CrossPlant;

    // Fluids: both families go through `fluid::mesh`.
    table[8] = Fluid(Water);
    table[9] = Fluid(Water);
    table[10] = Fluid(Lava);
    table[11] = Fluid(Lava);

    // Proven partial/custom models. Narrow domains are the values the native
    // model actually draws: stairs only 0..=3 (higher metadata emits nothing),
    // ladders only the four wall facings 2..=5, chest only 0..=3.
    table[27] = Special(Model::Rail, Domain::ALL); // powered rail
    table[28] = Special(Model::Rail, Domain::ALL); // detector rail
    table[44] = Special(Model::Slab, Domain::ALL);
    table[50] = Special(Model::Torch, Domain::ALL);
    table[53] = Special(Model::Stairs, Domain::range(0, 3)); // wood stairs
    table[54] = Special(Model::Redstone, Domain::range(0, 3)); // chest
    table[55] = Special(Model::Redstone, Domain::ALL); // redstone wire (neighbour mask)
    table[59] = Special(Model::Crops, Domain::ALL); // wheat
    table[60] = Special(Model::Farmland, Domain::ALL);
    table[64] = Special(Model::Door, Domain::ALL); // wooden door
    table[65] = Special(Model::Ladder, Domain::range(2, 5));
    table[66] = Special(Model::Rail, Domain::ALL); // plain rail
    table[67] = Special(Model::Stairs, Domain::range(0, 3)); // stone stairs
    table[69] = Special(Model::Redstone, Domain::range(0, 6)); // lever
    table[70] = Special(Model::PressurePlate, Domain::ALL); // stone plate
    table[71] = Special(Model::Door, Domain::ALL); // iron door
    table[72] = Special(Model::PressurePlate, Domain::ALL); // wooden plate
    table[75] = Special(Model::Torch, Domain::ALL); // redstone torch off
    table[76] = Special(Model::Torch, Domain::ALL); // redstone torch on
    table[77] = Special(Model::Redstone, Domain::range(0, 6)); // button
    table[78] = Special(Model::Snow, Domain::ALL); // snow layer
    table[81] = Special(Model::Cactus, Domain::ALL);
    table[85] = Special(Model::Fence, Domain::ALL);
    table[90] = Special(Model::Portal, Domain::ALL);
    table[93] = Special(Model::Redstone, Domain::ALL); // repeater off (direction + delay)
    table[94] = Special(Model::Redstone, Domain::ALL); // repeater on
    // Moving piston renders nothing natively (render type -1); the model is
    // reached only to reproduce that explicit empty result.
    table[36] = Special(Model::Redstone, Domain::range(0, 5));

    // Registered natively but not proven by an accepted beta-view corpus.
    table[26] = Unsupported(RenderTypeNotIntegrated); // bed
    table[29] = Special(
        Model::Redstone,
        Domain::range(0, 5).union(Domain::range(8, 13)),
    ); // sticky piston
    table[33] = Special(
        Model::Redstone,
        Domain::range(0, 5).union(Domain::range(8, 13)),
    ); // piston
    table[34] = Special(Model::Redstone, Domain::range(0, 5)); // piston head
    table[51] = Unsupported(RenderTypeNotIntegrated); // fire
    table[63] = Unsupported(RenderTypeNotIntegrated); // sign
    table[68] = Unsupported(RenderTypeNotIntegrated); // wall sign
    table[92] = Unsupported(PartialModelNotProven); // cake
    table[96] = Unsupported(PartialModelNotProven); // trapdoor

    table
}
