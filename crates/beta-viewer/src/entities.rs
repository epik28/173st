use crate::*;
impl App {
    pub(crate) fn spawn_supported_drop(&mut self, hit: BlockHit) {
        self.spawn_supported_drop_with_tool(
            hit,
            self.inventory.selected_stack().map(|stack| stack.id()),
        );
    }

    pub(crate) fn spawn_supported_drop_with_tool(&mut self, hit: BlockHit, tool: Option<u16>) {
        let mappings = &self.mappings;
        drop_runtime::spawn(
            &mut self.dropped_items,
            [hit.x, hit.y, hit.z],
            (hit.id, hit.metadata),
            tool,
            &mut self.drop_rng,
            &mut self.drop_visual_rng,
            |id, metadata| drop_item_is_renderable(mappings, id, metadata),
        );
    }

    pub(crate) fn tick_dropped_items(&mut self) {
        self.dropped_items.pickup(
            &mut self.inventory,
            self.controller.state.bbox,
            self.saved_health > 0,
        );
        let mut index = 0;
        while let Some(item) = self.dropped_items.items().get(index) {
            let motion = &item.entity.motion;
            let query = motion
                .bbox
                .swept(
                    motion.velocity[0],
                    motion.velocity[1] - 0.04,
                    motion.velocity[2],
                )
                .expanded(0.1, 0.1, 0.1);
            let Ok(colliders) = self.scene.colliders_in(query) else {
                index += 1;
                continue;
            };
            let [x, _, z] = motion.position;
            let bx = x.floor() as i32;
            let by = (motion.bbox.min[1].floor() as i32) - 1;
            let bz = z.floor() as i32;
            let surface = self
                .block_scene
                .block(bx, by, bz)
                .ok()
                .flatten()
                .and_then(|block| match block.id {
                    0 => None,
                    79 => Some(0.98),
                    _ => Some(0.6),
                });
            if self.dropped_items.tick_one(index, &colliders, surface) {
                index += 1;
            }
        }
    }

    pub(crate) fn dropped_item_vertices(
        &self,
    ) -> (
        Vec<dropped_item_mesh::Vertex>,
        Vec<dropped_item_mesh::Vertex>,
    ) {
        let mut vertices = Vec::new();
        let mut sprites = Vec::new();
        for item in self.dropped_items.items() {
            let pos = item.entity.motion.position;
            let light = self
                .block_scene
                .block(
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                )
                .ok()
                .flatten()
                .and_then(|s| {
                    sample_brightness(
                        s.block_light,
                        s.sky_light,
                        self.sky_subtraction,
                        0,
                        self.light_dimension,
                    )
                    .ok()
                })
                .unwrap_or(1.0);
            if let Some(tile) = dropped_sprite_tile(item.stack.id(), item.stack.damage()) {
                let sprite = dropped_item_mesh::sprite(
                    u16::from(tile),
                    pos.map(|v| v as f32),
                    self.camera.yaw,
                    item.entity.tick.age,
                    0.0,
                    item.entity.phase,
                    light,
                )
                .expect("known dropped-item sprite tile");
                if dropped_sprite_uses_terrain(item.stack.id()) {
                    vertices.extend(sprite);
                } else {
                    sprites.extend(sprite);
                }
            } else if let Some(mapping) = self.mappings.iter().find(|m| {
                u16::from(m.key.id) == item.stack.id()
                    && u16::from(m.key.metadata) == item.stack.damage()
                    && m.is_renderable_cube()
            }) {
                if let Some(cube) = dropped_item_mesh::cube(
                    mapping.tiles,
                    pos.map(|v| v as f32),
                    item.entity.tick.age,
                    0.0,
                    item.entity.phase,
                    item.stack.count(),
                    light,
                ) {
                    vertices.extend(cube);
                }
            } else {
                eprintln!(
                    "beta-viewer: dropped item {} has no world render mapping",
                    item.stack.id()
                );
            }
        }
        (vertices, sprites)
    }

    /// One 20 Hz tick of the bounded mob runtime. AI decisions are counted and
    /// logged only; they never damage the player or kill/drop mobs.
    pub(crate) fn tick_mobs(&mut self) {
        let (events, removed) = {
            let world = mob_runtime::ViewerWorld {
                scene: &self.scene,
                blocks: &self.block_scene,
            };
            let tick = self.mobs.tick(
                &world,
                self.controller.state.position,
                i32::from(self.saved_health),
            );
            (tick.events, tick.removed)
        };
        if removed > 0 {
            log_info!(
                "viewer.mob",
                "removed {removed} mob(s) outside bounds or in unloaded chunks"
            );
        }
        for event in events {
            log_debug!("viewer.mob", "AI event (counted only): {event}");
        }
        self.tick_mob_combat();
    }

    /// One 20 Hz combat tick over the accepted mob runtime poses. Mob melee
    /// damage goes through the accepted survival path; when that path is
    /// disabled (unsupported saved armor) the damage is logged, never
    /// silently weakened.
    pub(crate) fn tick_mob_combat(&mut self) {
        let poses: Vec<mob_combat_runtime::MobPose> = self
            .mobs
            .mobs()
            .iter()
            .map(|mob| mob_combat_runtime::MobPose {
                kind: mob.kind,
                position: mob.motion.position,
                bbox: mob.motion.bbox,
            })
            .collect();
        let tick = match self.mob_combat.tick(
            &poses,
            self.controller.state.position,
            i32::from(self.saved_health),
        ) {
            Ok(tick) => tick,
            Err(error) => {
                log_warn!("viewer.mob", "combat tick rejected: {error}");
                return;
            }
        };
        for event in &tick.events {
            log_debug!("viewer.mob", "combat event: {event}");
        }
        if tick.damage <= 0 {
            return;
        }
        let Some(health) = &mut self.fall_health else {
            log_warn!(
                "viewer.mob",
                "mob attack damage {} not applied: health damage disabled (unsupported saved armor)",
                tick.damage
            );
            return;
        };
        match health.apply_damage(tick.damage) {
            Some(applied) => {
                self.saved_health = health.health.health.clamp(0, 20) as i16;
                log_info!(
                    "viewer.mob",
                    "mob attack raw={} applied={applied} health={} attackers={}",
                    tick.damage,
                    self.saved_health,
                    tick.attackers
                );
            }
            None => log_warn!(
                "viewer.mob",
                "mob attack damage {} rejected by the survival path",
                tick.damage
            ),
        }
    }

    pub(crate) fn mob_brightness(&self, position: [f64; 3]) -> f32 {
        self.block_scene
            .block(
                position[0].floor() as i32,
                position[1].floor() as i32,
                position[2].floor() as i32,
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
            .unwrap_or(1.0)
    }

    /// Textured opaque mob vertices grouped in `MobKind::ALL` order.
    pub(crate) fn mob_vertices(&self) -> (Vec<[f32; 8]>, [u32; 4]) {
        let mut groups: [Vec<[f32; 8]>; 4] = std::array::from_fn(|_| Vec::new());
        for mob in self.mobs.mobs() {
            if self.mob_combat.is_dead(mob.kind) {
                continue;
            }
            let index = beta_core::entities::registry::MobKind::ALL
                .iter()
                .position(|kind| *kind == mob.kind)
                .unwrap_or(0);
            let position = mob.motion.position;
            groups[index].extend(mob_render::vertices(
                mob.kind,
                [position[0] as f32, position[1] as f32, position[2] as f32],
                mob.yaw,
                self.mob_brightness(position),
            ));
        }
        let counts = std::array::from_fn(|index| groups[index].len() as u32);
        (groups.into_iter().flatten().collect(), counts)
    }

    /// Native `px.a(float)` entity reach: block reach 5.0f shortened by the
    /// aimed block distance and capped at 3.0f (no creative controller here).
    pub(crate) fn entity_attack_reach(&self) -> f32 {
        let origin = self.camera.position;
        let direction = self.camera.forward();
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
        // The accepted block ray supplies the aimed cell; its unit box gives
        // the native block hit distance along the same eye ray.
        let block_hit_distance = self.aimed_hit.and_then(|hit| {
            beta_core::geometry::Aabb::new(
                [f64::from(hit.x), f64::from(hit.y), f64::from(hit.z)],
                [
                    f64::from(hit.x) + 1.0,
                    f64::from(hit.y) + 1.0,
                    f64::from(hit.z) + 1.0,
                ],
            )
            .ray_intersect(start, end)
            .map(|hit| start.distance(hit.position) as f32)
        });
        beta_core::entities_combat::entity_reach(
            beta_core::block::BLOCK_REACH as f32,
            block_hit_distance,
            false,
        )
        .unwrap_or(0.0)
    }

    /// Attacks the nearest mob under the crosshair within reach. Returns true
    /// when a mob was targeted (the click is consumed even if the native hurt
    /// cooldown blocks the damage).
    pub(crate) fn try_attack_mob(&mut self) -> bool {
        let origin = self.camera.position;
        let direction = self.camera.forward();
        let Ok(ray) = beta_core::entities_combat::AttackRay::new(
            [
                f64::from(origin.x),
                f64::from(origin.y),
                f64::from(origin.z),
            ],
            [
                f64::from(direction.x),
                f64::from(direction.y),
                f64::from(direction.z),
            ],
        ) else {
            return false;
        };
        let reach = self.entity_attack_reach();
        let held_item = self.inventory.selected_stack().map(|stack| stack.id());
        let falling = self.controller.state.velocity[1] < 0.0;
        match self.mob_combat.attack(ray, reach, held_item, falling) {
            Ok(outcome) if outcome.target.is_some() => {
                // The pure state committed the death and its drops together;
                // moving them into the accepted item runtime is infallible.
                for item in self.mob_combat.take_drops() {
                    self.dropped_items.spawn(item);
                }
                self.target_status = if outcome.died {
                    format!("mob killed; {} drop(s) published", outcome.drop_ids.len())
                } else if outcome.hit {
                    format!(
                        "mob hit for {} (health {})",
                        outcome.damage, outcome.health_after
                    )
                } else {
                    "mob attack blocked by hurt cooldown".to_owned()
                };
                true
            }
            Ok(_) => false,
            Err(error) => {
                self.target_status = format!("mob attack rejected: {error}");
                false
            }
        }
    }
}
