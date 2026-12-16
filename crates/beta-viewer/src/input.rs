use crate::*;
impl App {
    /// Events are forwarded by `Client`; `App` is no longer an
    /// `ApplicationHandler` of its own.
    pub(crate) fn handle_window_event(&mut self, e: &ActiveEventLoop, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => e.exit(),
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                self.last = Instant::now();
                self.mouse_delta.clear();
                if !focused {
                    self.mining_held = false;
                    self.mining.reset();
                    let _ = self.inventory_screen.focus_lost(&mut self.inventory);
                    let _ = self.crafting_table.close(&mut self.inventory);
                    let _ = self.furnace_screen.focus_lost(&mut self.inventory);
                    let _ = self
                        .chest_screen
                        .focus_lost(&mut self.chest_runtime, &mut self.inventory);
                    let _ = self
                        .dispenser_screen
                        .focus_lost(&mut self.redstone_runtime, &mut self.inventory);
                    self.controls = Controls::default();
                    self.wheel_input.clear();
                    self.controller.clear_clock();
                    self.controller
                        .sync_flight_position(self.camera.position.to_array());
                    self.captured = false;
                    if let Some(w) = &self.window {
                        w.set_cursor_visible(true);
                        let _ = w.set_cursor_grab(CursorGrabMode::None);
                    }
                }
            }
            WindowEvent::Resized(sz) => {
                if let Some(g) = self.gpu.as_mut()
                    && sz.width > 0
                    && sz.height > 0
                {
                    g.config.width = sz.width;
                    g.config.height = sz.height;
                    g.surface.configure(&g.device, &g.config);
                    g.depth = depth(&g.device, sz)
                }
            }
            WindowEvent::RedrawRequested => self.frame(),
            WindowEvent::ModifiersChanged(modifiers) => {
                // Viewer wiring: Ctrl state for the chat paste extension.
                let control = modifiers.state().control_key();
                chat::with_hud(|hud| hud.set_ctrl(control));
            }
            WindowEvent::Ime(winit::event::Ime::Commit(text))
                if chat::with_hud(|hud| hud.is_open()) =>
            {
                // Platforms that deliver clipboard text through IME paste it
                // into the open chat line.
                chat::with_hud(|hud| hud.input_mut().paste(&text));
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_position = Some((position.x as f32, position.y as f32));
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.mining_held = false;
                self.mining.reset();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } if self.focused
                && (self.inventory_screen.is_open()
                    || self.crafting_table.is_open()
                    || self.furnace_screen.is_open()
                    || self.chest_screen.is_open()
                    || self.dispenser_screen.is_open()) =>
            {
                let Some((x, y)) = self.cursor_position else {
                    return;
                };
                let Some(g) = self.gpu.as_ref() else {
                    return;
                };
                let right = match button {
                    MouseButton::Left => false,
                    MouseButton::Right => true,
                    _ => return,
                };
                let scale = hud::gui_scale_with_setting(
                    g.config.width,
                    g.config.height,
                    self.gui_scale_setting,
                );
                if self.dispenser_screen.is_open() {
                    if let Some(index) =
                        self.dispenser_screen
                            .hit_at(g.config.width, g.config.height, scale, x, y)
                    {
                        // Native shift is either Shift key; the viewer tracks
                        // the sneak control (ShiftLeft).
                        let shift = self.controls.sneak;
                        if let Err(error) =
                            self.dispenser_screen
                                .click(&mut self.inventory, index, right, shift)
                        {
                            self.target_status = format!("dispenser rejected: {error}");
                        }
                    }
                    return;
                }
                if self.chest_screen.is_open() {
                    if let Some(index) =
                        self.chest_screen
                            .hit_at(g.config.width, g.config.height, scale, x, y)
                    {
                        // Native shift is either Shift key; the viewer tracks
                        // the sneak control (ShiftLeft).
                        let shift = self.controls.sneak;
                        if let Err(error) =
                            self.chest_screen
                                .click(&mut self.inventory, index, right, shift)
                        {
                            self.target_status = format!("chest rejected: {error}");
                        }
                    }
                    return;
                }
                if self.furnace_screen.is_open() {
                    match self
                        .furnace_screen
                        .hit_at(g.config.width, g.config.height, scale, x, y)
                    {
                        Some(furnace_screen::FurnaceHit::Furnace(slot)) => {
                            if let Some(position) = self.furnace_screen.position()
                                && let Some(state) = self.furnace_runtime.state_mut(position)
                            {
                                self.furnace_screen.click_furnace(state, slot, right);
                            }
                        }
                        Some(furnace_screen::FurnaceHit::Player(slot)) => {
                            self.furnace_screen
                                .click_player(&mut self.inventory, slot, right);
                        }
                        None => {}
                    }
                    return;
                }
                if self.crafting_table.is_open() {
                    if let Some(hit) =
                        self.crafting_table
                            .slot_at(g.config.width, g.config.height, scale, x, y)
                    {
                        self.crafting_table.click_slot(hit, right);
                    } else {
                        let layout = crafting_table_screen::native_layout(
                            g.config.width,
                            g.config.height,
                            scale,
                        );
                        let margin = scale.max(1) as f32;
                        if let Some(slot) = layout.main_inventory.iter().position(|r| {
                            x >= r.x - margin
                                && x < r.x + r.width + margin
                                && y >= r.y - margin
                                && y < r.y + r.height + margin
                        }) {
                            self.crafting_table
                                .click_main(&mut self.inventory, slot, right);
                        }
                    }
                    return;
                }
                if let Some(slot) = self.inventory_screen.armor_slot_at(
                    g.config.width,
                    g.config.height,
                    scale,
                    x,
                    y,
                ) {
                    if let Some(armor) = self.fall_health.as_mut() {
                        self.inventory_screen.click_armor(&mut armor.slots, slot);
                    }
                } else if let Some(hit) = self.inventory_screen.crafting_slot_at(
                    g.config.width,
                    g.config.height,
                    scale,
                    x,
                    y,
                ) {
                    self.inventory_screen
                        .click_crafting(&mut self.inventory, hit, right);
                } else if let Some(slot) =
                    self.inventory_screen
                        .slot_at(g.config.width, g.config.height, scale, x, y)
                {
                    self.inventory_screen
                        .click(&mut self.inventory, slot, right);
                }
            }
            WindowEvent::MouseInput { state, button, .. }
                if state == ElementState::Pressed
                    && self.focused
                    && self.captured
                    && !self.inventory_screen.is_open()
                    && !self.crafting_table.is_open()
                    && !self.furnace_screen.is_open()
                    && !self.chest_screen.is_open()
                    && !self.dispenser_screen.is_open() =>
            {
                let breaking = match button {
                    MouseButton::Left => true,
                    MouseButton::Right => false,
                    _ => return,
                };
                if !breaking {
                    self.update_aimed_target();
                    if let Some(hit) = self.aimed_hit.filter(|hit| is_furnace_block(hit.id)) {
                        let position = [hit.x, hit.y, hit.z];
                        if let Err(error) = self.furnace_runtime.ensure(position) {
                            self.target_status = format!("furnace rejected: {error}");
                            return;
                        }
                        self.furnace_screen.open_at(position);
                        self.inventory_resume_capture = self.captured;
                        self.captured = false;
                        self.controls = Controls::default();
                        self.mouse_delta.clear();
                        if let Some(window) = &self.window {
                            window.set_cursor_visible(true);
                            let _ = window.set_cursor_grab(CursorGrabMode::None);
                        }
                        return;
                    }
                    if self.aimed_hit.is_some_and(|hit| hit.id == 58) {
                        self.crafting_table.open();
                        self.inventory_resume_capture = self.captured;
                        self.captured = false;
                        self.controls = Controls::default();
                        self.mouse_delta.clear();
                        if let Some(window) = &self.window {
                            window.set_cursor_visible(true);
                            let _ = window.set_cursor_grab(CursorGrabMode::None);
                        }
                        return;
                    }
                    if let Some(position) = chest_screen::chest_open_target(self.aimed_hit) {
                        match self.chest_screen.open(&mut self.chest_runtime, position) {
                            Ok(()) => {
                                self.inventory_resume_capture = self.captured;
                                self.captured = false;
                                let shift = self.controls.sneak;
                                self.controls = Controls::default();
                                // Native shift-click reads the Shift keys live;
                                // keep the held state across the screen open.
                                self.controls.sneak = shift;
                                self.mouse_delta.clear();
                                if let Some(window) = &self.window {
                                    window.set_cursor_visible(true);
                                    let _ = window.set_cursor_grab(CursorGrabMode::None);
                                }
                            }
                            Err(error) => {
                                self.target_status = format!("chest rejected: {error}");
                            }
                        }
                        return;
                    }
                    if let (Some(hit), Some(stack)) =
                        (self.aimed_hit, self.inventory.selected_stack())
                        && let Some(result) = bonemeal_crop_runtime::use_on_crop(
                            stack,
                            hit.id,
                            hit.metadata,
                            hit.face,
                            false,
                        )
                    {
                        let mut inventory = self.inventory.clone();
                        let slot = usize::from(inventory.selected_hotbar());
                        if inventory.set_slot(slot, result.held_after).is_err() {
                            self.target_status = "bone meal inventory update rejected".into();
                            return;
                        }
                        if let Some(age) = result.metadata_write
                            && let Err(error) =
                                self.publish_natural_block((hit.x, hit.y, hit.z), hit.id, age)
                        {
                            self.target_status = format!("bone meal update rejected: {error}");
                            return;
                        }
                        self.inventory = inventory;
                        return;
                    }
                }
                if breaking {
                    self.update_aimed_target();
                    // Native click priority: an entity under the crosshair is
                    // attacked before block mining starts.
                    if self.try_attack_mob() {
                        return;
                    }
                    self.mining_held = true;
                    if self
                        .aimed_hit
                        .and_then(|hit| self.mining_increment(hit))
                        .is_some_and(|value| value >= 1.0)
                        && let Err(error) = self.interact(true)
                    {
                        self.target_status = format!("action rejected: {error}");
                    }
                    return;
                }
                if !breaking {
                    self.update_aimed_target();
                    let target = if let Some(hit) = self.aimed_hit {
                        food_runtime::FoodTarget::Block {
                            id: hit.id,
                            metadata: hit.metadata,
                        }
                    } else if self.target_status == "no target" {
                        food_runtime::FoodTarget::Miss
                    } else {
                        food_runtime::FoodTarget::Unsupported
                    };
                    if let Some(health) = &mut self.fall_health
                        && food_runtime::use_selected_food_after_block(
                            &mut self.inventory,
                            &mut health.health,
                            target,
                        )
                    {
                        self.saved_health = health.health.health.clamp(0, 20) as i16;
                        return;
                    }
                }
                if let Err(error) = self.interact(breaking) {
                    self.target_status = format!("action rejected: {error}");
                    if let Some(window) = &self.window {
                        window.set_title(&format!(
                            "Beta 1.7.3 sandbox — LMB break / RMB place | {} | {}",
                            self.target_status, HUD_NOTICE
                        ));
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. }
                if self.focused
                    && !chat::with_hud(|hud| hud.is_open())
                    && !self.inventory_screen.is_open()
                    && !self.crafting_table.is_open()
                    && !self.furnace_screen.is_open()
                    && !self.chest_screen.is_open()
                    && !self.dispenser_screen.is_open() =>
            {
                let step = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => {
                        self.wheel_input.line_event(f64::from(y))
                    }
                    winit::event::MouseScrollDelta::PixelDelta(position) => {
                        self.wheel_input.pixel_event(position.y)
                    }
                };
                if let Some(step) = step {
                    hotbar_input::wheel_step(&mut self.inventory, step);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if !self.focused {
                    return;
                }
                if let PhysicalKey::Code(code) = event.physical_key {
                    let pressed = event.state == ElementState::Pressed;
                    // Native GuiChat owns the keyboard while it is open: every
                    // key is consumed here before gameplay or another screen.
                    if chat::with_hud(|hud| hud.is_open()) {
                        self.chat_key(code, pressed, event.repeat, event.text.as_deref());
                        return;
                    }
                    if pressed
                        && !event.repeat
                        && code == KeyCode::KeyT
                        && !self.screen_open()
                        && chat::with_hud(|hud| hud.open())
                    {
                        self.begin_chat_capture();
                        return;
                    }
                    if self.dispenser_screen.is_open() {
                        if code == KeyCode::ShiftLeft || code == KeyCode::ShiftRight {
                            // The screen swallows movement keys, but native
                            // shift-click reads the Shift state live.
                            self.controls.sneak = pressed;
                        }
                        let transition = self.dispenser_screen.key_event(
                            &mut self.redstone_runtime,
                            &mut self.inventory,
                            code == KeyCode::KeyE,
                            code == KeyCode::Escape,
                            pressed,
                            event.repeat,
                            self.focused,
                        );
                        if matches!(transition, dispenser_screen::Transition::Closed) {
                            self.controls = Controls::default();
                            self.mouse_delta.clear();
                            if self.inventory_resume_capture
                                && let Some(window) = &self.window
                                && window.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                            {
                                window.set_cursor_visible(false);
                                self.captured = true;
                            }
                            self.inventory_resume_capture = false;
                        }
                        return;
                    }
                    if self.chest_screen.is_open() {
                        if code == KeyCode::ShiftLeft || code == KeyCode::ShiftRight {
                            // The screen swallows movement keys, but native
                            // shift-click reads the Shift state live.
                            self.controls.sneak = pressed;
                        }
                        let transition = self.chest_screen.key_event(
                            &mut self.chest_runtime,
                            &mut self.inventory,
                            code == KeyCode::KeyE,
                            code == KeyCode::Escape,
                            pressed,
                            event.repeat,
                            self.focused,
                        );
                        if matches!(transition, chest_screen::Transition::Closed) {
                            self.controls = Controls::default();
                            self.mouse_delta.clear();
                            if self.inventory_resume_capture
                                && let Some(window) = &self.window
                                && window.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                            {
                                window.set_cursor_visible(false);
                                self.captured = true;
                            }
                            self.inventory_resume_capture = false;
                        }
                        return;
                    }
                    if self.furnace_screen.is_open() {
                        let transition = self.furnace_screen.escape(
                            &mut self.inventory,
                            pressed && code == KeyCode::Escape,
                            event.repeat,
                            self.focused,
                        );
                        if matches!(transition, furnace_screen::Transition::Closed) {
                            self.controls = Controls::default();
                            self.mouse_delta.clear();
                            if self.inventory_resume_capture
                                && let Some(window) = &self.window
                                && window.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                            {
                                window.set_cursor_visible(false);
                                self.captured = true;
                            }
                            self.inventory_resume_capture = false;
                        }
                        return;
                    }
                    if self.crafting_table.is_open() {
                        if code == KeyCode::Escape && pressed && !event.repeat {
                            let returned = self.crafting_table.close(&mut self.inventory);
                            self.controls = Controls::default();
                            self.mouse_delta.clear();
                            if returned
                                && self.inventory_resume_capture
                                && let Some(window) = &self.window
                                && window.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                            {
                                window.set_cursor_visible(false);
                                self.captured = true;
                            }
                            if returned {
                                self.inventory_resume_capture = false;
                            }
                        }
                        return;
                    }
                    let transition = self.inventory_screen.key_event(
                        code == KeyCode::KeyE,
                        code == KeyCode::Escape,
                        pressed,
                        event.repeat,
                        self.focused,
                    );
                    if matches!(transition, inventory_screen::Transition::Opened) {
                        self.controls = Controls::default();
                        self.inventory_resume_capture = self.captured;
                        self.captured = false;
                        self.mouse_delta.clear();
                        if let Some(w) = &self.window {
                            w.set_cursor_visible(true);
                            let _ = w.set_cursor_grab(CursorGrabMode::None);
                        }
                        return;
                    }
                    if matches!(transition, inventory_screen::Transition::Closed) {
                        let cursor_returned =
                            self.inventory_screen.return_cursor(&mut self.inventory);
                        self.controls = Controls::default();
                        self.mouse_delta.clear();
                        if cursor_returned
                            && self.inventory_resume_capture
                            && let Some(w) = &self.window
                            && w.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                        {
                            w.set_cursor_visible(false);
                            self.captured = true;
                        }
                        self.inventory_resume_capture = false;
                        return;
                    }
                    if matches!(transition, inventory_screen::Transition::ReleasedCapture) {
                        self.mining_held = false;
                        self.mining.reset();
                        self.captured = false;
                        self.mouse_delta.clear();
                        if let Some(w) = &self.window {
                            w.set_cursor_visible(true);
                            let _ = w.set_cursor_grab(CursorGrabMode::None);
                        }
                        return;
                    }
                    if self.inventory_screen.is_open() {
                        return;
                    }
                    // Native F3 toggles `kv.B` only with no screen open
                    // (Minecraft.k(): the screen branch skips the F-key block).
                    if pressed && !event.repeat && code == KeyCode::F3 {
                        debug_overlay::toggle();
                    }
                    let number = match code {
                        KeyCode::Digit1 => Some(1),
                        KeyCode::Digit2 => Some(2),
                        KeyCode::Digit3 => Some(3),
                        KeyCode::Digit4 => Some(4),
                        KeyCode::Digit5 => Some(5),
                        KeyCode::Digit6 => Some(6),
                        KeyCode::Digit7 => Some(7),
                        KeyCode::Digit8 => Some(8),
                        KeyCode::Digit9 => Some(9),
                        _ => None,
                    };
                    if let Some(number) = number {
                        hotbar_input::number_key(
                            &mut self.inventory,
                            number,
                            pressed,
                            event.repeat,
                            self.focused,
                        );
                    }
                    match code {
                        KeyCode::KeyW => self.controls.forward = pressed,
                        KeyCode::KeyS => self.controls.backward = pressed,
                        KeyCode::KeyA => self.controls.left = pressed,
                        KeyCode::KeyD => self.controls.right = pressed,
                        KeyCode::Space => self.controls.jump = pressed,
                        KeyCode::ShiftLeft => self.controls.sneak = pressed,
                        _ => {}
                    }
                    if pressed && !event.repeat && code == KeyCode::KeyF {
                        if self.controller.debug_flight {
                            self.controller.debug_flight = false;
                            self.controller.land_from_flight(
                                self.camera.position.to_array(),
                                -self.camera.yaw.to_degrees(),
                            );
                        } else {
                            self.controller
                                .begin_flight(self.camera.position.to_array());
                        }
                    }
                    if pressed && !event.repeat && code == KeyCode::KeyR {
                        eprintln!("viewer: reset key R pressed; returning to safe spawn");
                        self.controller.debug_flight = false;
                        self.controller.reset(self.safe_spawn);
                        self.camera.position = glam::Vec3::new(
                            self.safe_spawn[0] as f32,
                            self.safe_spawn[1] as f32 + 1.62,
                            self.safe_spawn[2] as f32,
                        );
                        self.camera.yaw = -self.controller.state.yaw_degrees.to_radians();
                    }
                    if pressed && !event.repeat && code == KeyCode::F6 {
                        self.save_disposable_copy();
                    }
                    if event.state == ElementState::Pressed
                        && code == KeyCode::Enter
                        && let Some(w) = &self.window
                    {
                        self.mouse_delta.clear();
                        let _ = w.set_cursor_grab(CursorGrabMode::Locked);
                        w.set_cursor_visible(false);
                        self.captured = true
                    }
                }
            }
            _ => {}
        }
    }
    pub(crate) fn handle_device_event(&mut self, event: DeviceEvent) {
        if self.captured
            && let DeviceEvent::MouseMotion { delta } = event
        {
            let (dx, dy) = self.mouse_delta.take_integer_deltas(delta.0, delta.1);
            if dx == 0 && dy == 0 {
                return;
            }
            let (native_yaw, native_pitch) = apply_native_mouse_delta(
                self.controller.state.yaw_degrees,
                self.native_pitch_degrees,
                dx,
                dy,
                self.mouse_sensitivity,
                self.invert_mouse,
            );
            self.controller.state.yaw_degrees = native_yaw;
            self.native_pitch_degrees = native_pitch;
            self.camera.yaw = -native_yaw.to_radians();
            self.camera.pitch = -self.native_pitch_degrees.to_radians();
        }
    }
    pub(crate) fn about_to_wait(&mut self) {
        if self.focused
            && let Some(w) = &self.window
        {
            w.request_redraw()
        }
    }

    /// Viewer wiring: release mouse capture when the native chat screen opens.
    fn begin_chat_capture(&mut self) {
        self.controls = Controls::default();
        self.inventory_resume_capture = self.captured;
        self.captured = false;
        self.mouse_delta.clear();
        if let Some(window) = &self.window {
            window.set_cursor_visible(true);
            let _ = window.set_cursor_grab(CursorGrabMode::None);
        }
    }

    /// Viewer wiring: restore capture after Enter/Escape closes chat.
    fn end_chat_capture(&mut self) {
        self.controls = Controls::default();
        self.mouse_delta.clear();
        if self.inventory_resume_capture
            && let Some(window) = &self.window
            && window.set_cursor_grab(CursorGrabMode::Locked).is_ok()
        {
            window.set_cursor_visible(false);
            self.captured = true;
        }
        self.inventory_resume_capture = false;
    }

    /// Keyboard while the chat screen is open. Native `gc.a(CI)` handles
    /// Escape, Enter and Backspace; cursor/arrows/Home/End and Ctrl+V paste
    /// are the documented viewer extensions.
    fn chat_key(&mut self, code: KeyCode, pressed: bool, repeat: bool, text: Option<&str>) {
        if !pressed {
            return;
        }
        let font = chat::FontMetrics::from_atlas(&self.font_atlas);
        let key = match code {
            KeyCode::Enter => Some(chat::ChatKey::Enter),
            KeyCode::Escape => Some(chat::ChatKey::Escape),
            KeyCode::Backspace => Some(chat::ChatKey::Backspace),
            KeyCode::Delete => Some(chat::ChatKey::Delete),
            KeyCode::ArrowLeft => Some(chat::ChatKey::Left),
            KeyCode::ArrowRight => Some(chat::ChatKey::Right),
            KeyCode::Home => Some(chat::ChatKey::Home),
            KeyCode::End => Some(chat::ChatKey::End),
            _ => None,
        };
        if let Some(key) = key {
            let repeats = matches!(
                key,
                chat::ChatKey::Backspace | chat::ChatKey::Left | chat::ChatKey::Right
            );
            if repeat && !repeats {
                return;
            }
            match chat::with_hud(|hud| hud.key(key)) {
                chat::ChatOutcome::Send(line) => {
                    // Local log only: commands are never executed (the pinned
                    // Minecraft.b is always false and dc.a is empty).
                    chat::with_hud(|hud| {
                        hud.log_mut()
                            .add_message(&format!("<Player> {line}"), &font)
                    });
                    self.end_chat_capture();
                }
                chat::ChatOutcome::Closed => self.end_chat_capture(),
                _ => {}
            }
            return;
        }
        if code == KeyCode::KeyV && chat::with_hud(|hud| hud.ctrl()) {
            if let Some(clipboard) = chat::read_clipboard() {
                chat::with_hud(|hud| hud.input_mut().paste(&clipboard));
            }
            return;
        }
        if let Some(text) = text {
            for character in text.chars() {
                chat::with_hud(|hud| hud.type_char(character));
            }
        }
    }

    pub(crate) fn screen_open(&self) -> bool {
        self.inventory_screen.is_open()
            || self.crafting_table.is_open()
            || self.furnace_screen.is_open()
            || self.chest_screen.is_open()
            || self.dispenser_screen.is_open()
    }
}
