//! Native Beta 1.7.3 main-menu and world-list presentation primitives.

use crate::create_world_screen;

mod assets;
mod draw;
mod format;
mod layout;
mod primitives;
mod splash;
#[cfg(test)]
mod tests;
mod text;

pub use assets::MenuAssets;
pub use draw::vertices;
pub use layout::{
    Layout, PAUSE_ACHIEVEMENTS, PAUSE_BACK, PAUSE_OPTIONS, PAUSE_QUIT, PAUSE_STATISTICS,
};
pub use primitives::Vertex;

// The remaining items were reachable as `menu::X` before the split but have no
// callers outside this module tree; keep the paths for compatibility.
#[allow(unused_imports)]
pub use format::{format_last_played, format_size_mb, world_summary};
#[allow(unused_imports)]
pub use splash::{
    JavaRandom, choose_splash, date_override, parse_splashes, splash_for_date, splash_scale,
    splash_transform, system_epoch_millis,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsParent {
    MainMenu,
    Pause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    MainMenu,
    WorldList,
    Options(OptionsParent),
    VideoSettings,
    Controls,
    Pause,
    CreateWorld,
}

/// Create World page state plus the folder preview computed by the caller
/// (collision checking touches the filesystem, so it stays out of the draw).
#[derive(Clone, Copy, Debug)]
pub struct CreateWorldView<'a> {
    pub state: &'a create_world_screen::CreateWorldState,
    pub folder: &'a str,
}
