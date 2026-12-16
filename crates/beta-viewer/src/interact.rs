use crate::*;
impl App {
    pub(crate) fn update_aimed_target(&mut self) {
        let direction = self.camera.forward();
        let origin = self.camera.position;
        let start = beta_core::geometry::Vec3::new(
            f64::from(origin.x),
            f64::from(origin.y),
            f64::from(origin.z),
        );
        let end = start.add_xyz(
            f64::from(direction.x) * beta_core::block::BLOCK_REACH,
            f64::from(direction.y) * beta_core::block::BLOCK_REACH,
            f64::from(direction.z) * beta_core::block::BLOCK_REACH,
        );
        let mappings = &self.mappings;
        let shapes = |id, metadata| interaction_shape(mappings, id, metadata);
        match self
            .block_scene
            .raycast_segment_with_shapes(start, end, false, &shapes)
        {
            Ok(RayResult::Hit(hit)) => {
                self.target_status = format!(
                    "target {} at ({},{},{}) face {}",
                    hit.id, hit.x, hit.y, hit.z, hit.face
                );
                self.aimed_hit = Some(hit);
            }
            Ok(RayResult::Unsupported(block)) => {
                self.target_status = format!(
                    "unsupported {} at ({},{},{})",
                    block.id, block.x, block.y, block.z
                );
                self.aimed_hit = None;
            }
            Ok(RayResult::Unloaded { x, y, z }) => {
                self.target_status = format!("unloaded target at ({x},{y},{z})");
                self.aimed_hit = None;
            }
            Ok(RayResult::Miss) => {
                self.target_status = "no target".to_owned();
                self.aimed_hit = None;
            }
            Err(error) => {
                self.target_status = format!("targeting error: {error}");
                self.aimed_hit = None;
            }
        }
        if let Some(window) = &self.window {
            window.set_title(&format!(
                "Beta 1.7.3 sandbox — LMB break / RMB place | {} | {}",
                self.target_status, HUD_NOTICE
            ));
        }
    }

    pub(crate) fn mining_increment(&self, hit: BlockHit) -> Option<f32> {
        let item = self.inventory.selected_stack().map(|stack| stack.id());
        let props = beta_core::mining::properties(hit.id, item)?;
        let submerged = !self.controller.debug_flight
            && drowning_runtime::eyes_in_water(&self.controller.state, |x, y, z| {
                self.block_scene.block(x, y, z).ok().flatten()
            })
            .unwrap_or(false);
        let on_ground = self.controller.debug_flight || self.controller.state.on_ground;
        Some(beta_core::mining::progress_per_tick(
            props, submerged, on_ground,
        ))
    }

    pub(crate) fn interact(
        &mut self,
        breaking: bool,
    ) -> Result<BlockEdit, Box<dyn std::error::Error>> {
        let trace = std::env::var_os("BETA_TRACE_EDIT_TIMING").is_some();
        let edit_start = trace.then(Instant::now);
        self.update_aimed_target();
        let hit = self.aimed_hit.ok_or("aim at a supported full cube")?;
        // REDSTONE-001-A03: activation clicks (lever 69, button 77,
        // repeater 93/94, dispenser 23, wooden door 64, iron door 71)
        // go through the separate redstone runtime — native `uu.a` in
        // the accepted core — instead of item use or block placement.
        // The runtime owns the iron-door handled no-op (never an error)
        // and the wooden-door rule that power takes precedence over the
        // click at the next neighbour change. Only when it reports the
        // click as unhandled does the pre-existing local path below run.
        if !breaking && matches!(hit.id, 64 | 71 | 69 | 77 | 93 | 94 | 23) {
            let outcome = self
                .redstone_runtime
                .activate(
                    &self.block_scene,
                    (hit.x, hit.y, hit.z),
                    Some(self.controller.state.bbox),
                )
                .map_err(|error| -> Box<dyn std::error::Error> { error.to_string().into() })?;
            if outcome.handled {
                if let Some(position) = dispenser_screen::dispenser_open_target(Some(hit)) {
                    match self
                        .dispenser_screen
                        .open(&mut self.redstone_runtime, position)
                    {
                        Ok(()) => {
                            self.inventory_resume_capture = self.captured;
                            self.captured = false;
                            self.controls = Controls::default();
                            self.mouse_delta.clear();
                            if let Some(window) = &self.window {
                                window.set_cursor_visible(true);
                                let _ = window.set_cursor_grab(CursorGrabMode::None);
                            }
                        }
                        Err(error) => {
                            self.target_status = format!("dispenser rejected: {error}");
                        }
                    }
                }
                return self.redstone_click_edit(hit, outcome);
            }
        }
        let mappings = &self.mappings;
        let supported = |id, metadata| {
            mappings.iter().any(|mapping| {
                mapping.key.id == id
                    && mapping.key.metadata == metadata
                    && mapping.is_renderable_cube()
            })
        };
        let mut next_block_scene = self.block_scene.clone();
        let door = !breaking && matches!(hit.id, 64 | 71);
        let hoe = if !door
            && !breaking
            && let Some(stack) = self.inventory.selected_stack()
            && (290..=294).contains(&stack.id())
        {
            let above = self
                .block_scene
                .block(hit.x, hit.y + 1, hit.z)?
                .ok_or("hoe target has no loaded block above")?;
            Some(
                hoe_runtime::hoe_result(stack, hit.id, above.id, hit.face)
                    .ok_or("hoe cannot till this block in the supported scene")?,
            )
        } else {
            None
        };
        let planting = if !door
            && !breaking
            && let Some(stack) = self.inventory.selected_stack()
            && stack.id() == 295
        {
            let above = self
                .block_scene
                .block(hit.x, hit.y + 1, hit.z)?
                .ok_or("seed target has no loaded block above")?;
            Some(
                seed_runtime::planting_result(stack, hit.id, above.id, hit.face)
                    .ok_or("seeds require the top of farmland with air above")?,
            )
        } else {
            None
        };
        let sapling = if !door
            && !breaking
            && let Some(stack) = self.inventory.selected_stack()
            && stack.id() == 6
        {
            let clicked = self
                .block_scene
                .block(hit.x, hit.y, hit.z)?
                .ok_or("sapling support click is outside the loaded scene")?;
            if clicked.id != hit.id || clicked.metadata != hit.metadata {
                return Err("sapling support click changed".into());
            }
            let (dx, dy, dz) = match hit.face {
                0 => (0, -1, 0),
                1 => (0, 1, 0),
                2 => (0, 0, -1),
                3 => (0, 0, 1),
                4 => (-1, 0, 0),
                5 => (1, 0, 0),
                _ => return Err("unsupported sapling placement face".into()),
            };
            let position = (
                hit.x.checked_add(dx).ok_or("sapling x overflow")?,
                hit.y.checked_add(dy).ok_or("sapling y overflow")?,
                hit.z.checked_add(dz).ok_or("sapling z overflow")?,
            );
            let target = self
                .block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("sapling target is outside the loaded scene")?;
            let support_y = position
                .1
                .checked_sub(1)
                .ok_or("sapling support y overflow")?;
            let support = self
                .block_scene
                .block(position.0, support_y, position.2)?
                .ok_or("sapling support is outside the loaded scene")?;
            let (metadata, remaining) =
                beta_viewer::sapling_placement::placement_result(stack, target.id, support.id)
                    .ok_or("sapling requires air above grass, dirt or farmland")?;
            Some((position, metadata, remaining))
        } else {
            None
        };
        let torch = !breaking
            && !door
            && hoe.is_none()
            && planting.is_none()
            && sapling.is_none()
            && self
                .inventory
                .selected_stack()
                .is_some_and(|stack| stack.id() == 50);
        let placement = if !breaking
            && !door
            && !torch
            && hoe.is_none()
            && planting.is_none()
            && sapling.is_none()
        {
            Some(
                placement_runtime::selected_block(&self.inventory)
                    .ok_or("selected item is not a supported placeable block")?,
            )
        } else {
            None
        };
        let mut edit = if breaking && matches!(hit.id, 64 | 71) {
            let clicked_pos = (hit.x, hit.y, hit.z);
            let other_y = if hit.metadata & 8 != 0 {
                hit.y.checked_sub(1)
            } else {
                hit.y.checked_add(1)
            }
            .ok_or("door neighbor coordinate overflow")?;
            let other_pos = (hit.x, other_y, hit.z);
            let clicked = next_block_scene
                .block(clicked_pos.0, clicked_pos.1, clicked_pos.2)?
                .ok_or("door target is unloaded")?;
            if clicked.id != hit.id || clicked.metadata != hit.metadata {
                return Err("door target changed".into());
            }
            let other = next_block_scene
                .block(other_pos.0, other_pos.1, other_pos.2)?
                .ok_or("door neighbor is unloaded")?;
            let (air, adjacent) = door_runtime::destroy(clicked, Some(other));
            let mut updates = vec![(clicked_pos, air)];
            if let Some(state) = adjacent
                && state != other
            {
                updates.push((other_pos, state));
            }
            next_block_scene
                .apply_block_states(&updates)?
                .ok_or("door was not changed")?
        } else if breaking {
            next_block_scene.break_block(hit, &supported)?
        } else if door {
            let lower_y = if hit.metadata & 8 != 0 {
                hit.y
                    .checked_sub(1)
                    .ok_or("door lower coordinate overflow")?
            } else {
                hit.y
            };
            let upper_y = lower_y
                .checked_add(1)
                .ok_or("door upper coordinate overflow")?;
            let lower_pos = (hit.x, lower_y, hit.z);
            let upper_pos = (hit.x, upper_y, hit.z);
            let lower = next_block_scene
                .block(lower_pos.0, lower_pos.1, lower_pos.2)?
                .ok_or("door lower half is unloaded")?;
            let upper = next_block_scene
                .block(upper_pos.0, upper_pos.1, upper_pos.2)?
                .ok_or("door upper half is unloaded")?;
            let (new_lower, new_upper) =
                door_runtime::activate(hit.id, hit.metadata & 8 != 0, Some(lower), Some(upper));
            let mut updates = Vec::new();
            if let Some(block) = new_lower
                && block != lower
            {
                updates.push((lower_pos, block));
            }
            if let Some(block) = new_upper
                && block != upper
            {
                updates.push((upper_pos, block));
            }
            next_block_scene
                .apply_block_states(&updates)?
                .ok_or("door was not changed")?
        } else if let Some((position, metadata, _)) = sapling {
            let mut target = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("sapling target is outside the loaded scene")?;
            target.id = 6;
            target.metadata = metadata;
            next_block_scene
                .apply_block_states(&[(position, target)])?
                .ok_or("sapling target was not changed")?
        } else if planting.is_some() {
            let position = (hit.x, hit.y + 1, hit.z);
            let mut target = next_block_scene
                .block(position.0, position.1, position.2)?
                .ok_or("seed target is outside the loaded scene")?;
            target.id = 59;
            target.metadata = 0;
            next_block_scene
                .apply_block_states(&[(position, target)])?
                .ok_or("seed target was not changed")?
        } else if hoe.is_some() {
            let mut target = next_block_scene
                .block(hit.x, hit.y, hit.z)?
                .ok_or("hoe target is outside the loaded scene")?;
            target.id = 60;
            target.metadata = 0;
            next_block_scene
                .apply_block_states(&[((hit.x, hit.y, hit.z), target)])?
                .ok_or("hoe target was not changed")?
        } else if torch {
            next_block_scene.place_torch_from_hit(hit, &supported)?
        } else if hit.id == 31 && hit.metadata == 0 {
            let (id, metadata) = placement.ok_or("missing selected block")?;
            next_block_scene.place_from_tallgrass_hit(hit, id, metadata)?
        } else {
            let (id, metadata) = placement.ok_or("missing selected block")?;
            next_block_scene.place_block(hit, id, metadata, &supported)?
        };
        let leaf_marks = match (breaking, hit.id) {
            (true, 17) => log_runtime::mark_leaves(&next_block_scene, (hit.x, hit.y, hit.z))
                .ok_or("log leaf-mark neighborhood could not be inspected")?,
            (true, 18) => beta_viewer::leaf_mark_runtime::mark_leaves(
                &next_block_scene,
                (hit.x, hit.y, hit.z),
            )
            .ok_or("leaf-mark neighborhood could not be inspected")?,
            _ => Vec::new(),
        };
        let leaf_metadata_changes: std::collections::BTreeSet<_> =
            leaf_marks.iter().map(|(pos, _)| *pos).collect();
        if let Some(marked) = next_block_scene.apply_block_states(&leaf_marks)? {
            edit.additional_changed.push(marked.changed);
            edit.additional_changed.extend(marked.additional_changed);
            edit.dirty_chunks.extend(marked.dirty_chunks);
            edit.dirty_chunks.sort_unstable();
            edit.dirty_chunks.dedup();
        }
        // The original farmland neighbor callback checks the material directly
        // above it. Apply its observed conversion before plant-support checks.
        let mut covered = BTreeMap::new();
        for &(x, y, z) in std::iter::once(&edit.changed).chain(&edit.additional_changed) {
            if let Some(below_y) = y.checked_sub(1)
                && let Some(Some(state)) =
                    farmland_cover_runtime::cover_edit(&next_block_scene, (x, below_y, z))
            {
                covered.insert((x, below_y, z), state);
            }
        }
        let covered: Vec<_> = covered.into_iter().collect();
        if let Some(converted) = next_block_scene.apply_block_states(&covered)? {
            edit.additional_changed.push(converted.changed);
            edit.additional_changed.extend(converted.additional_changed);
            edit.dirty_chunks.extend(converted.dirty_chunks);
            edit.dirty_chunks.sort_unstable();
            edit.dirty_chunks.dedup();
        }
        let changed_for_neighbors: Vec<_> = std::iter::once(edit.changed)
            .chain(edit.additional_changed.iter().copied())
            .collect();
        let support_sapling_drops =
            saplings_losing_support(&self.block_scene, &next_block_scene, &changed_for_neighbors)?;
        if !support_sapling_drops.is_empty() {
            let updates = support_sapling_drops
                .iter()
                .map(|&(position, _)| {
                    let mut air = next_block_scene
                        .block(position.0, position.1, position.2)?
                        .ok_or("sapling became unloaded")?;
                    air.id = 0;
                    air.metadata = 0;
                    Ok((position, air))
                })
                .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
            if let Some(removed) = next_block_scene.apply_block_states(&updates)? {
                edit.additional_changed.push(removed.changed);
                edit.additional_changed.extend(removed.additional_changed);
                edit.dirty_chunks.extend(removed.dirty_chunks);
                edit.dirty_chunks.sort_unstable();
                edit.dirty_chunks.dedup();
            }
        }
        let support_crop_drops =
            crops_losing_support(&self.block_scene, &next_block_scene, &changed_for_neighbors)?;
        if !support_crop_drops.is_empty() {
            let updates = support_crop_drops
                .iter()
                .map(|&(position, _)| {
                    let mut air = next_block_scene
                        .block(position.0, position.1, position.2)?
                        .ok_or("crop became unloaded")?;
                    air.id = 0;
                    air.metadata = 0;
                    Ok((position, air))
                })
                .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
            if let Some(removed) = next_block_scene.apply_block_states(&updates)? {
                edit.additional_changed.push(removed.changed);
                edit.additional_changed.extend(removed.additional_changed);
                edit.dirty_chunks.extend(removed.dirty_chunks);
                edit.dirty_chunks.sort_unstable();
                edit.dirty_chunks.dedup();
            }
        }
        let unsupported_torches = next_block_scene.torches_losing_support(
            &self.block_scene,
            &changed_for_neighbors,
            &supported,
        )?;
        let mut support_torch_drops = Vec::new();
        if !unsupported_torches.is_empty() {
            let torch_updates: Vec<_> = unsupported_torches
                .iter()
                .map(|&position @ (x, y, z)| {
                    let mut air = next_block_scene
                        .block(x, y, z)?
                        .ok_or("torch candidate became unloaded")?;
                    air.id = 0;
                    air.metadata = 0;
                    Ok((position, air))
                })
                .collect::<Result<_, Box<dyn std::error::Error>>>()?;
            if let Some(torch_edit) = next_block_scene.apply_block_states(&torch_updates)? {
                edit.additional_changed.push(torch_edit.changed);
                edit.additional_changed
                    .extend(torch_edit.additional_changed);
                edit.dirty_chunks.extend(torch_edit.dirty_chunks);
                edit.dirty_chunks.sort_unstable();
                edit.dirty_chunks.dedup();
                support_torch_drops = unsupported_torches;
            }
        }
        let (x, y, z) = edit.changed;
        let before_changed = self.block_scene.block(x, y, z)?;
        let mut relight_dirty_chunks = Vec::new();
        let mut relight_updates = Vec::new();
        let relight_start = trace.then(Instant::now);
        for &changed in std::iter::once(&edit.changed).chain(&edit.additional_changed) {
            if leaf_metadata_changes.contains(&changed) {
                continue;
            }
            let relight = next_block_scene.relight(
                changed,
                beta_core::block::MAX_RELIGHT_CELLS,
                |id, _metadata| {
                    let emission = beta_core::light::emission_level(id);
                    (beta_core::light::opacity_level(id), emission)
                },
            )?;
            relight_dirty_chunks.extend(relight.dirty_chunks);
            relight_updates.extend(relight.light_updates);
        }
        let relight_ms = relight_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        let mut dirty_chunks = dirty_chunk_union(&edit.dirty_chunks, &relight_dirty_chunks);
        let mut next_scene_chunks = self.scene_chunks.clone();
        let changed_cells: Vec<_> = std::iter::once(edit.changed)
            .chain(edit.additional_changed.iter().copied())
            .collect();
        sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &changed_cells)?;
        for &((lx_world, ly, lz_world), block_light, sky_light) in &relight_updates {
            let (cx, lx) = split_block_coord(lx_world);
            let (cz, lz) = split_block_coord(lz_world);
            let target = next_scene_chunks
                .iter_mut()
                .find(|candidate| candidate.x == cx && candidate.z == cz)
                .ok_or("relit cell is not in the disposable scene")?;
            let mut state = target.data.get(lx, ly as u8, lz)?;
            state.block_light = block_light;
            state.sky_light = sky_light;
            target.data.set(lx, ly as u8, lz, state)?;
        }
        let mut next_fluid_runtime = self.fluid_runtime.clone();
        let mut fluid_seed_event_count = 0;
        let seed_action = captured_seed_action_for_edit(
            &self.block_scene,
            &next_block_scene,
            breaking,
            hit.id,
            &edit,
        )
        .map(fluid_seed_action);
        let seed = if let Some(action) = seed_action {
            let seed_input = self.fluid_seed_cells(action)?;
            Some(next_fluid_runtime.apply_captured_seed(seed_input, action)?)
        } else if let Some(water) =
            captured_horizontal_water_edit(&self.block_scene, &next_block_scene, breaking, &edit)
        {
            let support = (water.0, water.1 - 1, water.2);
            let cells = [edit.changed, water, support]
                .into_iter()
                .map(|position @ (x, y, z)| {
                    let cell = match self.block_scene.block(x, y, z) {
                        Ok(Some(block)) => FluidCell::Loaded(FluidBlock {
                            id: block.id,
                            metadata: block.metadata,
                        }),
                        _ => FluidCell::Unloaded,
                    };
                    (position, cell)
                })
                .collect();
            Some(next_fluid_runtime.edit_horizontal_solid_and_notify(
                cells,
                edit.changed,
                water,
                !breaking,
            )?)
        } else {
            None
        };
        if let Some(seed) = seed {
            fluid_seed_event_count = seed.events.len();
            if !seed.events.is_empty() {
                log_debug!("viewer.fluid", "seed transcript: {:?}", seed.events);
            }
            let mut updates = Vec::new();
            for (position @ (sx, sy, sz), after) in &seed.cells {
                let FluidCell::Loaded(after) = after else {
                    continue;
                };
                let current = next_block_scene
                    .block(*sx, *sy, *sz)?
                    .ok_or("captured fluid edit targeted an unloaded cell")?;
                if (current.id, current.metadata) != (after.id, after.metadata) {
                    let mut state = current;
                    state.id = after.id;
                    state.metadata = after.metadata;
                    updates.push((*position, state));
                }
            }
            if let Some(seed_edit) = next_block_scene.apply_block_states(&updates)? {
                let seed_changed: Vec<_> = std::iter::once(seed_edit.changed)
                    .chain(seed_edit.additional_changed.iter().copied())
                    .collect();
                sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &seed_changed)?;
                let mut seed_relight_dirty = Vec::new();
                for &changed in &seed_changed {
                    let relight = next_block_scene.relight(
                        changed,
                        beta_core::block::MAX_RELIGHT_CELLS,
                        |id, _metadata| {
                            (
                                beta_core::light::opacity_level(id),
                                beta_core::light::emission_level(id),
                            )
                        },
                    )?;
                    seed_relight_dirty.extend(relight.dirty_chunks);
                    for &((wx, wy, wz), block_light, sky_light) in &relight.light_updates {
                        let (cx, lx) = split_block_coord(wx);
                        let (cz, lz) = split_block_coord(wz);
                        let target = next_scene_chunks
                            .iter_mut()
                            .find(|candidate| candidate.x == cx && candidate.z == cz)
                            .ok_or("fluid relight targeted a chunk outside the loaded scene")?;
                        let mut state = target.data.get(lx, wy as u8, lz)?;
                        state.block_light = block_light;
                        state.sky_light = sky_light;
                        target.data.set(lx, wy as u8, lz, state)?;
                    }
                }
                dirty_chunks.extend(seed_edit.dirty_chunks);
                dirty_chunks.extend(seed_relight_dirty);
                dirty_chunks.sort_unstable();
                dirty_chunks.dedup();
                // Relighting may alter the just-edited cells as well as their
                // neighbors; mirror candidate light values before meshing.
                sync_edited_blocks(&next_block_scene, &mut next_scene_chunks, &seed_changed)?;
            }
        }
        let rebuild_start = trace.then(Instant::now);
        self.rebuild_dirty_chunks(&dirty_chunks, next_block_scene, next_scene_chunks)?;
        let rebuild_ms = rebuild_start.map(|start| start.elapsed().as_secs_f64() * 1_000.0);
        // Schedule sand/gravel neighbour callbacks for the published edit
        // (itself plus the block above each changed cell) on the unified
        // TickQueue. Failures are logged inside; the edit stays applied.
        let mut sand_changed = vec![edit.changed];
        sand_changed.extend(edit.additional_changed.iter().copied());
        self.schedule_sand_after_edit(&sand_changed);
        // REDSTONE-001-A03: the published primary edit notifies the
        // separate redstone runtime once, the way `lm.a` calls `fd.i`
        // for the cell the player changed, so circuits react to player
        // edits — wooden-door power is re-asserted at the next
        // neighbour change, wires lose support, torches re-evaluate.
        // Side-effect cells of the same action (leaf marks, farmland
        // cover, sapling/crop drops) do not notify: bounded viewer
        // limitation. A failed notify never rolls the edit back.
        let notify_id = self
            .block_scene
            .block(edit.changed.0, edit.changed.1, edit.changed.2)?
            .ok_or("edited cell is no longer loaded")?
            .id;
        match self.redstone_runtime.notify_neighbors(
            &self.block_scene,
            edit.changed,
            notify_id,
            Some(self.controller.state.bbox),
        ) {
            Ok(outcome) => {
                if let Err(error) = self.publish_redstone_outcome(outcome) {
                    log_warn!(
                        "viewer.redstone",
                        "redstone publish after edit notify failed: {error}"
                    );
                }
            }
            Err(error) => {
                log_warn!(
                    "viewer.redstone",
                    "redstone notify after edit failed: {error}"
                );
            }
        }
        if let Some(replacement) = hoe {
            self.inventory
                .set_slot(usize::from(self.inventory.selected_hotbar()), replacement)?;
        }
        if let Some(replacement) = planting {
            self.inventory
                .set_slot(usize::from(self.inventory.selected_hotbar()), replacement)?;
        }
        if let Some((_, _, replacement)) = sapling {
            self.inventory
                .set_slot(usize::from(self.inventory.selected_hotbar()), replacement)?;
        }
        if placement.is_some() || torch {
            placement_runtime::consume_selected(&mut self.inventory);
        }
        if breaking {
            self.spawn_supported_drop(hit);
            block_wear_runtime::wear_selected_tool(&mut self.inventory, hit.id.into());
        }
        for (x, y, z) in support_torch_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x,
                    y,
                    z,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(x) + 0.5,
                        f64::from(y) + 0.5,
                        f64::from(z) + 0.5,
                    ),
                    kind: beta_core::block::BlockHitKind::Torch,
                    id: 50,
                    metadata: 0,
                },
                None,
            );
        }
        for ((x, y, z), metadata) in support_sapling_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x,
                    y,
                    z,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(x) + 0.5,
                        f64::from(y) + 0.5,
                        f64::from(z) + 0.5,
                    ),
                    kind: beta_core::block::BlockHitKind::Sapling,
                    id: 6,
                    metadata,
                },
                None,
            );
        }
        for ((x, y, z), metadata) in support_crop_drops {
            self.spawn_supported_drop_with_tool(
                BlockHit {
                    x,
                    y,
                    z,
                    face: 0,
                    position: beta_core::geometry::Vec3::new(
                        f64::from(x) + 0.5,
                        f64::from(y) + 0.5,
                        f64::from(z) + 0.5,
                    ),
                    kind: beta_core::block::BlockHitKind::Wheat,
                    id: 59,
                    metadata,
                },
                None,
            );
        }
        self.fluid_runtime = next_fluid_runtime;
        self.aimed_hit = None;
        if let (Some(start), Some(relight_ms), Some(rebuild_ms)) =
            (edit_start, relight_ms, rebuild_ms)
        {
            log_debug!(
                "viewer.edit",
                "timing op={} block={} total_ms={:.3} relight_ms={relight_ms:.3} rebuild_ms={rebuild_ms:.3} light_updates={} dirty_chunks={}",
                if breaking { "break" } else { "place" },
                hit.id,
                start.elapsed().as_secs_f64() * 1_000.0,
                relight_updates.len(),
                dirty_chunks.len()
            );
        }
        if std::env::var_os("BETA_TRACE_LIGHT_EDITS").is_some() {
            let after_changed = self.block_scene.block(x, y, z)?;
            let mesh_vertices =
                section_mesh_vertex_count_for_chunks(&self.section_meshes, &dirty_chunks);
            log_trace!(
                "viewer.light",
                "op={} hit={}/{}/face{} changed=({x},{y},{z}) before={before_changed:?} after={after_changed:?} relight_updates={} dirty={dirty_chunks:?} rebuilt_vertices={mesh_vertices}",
                if breaking { "break" } else { "place" },
                hit.id,
                hit.metadata,
                hit.face,
                relight_updates.len(),
            );
            for offset in -2_i32..=1 {
                let sample_y = y + offset;
                if !(0..128).contains(&sample_y) {
                    continue;
                }
                let core = self.block_scene.block(x, sample_y, z)?;
                let (cx, lx) = split_block_coord(x);
                let (cz, lz) = split_block_coord(z);
                let view = self
                    .scene_chunks
                    .iter()
                    .find(|chunk| chunk.x == cx && chunk.z == cz)
                    .map(|chunk| chunk.data.get(lx, sample_y as u8, lz))
                    .transpose()?;
                log_trace!(
                    "viewer.light",
                    "cell=({x},{sample_y},{z}) core={core:?} view={view:?}"
                );
            }
            // Face shading reads the cell adjacent to each visible face, not
            // necessarily the edited column. Capture that neighborhood too.
            for sample_y in y.saturating_sub(1)..=y.saturating_add(1).min(127) {
                if !(0..128).contains(&sample_y) {
                    continue;
                }
                for dx in -1_i32..=1 {
                    for dz in -1_i32..=1 {
                        let (Some(sx), Some(sz)) = (x.checked_add(dx), z.checked_add(dz)) else {
                            continue;
                        };
                        let core = self.block_scene.block(sx, sample_y, sz)?;
                        let (cx, lx) = split_block_coord(sx);
                        let (cz, lz) = split_block_coord(sz);
                        let view = self
                            .scene_chunks
                            .iter()
                            .find(|chunk| chunk.x == cx && chunk.z == cz)
                            .map(|chunk| chunk.data.get(lx, sample_y as u8, lz))
                            .transpose()?;
                        log_trace!(
                            "viewer.light",
                            "neighbor=({sx},{sample_y},{sz}) core={core:?} view={view:?}"
                        );
                    }
                }
            }
        }
        self.target_status = format!(
            "{} block at ({x},{y},{z}); rebuilt {} dirty chunks; fluid events {}",
            if breaking { "broke" } else { "placed" },
            dirty_chunks.len(),
            fluid_seed_event_count
        );
        Ok(edit)
    }
}

#[cfg(test)]
mod tests {
    use beta_core::block::{BlockScene, BlockSceneBounds, BlockSceneChunk};
    use beta_core::chunk::{BlockData, ChunkData};

    fn block_scene_with(states: &[(i32, i32, i32, u8)]) -> BlockScene {
        let mut data = ChunkData::new();
        for &(x, y, z, id) in states {
            data.set(
                x as u8,
                y as u8,
                z as u8,
                BlockData {
                    id,
                    ..BlockData::default()
                },
            )
            .unwrap();
        }
        BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap()
    }

    #[test]
    fn ore_blocks_place_on_all_native_supported_faces() {
        let offsets = [
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
            (-1, 0, 0),
            (1, 0, 0),
        ];
        for id in [14, 15] {
            for (face, &(dx, dy, dz)) in offsets.iter().enumerate() {
                let mut scene = block_scene_with(&[(8, 64, 8, 1)]);
                let hit = beta_core::block::BlockHit {
                    x: 8,
                    y: 64,
                    z: 8,
                    face: face as u8,
                    position: beta_core::geometry::Vec3::new(8.5, 64.5, 8.5),
                    kind: beta_core::block::BlockHitKind::FullCube,
                    id: 1,
                    metadata: 0,
                };
                scene
                    .place_block(hit, id, 0, &|id, meta| {
                        matches!(id, 1 | 14 | 15) && meta == 0
                    })
                    .unwrap();
                let placed = scene.block(8 + dx, 64 + dy, 8 + dz).unwrap().unwrap();
                assert_eq!((placed.id, placed.metadata), (id, 0));
            }
        }
    }
}
