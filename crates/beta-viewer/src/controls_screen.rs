//! Native `up` (GuiControls) geometry plus a documented Reset Keys extension.
//!
//! Ten 70x20 `ab` buttons over `kv.w`, one per key binding, with the action
//! description drawn to the right, then Done 200. Native b1.7.3 has no Reset
//! widget; [`RESET_ID`] is a viewer extension that restores the pinned default
//! codes. Remapping is not implemented: the viewer's input is hardcoded by
//! key, so there is no binding table to change (see the PRESENT-012 handoff).

use crate::settings::{GameSettings, KeyBinding};

pub const DONE_ID: u32 = 200;
/// Viewer extension; absent from `up` in b1.7.3.
pub const RESET_ID: u32 = 201;
pub const WIDGET_WIDTH: f32 = 70.0;
pub const WIDGET_HEIGHT: f32 = 20.0;
pub const PLAIN_WIDTH: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widget {
    pub id: u32,
    pub binding: Option<KeyBinding>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Widget {
    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// The twelve `up.b()` widgets in native creation order, then the Reset
/// extension: ten key bindings, Done 200, Reset 201.
pub fn widgets(width: u32, height: u32) -> Vec<Widget> {
    let center_x = (width / 2) as f32;
    let sixth = (height / 6) as f32;
    let mut widgets = Vec::with_capacity(12);
    for binding in KeyBinding::ALL {
        let i = binding.index() as i32;
        widgets.push(Widget {
            id: binding.index() as u32,
            binding: Some(binding),
            x: center_x - 155.0 + (i % 2) as f32 * 160.0,
            y: sixth + 24.0 * (i >> 1) as f32,
            width: WIDGET_WIDTH,
            height: WIDGET_HEIGHT,
        });
    }
    widgets.push(Widget {
        id: DONE_ID,
        binding: None,
        x: center_x - 100.0,
        y: sixth + 168.0,
        width: PLAIN_WIDTH,
        height: WIDGET_HEIGHT,
    });
    // Viewer extension in the free row between the binding grid and Done.
    widgets.push(Widget {
        id: RESET_ID,
        binding: None,
        x: center_x - 100.0,
        y: sixth + 144.0,
        width: PLAIN_WIDTH,
        height: WIDGET_HEIGHT,
    });
    widgets
}

/// Native title anchor `(w/2, 20)`.
pub fn title_anchor(width: u32) -> (f32, f32) {
    ((width / 2) as f32, 20.0)
}

/// Native description text anchor for binding `index`: the column left edge
/// plus the 70-wide button plus 6, at the button row plus 7.
pub fn description_anchor(width: u32, height: u32, index: usize) -> (f32, f32) {
    let i = index as i32;
    (
        (width / 2) as f32 - 155.0 + (i % 2) as f32 * 160.0 + WIDGET_WIDTH + 6.0,
        (height / 6) as f32 + 24.0 * (i >> 1) as f32 + 7.0,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Widget 200: native returns to the parent screen.
    Done,
    /// Viewer extension: default key codes restored.
    Reset,
    None,
}

/// Binding buttons select/remap natively; the viewer has no binding table, so
/// only Done and the Reset extension act.
pub fn click(settings: &mut GameSettings, width: u32, height: u32, x: f32, y: f32) -> Action {
    let Some(widget) = widgets(width, height)
        .into_iter()
        .find(|widget| widget.contains(x, y))
    else {
        return Action::None;
    };
    match widget.id {
        RESET_ID => {
            settings.keys.reset();
            Action::Reset
        }
        DONE_ID => Action::Done,
        _ => Action::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::key_name;

    #[test]
    fn native_grid_and_extension_geometry_at_320x240() {
        let widgets = widgets(320, 240);
        let bindings: Vec<_> = widgets
            .iter()
            .filter(|widget| widget.binding.is_some())
            .collect();
        assert_eq!(bindings.len(), 10);
        assert_eq!(
            bindings
                .iter()
                .map(|widget| (widget.x, widget.y))
                .collect::<Vec<_>>(),
            [
                (5.0, 40.0),
                (165.0, 40.0),
                (5.0, 64.0),
                (165.0, 64.0),
                (5.0, 88.0),
                (165.0, 88.0),
                (5.0, 112.0),
                (165.0, 112.0),
                (5.0, 136.0),
                (165.0, 136.0),
            ]
        );
        assert!(
            bindings
                .iter()
                .all(|widget| (widget.width, widget.height) == (70.0, 20.0))
        );
        let done = widgets.iter().find(|widget| widget.id == DONE_ID).unwrap();
        assert_eq!(
            (done.x, done.y, done.width, done.height),
            (60.0, 208.0, 200.0, 20.0)
        );
        let reset = widgets.iter().find(|widget| widget.id == RESET_ID).unwrap();
        assert_eq!((reset.x, reset.y), (60.0, 184.0));
        assert_eq!(title_anchor(320), (160.0, 20.0));
        assert_eq!(description_anchor(320, 240, 0), (81.0, 47.0));
        assert_eq!(description_anchor(320, 240, 9), (241.0, 143.0));
    }

    #[test]
    fn click_only_acts_on_done_and_reset() {
        let mut settings = GameSettings::default();
        // A binding button is inert: no binding table exists to remap.
        assert_eq!(
            click(&mut settings, 320, 240, 5.0 + 5.0, 40.0 + 5.0),
            Action::None
        );
        settings.keys.set(KeyBinding::Jump, 12).unwrap();
        assert_eq!(settings.keys.code(KeyBinding::Jump), 12);
        assert_eq!(
            click(&mut settings, 320, 240, 60.0 + 5.0, 184.0 + 5.0),
            Action::Reset
        );
        assert_eq!(settings.keys.code(KeyBinding::Jump), 57);
        assert_eq!(
            click(&mut settings, 320, 240, 60.0 + 5.0, 208.0 + 5.0),
            Action::Done
        );
        assert_eq!(click(&mut settings, 320, 240, 0.0, 0.0), Action::None);
        assert_eq!(key_name(17), "W");
        assert_eq!(key_name(999), "KEY999");
    }
}
