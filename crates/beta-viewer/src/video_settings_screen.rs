//! Native `nj` (GuiVideoSettings) geometry and actions.
//!
//! Eight `ab` buttons on the pinned two-column grid, then Done 200. The `ht`
//! flags make every entry a button (none is a `vz` slider); each click runs
//! `kv.a(ht, 1)` (which ends by saving options) and native re-runs initGui, so
//! labels are recomputed from the new values.

use crate::settings::{GameSettings, VideoSetting};

pub const DONE_ID: u32 = 200;
pub const WIDGET_WIDTH: f32 = 150.0;
pub const WIDGET_HEIGHT: f32 = 20.0;
pub const PLAIN_WIDTH: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widget {
    pub id: u32,
    pub setting: Option<VideoSetting>,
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

/// The nine `nj.b()` widgets in native creation order.
pub fn widgets(width: u32, height: u32) -> Vec<Widget> {
    let center_x = (width / 2) as f32;
    let sixth = (height / 6) as f32;
    let mut widgets = Vec::with_capacity(9);
    for (index, setting) in VideoSetting::ALL.into_iter().enumerate() {
        let k = index as i32;
        widgets.push(Widget {
            id: setting.id(),
            setting: Some(setting),
            x: center_x - 155.0 + (k % 2) as f32 * 160.0,
            y: sixth + 24.0 * (k >> 1) as f32,
            width: WIDGET_WIDTH,
            height: WIDGET_HEIGHT,
        });
    }
    widgets.push(Widget {
        id: DONE_ID,
        setting: None,
        x: center_x - 100.0,
        y: sixth + 168.0,
        width: PLAIN_WIDTH,
        height: WIDGET_HEIGHT,
    });
    widgets
}

/// Native title anchor `(w/2, 20)`.
pub fn title_anchor(width: u32) -> (f32, f32) {
    ((width / 2) as f32, 20.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A video value cycled; the caller saves and may apply it.
    Changed(VideoSetting),
    /// Widget 200: native saves and returns to the parent screen.
    Done,
    None,
}

/// Native `nj.a(ke)`: every setting widget is an `ab` button.
pub fn click(settings: &mut GameSettings, width: u32, height: u32, x: f32, y: f32) -> Action {
    let Some(widget) = widgets(width, height)
        .into_iter()
        .find(|widget| widget.contains(x, y))
    else {
        return Action::None;
    };
    match widget.setting {
        Some(setting) => {
            settings.video.activate(setting);
            Action::Changed(setting)
        }
        None if widget.id == DONE_ID => Action::Done,
        None => Action::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_ids_are_the_native_ht_ordinals_in_nj_l_order() {
        let widgets = widgets(320, 240);
        assert_eq!(
            widgets.iter().map(|widget| widget.id).collect::<Vec<_>>(),
            [10, 4, 11, 8, 6, 5, 12, 7, 200]
        );
        assert_eq!(
            widgets
                .iter()
                .filter_map(|widget| widget.setting)
                .collect::<Vec<_>>(),
            VideoSetting::ALL
        );
    }

    #[test]
    fn native_layout_at_320x240_matches_the_bytecode() {
        let expected = [
            (10, 5.0, 40.0),
            (4, 165.0, 40.0),
            (11, 5.0, 64.0),
            (8, 165.0, 64.0),
            (6, 5.0, 88.0),
            (5, 165.0, 88.0),
            (12, 5.0, 112.0),
            (7, 165.0, 112.0),
            (200, 60.0, 208.0),
        ];
        for (widget, (id, x, y)) in widgets(320, 240).into_iter().zip(expected) {
            assert_eq!((widget.id, widget.x, widget.y), (id, x, y));
            let size = if id == 200 {
                (PLAIN_WIDTH, WIDGET_HEIGHT)
            } else {
                (WIDGET_WIDTH, WIDGET_HEIGHT)
            };
            assert_eq!((widget.width, widget.height), size);
        }
        assert_eq!(title_anchor(320), (160.0, 20.0));
    }

    #[test]
    fn click_cycles_every_value_and_dispatches_done() {
        let mut settings = GameSettings::default();
        assert_eq!(
            click(&mut settings, 854, 480, 272.0 + 5.0, 80.0 + 5.0),
            Action::Changed(VideoSetting::Graphics)
        );
        assert!(!settings.video.graphics_fancy);
        assert_eq!(
            click(&mut settings, 854, 480, 432.0 + 5.0, 80.0 + 5.0),
            Action::Changed(VideoSetting::RenderDistance)
        );
        assert_eq!(settings.video.render_distance, 1);
        assert_eq!(
            click(&mut settings, 854, 480, 432.0 + 5.0, 80.0 + 5.0),
            Action::Changed(VideoSetting::RenderDistance)
        );
        assert_eq!(settings.video.render_distance, 2);
        assert_eq!(click(&mut settings, 854, 480, 377.0, 253.0), Action::Done);
        assert_eq!(click(&mut settings, 854, 480, 0.0, 0.0), Action::None);
    }
}
