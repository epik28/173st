use crate::chat::ChatHud;
use crate::*;
impl App {
    pub(crate) fn frame(&mut self) {
        let window = self.window.clone();
        // One pinned `kv.A` value drives the HUD and every container screen.
        let gui_scale_setting = self.gui_scale_setting;
        self.update_aimed_target();
        let now = Instant::now();
        let dt = now.duration_since(self.last);
        self.last = now;
        if self.focused {
            let controls = controls_for_health(
                controls_for_inventory(
                    self.controls,
                    self.inventory_screen.is_open()
                        || self.crafting_table.is_open()
                        || self.furnace_screen.is_open()
                        || self.chest_screen.is_open()
                        || self.dispenser_screen.is_open(),
                ),
                i32::from(self.saved_health),
            );
            self.controller.accumulate(dt);
            self.fluid_runtime.accumulate(dt);
            while self.fluid_runtime.ticks_due() > 0 {
                if let Err(error) = self.tick_fluid() {
                    log_warn!(
                        "viewer.fluid",
                        "tick paused after unsupported bounded transition: {error}"
                    );
                    self.fluid_runtime.clear_clock();
                    break;
                }
            }
            // REDSTONE-001-A03 frame order: the untouched fluid steps
            // above, then this separate 50 ms redstone pump (own queue
            // and world time), then the unified grass/random
            // `tick_world` inside the controller loop below. The three
            // queues stay separate by design.
            self.redstone_runtime.accumulate(dt);
            while self.redstone_runtime.ticks_due() > 0 {
                if let Err(error) = self.tick_redstone() {
                    log_warn!("viewer.redstone", "redstone tick paused: {error}");
                    self.redstone_runtime.clear_clock();
                    break;
                }
            }
            let furnace_position = self.furnace_screen.position();
            let player_position = self.controller.state.position;
            let block_scene = &self.block_scene;
            self.furnace_runtime.advance(dt, |position| {
                furnace_should_tick(
                    position,
                    furnace_position,
                    player_position,
                    block_scene
                        .block(position[0], position[1], position[2])
                        .ok()
                        .flatten(),
                )
            });
            while self.controller.ticks_due() > 0 {
                self.entity_ticks = self.entity_ticks.wrapping_add(1);
                // Native `uq.a()` per tick: chat lines age, input blinks.
                chat::with_hud(ChatHud::tick);
                self.tick_weather();
                self.tick_dropped_items();
                self.tick_mobs();
                // World-tick order in this 20 Hz loop: the untouched fluid
                // steps above, then the separate redstone pump (its own
                // 50 ms clock, REDSTONE-001-A03), then this unified tick —
                // scheduled pump first, random pass second.
                if let Err(error) = self.tick_world() {
                    log_warn!("viewer.ticks", "world tick paused: {error}");
                }
                if self.mining_held
                    && self.captured
                    && !self.inventory_screen.is_open()
                    && !self.crafting_table.is_open()
                    && !self.furnace_screen.is_open()
                    && !self.chest_screen.is_open()
                    && !self.dispenser_screen.is_open()
                {
                    self.update_aimed_target();
                    if let Some(hit) = self.aimed_hit
                        && let Some(increment) = self.mining_increment(hit)
                    {
                        if self.mining.tick((hit.x, hit.y, hit.z), increment)
                            && let Err(error) = self.interact(true)
                        {
                            self.target_status = format!("action rejected: {error}");
                        }
                    } else {
                        self.mining.reset();
                    }
                }
                let mut fire_wet = None;
                if !self.controller.debug_flight
                    && let Ok(cells) = self
                        .scene
                        .water_cells_in(self.controller.state.bbox.expanded(1.0, 1.0, 1.0))
                    && let Ok(wet) =
                        beta_core::motion::water_contact(&self.controller.state, &cells)
                    && let Some(lava) =
                        fire_runtime::lava_contact(&self.controller.state, |x, y, z| {
                            self.block_scene.block(x, y, z).ok().flatten()
                        })
                {
                    fire_wet = Some(wet);
                    let fire = beta_core::fire_tick::tick(self.fire, wet, lava, false, false);
                    self.fire = fire.fire;
                    for damage in fire.damage.into_iter().flatten() {
                        if let Some(health) = &mut self.fall_health
                            && health.apply_damage(i32::from(damage)).is_some()
                        {
                            self.saved_health = health.health.health.clamp(0, 20) as i16;
                        }
                    }
                }
                // Native living-entity tick checks solid eye samples before
                // drowning, sharing the same health-damage cooldown.
                if !self.controller.debug_flight
                    && self.saved_health > 0
                    && beta_viewer::suffocation_runtime::head_in_block(
                        &self.controller.state,
                        |x, y, z| self.block_scene.block(x, y, z).ok().flatten(),
                    ) == Some(true)
                    && let Some(health) = &mut self.fall_health
                    && health.apply_damage(1).is_some()
                {
                    self.saved_health = health.health.health.clamp(0, 20) as i16;
                }
                if !self.controller.debug_flight
                    && let Some(submerged) =
                        drowning_runtime::eyes_in_water(&self.controller.state, |x, y, z| {
                            self.block_scene.block(x, y, z).ok().flatten()
                        })
                {
                    let alive = self.saved_health > 0;
                    let result =
                        beta_core::drowning::tick_air(self.air, 300, alive, submerged, false);
                    self.air = result.air;
                    if result.damage > 0 {
                        self.fire = 0;
                    }
                    if result.damage > 0
                        && let Some(health) = &mut self.fall_health
                        && health.apply_damage(i32::from(result.damage)).is_some()
                    {
                        self.saved_health = health.health.health.clamp(0, 20) as i16;
                    }
                }
                if let Some(health) = &mut self.fall_health {
                    health.health.tick_counters();
                    if let Some(regen) = beta_core::peaceful_regen::peaceful_tick(
                        self.difficulty,
                        self.entity_ticks,
                        health.health.health,
                        health.health.hurt_timer,
                        health.health.max_hurt_timer,
                    ) {
                        health.health.health = regen.health;
                        health.health.hurt_timer = regen.hurt_timer;
                        self.saved_health = regen.health as i16;
                    }
                }
                if self.controller.debug_flight {
                    self.camera.position =
                        glam::Vec3::from_array(self.controller.flight_position());
                    let _ = self.camera.move_local(
                        u8::from(controls.forward) as f32 - u8::from(controls.backward) as f32,
                        u8::from(controls.right) as f32 - u8::from(controls.left) as f32,
                        u8::from(controls.jump) as f32 - u8::from(controls.sneak) as f32,
                        8.0,
                        0.05,
                    );
                    self.controller.flight_tick(self.camera.position.to_array());
                } else {
                    match self.controller.tick(&self.scene, controls) {
                        Ok(tick) => {
                            if let (Some(health), Some(distance)) =
                                (&mut self.fall_health, tick.dry_landing_distance)
                                && let Some(damage) =
                                    beta_core::fall_damage::landing_damage(distance)
                                && health.apply_damage(damage).is_some()
                            {
                                self.saved_health = health.health.health.clamp(0, 20) as i16;
                            }
                            if let Some(contacts) = beta_viewer::cactus_runtime::cactus_contacts(
                                &tick.current,
                                |x, y, z| self.block_scene.block(x, y, z).ok().flatten(),
                            ) && let Some(health) = &mut self.fall_health
                            {
                                for _ in 0..contacts {
                                    if health.apply_damage(1).is_some() {
                                        self.saved_health =
                                            health.health.health.clamp(0, 20) as i16;
                                    }
                                }
                            }
                            if let Some(wet) = fire_wet
                                && let Some(hazard) =
                                    fire_runtime::fire_contact(&tick.current, |x, y, z| {
                                        self.block_scene.block(x, y, z).ok().flatten()
                                    })
                            {
                                let (fire, damage) = beta_core::fire_tick::movement_contact(
                                    self.fire, hazard, wet, false,
                                );
                                self.fire = fire;
                                if let Some(damage) = damage
                                    && let Some(health) = &mut self.fall_health
                                    && health.apply_damage(i32::from(damage)).is_some()
                                {
                                    self.saved_health = health.health.health.clamp(0, 20) as i16;
                                }
                            }
                        }
                        Err(error) => {
                            eprintln!("beta-viewer motion query failed: {error}");
                            self.controller.clear_clock();
                            break;
                        }
                    }
                }
                // Contact uses the post-movement player box of this tick.
                self.tick_portal_contact();
                // Native `dc.C` keeps the previous `dc.B` for the portal-wash
                // interpolation; observe after every tick so a frame with
                // several ticks still sees each intermediate value. The
                // hotbar popup counter follows the selected slot.
                if let Err(error) = self
                    .portal_overlay
                    .observe(self.portal_runtime.time_in_portal())
                {
                    log_warn!("viewer.hud", "portal overlay time rejected: {error}");
                }
                self.hotbar_popup.tick(self.inventory.selected_hotbar());
            }
            if self.controller.debug_flight {
                let p = self.controller.interpolated_flight_position();
                self.camera.position = glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
            } else {
                let p = self.controller.interpolated_position();
                self.camera.position =
                    glam::Vec3::new(p[0] as f32, p[1] as f32 + 1.62, p[2] as f32);
                self.camera.yaw = -self.controller.state.yaw_degrees.to_radians();
            }
            // WORLD-STREAMING-001-A01: one call per frame; the window itself
            // short-circuits unless the player crossed a chunk boundary.
            if let Err(error) = self.stream_chunk_window() {
                log_warn!(
                    "viewer.streaming",
                    "chunk window recenter rejected: {error}"
                );
            }
        }
        let crack_vertices = if self.mining_held
            && !self.inventory_screen.is_open()
            && !self.crafting_table.is_open()
            && !self.furnace_screen.is_open()
            && !self.chest_screen.is_open()
            && !self.dispenser_screen.is_open()
        {
            self.aimed_hit
                .filter(|hit| hit.kind == beta_core::block::BlockHitKind::FullCube)
                .and_then(|hit| {
                    self.mining
                        .progress_at((hit.x, hit.y, hit.z))
                        .map(|progress| {
                            let brightness = std::array::from_fn(|face| {
                                let (dx, dy, dz) =
                                    beta_view::face_delta(face as u8).expect("valid face");
                                self.block_scene
                                    .block(hit.x + dx, hit.y + dy, hit.z + dz)
                                    .ok()
                                    .flatten()
                                    .and_then(|state| {
                                        sample_brightness(
                                            state.block_light,
                                            state.sky_light,
                                            self.sky_subtraction,
                                            0,
                                            self.light_dimension,
                                        )
                                        .ok()
                                    })
                                    .unwrap_or(1.0)
                            });
                            mining_overlay::vertices([hit.x, hit.y, hit.z], progress, brightness)
                        })
                })
        } else {
            None
        };
        let (dropped_vertices, dropped_sprite_vertices) = self.dropped_item_vertices();
        let (mob_vertex_data, mob_counts) = self.mob_vertices();
        let mob_vertex_count: u32 = mob_counts.iter().sum();
        let mob_fits = mob_vertex_data.len() <= mob_render::MAX_VIEWER_MOB_VERTICES;
        if !mob_fits {
            log_warn!(
                "viewer.mob",
                "mob vertex overflow: {} > {}",
                mob_vertex_data.len(),
                mob_render::MAX_VIEWER_MOB_VERTICES
            );
        }
        // Native `ji.a()V` runs once per rendered frame: tick every `aw`,
        // then upload its tile block (`aw.a(ji)V`). Both atlas copies rebuild
        // the whole mip chain of each animated tile so no level keeps a stale
        // frame; `aw.c` stays false: the viewer has no fancy-graphics setting.
        let animated = self.texture_animation.tick_frame(&mut self.atlas);
        let mut native_writes = Vec::new();
        let mut padded_writes = Vec::new();
        for tile in &animated {
            let (tile_x, tile_y) = (tile.x / NATIVE_TILE_SIZE, tile.y / NATIVE_TILE_SIZE);
            native_writes.extend(self.atlas_mips.update_tile(tile_x, tile_y, &tile.image));
            padded_writes.extend(self.terrain_atlas.update_tile(tile_x, tile_y, &tile.image));
        }
        let Some(g) = self.gpu.as_mut() else { return };
        for write in native_writes {
            upload_atlas_subregion(
                &g.queue,
                &g.terrain_texture,
                &self.atlas_mips.levels[write.level as usize],
                write,
            );
        }
        for write in padded_writes {
            upload_atlas_subregion(
                &g.queue,
                &g.padded_terrain_texture,
                &self.terrain_atlas.levels[write.level as usize],
                write,
            );
        }
        let dropped_buffer = (!dropped_vertices.is_empty()).then(|| {
            g.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("temporary dropped-item vertices"),
                    contents: bytemuck::cast_slice(&dropped_vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        let dropped_sprite_buffer = (!dropped_sprite_vertices.is_empty()).then(|| {
            g.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("temporary dropped-item sprite vertices"),
                    contents: bytemuck::cast_slice(&dropped_sprite_vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        if let Some(vertices) = &crack_vertices {
            g.queue
                .write_buffer(&g.crack_vertex, 0, bytemuck::cast_slice(vertices));
        }
        if mob_fits && mob_vertex_count > 0 {
            g.queue
                .write_buffer(&g.mob_vertex, 0, bytemuck::cast_slice(&mob_vertex_data));
        }
        let fluid_indices = match sort_fluid_quad_indices(
            &self.fluid_mesh.vertices,
            self.camera.position.to_array(),
        ) {
            Ok(indices) => indices,
            Err(error) => {
                eprintln!("beta-viewer fluid sort failed: {error}");
                Vec::new()
            }
        };
        if !fluid_indices.is_empty() {
            if let Some(upload_bytes) = fluid_frame_upload_bytes(fluid_indices.len()) {
                let contents = bytemuck::cast_slice(&fluid_indices);
                debug_assert_eq!(contents.len(), upload_bytes.indices);
                debug_assert_eq!(upload_bytes.vertex, 0);
                g.queue.write_buffer(&g.fluid_index, 0, contents);
            } else {
                eprintln!("beta-viewer fluid index upload size overflow");
            }
        }
        g.fluid_index_count = match u32::try_from(fluid_indices.len()) {
            Ok(count) => count,
            Err(_) => {
                eprintln!("beta-viewer fluid index count exceeds u32 draw range");
                0
            }
        };
        if let Ok(m) = self
            .camera
            .view_projection(g.config.width as f32 / g.config.height as f32)
        {
            g.queue.write_buffer(
                &g.camera_buffer,
                0,
                bytemuck::cast_slice(&m.to_cols_array()),
            )
        }
        let furnace_open = self.furnace_screen.is_open();
        let chest_open = self.chest_screen.is_open();
        let dispenser_open = self.dispenser_screen.is_open();
        let show_hud = !self.inventory_screen.is_open()
            && !self.crafting_table.is_open()
            && !furnace_open
            && !chest_open;
        // Native full-screen overlays: `uq.c` is updated once per rendered
        // frame (not per game tick) and only while the HUD is drawn. The
        // brightness input is a bounded approximation of `sn.a(F)F`: the
        // camera block's light sample with the accepted sky subtraction; eye
        // interpolation and the native minimum brightness are not claimed.
        //
        // PRESENT-009: the P4d vertices below are uploaded once and drawn at
        // their native positions (portal before the hotbar, popup in the hotbar
        // item loop, sleep tint after it). `partial` is the native
        // `renderPartialTicks`.
        let gui_scale =
            hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
        let logical_width = g.config.width.div_ceil(gui_scale) as f32;
        let logical_height = g.config.height.div_ceil(gui_scale) as f32;
        let partial = self.controller.interpolation() as f32;
        let mut p4d = hud_overlay::P4dFrame::new();
        if show_hud {
            let portal =
                p4d_portal_vertices(&self.portal_overlay, logical_width, logical_height, partial);
            if let Err(error) = p4d.push_portal(portal, logical_width, logical_height) {
                log_warn!("viewer.hud", "portal overlay rejected: {error}");
            }
            let popup_time = self.hotbar_popup.time();
            if popup_time > 0 {
                let slot = i32::from(self.inventory.selected_hotbar());
                match hud_overlay::item_name_popup(
                    popup_time,
                    partial,
                    g.config.width.div_ceil(gui_scale),
                    g.config.height.div_ceil(gui_scale),
                    slot,
                ) {
                    Ok(popup) => {
                        let (terrain, items) = popup_icon_vertices(
                            &popup,
                            &self.inventory,
                            g.config.width,
                            g.config.height,
                            gui_scale,
                        );
                        if let Err(error) = p4d.push_popup_terrain(terrain) {
                            log_warn!("viewer.hud", "popup terrain rejected: {error}");
                        }
                        if let Err(error) = p4d.push_popup_items(items) {
                            log_warn!("viewer.hud", "popup items rejected: {error}");
                        }
                    }
                    Err(error) => log_warn!("viewer.hud", "popup state rejected: {error}"),
                }
            }
            match hud_overlay::sleep_tint(self.sleep_timer) {
                Ok(tint) => {
                    if let Err(error) = p4d.push_sleep(&tint, logical_width, logical_height) {
                        log_warn!("viewer.hud", "sleep tint rejected: {error}");
                    }
                }
                Err(error) => log_warn!("viewer.hud", "sleep timer rejected: {error}"),
            }
            if !p4d.vertices().is_empty() {
                g.queue.write_buffer(&g.p4d_vertex, 0, p4d.upload());
            }
        }
        let pumpkin_blur_drawn = if show_hud {
            let position = self.camera.position;
            let brightness = self
                .block_scene
                .block(
                    position.x.floor() as i32,
                    position.y.floor() as i32,
                    position.z.floor() as i32,
                )
                .ok()
                .flatten()
                .and_then(|state| {
                    sample_brightness(
                        state.block_light,
                        state.sky_light,
                        self.sky_subtraction,
                        0,
                        self.light_dimension,
                    )
                    .ok()
                })
                .unwrap_or(1.0);
            self.vignette.tick(brightness);
            let mut vertices = overlay_clip_vertices(
                self.vignette.vertices(logical_width, logical_height),
                logical_width,
                logical_height,
            )
            .to_vec();
            let pumpkin =
                pumpkin_blur_visible(self.fall_health.as_ref().and_then(|armor| armor.slots[3]));
            if pumpkin {
                vertices.extend_from_slice(&overlay_clip_vertices(
                    hud_overlay::pumpkin_blur_vertices(logical_width, logical_height),
                    logical_width,
                    logical_height,
                ));
            }
            g.queue
                .write_buffer(&g.overlay_vertex, 0, bytemuck::cast_slice(&vertices));
            pumpkin
        } else {
            false
        };
        let heart_animation = self.fall_health.as_ref().map_or(
            hud::HeartAnimation {
                tick: self.hud_tick,
                health: i32::from(self.saved_health),
                previous_health: i32::from(self.saved_health),
                hurt_timer: 0,
            },
            |state| hud::HeartAnimation {
                tick: self.hud_tick,
                health: state.health.health,
                previous_health: state.health.previous_health,
                hurt_timer: state.health.hurt_timer,
            },
        );
        let (hud_gui, mut hud_icons) = hud::native_vertices_with_heart_animation(
            g.config.width,
            g.config.height,
            hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
            self.inventory.selected_hotbar(),
            heart_animation,
        );
        let submerged = !self.controller.debug_flight
            && drowning_runtime::eyes_in_water(&self.controller.state, |x, y, z| {
                self.block_scene.block(x, y, z).ok().flatten()
            })
            .unwrap_or(false);
        hud_icons.extend(hud::air_bubble_vertices(
            g.config.width,
            g.config.height,
            hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
            self.air,
            submerged,
        ));
        if let Some(armor) = self.fall_health.as_ref()
            && let Some(score) = beta_core::armor_equipment::armor_score(&armor.slots)
        {
            hud_icons.extend(beta_viewer::armor_hud::armor_vertices(
                g.config.width,
                g.config.height,
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
                i32::from(score),
            ));
        }
        let hud_icon_count = hud_icons.len() as u32;
        g.queue
            .write_buffer(&g.hud_gui_vertex, 0, bytemuck::cast_slice(&hud_gui));
        g.queue
            .write_buffer(&g.hud_icons_vertex, 0, bytemuck::cast_slice(&hud_icons));
        let table_open = self.crafting_table.is_open();
        let inventory_open = self.inventory_screen.is_open()
            || table_open
            || furnace_open
            || chest_open
            || dispenser_open;
        let cursor_stack = if table_open {
            self.crafting_table.cursor_stack()
        } else if furnace_open {
            self.furnace_screen.cursor_stack()
        } else if chest_open {
            self.chest_screen.cursor_stack()
        } else if dispenser_open {
            self.dispenser_screen.cursor_stack()
        } else {
            self.inventory_screen.cursor_stack()
        };
        let (craft_cubes, craft_terrain, craft_items, craft_counts) = if table_open {
            let scale =
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
            let layout =
                crafting_table_screen::native_layout(g.config.width, g.config.height, scale);
            let stacks = self
                .crafting_table
                .grid_stacks()
                .into_iter()
                .enumerate()
                .filter_map(|(index, stack)| stack.map(|stack| (layout.grid[index], stack)))
                .chain(
                    self.crafting_table
                        .result_stack()
                        .map(|stack| (layout.result, stack)),
                );
            inventory_screen::stack_vertices(stacks, g.config.width, g.config.height, scale)
        } else if self.inventory_screen.is_open() {
            inventory_screen::crafting_vertices(
                &self.inventory_screen,
                g.config.width,
                g.config.height,
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
            )
        } else {
            (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                inventory_screen::CountVertices {
                    shadow: Vec::new(),
                    foreground: Vec::new(),
                },
            )
        };
        let furnace_state = self
            .furnace_screen
            .position()
            .and_then(|position| self.furnace_runtime.state(position));
        let (furnace_cubes, furnace_terrain, furnace_items, furnace_counts) =
            if furnace_open && let Some(state) = furnace_state {
                let scale =
                    hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
                let items = furnace_screen::item_vertices(
                    state,
                    &self.inventory,
                    g.config.width,
                    g.config.height,
                    scale,
                );
                if items.unsupported_furnace > 0 {
                    log_warn!(
                        "viewer.furnace",
                        "{} native-only furnace stack(s) stay undrawn",
                        items.unsupported_furnace
                    );
                }
                (items.cubes, items.terrain, items.items, items.counts)
            } else {
                (
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    inventory_screen::CountVertices {
                        shadow: Vec::new(),
                        foreground: Vec::new(),
                    },
                )
            };
        let (chest_cubes, chest_terrain, chest_items, chest_counts) =
            if chest_open && let Some(view) = self.chest_screen.view() {
                let scale =
                    hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
                let items = chest_screen::item_vertices(
                    view,
                    &self.inventory,
                    g.config.width,
                    g.config.height,
                    scale,
                );
                if items.unsupported_chest > 0 {
                    log_warn!(
                        "viewer.chest",
                        "{} unsupported chest stack(s) stay undrawn",
                        items.unsupported_chest
                    );
                }
                (items.cubes, items.terrain, items.items, items.counts)
            } else {
                (
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    inventory_screen::CountVertices {
                        shadow: Vec::new(),
                        foreground: Vec::new(),
                    },
                )
            };
        let mut inventory_panel_count = 0_u32;
        let mut dispenser_counts = inventory_screen::CountVertices {
            shadow: Vec::new(),
            foreground: Vec::new(),
        };
        let (inventory_cube_count, inventory_terrain_count, inventory_icon_count) = if chest_open {
            let scale =
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
            let gui = chest_screen::gui_vertices(g.config.width, g.config.height, scale);
            g.queue
                .write_buffer(&g.inventory_vertex, 0, bytemuck::cast_slice(&gui.panel));
            inventory_panel_count = gui.panel.len() as u32;
            if !chest_cubes.is_empty() {
                g.queue.write_buffer(
                    &g.inventory_terrain_cubes_vertex,
                    0,
                    bytemuck::cast_slice(&chest_cubes),
                );
            }
            if !chest_terrain.is_empty() {
                g.queue.write_buffer(
                    &g.inventory_terrain_icons_vertex,
                    0,
                    bytemuck::cast_slice(&chest_terrain),
                );
            }
            if !chest_items.is_empty() {
                g.queue.write_buffer(
                    &g.inventory_icons_vertex,
                    0,
                    bytemuck::cast_slice(&chest_items),
                );
            }
            (
                chest_cubes.len() as u32,
                chest_terrain.len() as u32,
                chest_items.len() as u32,
            )
        } else if dispenser_open && let Some(view) = self.dispenser_screen.view() {
            let scale =
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
            let gui = dispenser_screen::gui_vertices(g.config.width, g.config.height, scale);
            g.queue
                .write_buffer(&g.inventory_vertex, 0, bytemuck::cast_slice(&gui.panel));
            inventory_panel_count = gui.panel.len() as u32;
            let items = dispenser_screen::item_vertices(
                view,
                &self.inventory,
                g.config.width,
                g.config.height,
                scale,
            );
            if items.unsupported > 0 {
                log_warn!(
                    "viewer.dispenser",
                    "{} unsupported dispenser stack(s) stay undrawn",
                    items.unsupported
                );
            }
            if !items.cubes.is_empty() {
                g.queue.write_buffer(
                    &g.inventory_terrain_cubes_vertex,
                    0,
                    bytemuck::cast_slice(&items.cubes),
                );
            }
            if !items.terrain.is_empty() {
                g.queue.write_buffer(
                    &g.inventory_terrain_icons_vertex,
                    0,
                    bytemuck::cast_slice(&items.terrain),
                );
            }
            if !items.items.is_empty() {
                g.queue.write_buffer(
                    &g.inventory_icons_vertex,
                    0,
                    bytemuck::cast_slice(&items.items),
                );
            }
            dispenser_counts = items.counts;
            (
                items.cubes.len() as u32,
                items.terrain.len() as u32,
                items.items.len() as u32,
            )
        } else if inventory_open {
            match inventory_screen::native_vertices(
                &self.inventory,
                g.config.width,
                g.config.height,
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
            ) {
                Ok(mut vertices) => {
                    vertices.terrain_cubes.extend(craft_cubes);
                    vertices.terrain_items.extend(craft_terrain);
                    vertices.items.extend(craft_items);
                    vertices.terrain_cubes.extend(furnace_cubes);
                    vertices.terrain_items.extend(furnace_terrain);
                    vertices.items.extend(furnace_items);
                    if furnace_open && let Some(state) = furnace_state {
                        let gui = furnace_screen::gui_vertices(
                            state,
                            g.config.width,
                            g.config.height,
                            hud::gui_scale_with_setting(
                                g.config.width,
                                g.config.height,
                                gui_scale_setting,
                            ),
                        );
                        vertices.panel = gui.panel;
                        vertices.panel.extend(gui.indicators);
                    }
                    inventory_panel_count = vertices.panel.len() as u32;
                    if !table_open
                        && !furnace_open
                        && let Some(armor) = self.fall_health.as_ref()
                    {
                        let scale = hud::gui_scale_with_setting(
                            g.config.width,
                            g.config.height,
                            gui_scale_setting,
                        );
                        let layout =
                            inventory_screen::armor_layout(g.config.width, g.config.height, scale);
                        let stacks =
                            armor
                                .slots
                                .iter()
                                .rev()
                                .enumerate()
                                .filter_map(|(row, piece)| {
                                    let stack = inventory_screen::armor_piece_stack((*piece)?)?;
                                    Some((layout[row], stack))
                                });
                        let (cubes, terrain, items, _) = inventory_screen::stack_vertices(
                            stacks,
                            g.config.width,
                            g.config.height,
                            scale,
                        );
                        vertices.terrain_cubes.extend(cubes);
                        vertices.terrain_items.extend(terrain);
                        vertices.items.extend(items);
                    }
                    g.queue.write_buffer(
                        &g.inventory_vertex,
                        0,
                        bytemuck::cast_slice(&vertices.panel),
                    );
                    if !vertices.terrain_cubes.is_empty() {
                        g.queue.write_buffer(
                            &g.inventory_terrain_cubes_vertex,
                            0,
                            bytemuck::cast_slice(&vertices.terrain_cubes),
                        );
                    }
                    if !vertices.items.is_empty() {
                        g.queue.write_buffer(
                            &g.inventory_icons_vertex,
                            0,
                            bytemuck::cast_slice(&vertices.items),
                        );
                    }
                    if !vertices.terrain_items.is_empty() {
                        g.queue.write_buffer(
                            &g.inventory_terrain_icons_vertex,
                            0,
                            bytemuck::cast_slice(&vertices.terrain_items),
                        );
                    }
                    (
                        vertices.terrain_cubes.len() as u32,
                        vertices.terrain_items.len() as u32,
                        vertices.items.len() as u32,
                    )
                }
                Err(error) => {
                    eprintln!("beta-viewer inventory render rejected: {error}");
                    (0, 0, 0)
                }
            }
        } else {
            (0, 0, 0)
        };
        let (hotbar_cube_count, hotbar_terrain_count, hotbar_items_count) = if show_hud {
            let (terrain, items) = inventory_screen::hotbar_vertices(
                &self.inventory,
                g.config.width,
                g.config.height,
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
            );
            if !terrain.is_empty() {
                g.queue
                    .write_buffer(&g.hotbar_terrain_vertex, 0, bytemuck::cast_slice(&terrain));
            }
            if !items.is_empty() {
                g.queue
                    .write_buffer(&g.hotbar_items_vertex, 0, bytemuck::cast_slice(&items));
            }
            let cubes = inventory_screen::hotbar_cube_vertices(
                &self.inventory,
                g.config.width,
                g.config.height,
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
            );
            if !cubes.is_empty() {
                g.queue.write_buffer(
                    &g.hotbar_terrain_cubes_vertex,
                    0,
                    bytemuck::cast_slice(&cubes),
                );
            }
            (cubes.len() as u32, terrain.len() as u32, items.len() as u32)
        } else {
            (0, 0, 0)
        };
        let (cursor_cube_count, cursor_terrain_count, cursor_items_count, cursor_counts) =
            if inventory_open {
                if let Some(mouse) = self.cursor_position {
                    let layout = inventory_screen::native_layout(
                        g.config.width,
                        g.config.height,
                        hud::gui_scale_with_setting(
                            g.config.width,
                            g.config.height,
                            gui_scale_setting,
                        ),
                    );
                    let (terrain, items, counts) = if chest_open {
                        chest_screen::cursor_vertices(
                            self.chest_screen.view(),
                            g.config.width,
                            g.config.height,
                            hud::gui_scale_with_setting(
                                g.config.width,
                                g.config.height,
                                gui_scale_setting,
                            ),
                            mouse,
                        )
                    } else if dispenser_open {
                        dispenser_screen::cursor_vertices(
                            self.dispenser_screen.view(),
                            g.config.width,
                            g.config.height,
                            hud::gui_scale_with_setting(
                                g.config.width,
                                g.config.height,
                                gui_scale_setting,
                            ),
                            mouse,
                        )
                    } else {
                        inventory_screen::cursor_vertices(
                            cursor_stack,
                            g.config.width,
                            g.config.height,
                            hud::gui_scale_with_setting(
                                g.config.width,
                                g.config.height,
                                gui_scale_setting,
                            ),
                            mouse,
                            (layout.panel.x, layout.panel.y),
                        )
                    };
                    if !terrain.is_empty() {
                        g.queue.write_buffer(
                            &g.cursor_terrain_vertex,
                            0,
                            bytemuck::cast_slice(&terrain),
                        );
                    }
                    if !items.is_empty() {
                        g.queue.write_buffer(
                            &g.cursor_items_vertex,
                            0,
                            bytemuck::cast_slice(&items),
                        );
                    }
                    let cubes = inventory_screen::cursor_cube_vertices(
                        cursor_stack,
                        g.config.width,
                        g.config.height,
                        hud::gui_scale_with_setting(
                            g.config.width,
                            g.config.height,
                            gui_scale_setting,
                        ),
                        mouse,
                    );
                    if !cubes.is_empty() {
                        g.queue.write_buffer(
                            &g.cursor_terrain_cubes_vertex,
                            0,
                            bytemuck::cast_slice(&cubes),
                        );
                    }
                    (
                        cubes.len() as u32,
                        terrain.len() as u32,
                        items.len() as u32,
                        counts,
                    )
                } else {
                    (
                        0,
                        0,
                        0,
                        inventory_screen::CountVertices {
                            shadow: Vec::new(),
                            foreground: Vec::new(),
                        },
                    )
                }
            } else {
                (
                    0,
                    0,
                    0,
                    inventory_screen::CountVertices {
                        shadow: Vec::new(),
                        foreground: Vec::new(),
                    },
                )
            };
        let mut durability = if chest_open {
            self.chest_screen.view().map_or_else(Vec::new, |view| {
                chest_screen::durability_vertices(
                    view,
                    &self.inventory,
                    g.config.width,
                    g.config.height,
                    hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
                )
            })
        } else if dispenser_open {
            self.dispenser_screen.view().map_or_else(Vec::new, |view| {
                dispenser_screen::durability_vertices(
                    view,
                    &self.inventory,
                    g.config.width,
                    g.config.height,
                    hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
                )
            })
        } else if inventory_open || show_hud {
            inventory_screen::durability_vertices(
                &self.inventory,
                g.config.width,
                g.config.height,
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
                !inventory_open,
            )
        } else {
            Vec::new()
        };
        if self.inventory_screen.is_open()
            && let Some(armor) = self.fall_health.as_ref()
        {
            let scale =
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
            let layout = inventory_screen::armor_layout(g.config.width, g.config.height, scale);
            for (row, piece) in armor.slots.iter().rev().enumerate() {
                if let Some(piece) = piece
                    && let Some(stack) = inventory_screen::armor_piece_stack(*piece)
                {
                    inventory_screen::append_durability_vertices(
                        &mut durability,
                        stack,
                        layout[row].x,
                        layout[row].y,
                        scale,
                        (g.config.width, g.config.height),
                    );
                }
            }
        }
        if furnace_open && let Some(state) = furnace_state {
            let scale =
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
            let layout = furnace_screen::native_layout(g.config.width, g.config.height, scale);
            for slot in 0..furnace_screen::FURNACE_CONTAINER_SLOTS {
                if let Some(stack) = state.slot(slot).and_then(|stack| stack.to_item_stack()) {
                    inventory_screen::append_durability_vertices(
                        &mut durability,
                        stack,
                        layout.furnace[slot].x,
                        layout.furnace[slot].y,
                        scale,
                        (g.config.width, g.config.height),
                    );
                }
            }
        }
        let inventory_durability_count = durability.len() as u32;
        if inventory_open && let (Some(stack), Some(mouse)) = (cursor_stack, self.cursor_position) {
            let scale =
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
            let s = scale.max(1) as f32;
            inventory_screen::append_durability_vertices(
                &mut durability,
                stack,
                mouse.0 - 8.0 * s,
                mouse.1 - 8.0 * s,
                scale,
                (g.config.width, g.config.height),
            );
        }
        let durability_count = durability.len() as u32;
        assert!(durability.len() <= 64 * 3 * 6);
        if !durability.is_empty() {
            g.queue
                .write_buffer(&g.durability_vertex, 0, bytemuck::cast_slice(&durability));
        }
        let count_pass = if inventory_open || show_hud {
            let counts = if chest_open || dispenser_open {
                inventory_screen::CountVertices {
                    shadow: Vec::new(),
                    foreground: Vec::new(),
                }
            } else {
                inventory_screen::count_vertices(
                    &self.inventory,
                    g.config.width,
                    g.config.height,
                    hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting),
                    !inventory_open,
                )
            };
            if !counts.shadow.is_empty() {
                g.queue.write_buffer(
                    &g.count_shadow_vertex,
                    0,
                    bytemuck::cast_slice(&counts.shadow),
                );
            }
            if !counts.foreground.is_empty() {
                g.queue.write_buffer(
                    &g.count_foreground_vertex,
                    0,
                    bytemuck::cast_slice(&counts.foreground),
                );
            }
            let mut counts = counts;
            counts.shadow.extend(craft_counts.shadow);
            counts.foreground.extend(craft_counts.foreground);
            counts.shadow.extend(furnace_counts.shadow);
            counts.foreground.extend(furnace_counts.foreground);
            counts.shadow.extend(chest_counts.shadow);
            counts.foreground.extend(chest_counts.foreground);
            counts.shadow.extend(dispenser_counts.shadow);
            counts.foreground.extend(dispenser_counts.foreground);
            counts.shadow.extend(cursor_counts.shadow);
            counts.foreground.extend(cursor_counts.foreground);
            if !counts.shadow.is_empty() {
                g.queue.write_buffer(
                    &g.count_shadow_vertex,
                    0,
                    bytemuck::cast_slice(&counts.shadow),
                );
            }
            if !counts.foreground.is_empty() {
                g.queue.write_buffer(
                    &g.count_foreground_vertex,
                    0,
                    bytemuck::cast_slice(&counts.foreground),
                );
            }
            (counts.shadow.len() as u32, counts.foreground.len() as u32)
        } else {
            (0, 0)
        };
        // Native chat overlay: drawn after the hotbar, before container
        // screens. PRESENT-011 routes it through the P4d RGBA pipelines so the
        // per-line fade alpha and the solid background rectangles of the
        // numeric model reach the frame; geometry and RGB bits are unchanged.
        let chat_p4d = if show_hud {
            let font = chat::FontMetrics::from_atlas(&self.font_atlas);
            let scale =
                hud::gui_scale_with_setting(g.config.width, g.config.height, gui_scale_setting);
            let logical_width = g.config.width.div_ceil(scale) as i32;
            let logical_height = g.config.height.div_ceil(scale) as i32;
            chat::with_hud(|hud| {
                let frame = hud.frame(&font, logical_width, logical_height);
                chat::p4d_frame(&frame, (g.config.width, g.config.height), scale)
            })
        } else {
            chat::ChatP4dFrame::default()
        };
        let chat_buffer = (!chat_p4d.is_empty()).then(|| {
            g.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("chat HUD P4d vertices"),
                    contents: chat_p4d.upload(),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        // The sky clear color follows the 20 Hz weather clock; static terrain
        // meshes keep their load-time saved-light subtraction.
        let current_sky_subtraction = self
            .weather_runtime
            .sky(self.controller.interpolation() as f32)
            .map_or(self.sky_subtraction, |sample| sample.subtraction);
        let clear_color = sky_clear_color(current_sky_subtraction);
        match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                let view = frame.texture.create_view(&Default::default());
                let mut e = g.device.create_command_encoder(&Default::default());
                {
                    let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Beta scene"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(clear_color),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &g.depth,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Store,
                            }),
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    p.set_pipeline(&g.pipeline);
                    // The opt-in mipmapped terrain path uses the padded atlas;
                    // every other draw keeps the native 256x256 atlas bind.
                    p.set_bind_group(
                        0,
                        if g.terrain_mipmapped {
                            &g.terrain_bind
                        } else {
                            &g.bind
                        },
                        &[],
                    );
                    for section in g.section_meshes.values() {
                        p.set_vertex_buffer(0, section.vertex.slice(..));
                        p.set_index_buffer(section.index.slice(..), wgpu::IndexFormat::Uint32);
                        p.draw_indexed(0..section.index_count, 0, 0..1);
                    }
                    p.set_bind_group(0, &g.bind, &[]);
                    // Textured mobs use the opaque terrain pipeline (alpha
                    // discard, no blend) after terrain and before dropped items.
                    if mob_fits && mob_vertex_count > 0 {
                        let mut first = 0;
                        for (kind, count) in mob_counts.iter().enumerate() {
                            if *count > 0 {
                                p.set_bind_group(0, &g.mob_binds[kind], &[]);
                                p.set_vertex_buffer(0, g.mob_vertex.slice(..));
                                p.draw(first..first + count, 0..1);
                            }
                            first += count;
                        }
                        p.set_bind_group(0, &g.bind, &[]);
                    }
                    if let Some(buffer) = &dropped_buffer {
                        p.set_vertex_buffer(0, buffer.slice(..));
                        p.draw(0..dropped_vertices.len() as u32, 0..1);
                    }
                    if let Some(buffer) = &dropped_sprite_buffer {
                        p.set_bind_group(0, &g.items_bind, &[]);
                        p.set_vertex_buffer(0, buffer.slice(..));
                        p.draw(0..dropped_sprite_vertices.len() as u32, 0..1);
                        p.set_bind_group(0, &g.bind, &[]);
                    }
                    if crack_vertices.is_some() {
                        p.set_pipeline(&g.crack_pipeline);
                        p.set_vertex_buffer(0, g.crack_vertex.slice(..));
                        p.draw(0..36, 0..1);
                    }
                    if g.fluid_vertex_count > 0 {
                        p.set_pipeline(&g.fluid_pipeline);
                        p.set_vertex_buffer(0, g.fluid_vertex.slice(..));
                        p.set_index_buffer(g.fluid_index.slice(..), wgpu::IndexFormat::Uint32);
                        p.draw_indexed(0..g.fluid_index_count, 0, 0..1);
                    }
                    // Separate translucent portal pass: own pipeline and
                    // buffer, submitted after water and before the HUD. Depth
                    // write stays disabled and the scene depth is only read.
                    if g.portal_vertex_count > 0 {
                        p.set_pipeline(&g.portal_pipeline);
                        p.set_vertex_buffer(0, g.portal_vertex.slice(..));
                        p.draw(0..g.portal_vertex_count, 0..1);
                    }
                    if inventory_open {
                        p.set_pipeline(&g.hud_pipeline);
                        p.set_bind_group(
                            0,
                            if table_open {
                                &g.crafting_bind
                            } else if furnace_open {
                                &g.furnace_bind
                            } else if chest_open {
                                &g.chest_bind
                            } else if dispenser_open {
                                &g.trap_bind
                            } else {
                                &g.inventory_bind
                            },
                            &[],
                        );
                        p.set_vertex_buffer(0, g.inventory_vertex.slice(..));
                        p.draw(0..inventory_panel_count, 0..1);
                        if inventory_cube_count > 0 {
                            p.set_pipeline(&g.hud_cube_pipeline);
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.inventory_terrain_cubes_vertex.slice(..));
                            p.draw(0..inventory_cube_count, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                        }
                        if inventory_terrain_count > 0 {
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.inventory_terrain_icons_vertex.slice(..));
                            p.draw(0..inventory_terrain_count, 0..1);
                        }
                        if inventory_icon_count > 0 {
                            p.set_bind_group(0, &g.items_bind, &[]);
                            p.set_vertex_buffer(0, g.inventory_icons_vertex.slice(..));
                            p.draw(0..inventory_icon_count, 0..1);
                        }
                        if inventory_durability_count > 0 {
                            p.set_pipeline(&g.durability_pipeline);
                            p.set_vertex_buffer(0, g.durability_vertex.slice(..));
                            p.draw(0..inventory_durability_count, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                        }
                        if cursor_cube_count > 0 {
                            p.set_pipeline(&g.hud_cube_pipeline);
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.cursor_terrain_cubes_vertex.slice(..));
                            p.draw(0..cursor_cube_count, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                        }
                        if cursor_terrain_count > 0 {
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.cursor_terrain_vertex.slice(..));
                            p.draw(0..cursor_terrain_count, 0..1);
                        }
                        if cursor_items_count > 0 {
                            p.set_bind_group(0, &g.items_bind, &[]);
                            p.set_vertex_buffer(0, g.cursor_items_vertex.slice(..));
                            p.draw(0..cursor_items_count, 0..1);
                        }
                        if durability_count > inventory_durability_count {
                            p.set_pipeline(&g.durability_pipeline);
                            p.set_vertex_buffer(0, g.durability_vertex.slice(..));
                            p.draw(inventory_durability_count..durability_count, 0..1);
                        }
                        if count_pass.0 > 0 {
                            p.set_pipeline(&g.hud_shadow_pipeline);
                            p.set_bind_group(0, &g.font_bind, &[]);
                            p.set_vertex_buffer(0, g.count_shadow_vertex.slice(..));
                            p.draw(0..count_pass.0, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                            p.set_vertex_buffer(0, g.count_foreground_vertex.slice(..));
                            p.draw(0..count_pass.1, 0..1);
                        }
                    } else if show_hud {
                        // Native overlay order inside `uq.a(FZII)V`: vignette
                        // first, then the pumpkin blur, both before the
                        // hotbar. The vignette has its own multiply-style
                        // blend; the pumpkin blur reuses the alpha-blended
                        // HUD cube pipeline.
                        p.set_pipeline(&g.vignette_pipeline);
                        p.set_bind_group(0, &g.vignette_bind, &[]);
                        p.set_vertex_buffer(0, g.overlay_vertex.slice(..));
                        p.draw(0..6, 0..1);
                        if pumpkin_blur_drawn {
                            p.set_pipeline(&g.hud_cube_pipeline);
                            p.set_bind_group(0, &g.pumpkinblur_bind, &[]);
                            p.draw(6..12, 0..1);
                        }
                        // P4d portal wash (`uq.b(FII)V`): native order puts
                        // it after the pumpkin blur and before the hotbar.
                        if let Some(range) = p4d.portal() {
                            p.set_pipeline(&g.p4d_pipeline);
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.p4d_vertex.slice(..));
                            p.draw(range, 0..1);
                        }
                        p.set_pipeline(&g.hud_pipeline);
                        p.set_bind_group(0, &g.gui_bind, &[]);
                        p.set_vertex_buffer(0, g.hud_gui_vertex.slice(..));
                        p.draw(0..12, 0..1);
                        p.set_bind_group(0, &g.icons_bind, &[]);
                        p.set_vertex_buffer(0, g.hud_icons_vertex.slice(..));
                        p.draw(0..hud_icon_count, 0..1);
                        if hotbar_cube_count > 0 {
                            p.set_pipeline(&g.hud_cube_pipeline);
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.hotbar_terrain_cubes_vertex.slice(..));
                            p.draw(0..hotbar_cube_count, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                        }
                        if hotbar_terrain_count > 0 {
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.hotbar_terrain_vertex.slice(..));
                            p.draw(0..hotbar_terrain_count, 0..1);
                        }
                        if hotbar_items_count > 0 {
                            p.set_bind_group(0, &g.items_bind, &[]);
                            p.set_vertex_buffer(0, g.hotbar_items_vertex.slice(..));
                            p.draw(0..hotbar_items_count, 0..1);
                        }
                        // Scaled hotbar icon of `uq.a(IIIF)V`: the same stack
                        // pass transformed around the native anchor, drawn
                        // before the count/durability overlay like `bb.b`.
                        if let Some(range) = p4d.popup_terrain() {
                            p.set_pipeline(&g.p4d_pipeline);
                            p.set_bind_group(0, &g.bind, &[]);
                            p.set_vertex_buffer(0, g.p4d_vertex.slice(..));
                            p.draw(range, 0..1);
                        }
                        if let Some(range) = p4d.popup_items() {
                            p.set_pipeline(&g.p4d_pipeline);
                            p.set_bind_group(0, &g.items_bind, &[]);
                            p.set_vertex_buffer(0, g.p4d_vertex.slice(..));
                            p.draw(range, 0..1);
                        }
                        if durability_count > 0 {
                            p.set_pipeline(&g.durability_pipeline);
                            p.set_vertex_buffer(0, g.durability_vertex.slice(..));
                            p.draw(0..durability_count, 0..1);
                        }
                        if count_pass.0 > 0 {
                            p.set_pipeline(&g.hud_shadow_pipeline);
                            p.set_bind_group(0, &g.font_bind, &[]);
                            p.set_vertex_buffer(0, g.count_shadow_vertex.slice(..));
                            p.draw(0..count_pass.0, 0..1);
                            p.set_pipeline(&g.hud_pipeline);
                            p.set_vertex_buffer(0, g.count_foreground_vertex.slice(..));
                            p.draw(0..count_pass.1, 0..1);
                        }
                        if let Some(buffer) = &chat_buffer {
                            p.set_vertex_buffer(0, buffer.slice(..));
                            // Solid pass first: the model order of the native
                            // `ub.a` rectangles (history, then input field).
                            if let Some(range) = chat_p4d.rects() {
                                p.set_pipeline(&g.p4d_solid_pipeline);
                                p.draw(range, 0..1);
                            }
                            // Textured pass: glyph quads with the native
                            // per-line alpha byte.
                            if let Some(range) = chat_p4d.glyphs() {
                                p.set_pipeline(&g.p4d_pipeline);
                                p.set_bind_group(0, &g.font_bind, &[]);
                                p.draw(range, 0..1);
                            }
                        }
                        // Sleep tint (`uq.a(FZII)V` 1032..1132) is the last
                        // P4d overlay, after the hotbar and popup.
                        if let Some(range) = p4d.sleep() {
                            p.set_pipeline(&g.p4d_solid_pipeline);
                            p.set_vertex_buffer(0, g.p4d_vertex.slice(..));
                            p.draw(range, 0..1);
                        }
                    }
                    // F3 debug screen: native gate `kv.B` only (also over a hidden
                    // HUD), drawn after the hotbar/health lines like `uq.a(FZII)V`.
                    // It is drawn on top of container screens here because the
                    // viewer has one HUD pass; native draws screens afterwards.
                    if debug_overlay::is_enabled() {
                        let scale = hud::gui_scale_with_setting(
                            g.config.width,
                            g.config.height,
                            gui_scale_setting,
                        );
                        let metrics = debug_overlay::FontMetrics::from_atlas(&self.font_atlas);
                        let memory = match debug_overlay::process_memory() {
                            Some(memory) => debug_overlay::DebugValue::known(memory),
                            None => debug_overlay::DebugValue::unavailable(
                                "process memory is not readable on this platform",
                            ),
                        };
                        let state = debug_overlay::DebugState {
                            version: debug_overlay::VersionInfo {
                                fps: debug_overlay::DebugValue::known(
                                    debug_overlay::observe_frame(),
                                ),
                                chunk_updates: debug_overlay::DebugValue::unavailable(
                                    "the viewer does not count chunk mesh updates",
                                ),
                            },
                            renderer: debug_overlay::DebugValue::unavailable(
                                "the viewer has no native chunk render-pass counters",
                            ),
                            profiler_sections: debug_overlay::DebugValue::unavailable(
                                "the viewer has no profiler section list",
                            ),
                            entity_count: debug_overlay::DebugValue::unavailable(
                                "the viewer entity stores expose no loaded entity count",
                            ),
                            chunk_provider: debug_overlay::DebugValue::known(format!(
                                "ChunkCache:{}",
                                self.loaded_chunks
                            )),
                            memory,
                            position: self.controller.state.position,
                            yaw: self.controller.state.yaw_degrees,
                            native_offset: 0,
                        };
                        match debug_overlay::overlay_vertices(
                            &state,
                            (g.config.width, g.config.height),
                            scale,
                            &metrics,
                        ) {
                            Ok(vertices) if !vertices.is_empty() => {
                                g.queue.write_buffer(
                                    &g.debug_text_vertex,
                                    0,
                                    bytemuck::cast_slice(&vertices),
                                );
                                p.set_pipeline(&g.hud_cube_pipeline);
                                p.set_bind_group(0, &g.font_bind, &[]);
                                p.set_vertex_buffer(0, g.debug_text_vertex.slice(..));
                                p.draw(0..vertices.len() as u32, 0..1);
                            }
                            Ok(_) => {}
                            Err(error) => {
                                log_warn!("viewer.debug", "debug overlay rejected: {error}")
                            }
                        }
                    }
                }
                g.queue.submit([e.finish()]);
                g.queue.present(frame)
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                if let Some(window) = window {
                    match g.instance.create_surface(window) {
                        Ok(surface) => {
                            surface.configure(&g.device, &g.config);
                            g.surface = surface;
                        }
                        Err(error) => {
                            eprintln!("beta-viewer could not recreate lost surface: {error}")
                        }
                    }
                }
            }
            wgpu::CurrentSurfaceTexture::Outdated => g.surface.configure(&g.device, &g.config),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {}
            wgpu::CurrentSurfaceTexture::Validation => {
                eprintln!("beta-viewer surface validation failure")
            }
        }
    }
}

/// Native `uq.b(FII)V` portal wash vertices, in logical GUI coordinates.
///
/// The native call site is `f = C + (B - C) * partial` followed by `f > 0`.
/// `PortalOverlay` stores the `dc.C`/`dc.B` pair observed from
/// `PortalRuntime`, so the wash fades with `partial` instead of being
/// limited to the full-alpha case.
fn p4d_portal_vertices(
    overlay: &hud_overlay::PortalOverlay,
    width: f32,
    height: f32,
    partial: f32,
) -> Option<[hud_overlay::P4dVertex; 6]> {
    overlay
        .vertices(
            width,
            height,
            i32::from(beta_view::portal::PORTAL_TILE),
            partial,
        )
        .ok()
        .flatten()
}

/// Scaled hotbar icon vertices for `uq.a(IIIF)V`: the same stack pass as
/// `hotbar_vertices`/`hotbar_cube_vertices` for the selected slot, transformed
/// around the native anchor. Returned as (terrain atlas, items atlas) groups.
fn popup_icon_vertices(
    popup: &hud_overlay::ItemNamePopup,
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
) -> (Vec<hud_overlay::P4dVertex>, Vec<hud_overlay::P4dVertex>) {
    let slot = inventory.selected_hotbar();
    let Ok(Some(stack)) = inventory.stack_at(usize::from(slot)) else {
        return (Vec::new(), Vec::new());
    };
    let layout = hud::layout_with_selection(width, height, scale, slot);
    let s = scale.max(1) as f32;
    let rect = hud::Rect {
        x: layout.hotbar.x + (3 + i32::from(slot) * 20) as f32 * s,
        y: layout.hotbar.y + 3.0 * s,
        width: 16.0 * s,
        height: 16.0 * s,
    };
    let (cubes, terrain, items, _counts) =
        inventory_screen::stack_vertices([(rect, stack)], width, height, scale);
    let anchor = popup.clip_anchor(scale, width, height);
    let mut terrain_vertices: Vec<_> = cubes
        .iter()
        .map(|vertex| hud_overlay::P4dVertex {
            position: popup.transform_clip([vertex[0], vertex[1]], anchor),
            uv: [vertex[2], vertex[3]],
            color: [vertex[4], vertex[5], vertex[6], 1.0],
        })
        .collect();
    terrain_vertices.extend(terrain.iter().map(|vertex| hud_overlay::P4dVertex {
        position: popup.transform_clip([vertex[0], vertex[1]], anchor),
        uv: [vertex[2], vertex[3]],
        color: [1.0; 4],
    }));
    let item_vertices = items
        .iter()
        .map(|vertex| hud_overlay::P4dVertex {
            position: popup.transform_clip([vertex[0], vertex[1]], anchor),
            uv: [vertex[2], vertex[3]],
            color: [1.0; 4],
        })
        .collect();
    (terrain_vertices, item_vertices)
}

#[cfg(test)]
mod p4d_tests {
    use super::*;

    #[test]
    fn portal_vertices_interpolate_and_fade_with_partial() {
        let mut overlay = hud_overlay::PortalOverlay::new();
        assert_eq!(p4d_portal_vertices(&overlay, 320.0, 240.0, 0.0), None);
        overlay.set_times(0.5, 1.0).unwrap();
        let vertices = p4d_portal_vertices(&overlay, 320.0, 240.0, 0.5).expect("f > 0");
        assert_eq!(vertices.len(), 6);
        assert_eq!(vertices[0].position, [0.0, 240.0]);
        assert_eq!(vertices[0].uv, [14.0f32 / 16.0, 1.0f32 / 16.0]);
        // f = 0.5 + (1.0 - 0.5) * 0.5 = 0.75 -> alpha 0x3ee80000.
        assert_eq!(vertices[0].color[3].to_bits(), 0x3ee8_0000);
        let later = p4d_portal_vertices(&overlay, 320.0, 240.0, 1.0).expect("f > 0");
        assert!(later[0].color[3] >= vertices[0].color[3]);
    }

    #[test]
    fn portal_vertices_accept_a_zero_viewport() {
        let overlay = hud_overlay::PortalOverlay::from_times(1.0, 1.0).unwrap();
        let vertices = p4d_portal_vertices(&overlay, 0.0, 0.0, 0.0).expect("f > 0");
        assert!(vertices.iter().all(|vertex| vertex.position == [0.0, 0.0]));
    }

    #[test]
    fn popup_vertices_apply_the_pinned_scale_around_the_anchor() {
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(beta_core::items::ItemStack::new(3, 1, 0).unwrap()))
            .unwrap();
        let scale = 2;
        let idle = hud_overlay::item_name_popup(0, 0.0, 320, 240, 0).unwrap();
        let (base, idle_items) = popup_icon_vertices(&idle, &inventory, 320, 240, scale);
        assert_eq!(base.len(), 36, "dirt is a full cube");
        assert!(idle_items.is_empty());
        let animated =
            hud_overlay::item_name_popup(hud_overlay::ITEM_POPUP_MAX, 0.0, 320, 240, 0).unwrap();
        let (scaled, _) = popup_icon_vertices(&animated, &inventory, 320, 240, scale);
        assert_eq!(scaled.len(), base.len());
        let anchor = animated.clip_anchor(scale, 320, 240);
        assert!(animated.scale_x().unwrap() < 1.0);
        assert!(animated.scale_y().unwrap() > 1.0);
        for (before, after) in base.iter().zip(&scaled) {
            assert_eq!(before.uv, after.uv);
            assert_eq!(before.color, after.color);
            assert_eq!(
                after.position,
                [
                    anchor[0] + (before.position[0] - anchor[0]) * animated.scale_x().unwrap(),
                    anchor[1] + (before.position[1] - anchor[1]) * animated.scale_y().unwrap(),
                ]
            );
        }
    }
}
