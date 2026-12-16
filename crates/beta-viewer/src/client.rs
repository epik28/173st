use crate::gpu::{ChooserGpu, GpuCore};
use crate::scene_loader::load_world_app;
// `ApplicationHandler` and `WindowId` are still re-imported by `main.rs`;
// consuming them from the crate root keeps that file warning-free here,
// since this task does not own `main.rs`.
use crate::{
    App, ApplicationHandler, Controls, WindowId, create_world_screen, depth, loader, log_info,
    menu, options_screen, settings, world_create,
};
use beta_viewer::{controls_screen, video_settings_screen};
use std::{sync::Arc, time::Instant};
use wgpu::util::DeviceExt;
use winit::{
    dpi::PhysicalSize,
    event::{DeviceEvent, ElementState, MouseButton, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window},
};
pub(crate) type ChooserLayout = menu::Layout;
type ChooserPage = menu::Page;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionsReturn {
    MainMenu,
    Pause,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    MainMenu,
    WorldList,
    CreateWorld,
    Options(OptionsReturn),
    VideoSettings(OptionsReturn),
    Controls(OptionsReturn),
    Pause,
    InGame,
}
/// One `ApplicationHandler` for the whole session. `resumed` creates the only
/// OS window; `Screen` decides whether menu, pause/options overlay or world
/// handles the events, and entering the world keeps the same `Arc<Window>`.
pub(crate) struct Client {
    pub(crate) window: Option<Arc<Window>>,
    pub(crate) core: Option<GpuCore>,
    pub(crate) menu_gpu: Option<ChooserGpu>,
    pub(crate) assets: menu::MenuAssets,
    pub(crate) client_jar: std::path::PathBuf,
    pub(crate) entries: Vec<beta_viewer::world_select::WorldEntry>,
    pub(crate) state: beta_viewer::world_select::ChooserState,
    pub(crate) screen: Screen,
    pub(crate) create: create_world_screen::CreateWorldState,
    pub(crate) cursor: (f32, f32),
    pub(crate) layout: ChooserLayout,
    pub(crate) scroll: f32,
    pub(crate) last_row_click: Option<(usize, Instant)>,
    pub(crate) gui_scale_setting: u32,
    pub(crate) initial_size: PhysicalSize<u32>,
    pub(crate) app: Option<App>,
    pub(crate) options: settings::Options,
    pub(crate) options_path: std::path::PathBuf,
    pub(crate) prism_instance: std::path::PathBuf,
    pub(crate) artifacts: std::path::PathBuf,
    pub(crate) status: String,
    pub(crate) options_dirty: bool,
}
impl ApplicationHandler for Client {
    fn resumed(&mut self, event: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        // Native `Minecraft` creates this title once and never changes it for
        // a screen; the world view below keeps the same window object.
        let attrs = Window::default_attributes()
            .with_title("Minecraft Minecraft Beta 1.7.3")
            .with_inner_size(self.initial_size)
            .with_resizable(true);
        let window = match event.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                eprintln!("beta-viewer window error: {error}");
                event.exit();
                return;
            }
        };
        let size = window.inner_size();
        self.layout =
            ChooserLayout::with_gui_scale(size.width, size.height, self.gui_scale_setting);
        self.scroll = self.layout.clamp_scroll(self.scroll, self.entries.len());
        let core = match GpuCore::new(event, &window) {
            Ok(core) => core,
            Err(error) => {
                eprintln!("beta-viewer graphics error: {error}");
                event.exit();
                return;
            }
        };
        let menu_gpu = match ChooserGpu::new(&core, window.clone(), &self.assets) {
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!("beta-viewer menu graphics error: {error}");
                event.exit();
                return;
            }
        };
        self.core = Some(core);
        self.menu_gpu = Some(menu_gpu);
        self.window = Some(window.clone());
        window.request_redraw();
    }

    fn window_event(&mut self, event: &ActiveEventLoop, _: WindowId, input: WindowEvent) {
        match input {
            WindowEvent::CloseRequested => {
                self.save_options();
                event.exit();
            }
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    return;
                }
                self.layout =
                    ChooserLayout::with_gui_scale(size.width, size.height, self.gui_scale_setting);
                self.scroll = self.layout.clamp_scroll(self.scroll, self.entries.len());
                if let Some(gpu) = &mut self.menu_gpu {
                    gpu.resize(size.width, size.height);
                }
                if let Some(app) = &mut self.app {
                    app.handle_window_event(event, WindowEvent::Resized(size));
                }
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => self.redraw(),
            input => {
                if self.screen == Screen::InGame {
                    if self.pause_on_escape(&input) {
                        return;
                    }
                    if let Some(app) = &mut self.app {
                        app.handle_window_event(event, input);
                    }
                } else {
                    self.menu_event(event, input);
                }
            }
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: winit::event::DeviceId, event: DeviceEvent) {
        if self.screen == Screen::InGame
            && let Some(app) = &mut self.app
        {
            app.handle_device_event(event);
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        match self.screen {
            Screen::InGame => {
                if let Some(app) = &mut self.app {
                    app.about_to_wait();
                }
            }
            _ => self.request_redraw(),
        }
    }
}
impl Client {
    /// Escape opens the pause menu only when no inventory-style screen owns
    /// the key; those screens keep their native close behavior.
    fn pause_on_escape(&mut self, input: &WindowEvent) -> bool {
        let WindowEvent::KeyboardInput { event, .. } = input else {
            return false;
        };
        if event.state != ElementState::Pressed
            || event.repeat
            || event.physical_key != PhysicalKey::Code(KeyCode::Escape)
        {
            return false;
        }
        if self.app.as_ref().is_none_or(App::screen_open) {
            return false;
        }
        self.open_pause();
        true
    }

    fn menu_page(&self) -> ChooserPage {
        match self.screen {
            Screen::MainMenu => ChooserPage::MainMenu,
            Screen::WorldList => ChooserPage::WorldList,
            Screen::CreateWorld => ChooserPage::CreateWorld,
            Screen::Options(OptionsReturn::MainMenu) => {
                ChooserPage::Options(menu::OptionsParent::MainMenu)
            }
            Screen::Options(OptionsReturn::Pause) => {
                ChooserPage::Options(menu::OptionsParent::Pause)
            }
            Screen::VideoSettings(_) => ChooserPage::VideoSettings,
            Screen::Controls(_) => ChooserPage::Controls,
            Screen::Pause => ChooserPage::Pause,
            Screen::InGame => ChooserPage::MainMenu,
        }
    }

    /// Native menu vertices for the current screen, used by both the menu
    /// swapchain and the in-game pause/options overlay.
    fn menu_vertices(&self) -> Vec<menu::Vertex> {
        let (width, height) = self
            .window
            .as_ref()
            .map(|window| {
                let size = window.inner_size();
                (size.width, size.height)
            })
            .unwrap_or((self.initial_size.width, self.initial_size.height));
        let folder = if self.screen == Screen::CreateWorld {
            let saves = self.prism_instance.join("minecraft/saves");
            let created = self.artifacts.join("viewer/created");
            world_create::resolve_folder(self.create.name.text(), |name| {
                saves.join(name).exists() || created.join(name).exists()
            })
            .unwrap_or_else(|_| self.create.name.text().to_owned())
        } else {
            String::new()
        };
        menu::vertices(
            (width, height),
            self.layout,
            &self.assets,
            &self.entries,
            self.state.selected,
            self.scroll,
            self.menu_page(),
            self.layout.point(self.cursor),
            &self.options.settings,
            menu::CreateWorldView {
                state: &self.create,
                folder: &folder,
            },
            &self.status,
        )
    }

    fn redraw(&mut self) {
        if self.screen == Screen::InGame {
            if let Some(app) = &mut self.app {
                app.frame();
            }
            return;
        }
        if self.app.is_some() {
            // Pause and pause-options draw through the world surface; the
            // menu surface does not exist while a world is loaded.
            let vertices = self.menu_vertices();
            if let Some(app) = &mut self.app {
                app.render_menu_overlay(&vertices);
            }
            return;
        }
        let Some(window) = self.window.clone() else {
            return;
        };
        let vertices = self.menu_vertices();
        let Some(gpu) = &mut self.menu_gpu else {
            return;
        };
        if let Err(error) = gpu.render_vertices(&window, vertices) {
            match error {
                wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                    let size = window.inner_size();
                    gpu.resize(size.width, size.height);
                    window.request_redraw();
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    window.request_redraw()
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    eprintln!("beta-viewer menu surface error: {error:?}");
                }
                wgpu::CurrentSurfaceTexture::Success(_)
                | wgpu::CurrentSurfaceTexture::Suboptimal(_) => unreachable!(),
            }
        }
    }

    fn menu_event(&mut self, event: &ActiveEventLoop, input: WindowEvent) {
        match input {
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } if self.screen == Screen::WorldList => {
                let amount = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                    winit::event::MouseScrollDelta::PixelDelta(position) => position.y as f32,
                };
                if amount.is_finite() && amount != 0.0 {
                    // Native `rq` ignores the wheel (Minecraft only routes it
                    // to the hotbar); scrolling the list is a documented
                    // usability extension sharing the native scroll state.
                    self.scroll += if amount > 0.0 { -36.0 } else { 36.0 };
                    self.scroll = self.layout.clamp_scroll(self.scroll, self.entries.len());
                    self.last_row_click = None;
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.menu_click(event),
            WindowEvent::KeyboardInput {
                event:
                    key @ winit::event::KeyEvent {
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => self.menu_key(key),
            _ => {}
        }
    }

    fn menu_click(&mut self, event: &ActiveEventLoop) {
        let (x, y) = self.layout.point(self.cursor);
        match self.screen {
            Screen::MainMenu => {
                if self.layout.singleplayer(x, y) {
                    self.screen = Screen::WorldList;
                    self.state.selected = None;
                    self.last_row_click = None;
                    self.scroll = 0.0;
                    self.scroll = self.layout.clamp_scroll(self.scroll, self.entries.len());
                    self.request_redraw();
                } else if self.layout.options(x, y) {
                    self.status.clear();
                    self.screen = Screen::Options(OptionsReturn::MainMenu);
                    self.request_redraw();
                } else if self.layout.quit(x, y) {
                    self.save_options();
                    event.exit();
                }
            }
            Screen::WorldList => {
                if let Some(index) = self.layout.row_at(x, y, self.entries.len(), self.scroll) {
                    let now = Instant::now();
                    let double_click = self.last_row_click.is_some_and(|(last, time)| {
                        last == index && now.duration_since(time).as_millis() <= 250
                    });
                    self.last_row_click = Some((index, now));
                    self.state.apply(
                        beta_viewer::world_select::ChooserAction::Select,
                        Some(index),
                        self.entries.len(),
                    );
                    if double_click {
                        self.enter_world(event);
                    } else {
                        self.request_redraw();
                    }
                } else if self.layout.select_world(x, y) {
                    self.enter_world(event);
                } else if self.layout.world_list_create(x, y) {
                    self.create = create_world_screen::CreateWorldState::new();
                    self.status.clear();
                    self.screen = Screen::CreateWorld;
                    self.request_redraw();
                } else if self.layout.cancel(x, y) {
                    self.last_row_click = None;
                    self.screen = Screen::MainMenu;
                    self.request_redraw();
                }
            }
            Screen::CreateWorld => {
                let action = create_world_screen::click(
                    &mut self.create,
                    self.layout.width,
                    self.layout.height,
                    x,
                    y,
                );
                match create_world_screen::transition(action) {
                    create_world_screen::PageTransition::Stay => self.request_redraw(),
                    create_world_screen::PageTransition::BackToWorldList => {
                        self.status.clear();
                        self.screen = Screen::WorldList;
                        self.request_redraw();
                    }
                    create_world_screen::PageTransition::StartWorld => self.create_world(event),
                }
            }
            Screen::Options(_) => {
                let width = self.layout.width;
                let height = self.layout.height;
                match options_screen::click(&mut self.options.settings, width, height, x, y) {
                    options_screen::Action::Changed(setting) => {
                        self.options_dirty = true;
                        self.apply_setting(setting);
                        self.status.clear();
                        self.request_redraw();
                    }
                    options_screen::Action::Video => {
                        // Native `co.a(ke)` saves before opening `nj`.
                        self.save_options();
                        self.status.clear();
                        self.screen = Screen::VideoSettings(match self.screen {
                            Screen::Options(parent) => parent,
                            _ => OptionsReturn::MainMenu,
                        });
                        self.request_redraw();
                    }
                    options_screen::Action::Controls => {
                        // Native `co.a(ke)` saves before opening `up`.
                        self.save_options();
                        self.status.clear();
                        self.screen = Screen::Controls(match self.screen {
                            Screen::Options(parent) => parent,
                            _ => OptionsReturn::MainMenu,
                        });
                        self.request_redraw();
                    }
                    options_screen::Action::Done => {
                        self.save_options();
                        self.screen = match self.screen {
                            Screen::Options(OptionsReturn::Pause) => Screen::Pause,
                            _ => Screen::MainMenu,
                        };
                        self.status.clear();
                        self.request_redraw();
                    }
                    options_screen::Action::None => {}
                }
            }
            Screen::VideoSettings(_) => {
                let width = self.layout.width;
                let height = self.layout.height;
                match video_settings_screen::click(&mut self.options.settings, width, height, x, y)
                {
                    video_settings_screen::Action::Changed(setting) => {
                        self.options_dirty = true;
                        self.apply_video_setting(setting);
                        // Native `kv.a(ht, 1)` ends with `kv.b()`: each click saves.
                        self.save_options();
                        self.status.clear();
                        self.request_redraw();
                    }
                    video_settings_screen::Action::Done => {
                        // Native `nj.a(ke)` saves and reopens the parent `co`.
                        self.save_options();
                        self.screen = Screen::Options(match self.screen {
                            Screen::VideoSettings(parent) => parent,
                            _ => OptionsReturn::MainMenu,
                        });
                        self.status.clear();
                        self.request_redraw();
                    }
                    video_settings_screen::Action::None => {}
                }
            }
            Screen::Controls(_) => {
                let width = self.layout.width;
                let height = self.layout.height;
                match controls_screen::click(&mut self.options.settings, width, height, x, y) {
                    controls_screen::Action::Reset => {
                        // Viewer extension (native has no Reset widget).
                        self.options_dirty = true;
                        self.save_options();
                        self.status.clear();
                        self.request_redraw();
                    }
                    controls_screen::Action::Done => {
                        // Native `up.a(ke)` returns to the parent without saving.
                        self.screen = Screen::Options(match self.screen {
                            Screen::Controls(parent) => parent,
                            _ => OptionsReturn::MainMenu,
                        });
                        self.status.clear();
                        self.request_redraw();
                    }
                    controls_screen::Action::None => {}
                }
            }
            Screen::Pause => {
                let action = self.layout.pause_button(x, y);
                match action {
                    Some(menu::PAUSE_BACK) => self.resume_game(),
                    Some(menu::PAUSE_OPTIONS) => {
                        self.status.clear();
                        self.screen = Screen::Options(OptionsReturn::Pause);
                        self.request_redraw();
                    }
                    Some(menu::PAUSE_QUIT) => {
                        self.save_options();
                        self.quit_to_title();
                    }
                    Some(menu::PAUSE_ACHIEVEMENTS) => {
                        self.status = "Achievements is not implemented".to_owned();
                        self.request_redraw();
                    }
                    Some(menu::PAUSE_STATISTICS) => {
                        self.status = "Statistics is not implemented".to_owned();
                        self.request_redraw();
                    }
                    _ => {}
                }
            }
            Screen::InGame => {}
        }
    }

    fn menu_key(&mut self, key: winit::event::KeyEvent) {
        if self.screen == Screen::CreateWorld {
            if key.state != ElementState::Pressed || key.repeat {
                return;
            }
            match key.physical_key {
                PhysicalKey::Code(KeyCode::Escape) => {
                    // Cancel: same destination as the Cancel button.
                    self.status.clear();
                    self.screen = Screen::WorldList;
                }
                // Viewer extension: Tab walks the two native fields.
                PhysicalKey::Code(KeyCode::Tab) => self.create.next_field(),
                PhysicalKey::Code(KeyCode::Backspace) => {
                    self.create.backspace();
                }
                _ => {
                    if let Some(text) = key.text {
                        for character in text.chars() {
                            self.create.type_char(character);
                        }
                    }
                }
            }
            self.request_redraw();
            return;
        }
        if key.physical_key != PhysicalKey::Code(KeyCode::Escape) || key.repeat {
            return;
        }
        match self.screen {
            Screen::WorldList => {
                self.last_row_click = None;
                self.screen = Screen::MainMenu;
                self.request_redraw();
            }
            Screen::Options(_) => {
                // Viewer extension: Escape behaves like Done so every Options
                // entry has a keyboard way back to its parent.
                self.save_options();
                self.screen = match self.screen {
                    Screen::Options(OptionsReturn::Pause) => Screen::Pause,
                    _ => Screen::MainMenu,
                };
                self.status.clear();
                self.request_redraw();
            }
            Screen::VideoSettings(_) | Screen::Controls(_) => {
                // Viewer extension: Escape behaves like Done (back to Options).
                self.save_options();
                self.screen = Screen::Options(match self.screen {
                    Screen::VideoSettings(parent) | Screen::Controls(parent) => parent,
                    _ => OptionsReturn::MainMenu,
                });
                self.status.clear();
                self.request_redraw();
            }
            Screen::Pause => self.resume_game(),
            _ => {}
        }
    }

    fn apply_setting(&mut self, setting: settings::Setting) {
        let current = self.options.settings;
        if let Some(app) = &mut self.app {
            match setting {
                settings::Setting::Difficulty => app.difficulty = current.difficulty,
                settings::Setting::Sensitivity => app.mouse_sensitivity = current.sensitivity,
                settings::Setting::InvertMouse => app.invert_mouse = current.invert_mouse,
                settings::Setting::Music | settings::Setting::Sound => {}
            }
        }
    }

    /// Only GUI scale has an existing runtime field among the video settings;
    /// every other value is stored in options.txt only (see the handoff).
    fn apply_video_setting(&mut self, setting: settings::VideoSetting) {
        if setting != settings::VideoSetting::GuiScale {
            return;
        }
        self.gui_scale_setting = u32::from(self.options.settings.video.gui_scale);
        if let Some(window) = &self.window {
            let size = window.inner_size();
            self.layout =
                ChooserLayout::with_gui_scale(size.width, size.height, self.gui_scale_setting);
        }
        if let Some(app) = &mut self.app {
            app.gui_scale_setting = self.gui_scale_setting;
        }
    }

    fn save_options(&mut self) {
        if !self.options_dirty {
            return;
        }
        match self.options.save(&self.options_path) {
            Ok(()) => self.options_dirty = false,
            Err(error) => {
                eprintln!("beta-viewer could not save options: {error}");
                self.status = format!("options save failed: {error}");
            }
        }
    }

    fn open_pause(&mut self) {
        self.screen = Screen::Pause;
        self.status.clear();
        if let Some(app) = &mut self.app {
            app.captured = false;
            app.controls = Controls::default();
            app.mouse_delta.clear();
            app.mining_held = false;
            app.mining.reset();
        }
        if let Some(window) = &self.window {
            window.set_cursor_visible(true);
            let _ = window.set_cursor_grab(CursorGrabMode::None);
        }
        self.request_redraw();
    }

    fn resume_game(&mut self) {
        self.screen = Screen::InGame;
        self.status.clear();
        if let (Some(app), Some(window)) = (&mut self.app, &self.window) {
            if window.set_cursor_grab(CursorGrabMode::Locked).is_ok() {
                window.set_cursor_visible(false);
                app.captured = true;
            }
            app.last = Instant::now();
        }
        self.request_redraw();
    }

    fn quit_to_title(&mut self) {
        // Dropping the world GPU frees the only surface; the menu swapchain is
        // recreated on the same window and shared device.
        self.app = None;
        self.screen = Screen::MainMenu;
        self.state.selected = None;
        self.restore_menu_gpu();
        self.request_redraw();
    }

    fn restore_menu_gpu(&mut self) {
        let Some(core) = self.core.clone() else {
            return;
        };
        let Some(window) = self.window.clone() else {
            return;
        };
        match ChooserGpu::new(&core, window, &self.assets) {
            Ok(gpu) => self.menu_gpu = Some(gpu),
            Err(error) => eprintln!("beta-viewer could not restore the menu surface: {error}"),
        }
    }

    fn enter_world(&mut self, _event: &ActiveEventLoop) {
        let Some(index) = self.state.activate(&self.entries) else {
            return;
        };
        // Present the menu once before the blocking world load.
        self.redraw();
        let selected = &self.entries[index];
        let saves_root = self.prism_instance.join("minecraft/saves");
        let loaded = (|| -> Result<App, Box<dyn std::error::Error>> {
            let snapshot = beta_viewer::world_select::snapshot(
                selected,
                &saves_root,
                &self.artifacts.join("viewer"),
            )?;
            let pins: Vec<_> = selected
                .pins
                .iter()
                .map(|pin| loader::PreviewSourcePin {
                    name: pin.name.clone(),
                    size: pin.size as usize,
                    sha256: pin.sha256.clone(),
                })
                .collect();
            let source_world = saves_root.join(&selected.folder);
            load_world_app(
                &self.client_jar,
                &snapshot,
                &pins,
                self.options.settings.difficulty,
                source_world,
                self.options.settings,
                self.gui_scale_setting,
                world_create::WorldOrigin::Selected,
            )
        })();
        self.finish_world_load(loaded);
    }

    /// Create World: build a disposable world under `artifacts/viewer/created`,
    /// snapshot it with the markers the selected-world loader expects and enter
    /// it through the same loader flow with origin `Created`.
    fn create_world(&mut self, _event: &ActiveEventLoop) {
        let saves_root = self.prism_instance.join("minecraft/saves");
        let created_root = self.artifacts.join("viewer/created");
        if let Err(error) = settings::check_not_prism(&created_root, &self.prism_instance) {
            self.status = error;
            self.request_redraw();
            return;
        }
        let folder = match world_create::resolve_folder(self.create.name.text(), |name| {
            saves_root.join(name).exists() || created_root.join(name).exists()
        }) {
            Ok(folder) => folder,
            Err(error) => {
                self.status = format!("create failed: {error}");
                self.request_redraw();
                return;
            }
        };
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(0);
        let mut random =
            beta_core::java_random::JavaRandom::new(now_ms ^ i64::from(std::process::id()));
        let seed = world_create::resolve_seed(self.create.seed.text(), &mut random);
        let level_name = if self.create.name.text().is_empty() {
            folder.clone()
        } else {
            self.create.name.text().to_owned()
        };
        let created = match world_create::create_world(world_create::CreateWorldRequest {
            root: &created_root,
            folder: &folder,
            level_name: &level_name,
            seed,
            now_ms,
        }) {
            Ok(created) => created,
            Err(error) => {
                self.status = format!("create failed: {error}");
                self.request_redraw();
                return;
            }
        };
        log_info!(
            "viewer.create",
            "created disposable world folder={} name={} seed={} spawn={:?} size_on_disk={} chunks={}",
            created.folder,
            created.level_name,
            created.seed,
            created.spawn,
            created.size_on_disk,
            created.chunks.len()
        );
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let snapshot = match world_create::snapshot_created_world(&created, &created_root, stamp) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.status = format!("create snapshot failed: {error}");
                self.request_redraw();
                return;
            }
        };
        let pins: Vec<_> = snapshot
            .pins
            .iter()
            .map(|pin| loader::PreviewSourcePin {
                name: pin.name.clone(),
                size: pin.size as usize,
                sha256: pin.sha256.clone(),
            })
            .collect();
        // Present the Create World page once before the blocking load.
        self.redraw();
        let loaded = load_world_app(
            &self.client_jar,
            &snapshot.directory,
            &pins,
            self.options.settings.difficulty,
            created.directory.clone(),
            self.options.settings,
            self.gui_scale_setting,
            world_create::WorldOrigin::Created,
        );
        self.finish_world_load(loaded);
    }

    fn finish_world_load(&mut self, loaded: Result<App, Box<dyn std::error::Error>>) {
        let mut app = match loaded {
            Ok(app) => app,
            Err(error) => {
                eprintln!("beta-viewer world open failed: {error}");
                self.status = format!("world open failed: {error}");
                self.request_redraw();
                return;
            }
        };
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(core) = self.core.clone() else {
            return;
        };
        // One surface per window: release the menu swapchain before the world
        // creates its own on the very same Arc<Window>.
        self.menu_gpu = None;
        if let Err(error) = app.init(&core, window, &self.assets.atlas) {
            eprintln!("beta-viewer world graphics failed: {error}");
            self.status = format!("world graphics failed: {error}");
            self.restore_menu_gpu();
            self.request_redraw();
            return;
        }
        self.app = Some(app);
        self.screen = Screen::InGame;
        self.last_row_click = None;
    }

    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

impl App {
    /// Draws the menu/pause/options overlay through the world surface. The
    /// world is not ticked while a menu owns input.
    pub(crate) fn render_menu_overlay(&mut self, vertices: &[menu::Vertex]) {
        if vertices.is_empty() {
            return;
        }
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(g) = &mut self.gpu else {
            return;
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if g.config.width != size.width || g.config.height != size.height {
            g.config.width = size.width;
            g.config.height = size.height;
            g.surface.configure(&g.device, &g.config);
            g.depth = depth(&g.device, size);
        }
        let buffer = g
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("native menu overlay vertices"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let frame = match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            error => {
                eprintln!("beta-viewer menu overlay surface error: {error:?}");
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = g
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("native menu overlay frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("native menu overlay pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&g.menu_pipeline);
            pass.set_bind_group(0, &g.menu_bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        g.queue.submit([encoder.finish()]);
        g.queue.present(frame);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn options_select_native_default_and_peaceful_difficulty() {
        use beta_viewer::settings::Options;
        assert_eq!(Options::parse("music:1.0\n").settings.difficulty, 2);
        assert_eq!(Options::parse("difficulty:0\n").settings.difficulty, 0);
        assert_eq!(Options::parse("difficulty:3\n").settings.difficulty, 3);
        assert_eq!(Options::parse("difficulty:4\n").settings.difficulty, 3);
        assert_eq!(Options::parse("difficulty:bad\n").settings.difficulty, 2);
    }
}
