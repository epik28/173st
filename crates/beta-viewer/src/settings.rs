//! `kv`-equivalent viewer settings backed by a viewer-owned `options.txt`.
//!
//! The pinned client stores its settings in
//! `minecraft/options.txt` of the Prism instance. The viewer only ever reads
//! that file as a seed; edits are serialized to `artifacts/viewer/options.txt`
//! (or the file named by `BETA_OPTIONS_FILE`). Lines the viewer does not model
//! are preserved verbatim so a round trip never drops a key.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

/// The `ht` entries the Options screen edits, with their native ordinals
/// (which are also the widget ids).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Music,
    Sound,
    InvertMouse,
    Sensitivity,
    Difficulty,
}

impl Setting {
    pub const ALL: [Self; 5] = [
        Self::Music,
        Self::Sound,
        Self::InvertMouse,
        Self::Sensitivity,
        Self::Difficulty,
    ];

    /// `ht.c()` returns the ordinal, which `co` uses as the widget id.
    pub const fn id(self) -> u32 {
        match self {
            Self::Music => 0,
            Self::Sound => 1,
            Self::InvertMouse => 2,
            Self::Sensitivity => 3,
            Self::Difficulty => 9,
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Sound => "sound",
            Self::InvertMouse => "invertYMouse",
            Self::Sensitivity => "mouseSensitivity",
            Self::Difficulty => "difficulty",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|setting| setting.key() == key)
    }
}

/// The modeled subset of `kv` fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameSettings {
    pub music: f32,
    pub sound: f32,
    pub invert_mouse: bool,
    /// `kv.c`, the sensitivity slider value in `[0, 1]`.
    pub sensitivity: f32,
    pub difficulty: u8,
}

impl Default for GameSettings {
    // Pinned defaults: music:1.0, sound:1.0, invertYMouse:false,
    // mouseSensitivity:0.5, difficulty:2.
    fn default() -> Self {
        Self {
            music: 1.0,
            sound: 1.0,
            invert_mouse: false,
            sensitivity: 0.5,
            difficulty: 2,
        }
    }
}

impl GameSettings {
    pub fn clamp(&mut self) {
        self.music = self.music.clamp(0.0, 1.0);
        self.sound = self.sound.clamp(0.0, 1.0);
        self.sensitivity = self.sensitivity.clamp(0.0, 1.0);
        self.difficulty = self.difficulty.min(3);
    }

    /// Numeric view used by sliders; buttons use [`Self::activate`].
    pub fn value(self, setting: Setting) -> f32 {
        match setting {
            Setting::Music => self.music,
            Setting::Sound => self.sound,
            Setting::InvertMouse => f32::from(u8::from(self.invert_mouse)),
            Setting::Sensitivity => self.sensitivity,
            Setting::Difficulty => f32::from(self.difficulty),
        }
    }

    pub fn set_value(&mut self, setting: Setting, value: f32) {
        match setting {
            Setting::Music => self.music = value.clamp(0.0, 1.0),
            Setting::Sound => self.sound = value.clamp(0.0, 1.0),
            Setting::InvertMouse => self.invert_mouse = value >= 0.5,
            Setting::Sensitivity => self.sensitivity = value.clamp(0.0, 1.0),
            Setting::Difficulty => {
                self.difficulty = (value.max(0.0) as u8).min(3);
            }
        }
    }

    /// Native `kv.a(ht, 1)` from a button click: toggles booleans and cycles
    /// the four difficulty values.
    pub fn activate(&mut self, setting: Setting) {
        match setting {
            Setting::InvertMouse => self.invert_mouse = !self.invert_mouse,
            Setting::Difficulty => self.difficulty = (self.difficulty + 1) % 4,
            Setting::Music | Setting::Sound | Setting::Sensitivity => {}
        }
    }

    /// Native `kv.c(ht)` label for the current value.
    pub fn label(self, setting: Setting) -> String {
        match setting {
            Setting::Music => percent("Music", self.music),
            Setting::Sound => percent("Sound", self.sound),
            Setting::InvertMouse => format!(
                "Invert Mouse: {}",
                if self.invert_mouse { "ON" } else { "OFF" }
            ),
            Setting::Sensitivity => {
                if self.sensitivity <= 0.0 {
                    "Sensitivity: *yawn*".to_owned()
                } else if self.sensitivity >= 1.0 {
                    "Sensitivity: HYPERSPEED!!!".to_owned()
                } else {
                    format!("Sensitivity: {}%", (self.sensitivity * 200.0) as i32)
                }
            }
            Setting::Difficulty => {
                const NAMES: [&str; 4] = ["Peaceful", "Easy", "Normal", "Hard"];
                format!("Difficulty: {}", NAMES[usize::from(self.difficulty.min(3))])
            }
        }
    }
}

fn percent(name: &str, value: f32) -> String {
    if value == 0.0 {
        format!("{name}: OFF")
    } else {
        format!("{name}: {}%", (value * 100.0) as i32)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Known(Setting),
    /// A line the viewer does not model, kept byte-for-byte (without EOL).
    Raw(String),
}

/// A parsed `options.txt`: modeled settings plus every other line in file
/// order. Duplicate modeled keys keep only their last occurrence, matching
/// `kv`'s "last assignment wins" parse.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub settings: GameSettings,
    entries: Vec<Entry>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            settings: GameSettings::default(),
            entries: Setting::ALL.into_iter().map(Entry::Known).collect(),
        }
    }
}

impl Options {
    pub fn parse(contents: &str) -> Self {
        let mut settings = GameSettings::default();
        let mut entries: Vec<Entry> = Vec::new();
        for line in contents.lines() {
            let Some((name, value)) = line.split_once(':') else {
                entries.push(Entry::Raw(line.to_owned()));
                continue;
            };
            let Some(setting) = Setting::from_key(name) else {
                entries.push(Entry::Raw(line.to_owned()));
                continue;
            };
            let applied = match setting {
                Setting::Music => value
                    .parse::<f32>()
                    .ok()
                    .map(|value| settings.music = value),
                Setting::Sound => value
                    .parse::<f32>()
                    .ok()
                    .map(|value| settings.sound = value),
                Setting::InvertMouse => match value {
                    "true" => {
                        settings.invert_mouse = true;
                        Some(())
                    }
                    "false" => {
                        settings.invert_mouse = false;
                        Some(())
                    }
                    _ => None,
                },
                Setting::Sensitivity => value
                    .parse::<f32>()
                    .ok()
                    .map(|value| settings.sensitivity = value),
                // Native stores the parsed integer; the game only has four
                // difficulties, so out-of-range values are clamped here.
                Setting::Difficulty => value
                    .parse::<i32>()
                    .ok()
                    .map(|value| settings.difficulty = value.clamp(0, 3) as u8),
            };
            if applied.is_some() {
                settings.clamp();
                entries.retain(|entry| *entry != Entry::Known(setting));
                entries.push(Entry::Known(setting));
            } else {
                // A malformed modeled line is kept instead of being dropped,
                // so serialization never loses data.
                entries.push(Entry::Raw(line.to_owned()));
            }
        }
        Self { settings, entries }
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        for entry in &self.entries {
            match entry {
                Entry::Known(setting) => {
                    out.push_str(&format!(
                        "{}:{}\n",
                        setting.key(),
                        format_value(self.settings, *setting)
                    ));
                }
                Entry::Raw(line) => {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
        // `kv.b()` always writes every modeled field; append ones the file
        // did not contain in the native order.
        for setting in Setting::ALL {
            if !self.entries.contains(&Entry::Known(setting)) {
                out.push_str(&format!(
                    "{}:{}\n",
                    setting.key(),
                    format_value(self.settings, setting)
                ));
            }
        }
        out
    }

    /// Reads `path`; when it does not exist yet, parses `seed` read-only.
    /// The seed (the Prism instance's file) is never written.
    pub fn load_seeded(path: &Path, seed: &Path) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(contents) => Ok(Self::parse(&contents)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match fs::read_to_string(seed) {
                    Ok(contents) => Ok(Self::parse(&contents)),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
                    Err(error) => Err(error),
                }
            }
            Err(error) => Err(error),
        }
    }

    /// Writes the serialized file, creating its parent directory. Callers only
    /// ever pass a viewer-owned path.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.serialize())
    }
}

fn format_value(settings: GameSettings, setting: Setting) -> String {
    match setting {
        Setting::Music => format_float(settings.music),
        Setting::Sound => format_float(settings.sound),
        Setting::InvertMouse => settings.invert_mouse.to_string(),
        Setting::Sensitivity => format_float(settings.sensitivity),
        Setting::Difficulty => settings.difficulty.to_string(),
    }
}

/// `Float.toString` for the values the sliders produce: integral floats keep
/// one decimal (`1.0`), everything else uses the shortest round-trip form.
fn format_float(value: f32) -> String {
    if value.is_finite() && value == value.trunc() {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

/// `BETA_OPTIONS_FILE` when set and non-empty, otherwise
/// `<artifacts>/viewer/options.txt`.
pub fn resolve_options_path(override_value: Option<&OsStr>, artifacts: &Path) -> PathBuf {
    match override_value {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => artifacts.join("viewer/options.txt"),
    }
}

/// Refuses a path inside the Prism instance so a misconfigured override can
/// never write there.
pub fn check_not_prism(path: &Path, prism_instance: &Path) -> Result<(), String> {
    if path.starts_with(prism_instance) {
        return Err(format!(
            "refusing to write options inside the Prism instance: {}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_labels_match_the_pinned_kv_strings() {
        let settings = GameSettings::default();
        assert_eq!(settings.label(Setting::Music), "Music: 100%");
        assert_eq!(settings.label(Setting::Sound), "Sound: 100%");
        assert_eq!(settings.label(Setting::InvertMouse), "Invert Mouse: OFF");
        assert_eq!(settings.label(Setting::Sensitivity), "Sensitivity: 100%");
        assert_eq!(settings.label(Setting::Difficulty), "Difficulty: Normal");
    }

    #[test]
    fn labels_cover_the_native_extremes_and_enum_variants() {
        let mut settings = GameSettings {
            music: 0.0,
            sound: 0.5,
            sensitivity: 0.0,
            ..GameSettings::default()
        };
        assert_eq!(settings.label(Setting::Music), "Music: OFF");
        assert_eq!(settings.label(Setting::Sound), "Sound: 50%");
        assert_eq!(settings.label(Setting::Sensitivity), "Sensitivity: *yawn*");
        settings.sensitivity = 1.0;
        assert_eq!(
            settings.label(Setting::Sensitivity),
            "Sensitivity: HYPERSPEED!!!"
        );
        settings.invert_mouse = true;
        assert_eq!(settings.label(Setting::InvertMouse), "Invert Mouse: ON");
        for (difficulty, label) in ["Peaceful", "Easy", "Normal", "Hard"]
            .into_iter()
            .enumerate()
        {
            settings.difficulty = difficulty as u8;
            assert_eq!(
                settings.label(Setting::Difficulty),
                format!("Difficulty: {label}")
            );
        }
    }

    #[test]
    fn activate_toggles_and_cycles_like_kv() {
        let mut settings = GameSettings::default();
        settings.activate(Setting::InvertMouse);
        assert!(settings.invert_mouse);
        settings.activate(Setting::InvertMouse);
        assert!(!settings.invert_mouse);
        for expected in [3, 0, 1, 2, 3] {
            settings.activate(Setting::Difficulty);
            assert_eq!(settings.difficulty, expected);
        }
    }

    #[test]
    fn parse_keeps_unknown_lines_and_last_duplicate_wins() {
        let options = Options::parse(
            "music:0.5\nunknownKey:42\nmusic:0.75\nlastServer:example.com:25565\nviewDistance:abc\n",
        );
        assert_eq!(options.settings.music, 0.75);
        let text = options.serialize();
        assert!(text.contains("unknownKey:42\n"));
        assert!(text.contains("lastServer:example.com:25565\n"));
        assert!(text.contains("viewDistance:abc\n"));
        assert_eq!(text.matches("music:").count(), 1);
        assert!(text.contains("music:0.75\n"));
    }

    #[test]
    fn malformed_known_lines_are_preserved_and_do_not_change_defaults() {
        let options = Options::parse("music\nsound:\ninvertYMouse:maybe\ndifficulty:4\n");
        assert_eq!(options.settings.music, 1.0);
        assert_eq!(options.settings.sound, 1.0);
        assert!(!options.settings.invert_mouse);
        assert_eq!(options.settings.difficulty, 3);
        let text = options.serialize();
        for line in ["music\n", "sound:\n", "invertYMouse:maybe\n"] {
            assert!(text.contains(line), "missing {line:?} in {text:?}");
        }
    }

    #[test]
    fn round_trip_preserves_unknown_keys_and_appends_missing_known() {
        let options = Options::parse("unknownKey:42\nbobView:false\n");
        let reparsed = Options::parse(&options.serialize());
        assert_eq!(reparsed.serialize(), options.serialize());
        let text = options.serialize();
        assert!(text.starts_with("unknownKey:42\nbobView:false\n"));
        for setting in Setting::ALL {
            assert!(text.contains(&format!("{}:", setting.key())));
        }
    }

    #[test]
    fn java_style_float_formatting_keeps_integral_values() {
        assert_eq!(format_float(0.0), "0.0");
        assert_eq!(format_float(1.0), "1.0");
        assert_eq!(format_float(0.5), "0.5");
        assert_eq!(format_float(0.25), "0.25");
        let options = Options::parse("music:1\n");
        assert!(options.serialize().contains("music:1.0\n"));
    }

    #[test]
    fn options_path_prefers_override_and_falls_back_to_artifacts() {
        let artifacts = Path::new("/repo/artifacts");
        assert_eq!(
            resolve_options_path(None, artifacts),
            PathBuf::from("/repo/artifacts/viewer/options.txt")
        );
        assert_eq!(
            resolve_options_path(Some(OsStr::new("/tmp/x.txt")), artifacts),
            PathBuf::from("/tmp/x.txt")
        );
        assert_eq!(
            resolve_options_path(Some(OsStr::new("")), artifacts),
            PathBuf::from("/repo/artifacts/viewer/options.txt")
        );
    }

    #[test]
    fn prism_paths_are_refused() {
        let prism = Path::new("/home/user/Prism/instances/b1.7.3");
        assert!(check_not_prism(&prism.join("minecraft/options.txt"), prism).is_err());
        assert!(check_not_prism(Path::new("/tmp/options.txt"), prism).is_ok());
    }
}
