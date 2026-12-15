//! Native `co` (GuiOptions) geometry and actions, independent of winit/wgpu.
//!
//! Layout is pinned by `tests/fixtures/client_ui/layout.tsv`: five setting
//! widgets at `x = w/2-155+(k%2)*160`, `y = h/6+24*(k>>1)`, `150x20`, with the
//! widget id equal to the `ht` ordinal (MUSIC 0, SOUND 1, INVERT_MOUSE 2,
//! SENSITIVITY 3, DIFFICULTY 9), then Video 101, Controls 100 and Done 200 at
//! `w/2-100`, `h/6+108+24*i`, `200x20`.

use crate::settings::{GameSettings, Setting};

pub const VIDEO_ID: u32 = 101;
pub const CONTROLS_ID: u32 = 100;
pub const DONE_ID: u32 = 200;

pub const WIDGET_WIDTH: f32 = 150.0;
pub const WIDGET_HEIGHT: f32 = 20.0;
pub const PLAIN_WIDTH: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetKind {
    Slider,
    Button,
    Plain,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widget {
    pub id: u32,
    pub kind: WidgetKind,
    /// `Some` for the five `ht` widgets.
    pub setting: Option<Setting>,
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

/// The eight `co.b()` widgets in native creation order.
pub fn widgets(width: u32, height: u32) -> Vec<Widget> {
    let center_x = (width / 2) as f32;
    let sixth = (height / 6) as f32;
    let mut widgets = Vec::with_capacity(8);
    for (index, setting) in Setting::ALL.into_iter().enumerate() {
        let k = index as i32;
        widgets.push(Widget {
            id: setting.id(),
            kind: if matches!(setting, Setting::InvertMouse | Setting::Difficulty) {
                WidgetKind::Button
            } else {
                WidgetKind::Slider
            },
            setting: Some(setting),
            x: center_x - 155.0 + (k % 2) as f32 * 160.0,
            y: sixth + 24.0 * (k >> 1) as f32,
            width: WIDGET_WIDTH,
            height: WIDGET_HEIGHT,
        });
    }
    for (index, id) in [VIDEO_ID, CONTROLS_ID, DONE_ID].into_iter().enumerate() {
        widgets.push(Widget {
            id,
            kind: WidgetKind::Plain,
            setting: None,
            x: center_x - 100.0,
            // Native offsets from h/6: 108, 132, then 168 for Done.
            y: sixth + [108.0, 132.0, 168.0][index],
            width: PLAIN_WIDTH,
            height: WIDGET_HEIGHT,
        });
    }
    widgets
}

/// Native `vz.b`: `((mouseX-(x+4))/(width-8))` clamped to `[0, 1]`.
pub fn slider_fraction(mouse_x: f32, widget: Widget) -> f32 {
    ((mouse_x - (widget.x + 4.0)) / (widget.width - 8.0)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A modeled setting changed; the caller updates labels and game state.
    Changed(Setting),
    /// Widget 101: native opens `nj`, out of scope here.
    Video,
    /// Widget 100: native opens `up`, out of scope here.
    Controls,
    /// Widget 200: native saves and returns to the parent screen.
    Done,
    None,
}

/// Native `co.a(ke)`: sliders take the click x, buttons toggle/cycle, plain
/// buttons dispatch by id.
pub fn click(settings: &mut GameSettings, width: u32, height: u32, x: f32, y: f32) -> Action {
    let Some(widget) = widgets(width, height)
        .into_iter()
        .find(|widget| widget.contains(x, y))
    else {
        return Action::None;
    };
    match widget.kind {
        WidgetKind::Slider => {
            let Some(setting) = widget.setting else {
                return Action::None;
            };
            settings.set_value(setting, slider_fraction(x, widget));
            Action::Changed(setting)
        }
        WidgetKind::Button => {
            let Some(setting) = widget.setting else {
                return Action::None;
            };
            settings.activate(setting);
            Action::Changed(setting)
        }
        WidgetKind::Plain => match widget.id {
            VIDEO_ID => Action::Video,
            CONTROLS_ID => Action::Controls,
            DONE_ID => Action::Done,
            _ => Action::None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_ids_are_the_native_ht_ordinals() {
        let ids: Vec<u32> = widgets(320, 240).iter().map(|widget| widget.id).collect();
        assert_eq!(ids, [0, 1, 2, 3, 9, 101, 100, 200]);
        assert_eq!(Setting::Difficulty.id(), 9);
    }

    #[test]
    fn native_layout_at_320x240_matches_the_fixture_rows() {
        let expected = [
            (0, 5.0, 40.0),
            (1, 165.0, 40.0),
            (2, 5.0, 64.0),
            (3, 165.0, 64.0),
            (9, 5.0, 88.0),
            (101, 60.0, 148.0),
            (100, 60.0, 172.0),
            (200, 60.0, 208.0),
        ];
        for (widget, (id, x, y)) in widgets(320, 240).into_iter().zip(expected) {
            assert_eq!((widget.id, widget.x, widget.y), (id, x, y));
        }
    }

    #[test]
    fn slider_fraction_clamps_like_the_native_slider() {
        let widget = widgets(320, 240)[0];
        assert_eq!(slider_fraction(widget.x - 100.0, widget), 0.0);
        assert_eq!(slider_fraction(widget.x + 4.0, widget), 0.0);
        assert_eq!(slider_fraction(widget.x + 4.0 + 71.0, widget), 0.5);
        assert_eq!(slider_fraction(widget.x + 500.0, widget), 1.0);
    }

    #[test]
    fn click_updates_sliders_toggles_and_dispatches_plain_buttons() {
        let mut settings = GameSettings::default();
        let widgets = widgets(854, 480);
        let music = widgets[0];
        assert_eq!(
            click(
                &mut settings,
                854,
                480,
                music.x + 4.0 + 71.0,
                music.y + 10.0
            ),
            Action::Changed(Setting::Music)
        );
        assert!((settings.music - 0.5).abs() < 1e-6);
        let invert = widgets[2];
        assert_eq!(
            click(&mut settings, 854, 480, invert.x + 10.0, invert.y + 10.0),
            Action::Changed(Setting::InvertMouse)
        );
        assert!(settings.invert_mouse);
        let difficulty = widgets[4];
        let before = settings.difficulty;
        click(
            &mut settings,
            854,
            480,
            difficulty.x + 1.0,
            difficulty.y + 1.0,
        );
        assert_eq!(settings.difficulty, (before + 1) % 4);
        assert_eq!(
            click(
                &mut settings,
                854,
                480,
                widgets[5].x + 5.0,
                widgets[5].y + 5.0
            ),
            Action::Video
        );
        assert_eq!(
            click(
                &mut settings,
                854,
                480,
                widgets[6].x + 5.0,
                widgets[6].y + 5.0
            ),
            Action::Controls
        );
        assert_eq!(
            click(
                &mut settings,
                854,
                480,
                widgets[7].x + 5.0,
                widgets[7].y + 5.0
            ),
            Action::Done
        );
        assert_eq!(click(&mut settings, 854, 480, 0.0, 0.0), Action::None);
    }
}
