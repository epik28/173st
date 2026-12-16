use crate::*;
impl App {
    /// One 20 Hz weather and world-clock tick. The accepted
    /// `WeatherState::tick` is driven from persisted level fields; a
    /// transition is logged once, and nothing is written to the save.
    pub(crate) fn tick_weather(&mut self) {
        let before = *self.weather_runtime.state();
        let after = self.weather_runtime.tick();
        let world_time = self.weather_runtime.world_time();
        if before.raining != after.weather.raining {
            log_info!(
                "viewer.weather",
                "rain {} at world_time={world_time}",
                if after.weather.raining {
                    "started"
                } else {
                    "stopped"
                }
            );
        }
        if before.thundering != after.weather.thundering {
            log_info!(
                "viewer.weather",
                "thunder {} at world_time={world_time}",
                if after.weather.thundering {
                    "started"
                } else {
                    "stopped"
                }
            );
        }
    }

    /// One client-player portal contact tick: native `timeInPortal`
    /// accumulation/decay through the accepted `portal_contact`
    /// cooldown model, with `portal.trigger`/`portal.travel` logged as
    /// events. On the once-per-crossing `Travel` event the dimension
    /// switch runs (DIMENSIONS-003-A02); a rejected switch is logged
    /// and the player stays in the current dimension.
    pub(crate) fn tick_portal_contact(&mut self) {
        let bbox = self.controller.state.bbox;
        let contact = {
            let block_scene = &self.block_scene;
            portal_runtime::portal_cells(bbox, |x, y, z| {
                block_scene
                    .block(x, y, z)
                    .map(|block| block.map(|block| block.id))
            })
        };
        match contact {
            Ok(cells) => {
                let tick = self
                    .portal_runtime
                    .tick_contact_cell(cells.first().copied());
                let time_in_portal = self.portal_runtime.time_in_portal();
                let portal_cooldown = self.portal_runtime.portal_cooldown();
                let mut travel = false;
                for event in &tick.events {
                    if *event == portal_runtime::PortalEvent::Travel {
                        travel = true;
                    }
                    log_info!(
                        "viewer.portal",
                        "{} time_in_portal={time_in_portal} portal_cooldown={portal_cooldown}",
                        event.native_name()
                    );
                }
                if travel {
                    match self.switch_dimension_on_portal_travel() {
                        Ok(report) => log_info!(
                            "viewer.dimension",
                            "travel {} -> {} found_before={} created={} found_after={} writes={} feet={:?}",
                            report.from,
                            report.to,
                            report.found_before,
                            report.created,
                            report.found_after,
                            report.writes_applied,
                            report.feet
                        ),
                        Err(error) => log_warn!(
                            "viewer.dimension",
                            "dimension switch rejected, staying in dimension {}: {error}",
                            self.dimension_runtime.active_dimension()
                        ),
                    }
                }
            }
            Err(error) => log_warn!("viewer.portal", "contact query failed: {error:?}"),
        }
    }

    /// One viewer world tick through the unified runtime: scheduled pump,
    /// falling entities, then the random pass over the player's ±9 chunk
    /// neighbourhood (explicit caller order, not native HashSet order).
    /// The whole pass runs on cloned state and publishes one batch of
    /// edits; the untouched fluid loop keeps its earlier slot in the
    /// frame. A random pass whose active set is not fully loaded is
    /// skipped whole by the runtime and logged via `note_random_report`.
    pub(crate) fn tick_world(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let player_position = self.controller.state.position;
        let player_chunk = (
            split_block_coord(player_position[0].floor() as i32).0,
            split_block_coord(player_position[2].floor() as i32).0,
        );
        let active_chunks = beta_core::random_chunk_tick::active_chunk_candidates(&[player_chunk]);
        let mut next_runtime = self.tick_runtime.clone();
        let mut next_block_scene = self.block_scene.clone();
        let report;
        let changed: Vec<(i32, i32, i32)>;
        let mut decay_drops: Vec<((i32, i32, i32), BlockData)> = Vec::new();
        {
            let mut world = ViewerTickWorld {
                scene: &mut next_block_scene,
                colliders: &self.scene,
                mappings: &self.mappings,
                sky_subtraction: self.sky_subtraction,
                player_position,
                pending: Vec::new(),
                changed: BTreeSet::new(),
                trees_requested: 0,
                tnt_primed: 0,
                lightning_spawned: 0,
                sounds_played: 0,
                fluid_selections: 0,
                unsupported_selections: 0,
            };
            report = next_runtime
                .tick(&mut world, &active_chunks)
                .map_err(|error| -> Box<dyn std::error::Error> { error.to_string().into() })?;
            changed = world.changed.iter().copied().collect();
            for &position in &changed {
                let before = self
                    .block_scene
                    .block(position.0, position.1, position.2)?
                    .ok_or("tick edit target became unloaded")?;
                let after = world
                    .cell(position)
                    .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
                if after.id == 0 && matches!(before.id, 18 | 59) {
                    decay_drops.push((position, before));
                }
            }
            if world.trees_requested > 0
                || world.tnt_primed > 0
                || world.lightning_spawned > 0
                || world.sounds_played > 0
                || world.fluid_selections > 0
                || world.unsupported_selections > 0
            {
                log_debug!(
                    "viewer.ticks",
                    "bounded viewer tick notes: tree_requests={} tnt_primed={} lightning={} cave_sounds={} fluid_selections_skipped={} unsupported_selections={}",
                    world.trees_requested,
                    world.tnt_primed,
                    world.lightning_spawned,
                    world.sounds_played,
                    world.fluid_selections,
                    world.unsupported_selections
                );
            }
        }
        if changed.is_empty() {
            self.tick_runtime = next_runtime;
            self.note_random_report(&report);
            return Ok(());
        }
        // Leaf check-bit marks for leaves removed by this tick, using the
        // same conservative adapter as single natural edits. A failed
        // neighbourhood plan is logged and skipped (the decay callback
        // will re-evaluate the leaf on a later selection) instead of
        // discarding the whole batch.
        let mut next_scene_chunks = self.scene_chunks.clone();
        let mut all_changed = changed.clone();
        for &position in &changed {
            let before = self
                .block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("tick edit target became unloaded")?;
            let after = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("tick edit target became unloaded")?;
            if before.id == 18 && after.id != 18 {
                match beta_viewer::leaf_mark_runtime::mark_leaves(&next_block_scene, position) {
                    Some(marks) if !marks.is_empty() => {
                        if let Some(marked) = next_block_scene.apply_block_states(&marks)? {
                            all_changed.push(marked.changed);
                            all_changed.extend(marked.additional_changed);
                        }
                    }
                    Some(_) => {}
                    None => log_warn!(
                        "viewer.ticks",
                        "leaf marking skipped at {position:?}: neighbourhood unavailable"
                    ),
                }
            }
        }
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &all_changed)?;
        let mut dirty = BTreeSet::new();
        for &(x, _, z) in &all_changed {
            dirty.insert((split_block_coord(x).0, split_block_coord(z).0));
        }
        for &position in &all_changed {
            let before = self
                .block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("tick edit target became unloaded")?;
            let after = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("tick edit target became unloaded")?;
            if before.id == after.id {
                continue;
            }
            let relight = next_block_scene.relight(
                position,
                beta_core::block::MAX_RELIGHT_CELLS,
                |block, _metadata| {
                    (
                        beta_core::light::opacity_level(block),
                        beta_core::light::emission_level(block),
                    )
                },
            )?;
            dirty.extend(relight.dirty_chunks);
            for &((x, y, z), block_light, sky_light) in &relight.light_updates {
                let (cx, lx) = split_block_coord(x);
                let (cz, lz) = split_block_coord(z);
                let chunk = next_scene_chunks
                    .iter_mut()
                    .find(|chunk| chunk.x == cx && chunk.z == cz)
                    .ok_or("tick relight targeted a chunk outside the loaded scene")?;
                let mut state = chunk.data.get(lx, y as u8, lz)?;
                state.block_light = block_light;
                state.sky_light = sky_light;
                chunk.data.set(lx, y as u8, lz, state)?;
            }
        }
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &all_changed)?;
        let dirty: Vec<_> = dirty.into_iter().collect();
        self.rebuild_dirty_chunks(&dirty, next_block_scene, next_scene_chunks)?;
        self.tick_runtime = next_runtime;
        self.note_random_report(&report);
        for (position, before) in decay_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x: position.0,
                    y: position.1,
                    z: position.2,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(position.0) + 0.5,
                        f64::from(position.1) + 0.5,
                        f64::from(position.2) + 0.5,
                    ),
                    kind: if before.id == 59 {
                        beta_core::block::BlockHitKind::Wheat
                    } else {
                        beta_core::block::BlockHitKind::FullCube
                    },
                    id: before.id,
                    metadata: before.metadata,
                },
                None,
            );
        }
        for &(position, id) in &report.falling_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x: position.0,
                    y: position.1,
                    z: position.2,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(position.0) + 0.5,
                        f64::from(position.1) + 0.5,
                        f64::from(position.2) + 0.5,
                    ),
                    kind: beta_core::block::BlockHitKind::FullCube,
                    id,
                    metadata: 0,
                },
                None,
            );
        }
        self.aimed_hit = None;
        Ok(())
    }

    pub(crate) fn publish_natural_block(
        &mut self,
        position: (i32, i32, i32),
        id: u8,
        metadata: u8,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let current = self
            .block_scene
            .block(position.0, position.1, position.2)?
            .ok_or("natural tick targeted an unloaded cell")?;
        if current.id == id && current.metadata == metadata {
            return Ok(());
        }
        let mut next_block_scene = self.block_scene.clone();
        let mut next = current;
        next.id = id;
        next.metadata = metadata;
        let mut edit = next_block_scene
            .apply_block_states(&[(position, next)])?
            .ok_or("natural tick did not change its target")?;
        if current.id == 18 && id != 18 {
            let marks = beta_viewer::leaf_mark_runtime::mark_leaves(&next_block_scene, position)
                .ok_or("leaf-mark neighborhood could not be inspected")?;
            if let Some(marked) = next_block_scene.apply_block_states(&marks)? {
                edit.additional_changed.push(marked.changed);
                edit.additional_changed.extend(marked.additional_changed);
                edit.dirty_chunks.extend(marked.dirty_chunks);
            }
        }
        let mut next_scene_chunks = self.scene_chunks.clone();
        let changed: Vec<_> = std::iter::once(edit.changed)
            .chain(edit.additional_changed.iter().copied())
            .collect();
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &changed)?;
        let mut dirty = edit.dirty_chunks;
        for changed in changed
            .iter()
            .filter(|&&changed| current.id != id && changed == position)
        {
            let relight = next_block_scene.relight(
                *changed,
                beta_core::block::MAX_RELIGHT_CELLS,
                |block, _metadata| {
                    (
                        beta_core::light::opacity_level(block),
                        beta_core::light::emission_level(block),
                    )
                },
            )?;
            dirty.extend(relight.dirty_chunks);
            for &((x, y, z), block_light, sky_light) in &relight.light_updates {
                let (cx, lx) = split_block_coord(x);
                let (cz, lz) = split_block_coord(z);
                let chunk = next_scene_chunks
                    .iter_mut()
                    .find(|chunk| chunk.x == cx && chunk.z == cz)
                    .ok_or("natural relight targeted a chunk outside the loaded scene")?;
                let mut state = chunk.data.get(lx, y as u8, lz)?;
                state.block_light = block_light;
                state.sky_light = sky_light;
                chunk.data.set(lx, y as u8, lz, state)?;
            }
        }
        dirty.sort_unstable();
        dirty.dedup();
        self.rebuild_dirty_chunks(&dirty, next_block_scene, next_scene_chunks)?;
        self.aimed_hit = None;
        Ok(())
    }

    /// One 50 ms redstone step (REDSTONE-001-A03): pump the separate
    /// redstone queue at this runtime's own world time and poll the
    /// pressure plates under the player, then publish the outcome.
    /// Called from `frame` after the fluid steps and before the unified
    /// grass/random tick.
    pub(crate) fn tick_redstone(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let outcome = self
            .redstone_runtime
            .tick(&self.block_scene, Some(self.controller.state.bbox))
            .map_err(|error| -> Box<dyn std::error::Error> { error.to_string().into() })?;
        if !outcome.spawns.is_empty()
            || !outcome.fx.is_empty()
            || !outcome.sounds.is_empty()
            || outcome.pump_processed > 0
        {
            // Side effects stay recorded, not played: the viewer has no
            // redstone sound/particle wiring yet (A03 limitation).
            log_debug!(
                "viewer.redstone",
                "pump processed={} remaining={} spawns={} fx={} sounds={} events={}",
                outcome.pump_processed,
                outcome.pump_remaining,
                outcome.spawns.len(),
                outcome.fx.len(),
                outcome.sounds.len(),
                outcome.events.len()
            );
        }
        self.publish_redstone_outcome(outcome)
    }

    /// Publish one redstone transaction atomically: the adapter's
    /// working clone (a clone of the published `BlockScene` plus this
    /// transaction's id/meta writes) becomes the published scene, its
    /// changed cells go through the existing dirty-chunk/mesh path, and
    /// every cell whose **id** changed is relit — that covers the
    /// required redstone torch 75<->76 toggle (emission 0 <-> 7) and
    /// repeater 93<->94 (emission 0 <-> 9). A transaction that changed
    /// no cell publishes nothing.
    pub(crate) fn publish_redstone_outcome(
        &mut self,
        outcome: redstone_runtime::RedstoneOutcome,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if outcome.changed.is_empty() {
            return Ok(());
        }
        let mut next_block_scene = outcome.scene;
        let changed = outcome.changed;
        let mut next_scene_chunks = self.scene_chunks.clone();
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &changed)?;
        let mut dirty: std::collections::BTreeSet<(i32, i32)> = changed
            .iter()
            .map(|&(x, _, z)| (split_block_coord(x).0, split_block_coord(z).0))
            .collect();
        for &position in &changed {
            let before = self
                .block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("redstone edit target became unloaded")?;
            let after = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("redstone edit target became unloaded")?;
            if before.id == after.id {
                continue;
            }
            let relight = next_block_scene.relight(
                position,
                beta_core::block::MAX_RELIGHT_CELLS,
                |id, _metadata| {
                    (
                        beta_core::light::opacity_level(id),
                        beta_core::light::emission_level(id),
                    )
                },
            )?;
            dirty.extend(relight.dirty_chunks);
            for &((x, y, z), block_light, sky_light) in &relight.light_updates {
                let (cx, lx) = split_block_coord(x);
                let (cz, lz) = split_block_coord(z);
                let chunk = next_scene_chunks
                    .iter_mut()
                    .find(|chunk| chunk.x == cx && chunk.z == cz)
                    .ok_or("redstone relight targeted a chunk outside the loaded scene")?;
                let mut state = chunk.data.get(lx, y as u8, lz)?;
                state.block_light = block_light;
                state.sky_light = sky_light;
                chunk.data.set(lx, y as u8, lz, state)?;
            }
        }
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &changed)?;
        let dirty: Vec<_> = dirty.into_iter().collect();
        self.rebuild_dirty_chunks(&dirty, next_block_scene, next_scene_chunks)
    }

    /// Publish one handled activation click (lever/button/repeater/
    /// dispenser/door) as a `BlockEdit`. A click that changed no cell
    /// — the iron door no-op — reports handled without a rebuild.
    pub(crate) fn redstone_click_edit(
        &mut self,
        hit: BlockHit,
        outcome: redstone_runtime::RedstoneOutcome,
    ) -> Result<BlockEdit, Box<dyn std::error::Error>> {
        let position = (hit.x, hit.y, hit.z);
        let changed = outcome.changed.clone();
        if changed.is_empty() {
            self.target_status = format!(
                "redstone click at ({},{},{}) handled; nothing changed",
                hit.x, hit.y, hit.z
            );
            self.aimed_hit = None;
            return Ok(BlockEdit {
                changed: position,
                additional_changed: Vec::new(),
                dirty_chunks: Vec::new(),
                revision: 0,
            });
        }
        let dirty: std::collections::BTreeSet<(i32, i32)> = changed
            .iter()
            .map(|&(x, _, z)| (split_block_coord(x).0, split_block_coord(z).0))
            .collect();
        self.publish_redstone_outcome(outcome)?;
        let mut changed = changed.into_iter();
        let edit = BlockEdit {
            changed: changed.next().unwrap_or(position),
            additional_changed: changed.collect(),
            dirty_chunks: dirty.into_iter().collect(),
            revision: 0,
        };
        self.target_status = format!(
            "redstone click at ({},{},{}); {} cell(s) published",
            hit.x,
            hit.y,
            hit.z,
            1 + edit.additional_changed.len()
        );
        self.aimed_hit = None;
        Ok(edit)
    }

    pub(crate) fn fluid_step_cells(&self) -> BTreeMap<FluidPos, FluidCell> {
        let next_time = self.fluid_runtime.world_time().saturating_add(1);
        let mut positions = std::collections::BTreeSet::new();
        for tick in self.fluid_runtime.queue() {
            if tick.due_time > next_time {
                break;
            }
            for y in tick.position.1.saturating_sub(2)..=tick.position.1.saturating_add(1) {
                for z in tick.position.2.saturating_sub(2)..=tick.position.2.saturating_add(2) {
                    for x in tick.position.0.saturating_sub(2)..=tick.position.0.saturating_add(2) {
                        positions.insert((x, y, z));
                    }
                }
            }
        }
        positions
            .into_iter()
            .map(|position @ (x, y, z)| {
                let cell = match self.block_scene.block(x, y, z) {
                    Ok(Some(block)) => FluidCell::Loaded(FluidBlock {
                        id: block.id,
                        metadata: block.metadata,
                    }),
                    Ok(None) | Err(_) => FluidCell::Unloaded,
                };
                (position, cell)
            })
            .collect()
    }

    pub(crate) fn fluid_seed_cells(
        &self,
        action: CapturedFluidSeedAction,
    ) -> Result<BTreeMap<FluidPos, FluidCell>, beta_core::fluids::FluidError> {
        let positions = match action {
            CapturedFluidSeedAction::PlaceFlowing { position, .. } => vec![position],
            CapturedFluidSeedAction::PlaceAdjacentSolidAndNotify { position } => {
                let source = (
                    position
                        .0
                        .checked_sub(1)
                        .ok_or(beta_core::fluids::FluidError::CoordinateOverflow)?,
                    position.1,
                    position.2,
                );
                let support = (
                    source.0,
                    source
                        .1
                        .checked_sub(1)
                        .ok_or(beta_core::fluids::FluidError::CoordinateOverflow)?,
                    source.2,
                );
                vec![position, source, support]
            }
            CapturedFluidSeedAction::RemoveSourceSupportAndNotify { position } => {
                vec![
                    position,
                    (
                        position.0,
                        position
                            .1
                            .checked_add(1)
                            .ok_or(beta_core::fluids::FluidError::CoordinateOverflow)?,
                        position.2,
                    ),
                ]
            }
        };
        Ok(positions
            .into_iter()
            .map(|position @ (x, y, z)| {
                let cell = match self.block_scene.block(x, y, z) {
                    Ok(Some(block)) => FluidCell::Loaded(FluidBlock {
                        id: block.id,
                        metadata: block.metadata,
                    }),
                    Ok(None) | Err(_) => FluidCell::Unloaded,
                };
                (position, cell)
            })
            .collect())
    }

    pub(crate) fn tick_fluid(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let cells = self.fluid_step_cells();
        let mut next_runtime = self.fluid_runtime.clone();
        let result = next_runtime.step(cells.clone())?;
        let mut changed = changed_positions(&result.events);
        changed.extend(cells.iter().filter_map(|(position, before)| {
            (result.cells.get(position) != Some(before)).then_some(*position)
        }));
        if !changed.is_empty() {
            self.publish_fluid_result(&result, &changed)?;
        }
        self.fluid_runtime = next_runtime;
        Ok(())
    }

    pub(crate) fn publish_fluid_result(
        &mut self,
        result: &FluidTickResult,
        changed: &std::collections::BTreeSet<FluidPos>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut next_scene_chunks = self.scene_chunks.clone();
        for &(x, y, z) in changed {
            let FluidCell::Loaded(block) = result.cells[&(x, y, z)] else {
                return Err("fluid transition returned an unloaded edited cell".into());
            };
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            let chunk = next_scene_chunks
                .iter_mut()
                .find(|chunk| chunk.x == cx && chunk.z == cz)
                .ok_or("fluid edit targeted a chunk outside the loaded scene")?;
            let mut state = chunk.data.get(lx, y as u8, lz)?;
            state.id = block.id;
            state.metadata = block.metadata;
            chunk.data.set(lx, y as u8, lz, state)?;
        }
        let bounds = self.block_scene.bounds();
        let mut next_block_scene = BlockScene::new(
            BlockSceneBounds::new(
                bounds.min_chunk_x,
                bounds.min_chunk_z,
                bounds.width,
                bounds.depth,
            )?,
            next_scene_chunks
                .iter()
                .map(|chunk| BlockSceneChunk {
                    x: chunk.x,
                    z: chunk.z,
                    data: chunk.data.clone(),
                })
                .collect(),
        )?;
        let mut dirty = std::collections::BTreeSet::new();
        for &(x, y, z) in changed {
            let relight = next_block_scene.relight(
                (x, y, z),
                beta_core::block::MAX_RELIGHT_CELLS,
                |id, _metadata| {
                    (
                        beta_core::light::opacity_level(id),
                        beta_core::light::emission_level(id),
                    )
                },
            )?;
            dirty.extend(relight.dirty_chunks);
            for &((lx_world, ly, lz_world), block_light, sky_light) in &relight.light_updates {
                let (cx, lx) = split_block_coord(lx_world);
                let (cz, lz) = split_block_coord(lz_world);
                let chunk = next_scene_chunks
                    .iter_mut()
                    .find(|candidate| candidate.x == cx && candidate.z == cz)
                    .ok_or("fluid relight targeted a chunk outside the loaded scene")?;
                let mut state = chunk.data.get(lx, ly as u8, lz)?;
                state.block_light = block_light;
                state.sky_light = sky_light;
                chunk.data.set(lx, ly as u8, lz, state)?;
            }
            // Mesh fluid corners sample diagonal neighbors. Expand only at a
            // touched chunk edge, matching BlockScene edit dirty semantics.
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            dirty.insert((cx, cz));
            let dxs: &[i32] = match lx {
                0 => &[-1, 0],
                15 => &[0, 1],
                _ => &[0],
            };
            let dzs: &[i32] = match lz {
                0 => &[-1, 0],
                15 => &[0, 1],
                _ => &[0],
            };
            for dx in dxs {
                for dz in dzs {
                    if next_scene_chunks
                        .iter()
                        .any(|chunk| chunk.x == cx + dx && chunk.z == cz + dz)
                    {
                        dirty.insert((cx + dx, cz + dz));
                    }
                }
            }
        }
        // Relighting mutates candidate block-scene state; mirror it into view
        // chunks before preparing any replacement meshes or GPU buffers.
        for ((x, y, z), state) in changed.iter().filter_map(|&(x, y, z)| {
            next_block_scene
                .block(x, y, z)
                .ok()
                .flatten()
                .map(|state| ((x, y, z), state))
        }) {
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            let chunk = next_scene_chunks
                .iter_mut()
                .find(|chunk| chunk.x == cx && chunk.z == cz)
                .ok_or("water result chunk disappeared")?;
            chunk.data.set(lx, y as u8, lz, state)?;
        }
        let dirty: Vec<_> = dirty.into_iter().collect();
        self.rebuild_dirty_chunks(&dirty, next_block_scene, next_scene_chunks)?;
        self.aimed_hit = None;
        Ok(())
    }

    /// Log a skipped random pass once per skip streak (the 20 Hz loop
    /// would otherwise repeat the same warning every tick) and reset the
    /// streak when a full pass runs.
    pub(crate) fn note_random_report(&mut self, report: &tick_runtime::TickReport) {
        match report.random {
            tick_runtime::RandomReport::SkippedUnloaded { chunk_x, chunk_z }
                if !self.tick_random_skip_logged =>
            {
                log_warn!(
                    "viewer.ticks",
                    "random tick pass skipped: active chunk ({chunk_x},{chunk_z}) is not loaded; scheduled pump still ran"
                );
                self.tick_random_skip_logged = true;
            }
            tick_runtime::RandomReport::Completed { .. } => {
                self.tick_random_skip_logged = false;
            }
            _ => {}
        }
    }

    /// Native neighbour scheduling for sand/gravel after a player edit:
    /// schedule a changed sand/gravel cell itself and any sand/gravel
    /// directly above a changed cell (the cell whose support may have
    /// moved). Runs after the edit has been published; queue errors are
    /// logged and never fail the already-applied edit.
    pub(crate) fn schedule_sand_after_edit(&mut self, changed: &[(i32, i32, i32)]) {
        let delay = i32::from(beta_core::sand_fall::native_schedule_delay());
        let mut targets = BTreeSet::new();
        for &(x, y, z) in changed {
            if let Ok(Some(block)) = self.block_scene.block(x, y, z)
                && matches!(block.id, 12 | 13)
            {
                targets.insert(((x, y, z), block.id));
            }
            if let Some(above_y) = y.checked_add(1)
                && let Ok(Some(block)) = self.block_scene.block(x, above_y, z)
                && matches!(block.id, 12 | 13)
            {
                targets.insert(((x, above_y, z), block.id));
            }
        }
        for (position, id) in targets {
            let area_loaded = scene_area_loaded(&self.block_scene, position, 8);
            let world_block = self
                .block_scene
                .block(position.0, position.1, position.2)
                .ok()
                .flatten()
                .map_or(0, |block| block.id);
            if let Err(error) =
                self.tick_runtime
                    .schedule(position, id, delay, area_loaded, world_block)
            {
                log_warn!(
                    "viewer.ticks",
                    "sand schedule after edit at {position:?} rejected: {error}"
                );
            }
        }
    }
}
