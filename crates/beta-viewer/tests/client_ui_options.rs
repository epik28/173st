//! CLIENT-UI-001-A01 integration pins against the frozen C01 fixtures.
//!
//! These tests read `tests/fixtures/client_ui/{layout,settings}.tsv` without
//! changing them: widget ids/geometry, `ht` ordinals, every native label the
//! Options screen can show, and the options.txt round trip. The single-window
//! requirement is an OS-level property covered by
//! `tools/viewer_smoke.py --enter-world --single-window` under Xvfb, not by a
//! unit test.

use beta_viewer::{
    controller::{apply_native_mouse_delta, native_mouse_scale},
    options_screen::{self, WidgetKind},
    settings::{GameSettings, Options, Setting},
};
use std::path::PathBuf;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/client_ui")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn viewport(text: &str) -> (u32, u32) {
    let (width, height) = text.split_once('x').expect("WIDTHxHEIGHT");
    (width.parse().unwrap(), height.parse().unwrap())
}

fn kind(name: &str) -> WidgetKind {
    match name {
        "slider" => WidgetKind::Slider,
        "button" => WidgetKind::Button,
        "plain" => WidgetKind::Plain,
        other => panic!("unexpected widget kind {other}"),
    }
}

#[test]
fn options_layout_ids_and_geometry_match_every_pinned_viewport() {
    let document = fixture("layout.tsv");
    let mut checked = 0;
    for line in document.lines() {
        let columns: Vec<&str> = line.split('\t').collect();
        if columns.first() != Some(&"options") {
            continue;
        }
        assert_eq!(columns.len(), 14, "layout column count: {line}");
        let (width, height) = viewport(columns[1]);
        let widgets = options_screen::widgets(width, height);
        let index: usize = columns[2].parse().unwrap();
        let widget = widgets[index];
        assert_eq!(widget.id, columns[4].parse::<u32>().unwrap(), "{line}");
        assert_eq!(widget.kind, kind(columns[3]), "{line}");
        assert_eq!(widget.x, columns[5].parse::<f32>().unwrap(), "{line}");
        assert_eq!(widget.y, columns[6].parse::<f32>().unwrap(), "{line}");
        assert_eq!(widget.width, columns[7].parse::<f32>().unwrap(), "{line}");
        assert_eq!(widget.height, columns[8].parse::<f32>().unwrap(), "{line}");
        checked += 1;
    }
    assert_eq!(checked, 8 * 3, "three viewports of eight widgets");
}

#[test]
fn modeled_settings_keep_the_native_ht_ordinals() {
    let document = fixture("settings.tsv");
    let expected = [
        ("MUSIC", Setting::Music),
        ("SOUND", Setting::Sound),
        ("INVERT_MOUSE", Setting::InvertMouse),
        ("SENSITIVITY", Setting::Sensitivity),
        ("DIFFICULTY", Setting::Difficulty),
    ];
    for (name, setting) in expected {
        let row = document
            .lines()
            .find(|line| line.starts_with("ht\t") && line.split('\t').nth(2) == Some(name))
            .unwrap_or_else(|| panic!("no ht row for {name}"));
        let columns: Vec<&str> = row.split('\t').collect();
        assert_eq!(columns[1].parse::<u32>().unwrap(), setting.id(), "{row}");
    }
    assert_eq!(
        Setting::ALL.map(Setting::id),
        [0, 1, 2, 3, 9],
        "DIFFICULTY is the ht ordinal 9, not the co loop index 4"
    );
}

#[test]
fn every_pinned_label_is_reproduced_for_the_five_options_widgets() {
    let document = fixture("settings.tsv");
    let mut checked = 0;
    for line in document.lines() {
        let columns: Vec<&str> = line.split('\t').collect();
        if columns.first() != Some(&"label") || columns.len() != 5 {
            continue;
        }
        let name = columns[1];
        let Some(setting) = Setting::ALL.into_iter().find(|setting| {
            setting.key().eq_ignore_ascii_case(name)
                || (*setting == Setting::InvertMouse && name == "INVERT_MOUSE")
                || (*setting == Setting::Sensitivity && name == "SENSITIVITY")
        }) else {
            continue;
        };
        let mut settings = GameSettings::default();
        match columns[3] {
            "-" => {}
            raw if raw.starts_with("bits:") => {
                let bits = u32::from_str_radix(&raw[5..], 16).unwrap();
                settings.set_value(setting, f32::from_bits(bits));
            }
            raw if raw.starts_with("int:") => {
                let value: i32 = raw[4..].parse().unwrap();
                settings.set_value(setting, value as f32);
            }
            raw => panic!("unexpected label value {raw}"),
        }
        assert_eq!(settings.label(setting), columns[4], "{line}");
        checked += 1;
    }
    assert_eq!(checked, 11, "all pinned labels of the five widgets");
}

#[test]
fn options_corpus_round_trip_keeps_every_unknown_key() {
    let document = fixture("settings.tsv");
    let mut corpus = String::new();
    for line in document.lines() {
        let columns: Vec<&str> = line.split('\t').collect();
        if columns.first() == Some(&"options_default") {
            corpus.push_str(columns[2]);
            corpus.push('\n');
        }
    }
    corpus.push_str("unknownKey:42\n");
    let options = Options::parse(&corpus);
    let serialized = options.serialize();
    for line in corpus.lines() {
        let key = line.split(':').next().unwrap();
        assert!(
            serialized
                .lines()
                .any(|saved| saved.split(':').next() == Some(key)),
            "lost {line:?} in {serialized:?}"
        );
    }
    assert!(serialized.contains("unknownKey:42\n"));
    // The modeled defaults survive and the viewer file stays parseable.
    assert_eq!(options.settings, GameSettings::default());
    assert_eq!(Options::parse(&serialized).settings, options.settings);
}

#[test]
fn sensitivity_uses_the_pinned_px_b_scale_and_invert_flips_pitch_only() {
    // Pinned f32 scale bits at s = 0, 0.5, 1 (audit.json mouse_sensitivity).
    for (sensitivity, bits) in [(0.0, 0x3d83_126f), (0.5, 0x3f80_0000), (1.0, 0x4083_126f)] {
        assert_eq!(
            (native_mouse_scale(sensitivity) as f32).to_bits(),
            bits,
            "sensitivity {sensitivity}"
        );
    }
    let normal = apply_native_mouse_delta(0.0, 0.0, 7, 11, 0.5, false);
    let inverted = apply_native_mouse_delta(0.0, 0.0, 7, 11, 0.5, true);
    assert_eq!(normal, (7.0, 11.0));
    assert_eq!(inverted, (7.0, -11.0));
    // Pitch stays clamped to the native ±90 degrees.
    assert_eq!(
        apply_native_mouse_delta(0.0, 0.0, 0, 1000, 1.0, false).1,
        90.0
    );
}
