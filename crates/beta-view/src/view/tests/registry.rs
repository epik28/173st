//! Registry-level tests: full 256-ID coverage, no dormant render module,
//! native fixture proof per model, metadata-domain atomicity and the two
//! connected dormant routes (chest 54, lava 10/11).

use super::*;

use std::collections::BTreeSet;

use crate::view::block_registry::{
    BLOCK_ID_COUNT, BlockModel, BlockRenderClass, FluidKind, MetadataDomain, REGISTRY,
    UnsupportedReason, classify,
};

/// Every module the card requires the registry to route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RenderModule {
    Cactus,
    Crops,
    Door,
    Farmland,
    Fence,
    Ladder,
    Plant,
    PressurePlate,
    Rail,
    Redstone,
    Slab,
    Snow,
    Stairs,
    Torch,
    Portal,
    Fluid,
}

impl RenderModule {
    const ALL: [Self; 16] = [
        Self::Cactus,
        Self::Crops,
        Self::Door,
        Self::Farmland,
        Self::Fence,
        Self::Ladder,
        Self::Plant,
        Self::PressurePlate,
        Self::Rail,
        Self::Redstone,
        Self::Slab,
        Self::Snow,
        Self::Stairs,
        Self::Torch,
        Self::Portal,
        Self::Fluid,
    ];
}

fn module_of(class: BlockRenderClass) -> Option<RenderModule> {
    match class {
        BlockRenderClass::Air | BlockRenderClass::FullCube | BlockRenderClass::Unsupported(_) => {
            None
        }
        BlockRenderClass::Fluid(FluidKind::Water | FluidKind::Lava) => Some(RenderModule::Fluid),
        BlockRenderClass::CrossPlant => Some(RenderModule::Plant),
        BlockRenderClass::Special(model, _) => Some(match model {
            BlockModel::Cactus => RenderModule::Cactus,
            BlockModel::Crops => RenderModule::Crops,
            BlockModel::Door => RenderModule::Door,
            BlockModel::Farmland => RenderModule::Farmland,
            BlockModel::Fence => RenderModule::Fence,
            BlockModel::Ladder => RenderModule::Ladder,
            BlockModel::PressurePlate => RenderModule::PressurePlate,
            BlockModel::Rail => RenderModule::Rail,
            BlockModel::Redstone => RenderModule::Redstone,
            BlockModel::Slab => RenderModule::Slab,
            BlockModel::Snow => RenderModule::Snow,
            BlockModel::Stairs => RenderModule::Stairs,
            BlockModel::Torch => RenderModule::Torch,
            BlockModel::Portal => RenderModule::Portal,
        }),
    }
}

fn routed_ids(module: RenderModule) -> BTreeSet<u8> {
    (0..=255_u8)
        .filter(|&id| module_of(classify(id)) == Some(module))
        .collect()
}

/// Native fixture text consumed by each module's own tests. `include_str!`
/// makes a missing or renamed fixture a compile error, not a silent skip.
fn fixture_sources(module: RenderModule) -> &'static [&'static str] {
    match module {
        RenderModule::Cactus => &[include_str!(
            "../../../../../tests/fixtures/cactus_render/native.tsv"
        )],
        RenderModule::Crops => &[include_str!(
            "../../../../../tests/fixtures/crops_render/native.tsv"
        )],
        RenderModule::Door => &[include_str!(
            "../../../../../tests/fixtures/door_render/native.tsv"
        )],
        RenderModule::Farmland => &[include_str!(
            "../../../../../tests/fixtures/farmland_render/native.tsv"
        )],
        RenderModule::Fence => &[include_str!(
            "../../../../../tests/fixtures/fence_render/native.tsv"
        )],
        RenderModule::Ladder => &[include_str!(
            "../../../../../tests/fixtures/ladder_render/native.tsv"
        )],
        RenderModule::Plant => &[
            include_str!("../../../../../tests/fixtures/plant_render/native.tsv"),
            include_str!("../../../../../tests/fixtures/wild_plant_render/native.tsv"),
            include_str!("../../../../../tests/fixtures/tall_grass/native.tsv"),
            include_str!("../../../../../tests/fixtures/web_render/native.tsv"),
        ],
        RenderModule::PressurePlate => &[include_str!(
            "../../../../../tests/fixtures/pressure_plate_render/native.tsv"
        )],
        RenderModule::Rail => &[include_str!(
            "../../../../../tests/fixtures/rail_render/native.tsv"
        )],
        RenderModule::Redstone => &[
            include_str!("../../../../../tests/fixtures/redstone_render/native.tsv"),
            include_str!("../../../../../tests/fixtures/redstone_render_002/native.tsv"),
        ],
        RenderModule::Slab => &[include_str!(
            "../../../../../tests/fixtures/slab_render/native.tsv"
        )],
        RenderModule::Snow => &[include_str!(
            "../../../../../tests/fixtures/snow_layer_render/native.tsv"
        )],
        RenderModule::Stairs => &[include_str!(
            "../../../../../tests/fixtures/stairs_render/native.tsv"
        )],
        RenderModule::Torch => &[include_str!(
            "../../../../../tests/fixtures/torch_render/native.tsv"
        )],
        RenderModule::Portal => &[include_str!(
            "../../../../../tests/fixtures/dimensions/portal-native.tsv"
        )],
        RenderModule::Fluid => &[
            include_str!("../../../../../tests/fixtures/fluid/native.tsv"),
            include_str!("../../../../../tests/fixtures/lava_render/native.tsv"),
        ],
    }
}

/// A fixture `case` record names the block ID in one of its first fields.
fn case_records_id(source: &str, id: u8) -> bool {
    source
        .lines()
        .filter(|line| line.starts_with("case\t"))
        .any(|line| {
            line.split('\t')
                .skip(1)
                .take(3)
                .any(|field| field.parse::<u8>().ok() == Some(id))
        })
}

/// IDs whose native proof is not an ID-keyed `case` record.
///
/// - 31: `tall_grass/native.tsv` captures the cross model per metadata and
///   climate, not per block ID.
/// - 90: `dimensions/portal-native.tsv` captures the portal frame and its
///   activation, not a per-ID render case.
const NON_CASE_PROOFS: [(u8, &str); 2] = [(31, "tall grass cross model"), (90, "portal frame")];

#[test]
fn every_block_id_is_classified_exactly_once() {
    assert_eq!(REGISTRY.len(), BLOCK_ID_COUNT);
    assert_eq!(BLOCK_ID_COUNT, 256);
    for id in 0..=255_u8 {
        assert_eq!(classify(id), REGISTRY[usize::from(id)], "id {id}");
    }
    assert_eq!(classify(0), BlockRenderClass::Air);
    // IDs the pinned client does not register are explicitly unsupported.
    for id in 97..=255_u8 {
        assert_eq!(
            classify(id),
            BlockRenderClass::Unsupported(UnsupportedReason::NotInBetaRegistry),
            "id {id}"
        );
    }
    // Every ID the pinned client registers has a real entry, never the
    // 97..=255 default.
    for id in 0..=96_u8 {
        assert_ne!(
            classify(id),
            BlockRenderClass::Unsupported(UnsupportedReason::NotInBetaRegistry),
            "id {id} left at the unregistered default"
        );
    }
}

#[test]
fn native_render_types_agree_with_the_cube_classification() {
    let mut rows = 0;
    for line in include_str!("../../../../../tests/fixtures/view/block-registry-meta0.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let fields: Vec<_> = line.split('\t').collect();
        let id: u8 = fields[0].parse().expect("registry id");
        let render_type: i32 = fields[3].parse().expect("render type");
        let class = classify(id);
        if class == BlockRenderClass::FullCube {
            assert_eq!(
                render_type, 0,
                "full cube {id} must use native render type 0"
            );
        }
        if render_type != 0 {
            assert_ne!(
                class,
                BlockRenderClass::FullCube,
                "id {id} has native render type {render_type}, not a cube"
            );
        }
        rows += 1;
    }
    assert_eq!(rows, 96, "native registry rows 1..=96");
}

#[test]
fn narrowed_metadata_domains_are_pinned_to_the_proven_values() {
    let narrowed: Vec<_> = (0..=255_u8)
        .filter_map(|id| match classify(id) {
            BlockRenderClass::Special(model, domain) if domain != MetadataDomain::ALL => {
                Some((id, model, domain.mask()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        narrowed,
        vec![
            (29, BlockModel::Redstone, 0x3f3f),
            (33, BlockModel::Redstone, 0x3f3f),
            (34, BlockModel::Redstone, 0x003f),
            (36, BlockModel::Redstone, 0x003f),
            (53, BlockModel::Stairs, 0x000f),
            (54, BlockModel::Redstone, 0x000f),
            (65, BlockModel::Ladder, 0x003c),
            (67, BlockModel::Stairs, 0x000f),
            (69, BlockModel::Redstone, 0x007f),
            (77, BlockModel::Redstone, 0x007f),
        ]
    );
}

#[test]
fn no_accepted_render_module_is_dormant() {
    let referenced: BTreeSet<_> = (0..=255_u8)
        .filter_map(|id| module_of(classify(id)))
        .collect();
    for module in RenderModule::ALL {
        assert!(
            referenced.contains(&module),
            "{module:?} is exported but the registry never routes to it"
        );
    }
    assert_eq!(referenced.len(), RenderModule::ALL.len());
}

#[test]
fn every_routed_id_has_a_native_fixture_proof() {
    for module in RenderModule::ALL {
        let sources = fixture_sources(module);
        assert!(!sources.is_empty(), "{module:?}");
        for id in routed_ids(module) {
            if NON_CASE_PROOFS.iter().any(|(special, _)| *special == id) {
                continue;
            }
            assert!(
                sources.iter().any(|source| case_records_id(source, id)),
                "{module:?} ID {id} has no case record in its native fixtures"
            );
        }
    }
    assert!(
        fixture_sources(RenderModule::Portal)
            .iter()
            .any(|source| source.contains("portal=90"))
    );
    assert!(
        fixture_sources(RenderModule::Plant)
            .iter()
            .any(|source| source.contains("tall grass"))
    );
}

#[test]
fn special_metadata_outside_its_domain_is_atomically_unsupported() {
    let mut checked = 0;
    for id in 0..=255_u8 {
        let BlockRenderClass::Special(model, domain) = classify(id) else {
            continue;
        };
        checked += 1;
        for metadata in 0..16_u8 {
            let scene = blocks_scene(&[(0, 64, 0, id, metadata)], vec![]);
            let mesh = scene.mesh(MeshLimits::default()).unwrap();
            if domain.contains(metadata) {
                assert_eq!(
                    mesh.unsupported_blocks, 0,
                    "id {id} meta {metadata} is in the {model:?} domain"
                );
            } else {
                assert_eq!(
                    mesh.unsupported_blocks, 1,
                    "id {id} meta {metadata} is outside the {model:?} domain"
                );
                assert!(mesh.vertices.is_empty(), "id {id} meta {metadata}");
                assert!(mesh.indices.is_empty(), "id {id} meta {metadata}");
            }
        }
    }
    assert!(checked >= 20, "only {checked} special IDs");
}

#[test]
fn no_non_air_id_is_silently_dropped() {
    for id in 1..=255_u8 {
        let class = classify(id);
        let scene = blocks_scene(&[(0, 64, 0, id, 0)], vec![]);
        let mesh = scene.mesh(MeshLimits::default()).unwrap();
        // These classes are deliberately empty here: water belongs to the
        // fluid pass, the portal to its own pass, and the moving piston is
        // natively a no-draw block.
        let deliberately_empty = matches!(class, BlockRenderClass::Fluid(FluidKind::Water))
            || matches!(class, BlockRenderClass::Special(BlockModel::Portal, _))
            || id == 36;
        if deliberately_empty {
            assert!(mesh.vertices.is_empty(), "id {id}");
            assert_eq!(mesh.unsupported_blocks, 0, "id {id}");
        } else if mesh.vertices.is_empty() {
            assert_eq!(
                mesh.unsupported_blocks, 1,
                "id {id} vanished silently as {class:?}"
            );
        }
        if let BlockRenderClass::Unsupported(reason) = class {
            assert!(!reason.message().is_empty());
            assert_eq!(mesh.unsupported_blocks, 1, "id {id} {reason:?}");
        }
    }
}

#[test]
fn chest_54_reproduces_the_pinned_redstone_chest_model() {
    let corpus = include_str!("../../../../../tests/fixtures/redstone_render/native.tsv");
    for metadata in 0..=3_u8 {
        let scene = blocks_scene(&[(0, 64, 0, 54, metadata)], vec![]);
        let mesh = scene.mesh(MeshLimits::default()).unwrap();
        assert_eq!(mesh.unsupported_blocks, 0, "chest meta {metadata}");
        let name = format!("chest-{metadata}");
        let expected: Vec<_> = corpus
            .lines()
            .map(|line| line.split('\t').collect::<Vec<_>>())
            .filter(|fields| fields[0] == "vertex" && fields[1] == name)
            .map(|fields| {
                (
                    [0, 1, 2].map(|i| u32::from_str_radix(fields[3 + i], 16).unwrap()),
                    [0, 1].map(|i| u32::from_str_radix(fields[6 + i], 16).unwrap()),
                    u32::from_str_radix(fields[8], 16).unwrap(),
                )
            })
            .collect();
        assert_eq!(expected.len(), 30, "chest meta {metadata} fixture count");
        assert_eq!(mesh.vertices.len(), expected.len());
        for (vertex, (position, uv, color)) in mesh.vertices.iter().zip(expected) {
            assert_eq!(vertex.position.map(f32::to_bits), position);
            assert_eq!(vertex.uv.map(f32::to_bits), uv);
            assert_eq!(vertex.tint, color_tint(color));
            assert_eq!(vertex.shade, 1.0);
        }
        assert_eq!(mesh.visible_faces, 5);
    }
}

#[test]
fn lava_10_11_reach_the_fluid_mesh_through_the_accepted_path() {
    for id in [8_u8, 9, 10, 11] {
        let scene = blocks_scene(&[(0, 64, 0, id, 0)], vec![]);
        let fluid = scene.fluid_mesh(MeshLimits::default()).unwrap();
        let expected = fluid::mesh(
            0,
            64,
            0,
            fluid::FluidNeighborhood {
                center: fluid::FluidCell { id, metadata: 0 },
                below: None,
                above: None,
                east: None,
                west: None,
                north: None,
                south: None,
                north_east: None,
                north_west: None,
                south_east: None,
                south_west: None,
            },
        )
        .unwrap();
        assert_eq!(fluid, expected, "id {id}");
        assert!(!fluid.vertices.is_empty(), "id {id}");
    }
    // Lava keeps its accepted depth-writing opaque vertices; water does not.
    for id in [10_u8, 11] {
        assert!(
            !blocks_scene(&[(0, 64, 0, id, 0)], vec![])
                .mesh(MeshLimits::default())
                .unwrap()
                .vertices
                .is_empty(),
            "lava {id} left the opaque pass"
        );
    }
    for id in [8_u8, 9] {
        assert!(
            blocks_scene(&[(0, 64, 0, id, 0)], vec![])
                .mesh(MeshLimits::default())
                .unwrap()
                .vertices
                .is_empty(),
            "water {id} entered the opaque pass"
        );
    }
}

fn wire_words(vertices: &[crate::redstone::RedstoneVertex]) -> Vec<[u32; 5]> {
    vertices
        .iter()
        .map(|vertex| {
            [
                vertex.position[0].to_bits(),
                vertex.position[1].to_bits(),
                vertex.position[2].to_bits(),
                vertex.uv[0].to_bits(),
                vertex.uv[1].to_bits(),
            ]
        })
        .collect()
}

fn wire_height_words(mesh: &crate::view::vertex::Mesh) -> Vec<[u32; 5]> {
    mesh.vertices
        .iter()
        .filter(|vertex| vertex.position[1].to_bits() == 0x4280_0800)
        .map(|vertex| {
            [
                vertex.position[0].to_bits(),
                vertex.position[1].to_bits(),
                vertex.position[2].to_bits(),
                vertex.uv[0].to_bits(),
                vertex.uv[1].to_bits(),
            ]
        })
        .collect()
}

#[test]
fn redstone_neighbour_context_reaches_wire_connections_and_culling() {
    use crate::redstone::{self, NeighborBlock, RedstoneNeighbors};

    let wire = NeighborBlock {
        id: 55,
        metadata: 0,
        opaque: false,
    };
    let stone = NeighborBlock {
        id: 1,
        metadata: 0,
        opaque: true,
    };

    // Wire next to wire: soft connections on both sides.
    let scene = blocks_scene(&[(0, 64, 0, 55, 0), (1, 64, 0, 55, 0)], vec![]);
    let mesh = scene.mesh(MeshLimits::default()).unwrap();
    assert_eq!(mesh.unsupported_blocks, 0);
    let east = redstone::render_with_neighbors(
        55,
        0,
        &RedstoneNeighbors {
            east: wire,
            ..RedstoneNeighbors::EMPTY
        },
        [0, 64, 0],
    )
    .unwrap();
    let west = redstone::render_with_neighbors(
        55,
        0,
        &RedstoneNeighbors {
            west: wire,
            ..RedstoneNeighbors::EMPTY
        },
        [1, 64, 0],
    )
    .unwrap();
    let mut expected = wire_words(&east.vertices);
    expected.extend(wire_words(&west.vertices));
    expected.sort();
    let mut got = wire_height_words(&mesh);
    got.sort();
    assert_eq!(got, expected, "wire-to-wire scene");

    // Wire next to an opaque stone cube: the connection is opaque, so the
    // captured soft-mask geometry stays at mask 0.
    let scene = blocks_scene(&[(0, 64, 0, 55, 0), (1, 64, 0, 1, 0)], vec![mapping(1)]);
    let mesh = scene.mesh(MeshLimits::default()).unwrap();
    assert_eq!(mesh.unsupported_blocks, 0);
    let isolated = redstone::render_with_neighbors(
        55,
        0,
        &RedstoneNeighbors {
            east: stone,
            ..RedstoneNeighbors::EMPTY
        },
        [0, 64, 0],
    )
    .unwrap();
    assert_eq!(wire_height_words(&mesh), wire_words(&isolated.vertices));
}
