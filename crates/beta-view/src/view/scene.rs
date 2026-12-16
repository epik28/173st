use std::collections::BTreeMap;

use beta_core::{
    chunk::{BlockData, ChunkData},
    geometry::Aabb,
    motion::{MAX_WATER_MOTION_CELLS, WaterMotionCell, WaterMotionPos},
};

use crate::{
    MAX_MESH_INDICES, MAX_MESH_VERTICES, MAX_SCENE_CHUNKS, WORLD_HEIGHT, cactus, crops, door,
    farmland, fence, fluid, ladder, plant, portal, pressure_plate, rail, redstone, slab, snow,
    stairs, tall_grass_biome_coords, torch,
    view::{
        block_registry::{BlockModel, BlockRenderClass, FluidKind, classify},
        error::ViewError,
        mapping::{BlockMapping, BlockStateKey},
        vertex::{
            Mesh, MeshLimits, Vertex, append_face_tinted, color_tint, face_delta,
            glass_face_visible,
        },
    },
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneChunk {
    pub x: i32,
    pub z: i32,
    pub data: ChunkData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneBounds {
    pub min_chunk_x: i32,
    pub min_chunk_z: i32,
    pub width: u8,
    pub depth: u8,
}

impl SceneBounds {
    pub fn new(
        min_chunk_x: i32,
        min_chunk_z: i32,
        width: u8,
        depth: u8,
    ) -> Result<Self, ViewError> {
        if width == 0 || depth == 0 || width > 5 || depth > 5 {
            return Err(ViewError::InvalidSceneBounds);
        }
        min_chunk_x
            .checked_add(i32::from(width) - 1)
            .ok_or(ViewError::InvalidSceneBounds)?;
        min_chunk_z
            .checked_add(i32::from(depth) - 1)
            .ok_or(ViewError::InvalidSceneBounds)?;
        let max_x = (i64::from(min_chunk_x) + i64::from(width) - 1) * 16 + 15;
        let max_z = (i64::from(min_chunk_z) + i64::from(depth) - 1) * 16 + 15;
        if i64::from(min_chunk_x) * 16 < i64::from(i32::MIN)
            || i64::from(min_chunk_z) * 16 < i64::from(i32::MIN)
            || max_x > i64::from(i32::MAX)
            || max_z > i64::from(i32::MAX)
        {
            return Err(ViewError::InvalidSceneBounds);
        }
        Ok(Self {
            min_chunk_x,
            min_chunk_z,
            width,
            depth,
        })
    }

    #[must_use]
    pub fn chunk_count(self) -> usize {
        usize::from(self.width) * usize::from(self.depth)
    }

    fn contains(self, x: i32, z: i32) -> bool {
        let x = i64::from(x);
        let z = i64::from(z);
        x >= i64::from(self.min_chunk_x)
            && z >= i64::from(self.min_chunk_z)
            && x < i64::from(self.min_chunk_x) + i64::from(self.width)
            && z < i64::from(self.min_chunk_z) + i64::from(self.depth)
    }
}

/// Fixed, immutable rectangle of at most 25 already-loaded chunks. Missing slots are air.
#[derive(Debug, Clone)]
pub struct Scene {
    bounds: SceneBounds,
    chunks: BTreeMap<(i32, i32), ChunkData>,
    mappings: BTreeMap<BlockStateKey, BlockMapping>,
    fancy_leaves: bool,
}

impl Scene {
    pub fn new(
        bounds: SceneBounds,
        chunks: Vec<SceneChunk>,
        mappings: Vec<BlockMapping>,
    ) -> Result<Self, ViewError> {
        let bounds = SceneBounds::new(
            bounds.min_chunk_x,
            bounds.min_chunk_z,
            bounds.width,
            bounds.depth,
        )?;
        if chunks.len() > MAX_SCENE_CHUNKS {
            return Err(ViewError::TooManyChunks(chunks.len()));
        }
        let mut chunk_map = BTreeMap::new();
        for chunk in chunks {
            if !bounds.contains(chunk.x, chunk.z) {
                return Err(ViewError::ChunkOutsideScene {
                    x: chunk.x,
                    z: chunk.z,
                });
            }
            if chunk_map.insert((chunk.x, chunk.z), chunk.data).is_some() {
                return Err(ViewError::DuplicateChunk {
                    x: chunk.x,
                    z: chunk.z,
                });
            }
        }
        let mut mapping_map = BTreeMap::new();
        for mapping in mappings {
            if mapping.key.metadata > 15 {
                return Err(ViewError::InvalidMetadata(mapping.key.metadata));
            }
            if let Some(tile) = mapping.tiles.iter().find(|tile| **tile >= 256) {
                return Err(ViewError::InvalidTile(*tile));
            }
            if mapping_map.insert(mapping.key, mapping.clone()).is_some() {
                return Err(ViewError::DuplicateMapping(mapping.key));
            }
        }
        Ok(Self {
            bounds,
            chunks: chunk_map,
            mappings: mapping_map,
            fancy_leaves: false,
        })
    }

    #[must_use]
    pub fn bounds(&self) -> SceneBounds {
        self.bounds
    }
    #[must_use]
    pub fn loaded_chunks(&self) -> usize {
        self.chunks.len()
    }

    /// Replaces a loaded chunk in place so a block edit need not clone the full scene.
    pub fn replace_chunk(&mut self, chunk: SceneChunk) -> Result<(), ViewError> {
        if !self.bounds.contains(chunk.x, chunk.z) {
            return Err(ViewError::ChunkOutsideScene {
                x: chunk.x,
                z: chunk.z,
            });
        }
        let Some(data) = self.chunks.get_mut(&(chunk.x, chunk.z)) else {
            return Err(ViewError::ChunkOutsideScene {
                x: chunk.x,
                z: chunk.z,
            });
        };
        *data = chunk.data;
        Ok(())
    }

    /// Builds the separate bounded fluid mesh for every [`FluidKind`] cell in
    /// the scene (water and lava), all through [`fluid::mesh`].
    ///
    /// The ordinary cube mesh is unchanged: water stays out of the opaque pass,
    /// while lava keeps its depth-writing opaque vertices there to preserve the
    /// accepted pass ordering. Lava is therefore present in both meshes; the
    /// duplicate is documented in the handoff.
    pub fn fluid_mesh(&self, limits: MeshLimits) -> Result<fluid::Mesh, ViewError> {
        self.fluid_mesh_selected(limits, None)
    }

    /// Builds fluid geometry only for selected chunks while sampling neighbors
    /// from the complete scene.
    pub fn fluid_mesh_chunks(
        &self,
        limits: MeshLimits,
        chunks: &[(i32, i32)],
    ) -> Result<fluid::Mesh, ViewError> {
        self.fluid_mesh_selected(limits, Some(chunks))
    }

    fn fluid_mesh_selected(
        &self,
        limits: MeshLimits,
        selected_chunks: Option<&[(i32, i32)]>,
    ) -> Result<fluid::Mesh, ViewError> {
        let mut mesh = fluid::Mesh {
            vertices: Vec::new(),
        };
        let vertex_limit = limits.max_vertices.min(MAX_MESH_VERTICES);
        let x0 = self
            .bounds
            .min_chunk_x
            .checked_mul(16)
            .ok_or(ViewError::InvalidSceneBounds)?;
        let z0 = self
            .bounds
            .min_chunk_z
            .checked_mul(16)
            .ok_or(ViewError::InvalidSceneBounds)?;
        for chunk_z in 0..self.bounds.depth {
            for chunk_x in 0..self.bounds.width {
                let cx = self.bounds.min_chunk_x + i32::from(chunk_x);
                let cz = self.bounds.min_chunk_z + i32::from(chunk_z);
                if selected_chunks.is_some_and(|selected| !selected.contains(&(cx, cz))) {
                    continue;
                }
                let Some(chunk) = self.chunks.get(&(cx, cz)) else {
                    continue;
                };
                let block_ids = chunk.raw_arrays().0;
                for local_x in 0..16_u8 {
                    for local_z in 0..16_u8 {
                        for y in 0..128_u8 {
                            let block_index = usize::from(y)
                                + usize::from(local_z) * 128
                                + usize::from(local_x) * 2048;
                            if !matches!(
                                classify(block_ids[block_index]),
                                BlockRenderClass::Fluid(_)
                            ) {
                                continue;
                            }
                            let block = chunk.get(local_x, y, local_z)?;
                            if !matches!(classify(block.id), BlockRenderClass::Fluid(_)) {
                                continue;
                            }
                            let x = x0 + i32::from(chunk_x) * 16 + i32::from(local_x);
                            let z = z0 + i32::from(chunk_z) * 16 + i32::from(local_z);
                            let liquid = self.liquid_at(x, i32::from(y), z, block)?;
                            if mesh.vertices.len().saturating_add(liquid.vertices.len())
                                > vertex_limit
                            {
                                return Err(ViewError::MeshLimitExceeded {
                                    vertices: mesh.vertices.len() + liquid.vertices.len(),
                                    indices: mesh.vertices.len() + liquid.vertices.len(),
                                });
                            }
                            mesh.vertices.extend(liquid.vertices);
                        }
                    }
                }
            }
        }
        Ok(mesh)
    }

    fn liquid_at(
        &self,
        x: i32,
        y: i32,
        z: i32,
        block: beta_core::chunk::BlockData,
    ) -> Result<fluid::Mesh, ViewError> {
        let cell = |dx: i32, dy: i32, dz: i32| -> Result<Option<fluid::FluidCell>, ViewError> {
            let b = self.block(x + dx, y + dy, z + dz)?;
            Ok((b.id != 0).then_some(fluid::FluidCell {
                id: b.id,
                metadata: b.metadata,
            }))
        };
        fluid::mesh(
            x,
            y,
            z,
            fluid::FluidNeighborhood {
                center: fluid::FluidCell {
                    id: block.id,
                    metadata: block.metadata,
                },
                below: cell(0, -1, 0)?,
                above: cell(0, 1, 0)?,
                east: cell(1, 0, 0)?,
                west: cell(-1, 0, 0)?,
                north: cell(0, 0, -1)?,
                south: cell(0, 0, 1)?,
                north_east: cell(1, 0, -1)?,
                north_west: cell(-1, 0, -1)?,
                south_east: cell(1, 0, 1)?,
                south_west: cell(-1, 0, 1)?,
            },
        )
    }

    /// Builds portal block (90) geometry only for selected chunks while
    /// sampling neighbours, face visibility and saved light from the complete
    /// scene. The separate translucent portal pass consumes this mesh.
    pub fn portal_mesh_chunks(
        &self,
        limits: MeshLimits,
        chunks: &[(i32, i32)],
    ) -> Result<Mesh, ViewError> {
        let mut mesh = Mesh::default();
        let vertex_limit = limits.max_vertices.min(MAX_MESH_VERTICES);
        let index_limit = limits.max_indices.min(MAX_MESH_INDICES);
        let x0 = self
            .bounds
            .min_chunk_x
            .checked_mul(16)
            .ok_or(ViewError::InvalidSceneBounds)?;
        let z0 = self
            .bounds
            .min_chunk_z
            .checked_mul(16)
            .ok_or(ViewError::InvalidSceneBounds)?;
        for chunk_z in 0..self.bounds.depth {
            for chunk_x in 0..self.bounds.width {
                let cx = self.bounds.min_chunk_x + i32::from(chunk_x);
                let cz = self.bounds.min_chunk_z + i32::from(chunk_z);
                if !chunks.contains(&(cx, cz)) {
                    continue;
                }
                let Some(chunk) = self.chunks.get(&(cx, cz)) else {
                    continue;
                };
                let block_ids = chunk.raw_arrays().0;
                for local_x in 0..16_u8 {
                    for local_z in 0..16_u8 {
                        for y in 0..128_u8 {
                            let block_index = usize::from(y)
                                + usize::from(local_z) * 128
                                + usize::from(local_x) * 2048;
                            if block_ids[block_index] != portal::PORTAL_BLOCK {
                                continue;
                            }
                            let block = chunk.get(local_x, y, local_z)?;
                            if block.id != portal::PORTAL_BLOCK {
                                continue;
                            }
                            let wx = x0 + i32::from(chunk_x) * 16 + i32::from(local_x);
                            let wz = z0 + i32::from(chunk_z) * 16 + i32::from(local_z);
                            let wy = i32::from(y);
                            let mut faces = [Default::default(); 6];
                            let mut opaque_faces = [false; 6];
                            for face in 0..6_u8 {
                                let (dx, dy, dz) = face_delta(face)?;
                                let neighbor = self.block(wx + dx, wy + dy, wz + dz)?;
                                let above = self.block(wx + dx, wy + dy + 1, wz + dz)?.id;
                                faces[usize::from(face)] = neighbor;
                                opaque_faces[usize::from(face)] = neighbor.id
                                    != portal::PORTAL_BLOCK
                                    && self.is_supported_cube(
                                        neighbor.id,
                                        neighbor.metadata,
                                        above,
                                    );
                            }
                            let cell = portal::mesh(
                                [wx, wy, wz],
                                portal::PortalNeighborhood {
                                    center: block,
                                    west_id: self.block(wx - 1, wy, wz)?.id,
                                    east_id: self.block(wx + 1, wy, wz)?.id,
                                    faces,
                                    opaque_faces,
                                },
                                limits,
                            )?;
                            if mesh.vertices.len().saturating_add(cell.vertices.len())
                                > vertex_limit
                                || mesh.indices.len().saturating_add(cell.indices.len())
                                    > index_limit
                            {
                                return Err(ViewError::MeshLimitExceeded {
                                    vertices: mesh.vertices.len() + cell.vertices.len(),
                                    indices: mesh.indices.len() + cell.indices.len(),
                                });
                            }
                            let base = u32::try_from(mesh.vertices.len())
                                .map_err(|_| ViewError::IndexOverflow)?;
                            mesh.indices
                                .extend(cell.indices.iter().map(|index| base + index));
                            mesh.vertices.extend(cell.vertices);
                            mesh.visible_faces += cell.visible_faces;
                        }
                    }
                }
            }
        }
        Ok(mesh)
    }

    /// Enables native fancy leaf cube rendering and full-cube leaf collision.
    pub fn enable_fancy_leaves(&mut self) {
        self.fancy_leaves = true;
    }

    /// Returns confirmed obstacles for a bounded local query. Missing chunks and
    /// unsupported block shapes are treated as air.
    pub fn colliders_in(&self, area: Aabb) -> Result<Vec<Aabb>, ViewError> {
        if (0..3).any(|axis| {
            !area.min[axis].is_finite()
                || !area.max[axis].is_finite()
                || area.min[axis] > area.max[axis]
        }) {
            return Err(ViewError::InvalidColliderQuery);
        }
        let world_min_x = i64::from(self.bounds.min_chunk_x) * 16;
        let world_min_z = i64::from(self.bounds.min_chunk_z) * 16;
        let world_max_x = world_min_x + i64::from(self.bounds.width) * 16;
        let world_max_z = world_min_z + i64::from(self.bounds.depth) * 16;
        let x0 = (area.min[0].floor() as i64).max(world_min_x);
        let x1 = (area.max[0].ceil() as i64).min(world_max_x);
        let y0 = (area.min[1].floor() as i32).clamp(0, WORLD_HEIGHT as i32);
        let y1 = (area.max[1].ceil() as i32).clamp(0, WORLD_HEIGHT as i32);
        let z0 = (area.min[2].floor() as i64).max(world_min_z);
        let z1 = (area.max[2].ceil() as i64).min(world_max_z);
        if x1.saturating_sub(x0) > 32 || y1.saturating_sub(y0) > 32 || z1.saturating_sub(z0) > 32 {
            return Err(ViewError::InvalidColliderQuery);
        }
        let mut result = Vec::new();
        for x in x0..x1 {
            // A fence extends half a block above its voxel, so inspect the row below.
            for y in y0.saturating_sub(1)..y1 {
                for z in z0..z1 {
                    let block = self.block(x as i32, y, z as i32)?;
                    if block.id == 85 {
                        let bounds = fence::collision_bounds(x as i32, y, z as i32);
                        if bounds.intersects(area) {
                            result.push(bounds);
                        }
                        continue;
                    }
                    if y >= y0 && matches!(block.id, 53 | 67) {
                        result.extend(
                            stairs::collision(block.metadata, x as i32, y, z as i32)
                                .into_iter()
                                .filter(|bounds| bounds.intersects(area)),
                        );
                        continue;
                    }
                    if y >= y0 && matches!(block.id, 64 | 71) {
                        let bounds = door_collision(block.metadata, x as i32, y, z as i32);
                        if bounds.intersects(area) {
                            result.push(bounds);
                        }
                        continue;
                    }
                    if y >= y0 && matches!(block.id, 65 | 78) {
                        if let Some(bounds) =
                            thin_block_collision(block.id, block.metadata, x as i32, y, z as i32)
                            && bounds.intersects(area)
                        {
                            result.push(bounds);
                        }
                        continue;
                    }
                    if y >= y0 && matches!(block.id, 44 | 60 | 81) {
                        let bounds = partial_block_collision(block.id, x as i32, y, z as i32);
                        if bounds.intersects(area) {
                            result.push(bounds);
                        }
                        continue;
                    }
                    if block.id == 0 || y < y0 {
                        continue;
                    }
                    let above = self.block(x as i32, y + 1, z as i32)?.id;
                    if self.is_collision_cube(block.id, block.metadata, above) {
                        result.push(Aabb::new(
                            [x as f64, y as f64, z as f64],
                            [(x + 1) as f64, (y + 1) as f64, (z + 1) as f64],
                        ));
                    }
                }
            }
        }
        Ok(result)
    }

    /// Native post-movement block contact scan, with the 0.001 inset.
    pub fn web_contact(&self, area: Aabb) -> Result<bool, ViewError> {
        if (0..3).any(|axis| {
            !area.min[axis].is_finite()
                || !area.max[axis].is_finite()
                || area.min[axis] > area.max[axis]
                || area.max[axis] - area.min[axis] > 32.0
        }) {
            return Err(ViewError::InvalidColliderQuery);
        }
        let lo = area.min.map(|v| (v + 0.001).floor() as i32);
        let hi = area.max.map(|v| (v - 0.001).floor() as i32);
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    if self.block(x, y, z)?.id == 30 {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    /// Returns only native water IDs in a small loaded-scene query region.
    /// Missing chunks and blocks outside build height are treated as air, as in
    /// the existing bounded collision query.
    pub fn water_cells_in(
        &self,
        area: Aabb,
    ) -> Result<BTreeMap<WaterMotionPos, WaterMotionCell>, ViewError> {
        if (0..3).any(|axis| {
            !area.min[axis].is_finite()
                || !area.max[axis].is_finite()
                || area.min[axis] > area.max[axis]
        }) {
            return Err(ViewError::InvalidColliderQuery);
        }
        let world_min_x = i64::from(self.bounds.min_chunk_x) * 16;
        let world_min_z = i64::from(self.bounds.min_chunk_z) * 16;
        let world_max_x = world_min_x + i64::from(self.bounds.width) * 16;
        let world_max_z = world_min_z + i64::from(self.bounds.depth) * 16;
        let x0 = (area.min[0].floor() as i64).max(world_min_x);
        let x1 = (area.max[0].ceil() as i64).min(world_max_x);
        let y0 = (area.min[1].floor() as i32).clamp(0, WORLD_HEIGHT as i32);
        let y1 = (area.max[1].ceil() as i32).clamp(0, WORLD_HEIGHT as i32);
        let z0 = (area.min[2].floor() as i64).max(world_min_z);
        let z1 = (area.max[2].ceil() as i64).min(world_max_z);
        if x1.saturating_sub(x0) > 32 || y1.saturating_sub(y0) > 32 || z1.saturating_sub(z0) > 32 {
            return Err(ViewError::InvalidColliderQuery);
        }
        let mut cells = BTreeMap::new();
        for x in x0..x1 {
            for y in y0..y1 {
                for z in z0..z1 {
                    let block = self.block(x as i32, y, z as i32)?;
                    if matches!(block.id, 8 | 9) {
                        cells.insert(
                            (x as i32, y, z as i32),
                            WaterMotionCell {
                                id: block.id,
                                metadata: block.metadata,
                            },
                        );
                        if cells.len() > MAX_WATER_MOTION_CELLS {
                            return Err(ViewError::TooManyWaterCells(cells.len()));
                        }
                    }
                }
            }
        }
        Ok(cells)
    }

    /// Finds a nearby cell with a confirmed solid floor and two clear blocks.
    ///
    /// The 0.6 x 1.8 player box footprint is checked, not only the centre
    /// column. The returned Y is the highest floor block under the confirmed
    /// clearance (not the first air cell), so `eye = Y + 1.62` matches the pose
    /// the pinned original client settles on: for a floor block at 64 that is
    /// 65.62. Native falling physics is not simulated here.
    pub fn safe_spawn_near(&self, spawn: [i32; 3]) -> Result<[f64; 3], ViewError> {
        let min_x = i64::from(self.bounds.min_chunk_x) * 16;
        let min_z = i64::from(self.bounds.min_chunk_z) * 16;
        let max_x = min_x + i64::from(self.bounds.width) * 16 - 1;
        let max_z = min_z + i64::from(self.bounds.depth) * 16 - 1;
        let center_x = i64::from(spawn[0]).clamp(min_x, max_x);
        let center_z = i64::from(spawn[2]).clamp(min_z, max_z);
        let start_y = spawn[1].clamp(1, WORLD_HEIGHT as i32 - 3);
        // Native player width is 0.6 (half 0.3) and height is 1.8.
        const HALF_WIDTH: f64 = 0.3;
        for radius in 0_i32..=16 {
            for dx in -radius..=radius {
                let dz_abs = radius - dx.abs();
                for dz in if dz_abs == 0 {
                    vec![0]
                } else {
                    vec![-dz_abs, dz_abs]
                } {
                    let x = center_x + i64::from(dx);
                    let z = center_z + i64::from(dz);
                    if x < min_x || x > max_x || z < min_z || z > max_z {
                        continue;
                    }
                    let (x, z) = (x as i32, z as i32);
                    let center = [x as f64 + 0.5, z as f64 + 0.5];
                    let fx0 = (center[0] - HALF_WIDTH).floor() as i32;
                    let fx1 = (center[0] + HALF_WIDTH).floor() as i32;
                    let fz0 = (center[1] - HALF_WIDTH).floor() as i32;
                    let fz1 = (center[1] + HALF_WIDTH).floor() as i32;
                    for y in (1..=start_y)
                        .rev()
                        .chain(start_y + 1..WORLD_HEIGHT as i32 - 2)
                    {
                        let mut floor_y = i32::MIN;
                        let mut supported = true;
                        'footprint: for bx in fx0..=fx1 {
                            for bz in fz0..=fz1 {
                                let floor = self.block(bx, y - 1, bz)?;
                                if floor.id == 0 {
                                    supported = false;
                                    break 'footprint;
                                }
                                let above = self.block(bx, y, bz)?;
                                let head = self.block(bx, y + 1, bz)?;
                                if above.id != 0
                                    || head.id != 0
                                    || !self.is_collision_cube(floor.id, floor.metadata, above.id)
                                {
                                    supported = false;
                                    break 'footprint;
                                }
                                floor_y = floor_y.max(y - 1);
                            }
                        }
                        if supported {
                            return Ok([x as f64 + 0.5, f64::from(floor_y), z as f64 + 0.5]);
                        }
                    }
                }
            }
        }
        Err(ViewError::NoSafeSpawn)
    }

    pub fn surface_below(&self, body: Aabb) -> Result<beta_core::motion::Surface, ViewError> {
        let x = ((body.min[0] + body.max[0]) * 0.5).floor() as i32;
        let z = ((body.min[2] + body.max[2]) * 0.5).floor() as i32;
        let Some(y) = (body.min[1].floor() as i64).checked_sub(1) else {
            return Ok(beta_core::motion::Surface::Air);
        };
        if !(0..WORLD_HEIGHT as i64).contains(&y) {
            return Ok(beta_core::motion::Surface::Air);
        }
        let y = y as i32;
        let block = self.block(x, y, z)?;
        if block.id == 0 {
            Ok(beta_core::motion::Surface::Air)
        } else if block.id == 79 {
            Ok(beta_core::motion::Surface::Ice)
        } else {
            Ok(beta_core::motion::Surface::Stone)
        }
    }

    /// Keeps the player body inside the loaded rectangular scene and build height.
    /// This viewer safety bound is separate from native block collision.
    pub fn constrain_motion_state(&self, state: &mut beta_core::motion::MotionState) {
        let min_x = f64::from(self.bounds.min_chunk_x * 16);
        let min_z = f64::from(self.bounds.min_chunk_z * 16);
        let max_x = min_x + f64::from(self.bounds.width) * 16.0;
        let max_z = min_z + f64::from(self.bounds.depth) * 16.0;
        let half_x = (state.bbox.max[0] - state.bbox.min[0]) * 0.5;
        let half_z = (state.bbox.max[2] - state.bbox.min[2]) * 0.5;
        let mut hit_horizontal = false;
        for (axis, lower, upper, half) in [(0, min_x, max_x, half_x), (2, min_z, max_z, half_z)] {
            let lower = lower + half;
            let upper = upper - half;
            let center = (state.bbox.min[axis] + state.bbox.max[axis]) * 0.5;
            let clamped = center.clamp(lower, upper);
            if clamped != center {
                let delta = clamped - center;
                state.bbox.min[axis] += delta;
                state.bbox.max[axis] += delta;
                state.position[axis] += delta;
                state.velocity[axis] = 0.0;
                hit_horizontal = true;
            }
        }
        if hit_horizontal {
            state.collided_horizontally = true;
            state.collided = true;
        }
        let lower_y = 0.0;
        let upper_y = WORLD_HEIGHT as f64 - (state.bbox.max[1] - state.bbox.min[1]);
        let clamped_y = state.bbox.min[1].clamp(lower_y, upper_y);
        if clamped_y != state.bbox.min[1] {
            let delta = clamped_y - state.bbox.min[1];
            state.bbox.min[1] += delta;
            state.bbox.max[1] += delta;
            state.position[1] += delta;
            state.velocity[1] = 0.0;
            state.collided_vertically = true;
            state.collided = true;
            state.on_ground = delta > 0.0;
        }
    }

    /// Returns a block from the bounded loaded scene; absent chunks and y outside
    /// the Beta build range are treated as air, consistent with rendering queries.
    pub fn block_at(
        &self,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<beta_core::chunk::BlockData, ViewError> {
        self.block(x, y, z)
    }

    fn block(&self, x: i32, y: i32, z: i32) -> Result<beta_core::chunk::BlockData, ViewError> {
        if !(0..WORLD_HEIGHT as i32).contains(&y) {
            return Ok(Default::default());
        }
        let chunk_x = x >> 4;
        let chunk_z = z >> 4;
        let Some(data) = self.chunks.get(&(chunk_x, chunk_z)) else {
            return Ok(Default::default());
        };
        Ok(data.get((x & 15) as u8, y as u8, (z & 15) as u8)?)
    }

    // fd.n delegates to the non-recursive light query on five neighbors for
    // slabs, stairs and farmland.  These can store zero light inside even when
    // their exposed surface is illuminated by the sky.
    pub(crate) fn render_light(&self, x: i32, y: i32, z: i32) -> Result<BlockData, ViewError> {
        let mut sample = self.block(x, y, z)?;
        if matches!(sample.id, 44 | 53 | 60 | 67) {
            sample.block_light = 0;
            sample.sky_light = 0;
            for (dx, dy, dz) in [(0, 1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
                let neighbor = self.block(x + dx, y + dy, z + dz)?;
                sample.block_light = sample.block_light.max(neighbor.block_light);
                sample.sky_light = sample.sky_light.max(neighbor.sky_light);
            }
        }
        Ok(sample)
    }

    fn mapping_for(&self, id: u8, metadata: u8, above_id: u8) -> Option<&BlockMapping> {
        self.mappings
            .get(&BlockStateKey {
                id,
                metadata,
                above_id: Some(above_id),
            })
            .or_else(|| {
                self.mappings.get(&BlockStateKey {
                    id,
                    metadata,
                    above_id: None,
                })
            })
    }

    fn is_supported_cube(&self, id: u8, metadata: u8, above_id: u8) -> bool {
        self.mapping_for(id, metadata, above_id)
            .is_some_and(BlockMapping::is_renderable_cube)
    }

    fn is_collision_cube(&self, id: u8, metadata: u8, above_id: u8) -> bool {
        (self.fancy_leaves && id == 18) || self.is_supported_cube(id, metadata, above_id)
    }

    /// Deterministic face mesh in world block coordinates. Unsupported states are omitted
    /// and counted once per occupied block. Adjacent supported full cubes share no face.
    pub fn mesh(&self, limits: MeshLimits) -> Result<Mesh, ViewError> {
        self.mesh_impl(limits, None, None, None, None)
    }

    /// Builds the extended render mesh using exact palette colors supplied by the caller.
    /// The callback receives block ID, metadata, and signed world X/Z; this crate does not
    /// compute climate, load palettes, or perform I/O.
    pub fn mesh_with_tint<F>(&self, limits: MeshLimits, mut tint: F) -> Result<Mesh, ViewError>
    where
        F: FnMut(u8, u8, i32, i32) -> u32,
    {
        self.mesh_impl(limits, Some(&mut tint), None, None, None)
    }

    /// Builds a tinted render mesh and carries a source-block emission minimum on every
    /// face vertex, including grass overlays. The legacy mesh helpers retain minimum 0.
    pub fn mesh_with_tint_and_emission<F, G>(
        &self,
        limits: MeshLimits,
        mut tint: F,
        mut emission_minimum: G,
    ) -> Result<Mesh, ViewError>
    where
        F: FnMut(u8, u8, i32, i32) -> u32,
        G: FnMut(u8) -> u8,
    {
        self.mesh_impl(
            limits,
            Some(&mut tint),
            Some(&mut emission_minimum),
            None,
            None,
        )
    }

    /// Builds only selected chunk meshes while retaining the complete scene for
    /// neighbor visibility and fluid corner queries.
    pub fn mesh_chunks_with_tint_and_emission<F, G>(
        &self,
        limits: MeshLimits,
        chunks: &[(i32, i32)],
        mut tint: F,
        mut emission_minimum: G,
    ) -> Result<Mesh, ViewError>
    where
        F: FnMut(u8, u8, i32, i32) -> u32,
        G: FnMut(u8) -> u8,
    {
        self.mesh_impl(
            limits,
            Some(&mut tint),
            Some(&mut emission_minimum),
            Some(chunks),
            None,
        )
    }

    /// Builds one 16-block-high render section from a chunk. Section zero covers Y 0..16;
    /// section seven covers Y 112..128. Neighbor visibility and lighting use the full scene.
    pub fn mesh_section_with_tint_and_emission<F, G>(
        &self,
        limits: MeshLimits,
        chunk: (i32, i32),
        section_y: u8,
        mut tint: F,
        mut emission_minimum: G,
    ) -> Result<Mesh, ViewError>
    where
        F: FnMut(u8, u8, i32, i32) -> u32,
        G: FnMut(u8) -> u8,
    {
        if section_y >= 8 {
            return Err(ViewError::InvalidMeshSection(section_y));
        }
        self.mesh_impl(
            limits,
            Some(&mut tint),
            Some(&mut emission_minimum),
            None,
            Some((chunk, section_y)),
        )
    }

    fn mesh_impl(
        &self,
        limits: MeshLimits,
        mut tint: Option<&mut dyn FnMut(u8, u8, i32, i32) -> u32>,
        mut emission_minimum: Option<&mut dyn FnMut(u8) -> u8>,
        only_chunks: Option<&[(i32, i32)]>,
        only_section: Option<((i32, i32), u8)>,
    ) -> Result<Mesh, ViewError> {
        let mut mesh = Mesh::default();
        let vertex_limit = limits.max_vertices.min(MAX_MESH_VERTICES);
        let index_limit = limits.max_indices.min(MAX_MESH_INDICES);
        let x0 = self
            .bounds
            .min_chunk_x
            .checked_mul(16)
            .ok_or(ViewError::InvalidSceneBounds)?;
        let z0 = self
            .bounds
            .min_chunk_z
            .checked_mul(16)
            .ok_or(ViewError::InvalidSceneBounds)?;
        let y_start = only_section.map_or(0, |(_, section_y)| section_y * 16);
        let y_end = y_start + if only_section.is_some() { 16 } else { 128 };
        for chunk_z in 0..self.bounds.depth {
            for chunk_x in 0..self.bounds.width {
                let cx = self.bounds.min_chunk_x + i32::from(chunk_x);
                let cz = self.bounds.min_chunk_z + i32::from(chunk_z);
                if only_chunks.is_some_and(|selected| !selected.contains(&(cx, cz))) {
                    continue;
                }
                if only_section.is_some_and(|(selected_chunk, _)| selected_chunk != (cx, cz)) {
                    continue;
                }
                let Some(chunk) = self.chunks.get(&(cx, cz)) else {
                    continue;
                };
                let block_ids = chunk.raw_arrays().0;
                for local_x in 0..16_u8 {
                    for local_z in 0..16_u8 {
                        for y in y_start..y_end {
                            let block_index = usize::from(y)
                                + usize::from(local_z) * 128
                                + usize::from(local_x) * 2048;
                            if block_ids[block_index] == 0 {
                                continue;
                            }
                            let block = chunk.get(local_x, y, local_z)?;
                            let class = classify(block.id);
                            if class.is_unsupported() {
                                mesh.unsupported_blocks += 1;
                                continue;
                            }
                            if !class.accepts_metadata(block.metadata) {
                                // Outside the model's proven metadata domain: the whole
                                // block is unsupported, never a partial mesh.
                                mesh.unsupported_blocks += 1;
                                continue;
                            }
                            let wx = x0 + i32::from(chunk_x) * 16 + i32::from(local_x);
                            let wz = z0 + i32::from(chunk_z) * 16 + i32::from(local_z);

                            match class {
                                BlockRenderClass::Air => continue,
                                BlockRenderClass::Unsupported(_) => continue, // counted above
                                BlockRenderClass::Fluid(FluidKind::Water) => {
                                    continue;
                                }
                                BlockRenderClass::Fluid(FluidKind::Lava) => {
                                    let lava = self.liquid_at(wx, i32::from(y), wz, block)?;
                                    let count = lava.vertices.len();
                                    if mesh.vertices.len().saturating_add(count) > vertex_limit
                                        || mesh.indices.len().saturating_add(count) > index_limit
                                    {
                                        return Err(ViewError::MeshLimitExceeded {
                                            vertices: mesh.vertices.len() + count,
                                            indices: mesh.indices.len() + count,
                                        });
                                    }
                                    for v in lava.vertices {
                                        let shade = f32::from((v.color & 0xff) as u8) / 255.0;
                                        mesh.vertices.push(Vertex {
                                            position: v.position,
                                            uv: v.uv,
                                            block_light: 15,
                                            sky_light: 0,
                                            minimum_light: 15,
                                            shade,
                                            tint: [1.0; 3],
                                            tint_after_light: false,
                                        });
                                        mesh.indices.push((mesh.vertices.len() - 1) as u32);
                                    }
                                    mesh.visible_faces += count / 6;
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Portal, _) => {
                                    // Drawn by the separate translucent portal pass.
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Ladder, _) => {
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    ladder::append(
                                        &mut mesh,
                                        [wx, i32::from(y), wz],
                                        block,
                                        source_minimum,
                                        limits,
                                    )?;
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Stairs, _) => {
                                    let mut opaque = [false; 6];
                                    for face in 0..6_u8 {
                                        let (dx, dy, dz) = face_delta(face)?;
                                        let neighbor =
                                            self.block(wx + dx, i32::from(y) + dy, wz + dz)?;
                                        let above =
                                            self.block(wx + dx, i32::from(y) + dy + 1, wz + dz)?.id;
                                        opaque[usize::from(face)] = self.is_supported_cube(
                                            neighbor.id,
                                            neighbor.metadata,
                                            above,
                                        );
                                    }
                                    let minimum =
                                        emission_minimum.as_deref_mut().map_or(0, |f| f(block.id));
                                    stairs::append(
                                        &mut mesh,
                                        [wx, i32::from(y), wz],
                                        block,
                                        opaque,
                                        minimum,
                                        limits,
                                    )?;
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Door, _) => {
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    door::append(
                                        &mut mesh,
                                        [wx, i32::from(y), wz],
                                        block,
                                        source_minimum,
                                        limits,
                                    )?;
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::PressurePlate, _) => {
                                    let below = self.block(wx, i32::from(y) - 1, wz)?;
                                    let below_above = self.block(wx, i32::from(y), wz)?.id;
                                    let visible = !self.is_supported_cube(
                                        below.id,
                                        below.metadata,
                                        below_above,
                                    );
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    pressure_plate::append(
                                        &mut mesh,
                                        [wx, i32::from(y), wz],
                                        block,
                                        below,
                                        visible,
                                        source_minimum,
                                        limits,
                                    )?;
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Fence, _) => {
                                    let mut mask = 0;
                                    for (bit, dx, dz) in
                                        [(1, -1, 0), (2, 1, 0), (4, 0, -1), (8, 0, 1)]
                                    {
                                        if self.block(wx + dx, i32::from(y), wz + dz)?.id == 85 {
                                            mask |= bit;
                                        }
                                    }
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    fence::append(
                                        &mut mesh,
                                        [wx, i32::from(y), wz],
                                        block,
                                        mask,
                                        source_minimum,
                                        limits,
                                    )?;
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Rail, _) => {
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    rail::append(
                                        &mut mesh,
                                        [wx, i32::from(y), wz],
                                        block,
                                        source_minimum,
                                        limits,
                                    )?;
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Crops, _) => {
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    crops::append(
                                        &mut mesh,
                                        [wx, i32::from(y), wz],
                                        block,
                                        source_minimum,
                                        limits,
                                    )?;
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Cactus, _) => {
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    for face in 0..6_u8 {
                                        let (dx, dy, dz) = face_delta(face)?;
                                        let neighbor =
                                            self.block(wx + dx, i32::from(y) + dy, wz + dz)?;
                                        let neighbor_above =
                                            self.block(wx + dx, i32::from(y) + dy + 1, wz + dz)?.id;
                                        if !cactus::is_visible(
                                            face,
                                            self.is_supported_cube(
                                                neighbor.id,
                                                neighbor.metadata,
                                                neighbor_above,
                                            ),
                                        ) {
                                            continue;
                                        }
                                        cactus::append_face(
                                            &mut mesh,
                                            [wx, i32::from(y), wz],
                                            block,
                                            neighbor,
                                            face,
                                            source_minimum,
                                            limits,
                                        )?;
                                    }
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Farmland, _) => {
                                    let lit_block = self.render_light(wx, i32::from(y), wz)?;
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    for face in 0..6_u8 {
                                        let (dx, dy, dz) = face_delta(face)?;
                                        let neighbor =
                                            self.block(wx + dx, i32::from(y) + dy, wz + dz)?;
                                        let neighbor_above =
                                            self.block(wx + dx, i32::from(y) + dy + 1, wz + dz)?.id;
                                        if !farmland::is_visible(
                                            face,
                                            self.is_supported_cube(
                                                neighbor.id,
                                                neighbor.metadata,
                                                neighbor_above,
                                            ),
                                        ) {
                                            continue;
                                        }
                                        farmland::append_face(
                                            &mut mesh,
                                            [wx, i32::from(y), wz],
                                            lit_block,
                                            neighbor,
                                            face,
                                            source_minimum,
                                            limits,
                                        )?;
                                    }
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Snow, _) => {
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    for face in 0..6_u8 {
                                        let (dx, dy, dz) = face_delta(face)?;
                                        let neighbor =
                                            self.block(wx + dx, i32::from(y) + dy, wz + dz)?;
                                        let neighbor_above =
                                            self.block(wx + dx, i32::from(y) + dy + 1, wz + dz)?.id;
                                        if !snow::is_visible(
                                            face,
                                            self.is_supported_cube(
                                                neighbor.id,
                                                neighbor.metadata,
                                                neighbor_above,
                                            ),
                                        ) {
                                            continue;
                                        }
                                        snow::append_face(
                                            &mut mesh,
                                            [wx, i32::from(y), wz],
                                            block,
                                            neighbor,
                                            face,
                                            source_minimum,
                                            limits,
                                        )?;
                                    }
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Slab, _) => {
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    for face in 0..6_u8 {
                                        let (dx, dy, dz) = face_delta(face)?;
                                        let neighbor =
                                            self.block(wx + dx, i32::from(y) + dy, wz + dz)?;
                                        let neighbor_above =
                                            self.block(wx + dx, i32::from(y) + dy + 1, wz + dz)?.id;
                                        if !slab::is_visible(
                                            face,
                                            neighbor.id,
                                            self.is_supported_cube(
                                                neighbor.id,
                                                neighbor.metadata,
                                                neighbor_above,
                                            ),
                                        ) {
                                            continue;
                                        }
                                        slab::append_face(
                                            &mut mesh,
                                            [wx, i32::from(y), wz],
                                            block,
                                            neighbor,
                                            face,
                                            source_minimum,
                                            limits,
                                        )?;
                                    }
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Torch, _) => {
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    torch::append(
                                        &mut mesh,
                                        [wx, i32::from(y), wz],
                                        block,
                                        source_minimum,
                                        limits,
                                    )?;
                                    continue;
                                }
                                BlockRenderClass::CrossPlant => {
                                    if block.id == 31 {
                                        let source_minimum = emission_minimum
                                            .as_deref_mut()
                                            .map_or(0, |minimum| minimum(block.id));
                                        let color = if block.metadata == 0 {
                                            [1.0; 3]
                                        } else if let Some(sample) = tint.as_deref_mut() {
                                            let (tx, tz) =
                                                tall_grass_biome_coords(wx, i32::from(y), wz);
                                            color_tint(sample(block.id, block.metadata, tx, tz))
                                        } else {
                                            [1.0; 3]
                                        };
                                        plant::append_grass(
                                            &mut mesh,
                                            [wx, i32::from(y), wz],
                                            block,
                                            source_minimum,
                                            color,
                                            limits,
                                        )?;
                                        continue;
                                    }
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    plant::append(
                                        &mut mesh,
                                        [wx, i32::from(y), wz],
                                        block,
                                        source_minimum,
                                        limits,
                                    )?;
                                    continue;
                                }
                                BlockRenderClass::Special(BlockModel::Redstone, _) => {
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    let mut neighbors = redstone::RedstoneNeighbors::EMPTY;
                                    for face in 0..6_u8 {
                                        let (dx, dy, dz) = face_delta(face)?;
                                        let neighbor =
                                            self.block(wx + dx, i32::from(y) + dy, wz + dz)?;
                                        let above =
                                            self.block(wx + dx, i32::from(y) + dy + 1, wz + dz)?.id;
                                        let cell = redstone::NeighborBlock {
                                            id: neighbor.id,
                                            metadata: neighbor.metadata,
                                            opaque: self.is_supported_cube(
                                                neighbor.id,
                                                neighbor.metadata,
                                                above,
                                            ),
                                        };
                                        match face {
                                            0 => neighbors.down = cell,
                                            1 => neighbors.up = cell,
                                            2 => neighbors.north = cell,
                                            3 => neighbors.south = cell,
                                            4 => neighbors.west = cell,
                                            _ => neighbors.east = cell,
                                        }
                                    }
                                    match redstone::render_with_neighbors(
                                        block.id,
                                        block.metadata,
                                        &neighbors,
                                        [wx, i32::from(y), wz],
                                    ) {
                                        Ok(rendered) => {
                                            let count = rendered.vertices.len();
                                            if mesh.vertices.len().saturating_add(count)
                                                > vertex_limit
                                                || mesh.indices.len().saturating_add(count)
                                                    > index_limit
                                            {
                                                return Err(ViewError::MeshLimitExceeded {
                                                    vertices: mesh.vertices.len() + count,
                                                    indices: mesh.indices.len() + count,
                                                });
                                            }
                                            debug_assert_eq!(count % 6, 0, "redstone quads");
                                            for vertex in rendered.vertices {
                                                mesh.vertices.push(Vertex {
                                                    position: vertex.position,
                                                    uv: vertex.uv,
                                                    block_light: block.block_light,
                                                    sky_light: block.sky_light,
                                                    minimum_light: source_minimum,
                                                    shade: 1.0,
                                                    tint: color_tint(vertex.color),
                                                    tint_after_light: false,
                                                });
                                                mesh.indices.push((mesh.vertices.len() - 1) as u32);
                                            }
                                            mesh.visible_faces += count / 6;
                                        }
                                        Err(_) => {
                                            // The redstone model returns no partial mesh:
                                            // an invalid state is counted as unsupported.
                                            mesh.unsupported_blocks += 1;
                                        }
                                    }
                                    continue;
                                }
                                BlockRenderClass::FullCube => {
                                    if block.id == 20 {
                                        let source_minimum = emission_minimum
                                            .as_deref_mut()
                                            .map_or(0, |minimum| minimum(block.id));
                                        for face in 0..6_u8 {
                                            let (dx, dy, dz) = face_delta(face)?;
                                            let neighbor =
                                                self.block(wx + dx, i32::from(y) + dy, wz + dz)?;
                                            let above = self
                                                .block(wx + dx, i32::from(y) + dy + 1, wz + dz)?
                                                .id;
                                            if !glass_face_visible(
                                                neighbor.id,
                                                self.is_supported_cube(
                                                    neighbor.id,
                                                    neighbor.metadata,
                                                    above,
                                                ),
                                            ) {
                                                continue;
                                            }
                                            if mesh.vertices.len().saturating_add(4) > vertex_limit
                                                || mesh.indices.len().saturating_add(6)
                                                    > index_limit
                                            {
                                                return Err(ViewError::MeshLimitExceeded {
                                                    vertices: mesh.vertices.len() + 4,
                                                    indices: mesh.indices.len() + 6,
                                                });
                                            }
                                            append_face_tinted(
                                                &mut mesh,
                                                [wx, i32::from(y), wz],
                                                face,
                                                49,
                                                neighbor.block_light,
                                                neighbor.sky_light,
                                                [1.0; 3],
                                                source_minimum,
                                                false,
                                            )?;
                                        }
                                        continue;
                                    }
                                    let above_id = self.block(wx, i32::from(y) + 1, wz)?.id;
                                    let fancy_leaf = self.fancy_leaves && block.id == 18;
                                    let mapping =
                                        self.mapping_for(block.id, block.metadata, above_id);
                                    if !fancy_leaf
                                        && !mapping.is_some_and(BlockMapping::is_renderable_cube)
                                    {
                                        mesh.unsupported_blocks += 1;
                                        continue;
                                    }
                                    let block_tint = if let Some(sample) = tint.as_deref_mut() {
                                        if fancy_leaf || block.id == 2 {
                                            Some(color_tint(sample(
                                                block.id,
                                                block.metadata,
                                                wx,
                                                wz,
                                            )))
                                        } else {
                                            None
                                        }
                                    } else {
                                        None
                                    };
                                    let source_minimum = emission_minimum
                                        .as_deref_mut()
                                        .map_or(0, |minimum| minimum(block.id));
                                    for face in 0..6_u8 {
                                        let (dx, dy, dz) = face_delta(face)?;
                                        let neighbor =
                                            self.block(wx + dx, i32::from(y) + dy, wz + dz)?;
                                        let lit_neighbor =
                                            if matches!(neighbor.id, 44 | 53 | 60 | 67) {
                                                self.render_light(
                                                    wx + dx,
                                                    i32::from(y) + dy,
                                                    wz + dz,
                                                )?
                                            } else {
                                                neighbor
                                            };
                                        let neighbor_above =
                                            self.block(wx + dx, i32::from(y) + dy + 1, wz + dz)?.id;
                                        if !(self.fancy_leaves && neighbor.id == 18)
                                            && self.is_supported_cube(
                                                neighbor.id,
                                                neighbor.metadata,
                                                neighbor_above,
                                            )
                                        {
                                            continue;
                                        }
                                        let tile = if fancy_leaf {
                                            if block.metadata & 3 == 1 { 132 } else { 52 }
                                        } else {
                                            mapping.expect("renderable mapping checked above").tiles
                                                [usize::from(face)]
                                        };
                                        let top_grass = block.id == 2 && face == 1;
                                        let overlay_grass = tint.is_some()
                                            && block.id == 2
                                            && (2..=5).contains(&face)
                                            && tile == 3;
                                        let face_tint = if fancy_leaf || top_grass {
                                            block_tint.unwrap_or([1.0; 3])
                                        } else {
                                            [1.0; 3]
                                        };
                                        if mesh.vertices.len().saturating_add(4) > vertex_limit
                                            || mesh.indices.len().saturating_add(6) > index_limit
                                        {
                                            return Err(ViewError::MeshLimitExceeded {
                                                vertices: mesh.vertices.len() + 4,
                                                indices: mesh.indices.len() + 6,
                                            });
                                        }
                                        append_face_tinted(
                                            &mut mesh,
                                            [wx, i32::from(y), wz],
                                            face,
                                            tile,
                                            lit_neighbor.block_light,
                                            lit_neighbor.sky_light,
                                            face_tint,
                                            source_minimum,
                                            false,
                                        )?;
                                        if overlay_grass {
                                            if mesh.vertices.len().saturating_add(4) > vertex_limit
                                                || mesh.indices.len().saturating_add(6)
                                                    > index_limit
                                            {
                                                return Err(ViewError::MeshLimitExceeded {
                                                    vertices: mesh.vertices.len() + 4,
                                                    indices: mesh.indices.len() + 6,
                                                });
                                            }
                                            append_face_tinted(
                                                &mut mesh,
                                                [wx, i32::from(y), wz],
                                                face,
                                                38,
                                                lit_neighbor.block_light,
                                                lit_neighbor.sky_light,
                                                block_tint.unwrap_or([1.0; 3]),
                                                source_minimum,
                                                true,
                                            )?;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(mesh)
    }
}

pub(crate) fn door_collision(metadata: u8, x: i32, y: i32, z: i32) -> Aabb {
    let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
    let mut min = [x, y, z];
    let mut max = [x + 1.0, y + 1.0, z + 1.0];
    let orientation = if metadata & 4 != 0 {
        metadata & 3
    } else {
        metadata.wrapping_sub(1) & 3
    };
    match orientation {
        0 => max[2] = z + 0.1875,
        1 => min[0] = x + 0.8125,
        2 => min[2] = z + 0.8125,
        _ => max[0] = x + 0.1875,
    }
    Aabb::new(min, max)
}

pub(crate) fn thin_block_collision(id: u8, metadata: u8, x: i32, y: i32, z: i32) -> Option<Aabb> {
    let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
    let mut min = [x, y, z];
    let mut max = [x + 1.0, y + 1.0, z + 1.0];
    match (id, metadata) {
        (65, 2) => min[2] += 0.875,
        (65, 3) => max[2] -= 0.875,
        (65, 4) => min[0] += 0.875,
        (65, 5) => max[0] -= 0.875,
        (78, m) if m & 7 >= 3 => max[1] = y + 0.5,
        _ => return None,
    }
    Some(Aabb::new(min, max))
}

pub(crate) fn partial_block_collision(id: u8, x: i32, y: i32, z: i32) -> Aabb {
    let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
    match id {
        44 => Aabb::new([x, y, z], [x + 1.0, y + 0.5, z + 1.0]),
        60 => Aabb::new([x, y, z], [x + 1.0, y + 1.0, z + 1.0]),
        // The original casts cactus coordinates to float before adding the inset.
        81 => Aabb::new(
            [
                f64::from(x as f32 + 0.0625),
                y,
                f64::from(z as f32 + 0.0625),
            ],
            [
                f64::from((x as i32).wrapping_add(1) as f32 - 0.0625),
                f64::from((y as i32).wrapping_add(1) as f32 - 0.0625),
                f64::from((z as i32).wrapping_add(1) as f32 - 0.0625),
            ],
        ),
        _ => unreachable!("unsupported partial block"),
    }
}
