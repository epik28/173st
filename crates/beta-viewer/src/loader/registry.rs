use std::collections::{BTreeMap, BTreeSet};

use beta_core::chunk::BlockData;
use beta_view::{BlockMapping, BlockStateKey, SceneChunk};

use super::ProbeError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct State {
    pub(super) id: u8,
    pub(super) meta: u8,
    pub(super) above: i16,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Neighbor {
    pub(super) id: u8,
    pub(super) meta: u8,
    pub(super) face: u8,
    pub(super) other: u8,
    pub(super) other_meta: u8,
}

pub(super) fn observed_rows(
    chunks: &[SceneChunk],
    min_x: i32,
    min_z: i32,
) -> Result<(BTreeSet<State>, BTreeSet<Neighbor>), ProbeError> {
    let map: BTreeMap<_, _> = chunks.iter().map(|c| ((c.x, c.z), &c.data)).collect();
    let block = |x: i32, y: i32, z: i32| -> Result<BlockData, ProbeError> {
        if !(0..128).contains(&y) {
            return Ok(BlockData::default());
        }
        let (cx, lx) = (x >> 4, (x & 15) as u8);
        let (cz, lz) = (z >> 4, (z & 15) as u8);
        match map.get(&(cx, cz)) {
            Some(data) => data
                .get(lx, y as u8, lz)
                .map_err(|e| ProbeError::Core(e.to_string())),
            None => Ok(BlockData::default()),
        }
    };
    let mut states = BTreeSet::new();
    let mut neighbors = BTreeSet::new();
    let deltas = [
        (0, -1, 0),
        (0, 1, 0),
        (0, 0, -1),
        (0, 0, 1),
        (-1, 0, 0),
        (1, 0, 0),
    ];
    for cz in min_z..min_z + 5 {
        for cx in min_x..min_x + 5 {
            let data = map[&(cx, cz)];
            for x in 0..16_u8 {
                for z in 0..16_u8 {
                    for y in 0..128_u8 {
                        let b = data
                            .get(x, y, z)
                            .map_err(|e| ProbeError::Core(e.to_string()))?;
                        if b.id == 0 {
                            continue;
                        }
                        let wx = cx * 16 + i32::from(x);
                        let wy = i32::from(y);
                        let wz = cz * 16 + i32::from(z);
                        let above = block(wx, wy + 1, wz)?.id;
                        let key = if b.id == 2 { i16::from(above) } else { -1 };
                        states.insert(State {
                            id: b.id,
                            meta: b.metadata,
                            above: key,
                        });
                        for (face, (dx, dy, dz)) in deltas.into_iter().enumerate() {
                            let n = block(wx + dx, wy + dy, wz + dz)?;
                            neighbors.insert(Neighbor {
                                id: b.id,
                                meta: b.metadata,
                                face: face as u8,
                                other: n.id,
                                other_meta: n.metadata,
                            });
                        }
                    }
                }
            }
        }
    }
    Ok((states, neighbors))
}

pub(super) fn visibility(row: Neighbor) -> Result<u8, ProbeError> {
    native_registry()
        .1
        .get(&row)
        .copied()
        .ok_or_else(|| ProbeError::UnsupportedCase(format!("neighbor {row:?}")))
}

pub(super) fn mapping_for_state(state: State) -> Option<BlockMapping> {
    native_registry().0.get(&state).cloned()
}

pub(super) fn mapping_registry() -> Vec<BlockMapping> {
    let mut mappings: Vec<_> = native_registry().0.values().cloned().collect();
    // Grass's world-aware side texture depends only on whether the material
    // above is snow. The native live-scene registry records only observed
    // neighbors, so edited scenes also need a default and both snow cases.
    let mut grass = mapping_for_state(State {
        id: 2,
        meta: 0,
        above: 0,
    })
    .expect("native grass mapping");
    grass.key.above_id = None;
    mappings.push(grass.clone());
    for above in [78, 80] {
        let mut snowy = grass.clone();
        snowy.key.above_id = Some(above);
        snowy.tiles = [2, 0, 68, 68, 68, 68];
        mappings.push(snowy);
    }
    // Native context-independent cubes with full [0,1] bounds and opaque tiles.
    // Keep these viewer-only additions out of the strict observed-scene registry.
    for (id, tiles) in [
        (4, [16; 6]),
        (5, [4; 6]),
        (22, [144; 6]),
        (41, [23; 6]),
        (42, [22; 6]),
        (45, [7; 6]),
        (47, [4, 4, 35, 35, 35, 35]),
        (48, [36; 6]),
        (57, [24; 6]),
        (58, [4, 43, 60, 59, 60, 59]),
        (80, [66; 6]),
        (82, [72; 6]),
        (87, [103; 6]),
        // Hellsand (`uu.bd`, DIMENSIONS-003-A02): native constructor
        // argument 104, between hellrock 103 and glowstone 105.
        (88, [104; 6]),
        (89, [105; 6]),
    ] {
        mappings.push(BlockMapping {
            key: BlockStateKey {
                id,
                metadata: 0,
                above_id: None,
            },
            render_type: 0,
            opaque: true,
            full_cube: true,
            alpha_opaque_faces: [true; 6],
            tiles,
            supported: true,
        });
    }
    // Metadata-dependent log and wool textures, checked against the native client.
    // The historical strict registry already owns log metadata 0 and 2.
    for metadata in 0..16 {
        if metadata != 0 && metadata != 2 {
            let side = if metadata == 1 { 116 } else { 20 };
            mappings.push(BlockMapping {
                key: BlockStateKey {
                    id: 17,
                    metadata,
                    above_id: None,
                },
                render_type: 0,
                opaque: true,
                full_cube: true,
                alpha_opaque_faces: [true; 6],
                tiles: [21, 21, side, side, side, side],
                supported: true,
            });
        }
        let tile = [
            64, 210, 194, 178, 162, 146, 130, 114, 225, 209, 193, 177, 161, 145, 129, 113,
        ][usize::from(metadata)];
        mappings.push(BlockMapping {
            key: BlockStateKey {
                id: 35,
                metadata,
                above_id: None,
            },
            render_type: 0,
            opaque: true,
            full_cube: true,
            alpha_opaque_faces: [true; 6],
            tiles: [tile; 6],
            supported: true,
        });
    }
    mappings
}

pub(super) fn native_registry() -> &'static (BTreeMap<State, BlockMapping>, BTreeMap<Neighbor, u8>)
{
    use std::sync::OnceLock;
    static REGISTRY: OnceLock<(BTreeMap<State, BlockMapping>, BTreeMap<Neighbor, u8>)> =
        OnceLock::new();
    REGISTRY.get_or_init(|| {
        // Reviewed rows from direct calls to the pinned original client's uu methods.
        // This is registry data, not a loaded expected-output fixture. Runtime results
        // are selected from actual world blocks and their six real neighbors.
        let mut states = BTreeMap::new();
        let mut neighbors = BTreeMap::new();
        for line in NATIVE_REGISTRY.lines() {
            let f: Vec<_> = line.split('\t').collect();
            if f.first() == Some(&"state") && f.len() == 10 {
                let id = f[1].parse::<u8>().expect("registry id");
                let meta = f[2].parse::<u8>().expect("registry meta");
                let above = f[3].parse::<i16>().expect("registry context");
                let render_type = f[4].parse::<u8>().expect("registry render type");
                let opaque = f[5] == "1";
                let full_cube = f[6] == "1";
                let mut alpha = [false; 6];
                for (i, ch) in f[7].bytes().enumerate() {
                    alpha[i] = ch == b'1';
                }
                let mut tiles = [0_u16; 6];
                for (i, tile) in f[8].split(',').enumerate() {
                    tiles[i] = tile.parse().expect("registry tile");
                }
                let supported = f[9] == "1";
                let key = State { id, meta, above };
                states.insert(
                    key,
                    BlockMapping {
                        key: BlockStateKey {
                            id,
                            metadata: meta,
                            above_id: (above >= 0).then_some(above as u8),
                        },
                        render_type,
                        opaque,
                        full_cube,
                        alpha_opaque_faces: alpha,
                        tiles,
                        supported,
                    },
                );
            } else if f.first() == Some(&"neighbor") && f.len() == 7 {
                let key = Neighbor {
                    id: f[1].parse().expect("source id"),
                    meta: f[2].parse().expect("source meta"),
                    face: f[3].parse().expect("face"),
                    other: f[4].parse().expect("neighbor id"),
                    other_meta: f[5].parse().expect("neighbor meta"),
                };
                neighbors.insert(key, f[6].parse().expect("visibility"));
            }
        }
        (states, neighbors)
    })
}

const NATIVE_REGISTRY: &str = r#"state	1	0	-1	0	1	1	111111	1,1,1,1,1,1	1
state	2	0	0	0	1	1	111111	2,0,3,3,3,3	1
state	2	0	17	0	1	1	111111	2,0,3,3,3,3	1
state	2	0	18	0	1	1	111111	2,0,3,3,3,3	1
state	2	0	31	0	1	1	111111	2,0,3,3,3,3	1
state	2	0	37	0	1	1	111111	2,0,3,3,3,3	1
state	3	0	-1	0	1	1	111111	2,2,2,2,2,2	1
state	7	0	-1	0	1	1	111111	17,17,17,17,17,17	1
state	8	4	-1	4	0	0	000000	205,205,206,206,206,206	0
state	8	5	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	0	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	1	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	2	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	3	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	4	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	5	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	6	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	7	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	9	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	10	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	11	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	12	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	13	-1	4	0	0	000000	205,205,206,206,206,206	0
state	9	14	-1	4	0	0	000000	205,205,206,206,206,206	0
state	10	0	-1	4	0	0	111111	237,237,238,238,238,238	0
state	11	0	-1	4	0	0	111111	237,237,238,238,238,238	0
state	11	2	-1	4	0	0	111111	237,237,238,238,238,238	0
state	11	4	-1	4	0	0	111111	237,237,238,238,238,238	0
state	11	6	-1	4	0	0	111111	237,237,238,238,238,238	0
state	12	0	-1	0	1	1	111111	18,18,18,18,18,18	1
state	13	0	-1	0	1	1	111111	19,19,19,19,19,19	1
state	14	0	-1	0	1	1	111111	32,32,32,32,32,32	1
state	15	0	-1	0	1	1	111111	33,33,33,33,33,33	1
state	16	0	-1	0	1	1	111111	34,34,34,34,34,34	1
state	17	0	-1	0	1	1	111111	21,21,20,20,20,20	1
state	17	2	-1	0	1	1	111111	21,21,117,117,117,117	1
state	18	0	-1	0	1	1	000000	52,52,52,52,52,52	0
state	18	2	-1	0	1	1	000000	52,52,52,52,52,52	0
state	18	8	-1	0	1	1	000000	52,52,52,52,52,52	0
state	18	10	-1	0	1	1	000000	52,52,52,52,52,52	0
state	21	0	-1	0	1	1	111111	160,160,160,160,160,160	1
state	24	0	-1	0	1	1	111111	208,176,192,192,192,192	1
state	31	1	-1	1	0	0	000000	39,39,39,39,39,39	0
state	31	2	-1	1	0	0	000000	56,56,56,56,56,56	0
state	37	0	-1	1	0	0	000000	13,13,13,13,13,13	0
state	39	0	-1	1	0	0	000000	29,29,29,29,29,29	0
state	40	0	-1	1	0	0	000000	28,28,28,28,28,28	0
state	49	0	-1	0	1	1	111111	37,37,37,37,37,37	1
state	56	0	-1	0	1	1	111111	50,50,50,50,50,50	1
state	73	0	-1	0	1	1	111111	51,51,51,51,51,51	1
neighbor	1	0	0	0	0	1
neighbor	1	0	0	1	0	0
neighbor	1	0	0	3	0	0
neighbor	1	0	0	7	0	0
neighbor	1	0	0	9	0	1
neighbor	1	0	0	9	1	1
neighbor	1	0	0	9	2	1
neighbor	1	0	0	9	3	1
neighbor	1	0	0	9	4	1
neighbor	1	0	0	9	5	1
neighbor	1	0	0	11	0	1
neighbor	1	0	0	13	0	0
neighbor	1	0	0	14	0	0
neighbor	1	0	0	15	0	0
neighbor	1	0	0	16	0	0
neighbor	1	0	0	21	0	0
neighbor	1	0	0	56	0	0
neighbor	1	0	0	73	0	0
neighbor	1	0	1	0	0	1
neighbor	1	0	1	1	0	0
neighbor	1	0	1	3	0	0
neighbor	1	0	1	7	0	0
neighbor	1	0	1	8	4	1
neighbor	1	0	1	8	5	1
neighbor	1	0	1	9	0	1
neighbor	1	0	1	9	1	1
neighbor	1	0	1	9	2	1
neighbor	1	0	1	9	3	1
neighbor	1	0	1	9	4	1
neighbor	1	0	1	9	5	1
neighbor	1	0	1	9	6	1
neighbor	1	0	1	9	7	1
neighbor	1	0	1	9	9	1
neighbor	1	0	1	9	10	1
neighbor	1	0	1	9	11	1
neighbor	1	0	1	9	12	1
neighbor	1	0	1	9	13	1
neighbor	1	0	1	9	14	1
neighbor	1	0	1	10	0	1
neighbor	1	0	1	11	0	1
neighbor	1	0	1	11	2	1
neighbor	1	0	1	11	4	1
neighbor	1	0	1	11	6	1
neighbor	1	0	1	12	0	0
neighbor	1	0	1	13	0	0
neighbor	1	0	1	14	0	0
neighbor	1	0	1	15	0	0
neighbor	1	0	1	16	0	0
neighbor	1	0	1	21	0	0
neighbor	1	0	1	24	0	0
neighbor	1	0	1	40	0	1
neighbor	1	0	1	49	0	0
neighbor	1	0	1	56	0	0
neighbor	1	0	1	73	0	0
neighbor	1	0	2	0	0	1
neighbor	1	0	2	1	0	0
neighbor	1	0	2	3	0	0
neighbor	1	0	2	7	0	0
neighbor	1	0	2	8	5	1
neighbor	1	0	2	9	0	1
neighbor	1	0	2	9	1	1
neighbor	1	0	2	9	2	1
neighbor	1	0	2	9	3	1
neighbor	1	0	2	9	4	1
neighbor	1	0	2	9	5	1
neighbor	1	0	2	9	6	1
neighbor	1	0	2	9	7	1
neighbor	1	0	2	9	9	1
neighbor	1	0	2	9	10	1
neighbor	1	0	2	9	11	1
neighbor	1	0	2	9	14	1
neighbor	1	0	2	10	0	1
neighbor	1	0	2	11	0	1
neighbor	1	0	2	11	2	1
neighbor	1	0	2	11	6	1
neighbor	1	0	2	12	0	0
neighbor	1	0	2	13	0	0
neighbor	1	0	2	14	0	0
neighbor	1	0	2	15	0	0
neighbor	1	0	2	16	0	0
neighbor	1	0	2	21	0	0
neighbor	1	0	2	24	0	0
neighbor	1	0	2	49	0	0
neighbor	1	0	2	56	0	0
neighbor	1	0	2	73	0	0
neighbor	1	0	3	0	0	1
neighbor	1	0	3	1	0	0
neighbor	1	0	3	3	0	0
neighbor	1	0	3	7	0	0
neighbor	1	0	3	9	0	1
neighbor	1	0	3	9	1	1
neighbor	1	0	3	9	2	1
neighbor	1	0	3	9	3	1
neighbor	1	0	3	9	4	1
neighbor	1	0	3	9	5	1
neighbor	1	0	3	9	6	1
neighbor	1	0	3	9	7	1
neighbor	1	0	3	9	9	1
neighbor	1	0	3	9	11	1
neighbor	1	0	3	9	12	1
neighbor	1	0	3	9	13	1
neighbor	1	0	3	10	0	1
neighbor	1	0	3	11	0	1
neighbor	1	0	3	11	2	1
neighbor	1	0	3	11	4	1
neighbor	1	0	3	11	6	1
neighbor	1	0	3	12	0	0
neighbor	1	0	3	13	0	0
neighbor	1	0	3	14	0	0
neighbor	1	0	3	15	0	0
neighbor	1	0	3	16	0	0
neighbor	1	0	3	21	0	0
neighbor	1	0	3	24	0	0
neighbor	1	0	3	56	0	0
neighbor	1	0	3	73	0	0
neighbor	1	0	4	0	0	1
neighbor	1	0	4	1	0	0
neighbor	1	0	4	2	0	0
neighbor	1	0	4	3	0	0
neighbor	1	0	4	7	0	0
neighbor	1	0	4	8	5	1
neighbor	1	0	4	9	0	1
neighbor	1	0	4	9	1	1
neighbor	1	0	4	9	2	1
neighbor	1	0	4	9	3	1
neighbor	1	0	4	9	5	1
neighbor	1	0	4	9	6	1
neighbor	1	0	4	9	9	1
neighbor	1	0	4	9	12	1
neighbor	1	0	4	9	13	1
neighbor	1	0	4	10	0	1
neighbor	1	0	4	11	0	1
neighbor	1	0	4	12	0	0
neighbor	1	0	4	13	0	0
neighbor	1	0	4	14	0	0
neighbor	1	0	4	15	0	0
neighbor	1	0	4	16	0	0
neighbor	1	0	4	21	0	0
neighbor	1	0	4	24	0	0
neighbor	1	0	4	56	0	0
neighbor	1	0	4	73	0	0
neighbor	1	0	5	0	0	1
neighbor	1	0	5	1	0	0
neighbor	1	0	5	3	0	0
neighbor	1	0	5	7	0	0
neighbor	1	0	5	9	0	1
neighbor	1	0	5	9	1	1
neighbor	1	0	5	9	2	1
neighbor	1	0	5	9	3	1
neighbor	1	0	5	9	4	1
neighbor	1	0	5	9	5	1
neighbor	1	0	5	9	6	1
neighbor	1	0	5	9	9	1
neighbor	1	0	5	9	10	1
neighbor	1	0	5	9	11	1
neighbor	1	0	5	9	13	1
neighbor	1	0	5	9	14	1
neighbor	1	0	5	10	0	1
neighbor	1	0	5	11	0	1
neighbor	1	0	5	11	6	1
neighbor	1	0	5	12	0	0
neighbor	1	0	5	13	0	0
neighbor	1	0	5	14	0	0
neighbor	1	0	5	15	0	0
neighbor	1	0	5	16	0	0
neighbor	1	0	5	21	0	0
neighbor	1	0	5	24	0	0
neighbor	1	0	5	49	0	0
neighbor	1	0	5	56	0	0
neighbor	1	0	5	73	0	0
neighbor	2	0	0	3	0	0
neighbor	2	0	1	0	0	1
neighbor	2	0	1	17	0	0
neighbor	2	0	1	18	0	0
neighbor	2	0	1	18	2	0
neighbor	2	0	1	18	8	0
neighbor	2	0	1	31	1	1
neighbor	2	0	1	31	2	1
neighbor	2	0	1	37	0	1
neighbor	2	0	2	0	0	1
neighbor	2	0	2	2	0	0
neighbor	2	0	2	3	0	0
neighbor	2	0	2	17	0	0
neighbor	2	0	2	17	2	0
neighbor	2	0	2	18	0	0
neighbor	2	0	2	31	1	1
neighbor	2	0	2	31	2	1
neighbor	2	0	2	37	0	1
neighbor	2	0	3	0	0	1
neighbor	2	0	3	2	0	0
neighbor	2	0	3	3	0	0
neighbor	2	0	3	17	0	0
neighbor	2	0	3	17	2	0
neighbor	2	0	3	18	0	0
neighbor	2	0	3	18	2	0
neighbor	2	0	3	31	1	1
neighbor	2	0	3	31	2	1
neighbor	2	0	4	0	0	1
neighbor	2	0	4	2	0	0
neighbor	2	0	4	3	0	0
neighbor	2	0	4	17	0	0
neighbor	2	0	4	17	2	0
neighbor	2	0	4	18	0	0
neighbor	2	0	4	18	2	0
neighbor	2	0	4	18	8	0
neighbor	2	0	4	31	1	1
neighbor	2	0	4	31	2	1
neighbor	2	0	4	37	0	1
neighbor	2	0	5	0	0	1
neighbor	2	0	5	1	0	0
neighbor	2	0	5	2	0	0
neighbor	2	0	5	3	0	0
neighbor	2	0	5	17	0	0
neighbor	2	0	5	31	1	1
neighbor	2	0	5	31	2	1
neighbor	3	0	0	0	0	1
neighbor	3	0	0	1	0	0
neighbor	3	0	0	3	0	0
neighbor	3	0	0	7	0	0
neighbor	3	0	0	10	0	1
neighbor	3	0	0	11	0	1
neighbor	3	0	0	13	0	0
neighbor	3	0	0	14	0	0
neighbor	3	0	0	15	0	0
neighbor	3	0	0	16	0	0
neighbor	3	0	0	21	0	0
neighbor	3	0	0	56	0	0
neighbor	3	0	0	73	0	0
neighbor	3	0	1	0	0	1
neighbor	3	0	1	1	0	0
neighbor	3	0	1	2	0	0
neighbor	3	0	1	3	0	0
neighbor	3	0	1	7	0	0
neighbor	3	0	1	9	0	1
neighbor	3	0	1	9	1	1
neighbor	3	0	1	9	9	1
neighbor	3	0	1	9	10	1
neighbor	3	0	1	10	0	1
neighbor	3	0	1	11	0	1
neighbor	3	0	1	12	0	0
neighbor	3	0	1	13	0	0
neighbor	3	0	1	14	0	0
neighbor	3	0	1	15	0	0
neighbor	3	0	1	16	0	0
neighbor	3	0	1	17	0	0
neighbor	3	0	1	17	2	0
neighbor	3	0	1	21	0	0
neighbor	3	0	1	24	0	0
neighbor	3	0	1	56	0	0
neighbor	3	0	1	73	0	0
neighbor	3	0	2	0	0	1
neighbor	3	0	2	1	0	0
neighbor	3	0	2	2	0	0
neighbor	3	0	2	3	0	0
neighbor	3	0	2	7	0	0
neighbor	3	0	2	9	0	1
neighbor	3	0	2	9	1	1
neighbor	3	0	2	9	9	1
neighbor	3	0	2	10	0	1
neighbor	3	0	2	11	0	1
neighbor	3	0	2	12	0	0
neighbor	3	0	2	13	0	0
neighbor	3	0	2	14	0	0
neighbor	3	0	2	15	0	0
neighbor	3	0	2	16	0	0
neighbor	3	0	2	24	0	0
neighbor	3	0	2	31	1	1
neighbor	3	0	2	31	2	1
neighbor	3	0	2	56	0	0
neighbor	3	0	2	73	0	0
neighbor	3	0	3	0	0	1
neighbor	3	0	3	1	0	0
neighbor	3	0	3	2	0	0
neighbor	3	0	3	3	0	0
neighbor	3	0	3	7	0	0
neighbor	3	0	3	9	0	1
neighbor	3	0	3	9	10	1
neighbor	3	0	3	10	0	1
neighbor	3	0	3	11	0	1
neighbor	3	0	3	12	0	0
neighbor	3	0	3	13	0	0
neighbor	3	0	3	14	0	0
neighbor	3	0	3	15	0	0
neighbor	3	0	3	16	0	0
neighbor	3	0	3	24	0	0
neighbor	3	0	3	31	1	1
neighbor	3	0	3	56	0	0
neighbor	3	0	3	73	0	0
neighbor	3	0	4	0	0	1
neighbor	3	0	4	1	0	0
neighbor	3	0	4	2	0	0
neighbor	3	0	4	3	0	0
neighbor	3	0	4	7	0	0
neighbor	3	0	4	9	0	1
neighbor	3	0	4	9	1	1
neighbor	3	0	4	9	2	1
neighbor	3	0	4	9	3	1
neighbor	3	0	4	9	9	1
neighbor	3	0	4	9	10	1
neighbor	3	0	4	9	11	1
neighbor	3	0	4	10	0	1
neighbor	3	0	4	11	0	1
neighbor	3	0	4	12	0	0
neighbor	3	0	4	13	0	0
neighbor	3	0	4	14	0	0
neighbor	3	0	4	15	0	0
neighbor	3	0	4	16	0	0
neighbor	3	0	4	17	0	0
neighbor	3	0	4	21	0	0
neighbor	3	0	4	24	0	0
neighbor	3	0	4	31	1	1
neighbor	3	0	4	56	0	0
neighbor	3	0	4	73	0	0
neighbor	3	0	5	0	0	1
neighbor	3	0	5	1	0	0
neighbor	3	0	5	2	0	0
neighbor	3	0	5	3	0	0
neighbor	3	0	5	7	0	0
neighbor	3	0	5	9	0	1
neighbor	3	0	5	11	0	1
neighbor	3	0	5	12	0	0
neighbor	3	0	5	13	0	0
neighbor	3	0	5	14	0	0
neighbor	3	0	5	15	0	0
neighbor	3	0	5	16	0	0
neighbor	3	0	5	21	0	0
neighbor	3	0	5	24	0	0
neighbor	3	0	5	31	1	1
neighbor	3	0	5	73	0	0
neighbor	7	0	0	0	0	1
neighbor	7	0	0	1	0	0
neighbor	7	0	0	3	0	0
neighbor	7	0	0	7	0	0
neighbor	7	0	0	13	0	0
neighbor	7	0	0	15	0	0
neighbor	7	0	0	16	0	0
neighbor	7	0	0	56	0	0
neighbor	7	0	0	73	0	0
neighbor	7	0	1	0	0	1
neighbor	7	0	1	1	0	0
neighbor	7	0	1	3	0	0
neighbor	7	0	1	7	0	0
neighbor	7	0	1	9	0	1
neighbor	7	0	1	13	0	0
neighbor	7	0	1	14	0	0
neighbor	7	0	1	15	0	0
neighbor	7	0	1	16	0	0
neighbor	7	0	1	56	0	0
neighbor	7	0	1	73	0	0
neighbor	7	0	2	0	0	1
neighbor	7	0	2	1	0	0
neighbor	7	0	2	3	0	0
neighbor	7	0	2	7	0	0
neighbor	7	0	2	9	0	1
neighbor	7	0	2	13	0	0
neighbor	7	0	2	14	0	0
neighbor	7	0	2	15	0	0
neighbor	7	0	2	16	0	0
neighbor	7	0	2	56	0	0
neighbor	7	0	2	73	0	0
neighbor	7	0	3	0	0	1
neighbor	7	0	3	1	0	0
neighbor	7	0	3	3	0	0
neighbor	7	0	3	7	0	0
neighbor	7	0	3	9	0	1
neighbor	7	0	3	13	0	0
neighbor	7	0	3	14	0	0
neighbor	7	0	3	15	0	0
neighbor	7	0	3	16	0	0
neighbor	7	0	3	56	0	0
neighbor	7	0	3	73	0	0
neighbor	7	0	4	0	0	1
neighbor	7	0	4	1	0	0
neighbor	7	0	4	3	0	0
neighbor	7	0	4	7	0	0
neighbor	7	0	4	9	0	1
neighbor	7	0	4	13	0	0
neighbor	7	0	4	14	0	0
neighbor	7	0	4	15	0	0
neighbor	7	0	4	16	0	0
neighbor	7	0	4	56	0	0
neighbor	7	0	4	73	0	0
neighbor	7	0	5	0	0	1
neighbor	7	0	5	1	0	0
neighbor	7	0	5	3	0	0
neighbor	7	0	5	7	0	0
neighbor	7	0	5	9	0	1
neighbor	7	0	5	13	0	0
neighbor	7	0	5	14	0	0
neighbor	7	0	5	15	0	0
neighbor	7	0	5	16	0	0
neighbor	7	0	5	56	0	0
neighbor	7	0	5	73	0	0
neighbor	8	4	0	1	0	0
neighbor	8	4	1	0	0	1
neighbor	8	4	2	9	3	1
neighbor	8	4	3	9	5	1
neighbor	8	4	4	9	5	1
neighbor	8	4	5	9	3	1
neighbor	8	5	0	1	0	0
neighbor	8	5	1	0	0	1
neighbor	8	5	2	9	4	1
neighbor	8	5	3	0	0	1
neighbor	8	5	3	1	0	0
neighbor	8	5	4	9	4	1
neighbor	8	5	4	9	6	1
neighbor	8	5	5	1	0	0
neighbor	8	5	5	9	6	1
neighbor	9	0	0	1	0	0
neighbor	9	0	0	3	0	0
neighbor	9	0	0	7	0	0
neighbor	9	0	0	9	0	1
neighbor	9	0	0	12	0	0
neighbor	9	0	0	13	0	0
neighbor	9	0	0	15	0	0
neighbor	9	0	0	16	0	0
neighbor	9	0	0	56	0	0
neighbor	9	0	0	73	0	0
neighbor	9	0	1	0	0	1
neighbor	9	0	1	1	0	1
neighbor	9	0	1	9	0	1
neighbor	9	0	2	0	0	1
neighbor	9	0	2	1	0	0
neighbor	9	0	2	3	0	0
neighbor	9	0	2	7	0	0
neighbor	9	0	2	9	0	1
neighbor	9	0	2	9	1	1
neighbor	9	0	2	12	0	0
neighbor	9	0	2	13	0	0
neighbor	9	0	2	16	0	0
neighbor	9	0	3	0	0	1
neighbor	9	0	3	1	0	0
neighbor	9	0	3	3	0	0
neighbor	9	0	3	7	0	0
neighbor	9	0	3	9	0	1
neighbor	9	0	3	12	0	0
neighbor	9	0	3	13	0	0
neighbor	9	0	4	0	0	1
neighbor	9	0	4	1	0	0
neighbor	9	0	4	3	0	0
neighbor	9	0	4	7	0	0
neighbor	9	0	4	9	0	1
neighbor	9	0	4	9	1	1
neighbor	9	0	4	12	0	0
neighbor	9	0	4	13	0	0
neighbor	9	0	5	0	0	1
neighbor	9	0	5	1	0	0
neighbor	9	0	5	3	0	0
neighbor	9	0	5	7	0	0
neighbor	9	0	5	9	0	1
neighbor	9	0	5	9	1	1
neighbor	9	0	5	12	0	0
neighbor	9	0	5	13	0	0
neighbor	9	0	5	16	0	0
neighbor	9	1	0	1	0	0
neighbor	9	1	0	3	0	0
neighbor	9	1	0	9	2	1
neighbor	9	1	0	9	9	1
neighbor	9	1	0	49	0	0
neighbor	9	1	1	0	0	1
neighbor	9	1	1	1	0	1
neighbor	9	1	2	0	0	1
neighbor	9	1	2	1	0	0
neighbor	9	1	2	9	1	1
neighbor	9	1	2	9	2	1
neighbor	9	1	2	9	9	1
neighbor	9	1	2	9	11	1
neighbor	9	1	2	9	12	1
neighbor	9	1	2	9	13	1
neighbor	9	1	3	0	0	1
neighbor	9	1	3	1	0	0
neighbor	9	1	3	3	0	0
neighbor	9	1	3	9	0	1
neighbor	9	1	3	9	1	1
neighbor	9	1	3	9	2	1
neighbor	9	1	3	9	9	1
neighbor	9	1	3	9	10	1
neighbor	9	1	3	9	11	1
neighbor	9	1	3	9	13	1
neighbor	9	1	4	0	0	1
neighbor	9	1	4	1	0	0
neighbor	9	1	4	9	0	1
neighbor	9	1	4	9	2	1
neighbor	9	1	4	9	9	1
neighbor	9	1	4	9	10	1
neighbor	9	1	4	9	11	1
neighbor	9	1	5	0	0	1
neighbor	9	1	5	1	0	0
neighbor	9	1	5	3	0	0
neighbor	9	1	5	9	0	1
neighbor	9	1	5	9	2	1
neighbor	9	1	5	9	9	1
neighbor	9	1	5	9	10	1
neighbor	9	1	5	9	11	1
neighbor	9	1	5	9	12	1
neighbor	9	1	5	9	13	1
neighbor	9	1	5	21	0	0
neighbor	9	2	0	1	0	0
neighbor	9	2	0	9	10	1
neighbor	9	2	0	11	0	1
neighbor	9	2	0	13	0	0
neighbor	9	2	0	14	0	0
neighbor	9	2	0	49	0	0
neighbor	9	2	1	0	0	1
neighbor	9	2	1	1	0	1
neighbor	9	2	1	9	1	1
neighbor	9	2	1	9	5	1
neighbor	9	2	2	0	0	1
neighbor	9	2	2	1	0	0
neighbor	9	2	2	9	1	1
neighbor	9	2	2	9	2	1
neighbor	9	2	2	9	3	1
neighbor	9	2	3	0	0	1
neighbor	9	2	3	1	0	0
neighbor	9	2	3	9	1	1
neighbor	9	2	3	9	2	1
neighbor	9	2	3	9	3	1
neighbor	9	2	3	9	5	1
neighbor	9	2	4	0	0	1
neighbor	9	2	4	1	0	0
neighbor	9	2	4	9	1	1
neighbor	9	2	4	9	3	1
neighbor	9	2	5	0	0	1
neighbor	9	2	5	1	0	0
neighbor	9	2	5	3	0	0
neighbor	9	2	5	9	1	1
neighbor	9	2	5	9	3	1
neighbor	9	3	0	1	0	0
neighbor	9	3	0	9	11	1
neighbor	9	3	0	11	0	1
neighbor	9	3	0	13	0	0
neighbor	9	3	0	49	0	0
neighbor	9	3	1	0	0	1
neighbor	9	3	1	1	0	1
neighbor	9	3	2	0	0	1
neighbor	9	3	2	1	0	0
neighbor	9	3	2	9	2	1
neighbor	9	3	2	9	4	1
neighbor	9	3	3	0	0	1
neighbor	9	3	3	1	0	0
neighbor	9	3	3	8	4	1
neighbor	9	3	3	9	2	1
neighbor	9	3	3	9	4	1
neighbor	9	3	4	0	0	1
neighbor	9	3	4	1	0	0
neighbor	9	3	4	8	4	1
neighbor	9	3	4	9	2	1
neighbor	9	3	4	9	4	1
neighbor	9	3	4	9	13	1
neighbor	9	3	5	0	0	1
neighbor	9	3	5	1	0	0
neighbor	9	3	5	3	0	0
neighbor	9	3	5	9	2	1
neighbor	9	3	5	9	4	1
neighbor	9	4	0	1	0	0
neighbor	9	4	0	9	12	1
neighbor	9	4	0	11	0	1
neighbor	9	4	0	13	0	0
neighbor	9	4	0	49	0	0
neighbor	9	4	1	0	0	1
neighbor	9	4	1	1	0	1
neighbor	9	4	2	0	0	1
neighbor	9	4	2	1	0	0
neighbor	9	4	2	9	3	1
neighbor	9	4	2	9	4	1
neighbor	9	4	2	9	5	1
neighbor	9	4	3	0	0	1
neighbor	9	4	3	1	0	0
neighbor	9	4	3	8	5	1
neighbor	9	4	3	9	3	1
neighbor	9	4	3	9	4	1
neighbor	9	4	3	9	5	1
neighbor	9	4	4	0	0	1
neighbor	9	4	4	1	0	0
neighbor	9	4	4	9	3	1
neighbor	9	4	4	9	5	1
neighbor	9	4	4	9	14	1
neighbor	9	4	5	0	0	1
neighbor	9	4	5	8	5	1
neighbor	9	4	5	9	3	1
neighbor	9	4	5	9	5	1
neighbor	9	4	5	13	0	0
neighbor	9	5	0	1	0	0
neighbor	9	5	0	9	2	1
neighbor	9	5	0	9	13	1
neighbor	9	5	0	11	0	1
neighbor	9	5	0	13	0	0
neighbor	9	5	1	0	0	1
neighbor	9	5	1	1	0	1
neighbor	9	5	2	0	0	1
neighbor	9	5	2	1	0	0
neighbor	9	5	2	8	4	1
neighbor	9	5	2	9	2	1
neighbor	9	5	2	9	4	1
neighbor	9	5	2	9	5	1
neighbor	9	5	2	9	6	1
neighbor	9	5	3	0	0	1
neighbor	9	5	3	1	0	0
neighbor	9	5	3	9	4	1
neighbor	9	5	3	9	5	1
neighbor	9	5	3	9	6	1
neighbor	9	5	3	15	0	0
neighbor	9	5	4	0	0	1
neighbor	9	5	4	1	0	0
neighbor	9	5	4	9	4	1
neighbor	9	5	4	9	6	1
neighbor	9	5	5	0	0	1
neighbor	9	5	5	1	0	0
neighbor	9	5	5	8	4	1
neighbor	9	5	5	9	4	1
neighbor	9	5	5	9	6	1
neighbor	9	6	0	1	0	0
neighbor	9	6	0	9	14	1
neighbor	9	6	0	13	0	0
neighbor	9	6	1	0	0	1
neighbor	9	6	2	1	0	0
neighbor	9	6	2	9	5	1
neighbor	9	6	2	9	6	1
neighbor	9	6	2	9	7	1
neighbor	9	6	2	13	0	0
neighbor	9	6	3	0	0	1
neighbor	9	6	3	1	0	0
neighbor	9	6	3	9	5	1
neighbor	9	6	3	9	6	1
neighbor	9	6	3	9	7	1
neighbor	9	6	3	13	0	0
neighbor	9	6	4	1	0	0
neighbor	9	6	4	8	5	1
neighbor	9	6	4	9	5	1
neighbor	9	6	4	9	7	1
neighbor	9	6	4	13	0	0
neighbor	9	6	5	0	0	1
neighbor	9	6	5	1	0	0
neighbor	9	6	5	8	5	1
neighbor	9	6	5	9	5	1
neighbor	9	6	5	9	7	1
neighbor	9	7	0	1	0	0
neighbor	9	7	0	13	0	0
neighbor	9	7	1	0	0	1
neighbor	9	7	2	0	0	1
neighbor	9	7	2	1	0	0
neighbor	9	7	2	9	6	1
neighbor	9	7	3	0	0	1
neighbor	9	7	3	1	0	0
neighbor	9	7	3	9	6	1
neighbor	9	7	3	13	0	0
neighbor	9	7	4	0	0	1
neighbor	9	7	4	9	6	1
neighbor	9	7	4	13	0	0
neighbor	9	7	5	0	0	1
neighbor	9	7	5	9	6	1
neighbor	9	9	0	1	0	0
neighbor	9	9	0	3	0	0
neighbor	9	9	0	9	9	1
neighbor	9	9	1	9	1	1
neighbor	9	9	1	9	9	1
neighbor	9	9	2	0	0	1
neighbor	9	9	2	1	0	0
neighbor	9	9	2	9	1	1
neighbor	9	9	2	9	10	1
neighbor	9	9	3	0	0	1
neighbor	9	9	3	1	0	0
neighbor	9	9	3	3	0	0
neighbor	9	9	3	9	1	1
neighbor	9	9	4	0	0	1
neighbor	9	9	4	1	0	0
neighbor	9	9	4	9	1	1
neighbor	9	9	5	0	0	1
neighbor	9	9	5	1	0	0
neighbor	9	9	5	3	0	0
neighbor	9	9	5	9	1	1
neighbor	9	9	5	21	0	0
neighbor	9	10	0	1	0	0
neighbor	9	10	0	3	0	0
neighbor	9	10	1	9	2	1
neighbor	9	10	2	3	0	0
neighbor	9	10	2	9	1	1
neighbor	9	10	3	1	0	0
neighbor	9	10	3	9	9	1
neighbor	9	10	4	1	0	0
neighbor	9	10	4	9	1	1
neighbor	9	10	5	3	0	0
neighbor	9	10	5	9	1	1
neighbor	9	11	0	1	0	0
neighbor	9	11	0	14	0	0
neighbor	9	11	1	9	3	1
neighbor	9	11	2	1	0	0
neighbor	9	11	2	9	1	1
neighbor	9	11	2	14	0	0
neighbor	9	11	3	1	0	0
neighbor	9	11	3	9	1	1
neighbor	9	11	4	1	0	0
neighbor	9	11	4	9	1	1
neighbor	9	11	5	0	0	1
neighbor	9	11	5	3	0	0
neighbor	9	11	5	9	1	1
neighbor	9	11	5	14	0	0
neighbor	9	12	0	1	0	0
neighbor	9	12	0	9	12	1
neighbor	9	12	1	9	4	1
neighbor	9	12	1	9	12	1
neighbor	9	12	2	1	0	0
neighbor	9	12	3	0	0	1
neighbor	9	12	3	9	1	1
neighbor	9	12	4	0	0	1
neighbor	9	12	4	9	1	1
neighbor	9	12	5	1	0	0
neighbor	9	13	0	1	0	0
neighbor	9	13	1	9	5	1
neighbor	9	13	2	1	0	0
neighbor	9	13	2	9	1	1
neighbor	9	13	3	9	1	1
neighbor	9	13	3	9	14	1
neighbor	9	13	4	1	0	0
neighbor	9	13	4	9	1	1
neighbor	9	13	5	1	0	0
neighbor	9	13	5	9	3	1
neighbor	9	14	0	1	0	0
neighbor	9	14	1	9	6	1
neighbor	9	14	2	9	13	1
neighbor	9	14	3	1	0	0
neighbor	9	14	4	1	0	0
neighbor	9	14	5	9	4	1
neighbor	10	0	0	1	0	0
neighbor	10	0	0	3	0	0
neighbor	10	0	0	11	0	1
neighbor	10	0	1	0	0	1
neighbor	10	0	1	3	0	1
neighbor	10	0	1	11	0	1
neighbor	10	0	2	1	0	0
neighbor	10	0	2	3	0	0
neighbor	10	0	2	10	0	1
neighbor	10	0	2	11	0	1
neighbor	10	0	3	1	0	0
neighbor	10	0	3	3	0	0
neighbor	10	0	3	10	0	1
neighbor	10	0	3	11	0	1
neighbor	10	0	4	1	0	0
neighbor	10	0	4	10	0	1
neighbor	10	0	4	11	0	1
neighbor	10	0	5	1	0	0
neighbor	10	0	5	3	0	0
neighbor	10	0	5	10	0	1
neighbor	10	0	5	11	0	1
neighbor	11	0	0	1	0	0
neighbor	11	0	0	3	0	0
neighbor	11	0	0	10	0	1
neighbor	11	0	0	11	0	1
neighbor	11	0	0	13	0	0
neighbor	11	0	0	16	0	0
neighbor	11	0	0	73	0	0
neighbor	11	0	1	0	0	1
neighbor	11	0	1	1	0	1
neighbor	11	0	1	3	0	1
neighbor	11	0	1	9	2	1
neighbor	11	0	1	9	3	1
neighbor	11	0	1	9	4	1
neighbor	11	0	1	9	5	1
neighbor	11	0	1	10	0	1
neighbor	11	0	1	11	0	1
neighbor	11	0	2	1	0	0
neighbor	11	0	2	3	0	0
neighbor	11	0	2	10	0	1
neighbor	11	0	2	11	0	1
neighbor	11	0	2	13	0	0
neighbor	11	0	2	15	0	0
neighbor	11	0	2	16	0	0
neighbor	11	0	2	73	0	0
neighbor	11	0	3	1	0	0
neighbor	11	0	3	3	0	0
neighbor	11	0	3	10	0	1
neighbor	11	0	3	11	0	1
neighbor	11	0	3	13	0	0
neighbor	11	0	3	15	0	0
neighbor	11	0	3	49	0	0
neighbor	11	0	3	73	0	0
neighbor	11	0	4	1	0	0
neighbor	11	0	4	3	0	0
neighbor	11	0	4	10	0	1
neighbor	11	0	4	11	0	1
neighbor	11	0	4	13	0	0
neighbor	11	0	4	15	0	0
neighbor	11	0	4	16	0	0
neighbor	11	0	4	49	0	0
neighbor	11	0	4	73	0	0
neighbor	11	0	5	1	0	0
neighbor	11	0	5	3	0	0
neighbor	11	0	5	10	0	1
neighbor	11	0	5	11	0	1
neighbor	11	0	5	13	0	0
neighbor	11	2	0	1	0	0
neighbor	11	2	1	0	0	1
neighbor	11	2	2	1	0	0
neighbor	11	2	3	1	0	0
neighbor	11	2	4	0	0	1
neighbor	11	2	5	11	4	1
neighbor	11	4	0	1	0	0
neighbor	11	4	1	0	0	1
neighbor	11	4	2	1	0	0
neighbor	11	4	3	11	6	1
neighbor	11	4	4	11	2	1
neighbor	11	4	5	11	6	1
neighbor	11	6	0	1	0	0
neighbor	11	6	1	0	0	1
neighbor	11	6	2	1	0	0
neighbor	11	6	2	11	4	1
neighbor	11	6	3	0	0	1
neighbor	11	6	3	1	0	0
neighbor	11	6	4	1	0	0
neighbor	11	6	4	11	4	1
neighbor	11	6	5	0	0	1
neighbor	12	0	0	1	0	0
neighbor	12	0	0	3	0	0
neighbor	12	0	0	12	0	0
neighbor	12	0	0	13	0	0
neighbor	12	0	0	15	0	0
neighbor	12	0	0	16	0	0
neighbor	12	0	0	24	0	0
neighbor	12	0	1	0	0	1
neighbor	12	0	1	9	0	1
neighbor	12	0	1	12	0	0
neighbor	12	0	2	0	0	1
neighbor	12	0	2	1	0	0
neighbor	12	0	2	3	0	0
neighbor	12	0	2	9	0	1
neighbor	12	0	2	12	0	0
neighbor	12	0	2	16	0	0
neighbor	12	0	2	24	0	0
neighbor	12	0	3	0	0	1
neighbor	12	0	3	1	0	0
neighbor	12	0	3	3	0	0
neighbor	12	0	3	9	0	1
neighbor	12	0	3	12	0	0
neighbor	12	0	3	13	0	0
neighbor	12	0	3	16	0	0
neighbor	12	0	3	24	0	0
neighbor	12	0	4	0	0	1
neighbor	12	0	4	1	0	0
neighbor	12	0	4	3	0	0
neighbor	12	0	4	9	0	1
neighbor	12	0	4	12	0	0
neighbor	12	0	4	16	0	0
neighbor	12	0	4	24	0	0
neighbor	12	0	5	0	0	1
neighbor	12	0	5	1	0	0
neighbor	12	0	5	3	0	0
neighbor	12	0	5	9	0	1
neighbor	12	0	5	12	0	0
neighbor	12	0	5	13	0	0
neighbor	12	0	5	16	0	0
neighbor	12	0	5	24	0	0
neighbor	13	0	0	0	0	1
neighbor	13	0	0	1	0	0
neighbor	13	0	0	3	0	0
neighbor	13	0	0	7	0	0
neighbor	13	0	0	13	0	0
neighbor	13	0	0	14	0	0
neighbor	13	0	0	15	0	0
neighbor	13	0	0	16	0	0
neighbor	13	0	0	73	0	0
neighbor	13	0	1	0	0	1
neighbor	13	0	1	1	0	0
neighbor	13	0	1	3	0	0
neighbor	13	0	1	7	0	0
neighbor	13	0	1	9	0	1
neighbor	13	0	1	9	2	1
neighbor	13	0	1	9	3	1
neighbor	13	0	1	9	4	1
neighbor	13	0	1	9	5	1
neighbor	13	0	1	9	6	1
neighbor	13	0	1	9	7	1
neighbor	13	0	1	11	0	1
neighbor	13	0	1	12	0	0
neighbor	13	0	1	13	0	0
neighbor	13	0	1	15	0	0
neighbor	13	0	1	16	0	0
neighbor	13	0	1	24	0	0
neighbor	13	0	1	73	0	0
neighbor	13	0	2	0	0	1
neighbor	13	0	2	1	0	0
neighbor	13	0	2	3	0	0
neighbor	13	0	2	7	0	0
neighbor	13	0	2	9	0	1
neighbor	13	0	2	9	6	1
neighbor	13	0	2	9	7	1
neighbor	13	0	2	11	0	1
neighbor	13	0	2	12	0	0
neighbor	13	0	2	13	0	0
neighbor	13	0	2	15	0	0
neighbor	13	0	2	16	0	0
neighbor	13	0	2	24	0	0
neighbor	13	0	2	73	0	0
neighbor	13	0	3	0	0	1
neighbor	13	0	3	1	0	0
neighbor	13	0	3	3	0	0
neighbor	13	0	3	7	0	0
neighbor	13	0	3	9	0	1
neighbor	13	0	3	9	6	1
neighbor	13	0	3	11	0	1
neighbor	13	0	3	13	0	0
neighbor	13	0	3	14	0	0
neighbor	13	0	3	15	0	0
neighbor	13	0	3	16	0	0
neighbor	13	0	3	24	0	0
neighbor	13	0	3	56	0	0
neighbor	13	0	3	73	0	0
neighbor	13	0	4	0	0	1
neighbor	13	0	4	1	0	0
neighbor	13	0	4	3	0	0
neighbor	13	0	4	7	0	0
neighbor	13	0	4	9	0	1
neighbor	13	0	4	9	4	1
neighbor	13	0	4	11	0	1
neighbor	13	0	4	12	0	0
neighbor	13	0	4	13	0	0
neighbor	13	0	4	14	0	0
neighbor	13	0	4	15	0	0
neighbor	13	0	4	16	0	0
neighbor	13	0	4	24	0	0
neighbor	13	0	4	73	0	0
neighbor	13	0	5	0	0	1
neighbor	13	0	5	1	0	0
neighbor	13	0	5	3	0	0
neighbor	13	0	5	7	0	0
neighbor	13	0	5	9	0	1
neighbor	13	0	5	9	6	1
neighbor	13	0	5	9	7	1
neighbor	13	0	5	11	0	1
neighbor	13	0	5	13	0	0
neighbor	13	0	5	15	0	0
neighbor	13	0	5	16	0	0
neighbor	13	0	5	21	0	0
neighbor	13	0	5	24	0	0
neighbor	13	0	5	73	0	0
neighbor	14	0	0	0	0	1
neighbor	14	0	0	1	0	0
neighbor	14	0	0	3	0	0
neighbor	14	0	0	7	0	0
neighbor	14	0	0	14	0	0
neighbor	14	0	0	15	0	0
neighbor	14	0	0	16	0	0
neighbor	14	0	1	1	0	0
neighbor	14	0	1	3	0	0
neighbor	14	0	1	9	2	1
neighbor	14	0	1	9	11	1
neighbor	14	0	1	13	0	0
neighbor	14	0	1	14	0	0
neighbor	14	0	1	15	0	0
neighbor	14	0	1	16	0	0
neighbor	14	0	2	0	0	1
neighbor	14	0	2	1	0	0
neighbor	14	0	2	3	0	0
neighbor	14	0	2	7	0	0
neighbor	14	0	2	13	0	0
neighbor	14	0	2	14	0	0
neighbor	14	0	2	15	0	0
neighbor	14	0	2	16	0	0
neighbor	14	0	3	0	0	1
neighbor	14	0	3	1	0	0
neighbor	14	0	3	3	0	0
neighbor	14	0	3	7	0	0
neighbor	14	0	3	9	11	1
neighbor	14	0	3	14	0	0
neighbor	14	0	3	15	0	0
neighbor	14	0	3	16	0	0
neighbor	14	0	4	0	0	1
neighbor	14	0	4	1	0	0
neighbor	14	0	4	3	0	0
neighbor	14	0	4	7	0	0
neighbor	14	0	4	9	11	1
neighbor	14	0	4	14	0	0
neighbor	14	0	4	15	0	0
neighbor	14	0	4	16	0	0
neighbor	14	0	5	0	0	1
neighbor	14	0	5	1	0	0
neighbor	14	0	5	3	0	0
neighbor	14	0	5	7	0	0
neighbor	14	0	5	13	0	0
neighbor	14	0	5	14	0	0
neighbor	14	0	5	16	0	0
neighbor	15	0	0	0	0	1
neighbor	15	0	0	1	0	0
neighbor	15	0	0	3	0	0
neighbor	15	0	0	7	0	0
neighbor	15	0	0	13	0	0
neighbor	15	0	0	14	0	0
neighbor	15	0	0	15	0	0
neighbor	15	0	0	16	0	0
neighbor	15	0	0	21	0	0
neighbor	15	0	0	73	0	0
neighbor	15	0	1	0	0	1
neighbor	15	0	1	1	0	0
neighbor	15	0	1	3	0	0
neighbor	15	0	1	7	0	0
neighbor	15	0	1	9	0	1
neighbor	15	0	1	12	0	0
neighbor	15	0	1	13	0	0
neighbor	15	0	1	14	0	0
neighbor	15	0	1	15	0	0
neighbor	15	0	1	16	0	0
neighbor	15	0	1	24	0	0
neighbor	15	0	1	56	0	0
neighbor	15	0	1	73	0	0
neighbor	15	0	2	0	0	1
neighbor	15	0	2	1	0	0
neighbor	15	0	2	3	0	0
neighbor	15	0	2	7	0	0
neighbor	15	0	2	9	5	1
neighbor	15	0	2	11	0	1
neighbor	15	0	2	13	0	0
neighbor	15	0	2	14	0	0
neighbor	15	0	2	15	0	0
neighbor	15	0	2	16	0	0
neighbor	15	0	2	24	0	0
neighbor	15	0	2	56	0	0
neighbor	15	0	2	73	0	0
neighbor	15	0	3	0	0	1
neighbor	15	0	3	1	0	0
neighbor	15	0	3	3	0	0
neighbor	15	0	3	7	0	0
neighbor	15	0	3	11	0	1
neighbor	15	0	3	13	0	0
neighbor	15	0	3	14	0	0
neighbor	15	0	3	15	0	0
neighbor	15	0	3	16	0	0
neighbor	15	0	3	21	0	0
neighbor	15	0	3	24	0	0
neighbor	15	0	3	73	0	0
neighbor	15	0	4	0	0	1
neighbor	15	0	4	1	0	0
neighbor	15	0	4	3	0	0
neighbor	15	0	4	7	0	0
neighbor	15	0	4	13	0	0
neighbor	15	0	4	15	0	0
neighbor	15	0	4	16	0	0
neighbor	15	0	4	24	0	0
neighbor	15	0	4	56	0	0
neighbor	15	0	4	73	0	0
neighbor	15	0	5	0	0	1
neighbor	15	0	5	1	0	0
neighbor	15	0	5	3	0	0
neighbor	15	0	5	7	0	0
neighbor	15	0	5	11	0	1
neighbor	15	0	5	13	0	0
neighbor	15	0	5	14	0	0
neighbor	15	0	5	15	0	0
neighbor	15	0	5	16	0	0
neighbor	15	0	5	21	0	0
neighbor	15	0	5	24	0	0
neighbor	15	0	5	56	0	0
neighbor	15	0	5	73	0	0
neighbor	16	0	0	0	0	1
neighbor	16	0	0	1	0	0
neighbor	16	0	0	3	0	0
neighbor	16	0	0	7	0	0
neighbor	16	0	0	13	0	0
neighbor	16	0	0	14	0	0
neighbor	16	0	0	15	0	0
neighbor	16	0	0	16	0	0
neighbor	16	0	0	21	0	0
neighbor	16	0	0	73	0	0
neighbor	16	0	1	0	0	1
neighbor	16	0	1	1	0	0
neighbor	16	0	1	3	0	0
neighbor	16	0	1	7	0	0
neighbor	16	0	1	9	0	1
neighbor	16	0	1	11	0	1
neighbor	16	0	1	12	0	0
neighbor	16	0	1	13	0	0
neighbor	16	0	1	14	0	0
neighbor	16	0	1	15	0	0
neighbor	16	0	1	16	0	0
neighbor	16	0	1	21	0	0
neighbor	16	0	1	24	0	0
neighbor	16	0	1	73	0	0
neighbor	16	0	2	0	0	1
neighbor	16	0	2	1	0	0
neighbor	16	0	2	3	0	0
neighbor	16	0	2	7	0	0
neighbor	16	0	2	12	0	0
neighbor	16	0	2	13	0	0
neighbor	16	0	2	14	0	0
neighbor	16	0	2	15	0	0
neighbor	16	0	2	16	0	0
neighbor	16	0	2	24	0	0
neighbor	16	0	2	73	0	0
neighbor	16	0	3	0	0	1
neighbor	16	0	3	1	0	0
neighbor	16	0	3	3	0	0
neighbor	16	0	3	7	0	0
neighbor	16	0	3	9	0	1
neighbor	16	0	3	11	0	1
neighbor	16	0	3	12	0	0
neighbor	16	0	3	13	0	0
neighbor	16	0	3	14	0	0
neighbor	16	0	3	15	0	0
neighbor	16	0	3	16	0	0
neighbor	16	0	3	24	0	0
neighbor	16	0	3	73	0	0
neighbor	16	0	4	0	0	1
neighbor	16	0	4	1	0	0
neighbor	16	0	4	3	0	0
neighbor	16	0	4	7	0	0
neighbor	16	0	4	9	0	1
neighbor	16	0	4	12	0	0
neighbor	16	0	4	13	0	0
neighbor	16	0	4	14	0	0
neighbor	16	0	4	15	0	0
neighbor	16	0	4	16	0	0
neighbor	16	0	4	21	0	0
neighbor	16	0	4	24	0	0
neighbor	16	0	4	73	0	0
neighbor	16	0	5	0	0	1
neighbor	16	0	5	1	0	0
neighbor	16	0	5	3	0	0
neighbor	16	0	5	7	0	0
neighbor	16	0	5	11	0	1
neighbor	16	0	5	12	0	0
neighbor	16	0	5	13	0	0
neighbor	16	0	5	14	0	0
neighbor	16	0	5	15	0	0
neighbor	16	0	5	16	0	0
neighbor	16	0	5	21	0	0
neighbor	16	0	5	24	0	0
neighbor	16	0	5	73	0	0
neighbor	17	0	0	0	0	1
neighbor	17	0	0	2	0	0
neighbor	17	0	0	3	0	0
neighbor	17	0	0	17	0	0
neighbor	17	0	0	18	0	0
neighbor	17	0	0	18	8	0
neighbor	17	0	1	0	0	1
neighbor	17	0	1	17	0	0
neighbor	17	0	1	18	0	0
neighbor	17	0	1	18	8	0
neighbor	17	0	2	0	0	1
neighbor	17	0	2	2	0	0
neighbor	17	0	2	17	0	0
neighbor	17	0	2	18	0	0
neighbor	17	0	2	18	2	0
neighbor	17	0	2	18	8	0
neighbor	17	0	2	18	10	0
neighbor	17	0	2	31	1	1
neighbor	17	0	2	31	2	1
neighbor	17	0	2	37	0	1
neighbor	17	0	3	0	0	1
neighbor	17	0	3	2	0	0
neighbor	17	0	3	17	0	0
neighbor	17	0	3	18	0	0
neighbor	17	0	3	18	8	0
neighbor	17	0	3	31	1	1
neighbor	17	0	3	31	2	1
neighbor	17	0	4	0	0	1
neighbor	17	0	4	2	0	0
neighbor	17	0	4	17	0	0
neighbor	17	0	4	18	0	0
neighbor	17	0	4	18	8	0
neighbor	17	0	4	31	1	1
neighbor	17	0	4	31	2	1
neighbor	17	0	5	0	0	1
neighbor	17	0	5	2	0	0
neighbor	17	0	5	3	0	0
neighbor	17	0	5	17	0	0
neighbor	17	0	5	18	0	0
neighbor	17	0	5	18	8	0
neighbor	17	0	5	31	1	1
neighbor	17	0	5	31	2	1
neighbor	17	0	5	37	0	1
neighbor	17	2	0	3	0	0
neighbor	17	2	0	17	2	0
neighbor	17	2	1	17	2	0
neighbor	17	2	1	18	2	0
neighbor	17	2	1	18	10	0
neighbor	17	2	2	0	0	1
neighbor	17	2	2	2	0	0
neighbor	17	2	2	18	0	0
neighbor	17	2	2	18	2	0
neighbor	17	2	2	18	10	0
neighbor	17	2	3	0	0	1
neighbor	17	2	3	2	0	0
neighbor	17	2	3	18	2	0
neighbor	17	2	3	18	10	0
neighbor	17	2	3	37	0	1
neighbor	17	2	4	0	0	1
neighbor	17	2	4	18	0	0
neighbor	17	2	4	18	2	0
neighbor	17	2	4	18	8	0
neighbor	17	2	4	18	10	0
neighbor	17	2	4	31	1	1
neighbor	17	2	4	37	0	1
neighbor	17	2	5	0	0	1
neighbor	17	2	5	2	0	0
neighbor	17	2	5	18	0	0
neighbor	17	2	5	18	2	0
neighbor	17	2	5	18	10	0
neighbor	18	0	0	0	0	1
neighbor	18	0	0	2	0	0
neighbor	18	0	0	17	0	0
neighbor	18	0	0	18	0	0
neighbor	18	0	0	18	2	0
neighbor	18	0	0	18	8	0
neighbor	18	0	0	18	10	0
neighbor	18	0	0	31	1	1
neighbor	18	0	0	31	2	1
neighbor	18	0	0	37	0	1
neighbor	18	0	1	0	0	1
neighbor	18	0	1	17	0	0
neighbor	18	0	1	18	0	0
neighbor	18	0	1	18	2	0
neighbor	18	0	1	18	8	0
neighbor	18	0	1	18	10	0
neighbor	18	0	1	39	0	1
neighbor	18	0	2	0	0	1
neighbor	18	0	2	2	0	0
neighbor	18	0	2	17	0	0
neighbor	18	0	2	18	0	0
neighbor	18	0	2	18	2	0
neighbor	18	0	2	18	8	0
neighbor	18	0	2	18	10	0
neighbor	18	0	2	31	1	1
neighbor	18	0	3	0	0	1
neighbor	18	0	3	2	0	0
neighbor	18	0	3	17	0	0
neighbor	18	0	3	17	2	0
neighbor	18	0	3	18	0	0
neighbor	18	0	3	18	2	0
neighbor	18	0	3	18	8	0
neighbor	18	0	3	31	1	1
neighbor	18	0	3	37	0	1
neighbor	18	0	3	39	0	1
neighbor	18	0	4	0	0	1
neighbor	18	0	4	17	0	0
neighbor	18	0	4	17	2	0
neighbor	18	0	4	18	0	0
neighbor	18	0	4	18	2	0
neighbor	18	0	4	18	8	0
neighbor	18	0	4	18	10	0
neighbor	18	0	4	39	0	1
neighbor	18	0	5	0	0	1
neighbor	18	0	5	2	0	0
neighbor	18	0	5	17	0	0
neighbor	18	0	5	17	2	0
neighbor	18	0	5	18	0	0
neighbor	18	0	5	18	2	0
neighbor	18	0	5	18	8	0
neighbor	18	0	5	18	10	0
neighbor	18	0	5	31	1	1
neighbor	18	0	5	39	0	1
neighbor	18	2	0	0	0	1
neighbor	18	2	0	2	0	0
neighbor	18	2	0	17	2	0
neighbor	18	2	0	18	0	0
neighbor	18	2	0	18	2	0
neighbor	18	2	0	18	10	0
neighbor	18	2	1	0	0	1
neighbor	18	2	1	18	0	0
neighbor	18	2	1	18	2	0
neighbor	18	2	1	18	8	0
neighbor	18	2	1	18	10	0
neighbor	18	2	2	0	0	1
neighbor	18	2	2	2	0	0
neighbor	18	2	2	17	2	0
neighbor	18	2	2	18	0	0
neighbor	18	2	2	18	2	0
neighbor	18	2	2	18	8	0
neighbor	18	2	2	18	10	0
neighbor	18	2	3	0	0	1
neighbor	18	2	3	17	0	0
neighbor	18	2	3	17	2	0
neighbor	18	2	3	18	0	0
neighbor	18	2	3	18	2	0
neighbor	18	2	3	18	8	0
neighbor	18	2	3	18	10	0
neighbor	18	2	4	0	0	1
neighbor	18	2	4	17	2	0
neighbor	18	2	4	18	0	0
neighbor	18	2	4	18	2	0
neighbor	18	2	4	18	8	0
neighbor	18	2	4	18	10	0
neighbor	18	2	5	0	0	1
neighbor	18	2	5	2	0	0
neighbor	18	2	5	17	2	0
neighbor	18	2	5	18	0	0
neighbor	18	2	5	18	2	0
neighbor	18	2	5	18	8	0
neighbor	18	2	5	18	10	0
neighbor	18	8	0	0	0	1
neighbor	18	8	0	2	0	0
neighbor	18	8	0	17	0	0
neighbor	18	8	0	18	0	0
neighbor	18	8	0	18	2	0
neighbor	18	8	0	18	8	0
neighbor	18	8	0	31	1	1
neighbor	18	8	1	0	0	1
neighbor	18	8	1	17	0	0
neighbor	18	8	1	18	0	0
neighbor	18	8	1	18	8	0
neighbor	18	8	1	18	10	0
neighbor	18	8	2	0	0	1
neighbor	18	8	2	17	0	0
neighbor	18	8	2	18	0	0
neighbor	18	8	2	18	2	0
neighbor	18	8	2	18	8	0
neighbor	18	8	2	18	10	0
neighbor	18	8	3	0	0	1
neighbor	18	8	3	17	0	0
neighbor	18	8	3	18	0	0
neighbor	18	8	3	18	2	0
neighbor	18	8	3	18	8	0
neighbor	18	8	4	0	0	1
neighbor	18	8	4	17	0	0
neighbor	18	8	4	18	0	0
neighbor	18	8	4	18	2	0
neighbor	18	8	4	18	8	0
neighbor	18	8	5	0	0	1
neighbor	18	8	5	2	0	0
neighbor	18	8	5	17	0	0
neighbor	18	8	5	17	2	0
neighbor	18	8	5	18	0	0
neighbor	18	8	5	18	2	0
neighbor	18	8	5	18	8	0
neighbor	18	10	0	0	0	1
neighbor	18	10	0	17	2	0
neighbor	18	10	0	18	0	0
neighbor	18	10	0	18	2	0
neighbor	18	10	0	18	8	0
neighbor	18	10	0	18	10	0
neighbor	18	10	1	0	0	1
neighbor	18	10	1	18	0	0
neighbor	18	10	1	18	2	0
neighbor	18	10	1	18	10	0
neighbor	18	10	2	0	0	1
neighbor	18	10	2	17	2	0
neighbor	18	10	2	18	2	0
neighbor	18	10	2	18	10	0
neighbor	18	10	3	0	0	1
neighbor	18	10	3	17	0	0
neighbor	18	10	3	17	2	0
neighbor	18	10	3	18	0	0
neighbor	18	10	3	18	2	0
neighbor	18	10	3	18	8	0
neighbor	18	10	3	18	10	0
neighbor	18	10	4	0	0	1
neighbor	18	10	4	17	2	0
neighbor	18	10	4	18	0	0
neighbor	18	10	4	18	2	0
neighbor	18	10	4	18	10	0
neighbor	18	10	5	0	0	1
neighbor	18	10	5	17	2	0
neighbor	18	10	5	18	0	0
neighbor	18	10	5	18	2	0
neighbor	18	10	5	18	10	0
neighbor	21	0	0	0	0	1
neighbor	21	0	0	1	0	0
neighbor	21	0	0	3	0	0
neighbor	21	0	0	16	0	0
neighbor	21	0	0	21	0	0
neighbor	21	0	1	1	0	0
neighbor	21	0	1	3	0	0
neighbor	21	0	1	15	0	0
neighbor	21	0	1	16	0	0
neighbor	21	0	1	21	0	0
neighbor	21	0	2	1	0	0
neighbor	21	0	2	15	0	0
neighbor	21	0	2	21	0	0
neighbor	21	0	3	0	0	1
neighbor	21	0	3	1	0	0
neighbor	21	0	3	21	0	0
neighbor	21	0	4	1	0	0
neighbor	21	0	4	3	0	0
neighbor	21	0	4	9	1	1
neighbor	21	0	4	9	9	1
neighbor	21	0	4	13	0	0
neighbor	21	0	4	15	0	0
neighbor	21	0	4	16	0	0
neighbor	21	0	4	21	0	0
neighbor	21	0	5	1	0	0
neighbor	21	0	5	3	0	0
neighbor	21	0	5	16	0	0
neighbor	21	0	5	21	0	0
neighbor	21	0	5	73	0	0
neighbor	24	0	0	0	0	1
neighbor	24	0	0	1	0	0
neighbor	24	0	0	3	0	0
neighbor	24	0	0	13	0	0
neighbor	24	0	0	15	0	0
neighbor	24	0	0	16	0	0
neighbor	24	0	0	24	0	0
neighbor	24	0	1	12	0	0
neighbor	24	0	1	24	0	0
neighbor	24	0	2	0	0	1
neighbor	24	0	2	1	0	0
neighbor	24	0	2	3	0	0
neighbor	24	0	2	12	0	0
neighbor	24	0	2	13	0	0
neighbor	24	0	2	15	0	0
neighbor	24	0	2	16	0	0
neighbor	24	0	2	24	0	0
neighbor	24	0	3	0	0	1
neighbor	24	0	3	1	0	0
neighbor	24	0	3	3	0	0
neighbor	24	0	3	12	0	0
neighbor	24	0	3	13	0	0
neighbor	24	0	3	15	0	0
neighbor	24	0	3	16	0	0
neighbor	24	0	3	24	0	0
neighbor	24	0	4	0	0	1
neighbor	24	0	4	1	0	0
neighbor	24	0	4	3	0	0
neighbor	24	0	4	12	0	0
neighbor	24	0	4	13	0	0
neighbor	24	0	4	15	0	0
neighbor	24	0	4	16	0	0
neighbor	24	0	4	24	0	0
neighbor	24	0	5	0	0	1
neighbor	24	0	5	1	0	0
neighbor	24	0	5	3	0	0
neighbor	24	0	5	12	0	0
neighbor	24	0	5	13	0	0
neighbor	24	0	5	15	0	0
neighbor	24	0	5	16	0	0
neighbor	24	0	5	24	0	0
neighbor	31	1	0	2	0	0
neighbor	31	1	1	0	0	1
neighbor	31	1	1	18	0	1
neighbor	31	1	1	18	8	1
neighbor	31	1	2	0	0	1
neighbor	31	1	2	2	0	1
neighbor	31	1	2	3	0	1
neighbor	31	1	2	17	0	1
neighbor	31	1	2	18	0	1
neighbor	31	1	2	31	1	1
neighbor	31	1	2	31	2	1
neighbor	31	1	3	0	0	1
neighbor	31	1	3	2	0	1
neighbor	31	1	3	3	0	1
neighbor	31	1	3	17	0	1
neighbor	31	1	3	18	0	1
neighbor	31	1	3	31	1	1
neighbor	31	1	3	31	2	1
neighbor	31	1	4	0	0	1
neighbor	31	1	4	2	0	1
neighbor	31	1	4	3	0	1
neighbor	31	1	4	17	0	1
neighbor	31	1	4	18	0	1
neighbor	31	1	4	31	1	1
neighbor	31	1	4	31	2	1
neighbor	31	1	5	0	0	1
neighbor	31	1	5	2	0	1
neighbor	31	1	5	3	0	1
neighbor	31	1	5	17	0	1
neighbor	31	1	5	17	2	1
neighbor	31	1	5	31	1	1
neighbor	31	1	5	31	2	1
neighbor	31	2	0	2	0	0
neighbor	31	2	1	0	0	1
neighbor	31	2	1	18	0	1
neighbor	31	2	2	0	0	1
neighbor	31	2	2	2	0	1
neighbor	31	2	2	17	0	1
neighbor	31	2	2	31	1	1
neighbor	31	2	2	31	2	1
neighbor	31	2	3	0	0	1
neighbor	31	2	3	2	0	1
neighbor	31	2	3	3	0	1
neighbor	31	2	3	17	0	1
neighbor	31	2	3	31	1	1
neighbor	31	2	3	31	2	1
neighbor	31	2	4	0	0	1
neighbor	31	2	4	2	0	1
neighbor	31	2	4	17	0	1
neighbor	31	2	4	31	1	1
neighbor	31	2	4	31	2	1
neighbor	31	2	5	0	0	1
neighbor	31	2	5	2	0	1
neighbor	31	2	5	17	0	1
neighbor	31	2	5	31	1	1
neighbor	31	2	5	31	2	1
neighbor	37	0	0	2	0	0
neighbor	37	0	1	0	0	1
neighbor	37	0	1	18	0	1
neighbor	37	0	2	0	0	1
neighbor	37	0	2	17	2	1
neighbor	37	0	2	18	0	1
neighbor	37	0	2	37	0	1
neighbor	37	0	3	0	0	1
neighbor	37	0	3	2	0	1
neighbor	37	0	3	17	0	1
neighbor	37	0	3	37	0	1
neighbor	37	0	4	0	0	1
neighbor	37	0	4	17	0	1
neighbor	37	0	4	37	0	1
neighbor	37	0	5	0	0	1
neighbor	37	0	5	2	0	1
neighbor	37	0	5	17	2	1
neighbor	37	0	5	37	0	1
neighbor	39	0	0	18	0	0
neighbor	39	0	1	0	0	1
neighbor	39	0	2	18	0	1
neighbor	39	0	3	0	0	1
neighbor	39	0	4	0	0	1
neighbor	39	0	4	18	0	1
neighbor	39	0	5	0	0	1
neighbor	39	0	5	18	0	1
neighbor	40	0	0	1	0	0
neighbor	40	0	1	0	0	1
neighbor	40	0	2	0	0	1
neighbor	40	0	3	0	0	1
neighbor	40	0	4	0	0	1
neighbor	40	0	5	0	0	1
neighbor	49	0	0	1	0	0
neighbor	49	0	1	9	1	1
neighbor	49	0	1	9	2	1
neighbor	49	0	1	9	3	1
neighbor	49	0	1	9	4	1
neighbor	49	0	2	11	0	1
neighbor	49	0	2	49	0	0
neighbor	49	0	3	1	0	0
neighbor	49	0	3	49	0	0
neighbor	49	0	4	1	0	0
neighbor	49	0	5	11	0	1
neighbor	56	0	0	0	0	1
neighbor	56	0	0	1	0	0
neighbor	56	0	0	3	0	0
neighbor	56	0	0	7	0	0
neighbor	56	0	0	15	0	0
neighbor	56	0	0	56	0	0
neighbor	56	0	1	0	0	1
neighbor	56	0	1	1	0	0
neighbor	56	0	1	3	0	0
neighbor	56	0	1	7	0	0
neighbor	56	0	1	9	0	1
neighbor	56	0	1	56	0	0
neighbor	56	0	1	73	0	0
neighbor	56	0	2	0	0	1
neighbor	56	0	2	1	0	0
neighbor	56	0	2	3	0	0
neighbor	56	0	2	7	0	0
neighbor	56	0	2	13	0	0
neighbor	56	0	2	56	0	0
neighbor	56	0	2	73	0	0
neighbor	56	0	3	0	0	1
neighbor	56	0	3	1	0	0
neighbor	56	0	3	3	0	0
neighbor	56	0	3	7	0	0
neighbor	56	0	3	15	0	0
neighbor	56	0	3	56	0	0
neighbor	56	0	3	73	0	0
neighbor	56	0	4	1	0	0
neighbor	56	0	4	7	0	0
neighbor	56	0	4	15	0	0
neighbor	56	0	4	56	0	0
neighbor	56	0	4	73	0	0
neighbor	56	0	5	0	0	1
neighbor	56	0	5	1	0	0
neighbor	56	0	5	3	0	0
neighbor	56	0	5	7	0	0
neighbor	56	0	5	15	0	0
neighbor	56	0	5	56	0	0
neighbor	73	0	0	0	0	1
neighbor	73	0	0	1	0	0
neighbor	73	0	0	3	0	0
neighbor	73	0	0	7	0	0
neighbor	73	0	0	13	0	0
neighbor	73	0	0	15	0	0
neighbor	73	0	0	16	0	0
neighbor	73	0	0	56	0	0
neighbor	73	0	0	73	0	0
neighbor	73	0	1	0	0	1
neighbor	73	0	1	1	0	0
neighbor	73	0	1	3	0	0
neighbor	73	0	1	7	0	0
neighbor	73	0	1	9	0	1
neighbor	73	0	1	11	0	1
neighbor	73	0	1	13	0	0
neighbor	73	0	1	15	0	0
neighbor	73	0	1	16	0	0
neighbor	73	0	1	73	0	0
neighbor	73	0	2	0	0	1
neighbor	73	0	2	1	0	0
neighbor	73	0	2	3	0	0
neighbor	73	0	2	7	0	0
neighbor	73	0	2	11	0	1
neighbor	73	0	2	13	0	0
neighbor	73	0	2	15	0	0
neighbor	73	0	2	16	0	0
neighbor	73	0	2	56	0	0
neighbor	73	0	2	73	0	0
neighbor	73	0	3	0	0	1
neighbor	73	0	3	1	0	0
neighbor	73	0	3	3	0	0
neighbor	73	0	3	7	0	0
neighbor	73	0	3	11	0	1
neighbor	73	0	3	13	0	0
neighbor	73	0	3	15	0	0
neighbor	73	0	3	16	0	0
neighbor	73	0	3	56	0	0
neighbor	73	0	3	73	0	0
neighbor	73	0	4	0	0	1
neighbor	73	0	4	1	0	0
neighbor	73	0	4	3	0	0
neighbor	73	0	4	7	0	0
neighbor	73	0	4	13	0	0
neighbor	73	0	4	15	0	0
neighbor	73	0	4	16	0	0
neighbor	73	0	4	21	0	0
neighbor	73	0	4	73	0	0
neighbor	73	0	5	0	0	1
neighbor	73	0	5	1	0	0
neighbor	73	0	5	3	0	0
neighbor	73	0	5	7	0	0
neighbor	73	0	5	11	0	1
neighbor	73	0	5	13	0	0
neighbor	73	0	5	15	0	0
neighbor	73	0	5	16	0	0
neighbor	73	0	5	56	0	0
neighbor	73	0	5	73	0	0
neighbor	3	0	2	9	6	1
neighbor	9	6	3	3	0	0
"#;
