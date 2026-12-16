use crate::*;

impl App {
    pub(crate) fn rebuild_dirty_chunks(
        &mut self,
        dirty: &[(i32, i32)],
        next_block_scene: BlockScene,
        next_scene_chunks: Vec<SceneChunk>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let trace = std::env::var_os("BETA_TRACE_EDIT_TIMING").is_some();
        let rebuild_start = trace.then(Instant::now);
        let dirty_start = trace.then(Instant::now);
        let dirty_sections = dirty_sections_between(&self.scene_chunks, &next_scene_chunks)?;
        let opaque_dirty_chunks: std::collections::BTreeSet<_> =
            dirty_sections.iter().map(|&(x, z, _)| (x, z)).collect();
        let dirty_diff_ms = dirty_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        let mut next_scene = self.scene.clone();
        for chunk in &next_scene_chunks {
            let changed = self
                .scene_chunks
                .iter()
                .find(|before| before.x == chunk.x && before.z == chunk.z)
                .is_none_or(|before| before.data != chunk.data);
            if changed || dirty.contains(&(chunk.x, chunk.z)) {
                next_scene.replace_chunk(chunk.clone())?;
            }
        }
        let mut section_replacements = SectionMeshReplacements::new();
        let mut fluid_replacements = Vec::with_capacity(dirty.len());
        let scene = &next_scene;
        let mesh_start = trace.then(Instant::now);
        let mut opaque_mesh_ms = 0.0;
        let mut fluid_mesh_ms = 0.0;
        for &(x, z, section_y) in &dirty_sections {
            let opaque_start = trace.then(Instant::now);
            let mesh = scene.mesh_section_with_tint_and_emission(
                beta_view::MeshLimits::default(),
                (x, z),
                section_y,
                |id, metadata, block_x, block_z| {
                    self.climate_cache
                        .tint(&self.color_maps, id, metadata, block_x, block_z)
                },
                beta_core::light::emission_level,
            )?;
            if let Some(start) = opaque_start {
                opaque_mesh_ms += start.elapsed().as_secs_f64() * 1_000.0;
            }
            if mesh.vertices.is_empty() && mesh.unsupported_blocks == 0 {
                section_replacements.insert((x, z, section_y), None);
            } else {
                section_replacements.insert((x, z, section_y), Some(mesh));
            }
        }
        let validation_start = trace.then(Instant::now);
        validate_section_mesh_limits(
            &self.section_meshes,
            &section_replacements,
            &opaque_dirty_chunks,
            beta_view::MeshLimits::default(),
        )?;
        let section_validate_ms =
            validation_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        for &(x, z) in dirty {
            let selected = [(x, z)];
            let fluid_start = trace.then(Instant::now);
            let fluid = scene.fluid_mesh_chunks(beta_view::MeshLimits::default(), &selected)?;
            if let Some(start) = fluid_start {
                fluid_mesh_ms += start.elapsed().as_secs_f64() * 1_000.0;
            }
            let fluid = (!fluid.vertices.is_empty()).then_some(fluid);
            fluid_replacements.push(((x, z), fluid));
        }
        let fluid_changed = fluid_cache_changed(&self.chunk_fluid_meshes, &fluid_replacements);
        let next_fluid_mesh = fluid_changed.then(|| {
            join_fluid_cache_with_updates(&self.chunk_fluid_meshes, dirty, &fluid_replacements)
        });
        let mesh_ms = mesh_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        let upload_start = trace.then(Instant::now);
        self.upload_dirty_meshes(&section_replacements, next_fluid_mesh.as_ref())?;
        let upload_ms = upload_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        for (key, mesh) in fluid_replacements {
            if let Some(mesh) = mesh {
                self.chunk_fluid_meshes.insert(key, mesh);
            } else {
                self.chunk_fluid_meshes.remove(&key);
            }
        }
        for (key, mesh) in section_replacements {
            if let Some(mesh) = mesh {
                self.section_meshes.insert(key, mesh);
            } else {
                self.section_meshes.remove(&key);
            }
        }
        // Prepare the portal pass from the next scene before publishing any
        // of the edit, so a failure leaves the current state untouched.
        let prepared_portal = self.prepare_portal_meshes(&next_scene, dirty)?;
        self.scene = next_scene;
        self.scene_chunks = next_scene_chunks;
        self.block_scene = next_block_scene;
        self.publish_portal_meshes(prepared_portal);
        (self.visible_faces, self.unsupported_blocks) = section_mesh_stats(&self.section_meshes);
        if let Some(mesh) = next_fluid_mesh {
            self.fluid_mesh = mesh;
        }
        if let (
            Some(start),
            Some(mesh_ms),
            Some(upload_ms),
            Some(dirty_diff_ms),
            Some(section_validate_ms),
        ) = (
            rebuild_start,
            mesh_ms,
            upload_ms,
            dirty_diff_ms,
            section_validate_ms,
        ) {
            log_debug!(
                "viewer.edit",
                "timing rebuild_ms={:.3} dirty_diff_ms={dirty_diff_ms:.3} section_validate_ms={section_validate_ms:.3} mesh_and_fluid_ms={mesh_ms:.3} opaque_section_mesh_ms={opaque_mesh_ms:.3} fluid_mesh_ms={fluid_mesh_ms:.3} gpu_prepare_ms={upload_ms:.3} dirty_chunks={} dirty_sections={}",
                start.elapsed().as_secs_f64() * 1_000.0,
                dirty.len(),
                dirty_sections.len()
            );
        }
        Ok(())
    }

    /// Rebuilds portal geometry only for dirty chunks. Portal blocks are
    /// static in this viewer (no placement/mining path), so cross-chunk
    /// neighbour edits are not a case that can occur here; the dirty chunk
    /// itself is rescanned. Returns `None` when nothing changed.
    pub(crate) fn prepare_portal_meshes(
        &self,
        scene: &Scene,
        dirty: &[(i32, i32)],
    ) -> Result<Option<PreparedPortal>, Box<dyn std::error::Error>> {
        let mut cache = self.chunk_portal_meshes.clone();
        let mut changed = false;
        for &(x, z) in dirty {
            let mesh = scene.portal_mesh_chunks(beta_view::MeshLimits::default(), &[(x, z)])?;
            let replacement = (!mesh.vertices.is_empty()).then_some(mesh);
            if cache.get(&(x, z)) != replacement.as_ref() {
                changed = true;
                if let Some(mesh) = replacement {
                    cache.insert((x, z), mesh);
                } else {
                    cache.remove(&(x, z));
                }
            }
        }
        if !changed {
            return Ok(None);
        }
        let vertices = join_portal_cache(&cache, self.sky_subtraction, self.light_dimension)?;
        let gpu = match self.gpu.as_ref() {
            Some(gpu) => Some(prepare_portal_gpu_buffer(&gpu.device, &vertices)?),
            None => None,
        };
        Ok(Some(PreparedPortal {
            cache,
            vertices,
            gpu,
        }))
    }

    pub(crate) fn publish_portal_meshes(&mut self, prepared: Option<PreparedPortal>) {
        let Some(prepared) = prepared else {
            return;
        };
        self.chunk_portal_meshes = prepared.cache;
        self.portal_vertices = prepared.vertices;
        if let Some((vertex, count)) = prepared.gpu {
            let gpu = self
                .gpu
                .as_mut()
                .expect("portal GPU prepared only when present");
            gpu.portal_vertex = vertex;
            gpu.portal_vertex_count = count;
        }
    }

    pub(crate) fn upload_dirty_meshes(
        &mut self,
        replacements: &SectionMeshReplacements,
        fluid_mesh: Option<&FluidMesh>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let Some(gpu) = self.gpu.as_mut() else {
            return Ok(());
        };
        // Prepare all replacement GPU data first. Any fallible mesh/layout
        // validation leaves the currently published GPU state untouched.
        let mut prepared_sections = Vec::with_capacity(replacements.len());
        for (key, mesh) in replacements {
            let prepared = if let Some(mesh) = mesh.as_ref().filter(|mesh| !mesh.indices.is_empty())
            {
                Some(create_gpu_section_mesh(
                    &gpu.device,
                    mesh,
                    self.sky_subtraction,
                    self.light_dimension,
                    gpu.terrain_mipmapped,
                )?)
            } else {
                None
            };
            prepared_sections.push((*key, prepared));
        }
        let fluid_buffers = fluid_mesh
            .map(|mesh| prepare_fluid_gpu_buffers(&gpu.device, &mesh.vertices))
            .transpose()?;

        for (key, mesh) in prepared_sections {
            if let Some(mesh) = mesh {
                gpu.section_meshes.insert(key, mesh);
            } else {
                gpu.section_meshes.remove(&key);
            }
        }
        // Assign the validated fluid buffers as one coherent set after both
        // replacements have been created successfully.
        if let Some((fluid_vertex, fluid_index, fluid_vertex_count)) = fluid_buffers {
            gpu.fluid_vertex = fluid_vertex;
            gpu.fluid_index = fluid_index;
            gpu.fluid_vertex_count = fluid_vertex_count;
            gpu.fluid_index_count = 0;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use beta_core::chunk::{BlockData, ChunkData};
    use beta_view::{BlockMapping, BlockStateKey, SceneChunk};

    #[test]
    #[ignore = "manual release-mode chunk versus section mesh benchmark"]
    fn benchmark_full_chunk_and_single_section_mesh_builds() {
        use std::{hint::black_box, time::Instant};

        let mut data = ChunkData::new();
        for x in 0..16_u8 {
            for z in 0..16_u8 {
                for y in 0..128_u8 {
                    if (x + y + z) % 2 == 0 {
                        data.set(
                            x,
                            y,
                            z,
                            BlockData {
                                id: 1,
                                ..Default::default()
                            },
                        )
                        .unwrap();
                    }
                }
            }
        }
        let mapping = BlockMapping {
            key: BlockStateKey {
                id: 1,
                metadata: 0,
                above_id: None,
            },
            render_type: 0,
            opaque: true,
            full_cube: true,
            alpha_opaque_faces: [true; 6],
            tiles: [1; 6],
            supported: true,
        };
        let scene = beta_view::Scene::new(
            beta_view::SceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![SceneChunk { x: 0, z: 0, data }],
            vec![mapping],
        )
        .unwrap();
        let limits = beta_view::MeshLimits::default();
        let selected = [(0, 0)];
        for _ in 0..3 {
            black_box(
                scene
                    .mesh_chunks_with_tint_and_emission(
                        limits,
                        &selected,
                        |_, _, _, _| 0x00ff_ffff,
                        |_| 0,
                    )
                    .unwrap(),
            );
            black_box(
                scene
                    .mesh_section_with_tint_and_emission(
                        limits,
                        (0, 0),
                        4,
                        |_, _, _, _| 0x00ff_ffff,
                        |_| 0,
                    )
                    .unwrap(),
            );
        }
        let rounds = 40;
        let start = Instant::now();
        let mut full_vertices = 0_usize;
        for _ in 0..rounds {
            full_vertices += black_box(
                scene
                    .mesh_chunks_with_tint_and_emission(
                        limits,
                        &selected,
                        |_, _, _, _| 0x00ff_ffff,
                        |_| 0,
                    )
                    .unwrap(),
            )
            .vertices
            .len();
        }
        let full_time = start.elapsed();
        let start = Instant::now();
        let mut section_vertices = 0_usize;
        for _ in 0..rounds {
            section_vertices += black_box(
                scene
                    .mesh_section_with_tint_and_emission(
                        limits,
                        (0, 0),
                        4,
                        |_, _, _, _| 0x00ff_ffff,
                        |_| 0,
                    )
                    .unwrap(),
            )
            .vertices
            .len();
        }
        let section_time = start.elapsed();
        assert!(full_vertices > section_vertices);
        eprintln!(
            "section mesh benchmark: rounds={rounds} full_ms={:.3} single_section_ms={:.3} full_vertices={full_vertices} section_vertices={section_vertices}",
            full_time.as_secs_f64() * 1_000.0,
            section_time.as_secs_f64() * 1_000.0,
        );
    }
}
