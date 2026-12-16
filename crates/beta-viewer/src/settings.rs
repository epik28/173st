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

/// The eight `nj` (Video Settings) entries in native `nj.l` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoSetting {
    Graphics,
    RenderDistance,
    AmbientOcclusion,
    FramerateLimit,
    Anaglyph,
    ViewBobbing,
    GuiScale,
    AdvancedOpengl,
}

impl VideoSetting {
    pub const ALL: [Self; 8] = [
        Self::Graphics,
        Self::RenderDistance,
        Self::AmbientOcclusion,
        Self::FramerateLimit,
        Self::Anaglyph,
        Self::ViewBobbing,
        Self::GuiScale,
        Self::AdvancedOpengl,
    ];

    /// `ht.c()` ordinal, which is also the native widget id.
    pub const fn id(self) -> u32 {
        match self {
            Self::Graphics => 10,
            Self::RenderDistance => 4,
            Self::AmbientOcclusion => 11,
            Self::FramerateLimit => 8,
            Self::Anaglyph => 6,
            Self::ViewBobbing => 5,
            Self::GuiScale => 12,
            Self::AdvancedOpengl => 7,
        }
    }

    /// Native stores these as booleans (`true`/`false`), the rest as ints.
    pub const fn is_boolean(self) -> bool {
        matches!(
            self,
            Self::Graphics
                | Self::AmbientOcclusion
                | Self::Anaglyph
                | Self::ViewBobbing
                | Self::AdvancedOpengl
        )
    }

    /// The `kv.b()` options.txt key.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Graphics => "fancyGraphics",
            Self::RenderDistance => "viewDistance",
            Self::AmbientOcclusion => "ao",
            Self::FramerateLimit => "fpsLimit",
            Self::Anaglyph => "anaglyph3d",
            Self::ViewBobbing => "bobView",
            Self::GuiScale => "guiScale",
            Self::AdvancedOpengl => "advancedOpengl",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|setting| setting.key() == key)
    }
}

/// The ten `kv.w` key bindings in native array order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyBinding {
    Forward,
    Left,
    Back,
    Right,
    Jump,
    Sneak,
    Drop,
    Inventory,
    Chat,
    Fog,
}

impl KeyBinding {
    pub const ALL: [Self; 10] = [
        Self::Forward,
        Self::Left,
        Self::Back,
        Self::Right,
        Self::Jump,
        Self::Sneak,
        Self::Drop,
        Self::Inventory,
        Self::Chat,
        Self::Fog,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Forward => 0,
            Self::Left => 1,
            Self::Back => 2,
            Self::Right => 3,
            Self::Jump => 4,
            Self::Sneak => 5,
            Self::Drop => 6,
            Self::Inventory => 7,
            Self::Chat => 8,
            Self::Fog => 9,
        }
    }

    /// `qb.a`, e.g. `key.forward`; options.txt stores it as `key_<name>`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Forward => "key.forward",
            Self::Left => "key.left",
            Self::Back => "key.back",
            Self::Right => "key.right",
            Self::Jump => "key.jump",
            Self::Sneak => "key.sneak",
            Self::Drop => "key.drop",
            Self::Inventory => "key.inventory",
            Self::Chat => "key.chat",
            Self::Fog => "key.fog",
        }
    }

    /// The pinned `qb` constructor default code.
    pub const fn default_code(self) -> i32 {
        match self {
            Self::Forward => 17,
            Self::Left => 30,
            Self::Back => 31,
            Self::Right => 32,
            Self::Jump => 57,
            Self::Sneak => 42,
            Self::Drop => 16,
            Self::Inventory => 18,
            Self::Chat => 20,
            Self::Fog => 33,
        }
    }

    /// `nh.a(qb.a)`, e.g. `Forward`.
    pub const fn description(self) -> &'static str {
        match self {
            Self::Forward => "Forward",
            Self::Left => "Left",
            Self::Back => "Back",
            Self::Right => "Right",
            Self::Jump => "Jump",
            Self::Sneak => "Sneak",
            Self::Drop => "Drop",
            Self::Inventory => "Inventory",
            Self::Chat => "Chat",
            Self::Fog => "Toggle Fog",
        }
    }

    fn from_options_key(key: &str) -> Option<Self> {
        let name = key.strip_prefix("key_")?;
        Self::ALL.into_iter().find(|binding| binding.name() == name)
    }
}

/// Local `Keyboard.getKeyName` replacement. LWJGL is not part of the pinned
/// JAR, so only the ten native default codes are named; anything else renders
/// as `KEY<code>` (documented limitation).
pub fn key_name(code: i32) -> String {
    match code {
        16 => "Q".to_owned(),
        17 => "W".to_owned(),
        18 => "E".to_owned(),
        20 => "T".to_owned(),
        30 => "A".to_owned(),
        31 => "S".to_owned(),
        32 => "D".to_owned(),
        33 => "F".to_owned(),
        42 => "LSHIFT".to_owned(),
        57 => "SPACE".to_owned(),
        _ => format!("KEY{code}"),
    }
}

/// The eight `nj` values; one field per native `kv` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoValues {
    pub graphics_fancy: bool,
    pub render_distance: u8,
    pub ambient_occlusion: bool,
    pub framerate_limit: u8,
    pub anaglyph: bool,
    pub view_bobbing: bool,
    pub gui_scale: u8,
    pub advanced_opengl: bool,
}

impl Default for VideoValues {
    // kv ctor: fancyGraphics:true, viewDistance:0, ao:true, fpsLimit:1,
    // anaglyph3d:false, bobView:true, guiScale:0, advancedOpengl:false.
    fn default() -> Self {
        Self {
            graphics_fancy: true,
            render_distance: 0,
            ambient_occlusion: true,
            framerate_limit: 1,
            anaglyph: false,
            view_bobbing: true,
            gui_scale: 0,
            advanced_opengl: false,
        }
    }
}

impl VideoValues {
    pub const fn range(setting: VideoSetting) -> (i32, i32) {
        match setting {
            VideoSetting::RenderDistance | VideoSetting::GuiScale => (0, 3),
            VideoSetting::FramerateLimit => (0, 2),
            _ => (0, 1),
        }
    }

    pub fn value(self, setting: VideoSetting) -> i32 {
        match setting {
            VideoSetting::Graphics => i32::from(self.graphics_fancy),
            VideoSetting::RenderDistance => i32::from(self.render_distance),
            VideoSetting::AmbientOcclusion => i32::from(self.ambient_occlusion),
            VideoSetting::FramerateLimit => i32::from(self.framerate_limit),
            VideoSetting::Anaglyph => i32::from(self.anaglyph),
            VideoSetting::ViewBobbing => i32::from(self.view_bobbing),
            VideoSetting::GuiScale => i32::from(self.gui_scale),
            VideoSetting::AdvancedOpengl => i32::from(self.advanced_opengl),
        }
    }

    /// Validated write: an out-of-range value is rejected and nothing changes.
    pub fn set(&mut self, setting: VideoSetting, value: i32) -> Result<(), String> {
        let (low, high) = Self::range(setting);
        if !(low..=high).contains(&value) {
            return Err(format!(
                "{} must be {low}..={high}, got {value}",
                setting.key()
            ));
        }
        let mut next = *self;
        match setting {
            VideoSetting::Graphics => next.graphics_fancy = value == 1,
            VideoSetting::RenderDistance => next.render_distance = value as u8,
            VideoSetting::AmbientOcclusion => next.ambient_occlusion = value == 1,
            VideoSetting::FramerateLimit => next.framerate_limit = value as u8,
            VideoSetting::Anaglyph => next.anaglyph = value == 1,
            VideoSetting::ViewBobbing => next.view_bobbing = value == 1,
            VideoSetting::GuiScale => next.gui_scale = value as u8,
            VideoSetting::AdvancedOpengl => next.advanced_opengl = value == 1,
        }
        *self = next;
        Ok(())
    }

    /// Native `kv.a(ht, 1)` cycles pinned from the bytecode.
    pub fn activate(&mut self, setting: VideoSetting) {
        match setting {
            VideoSetting::Graphics => self.graphics_fancy = !self.graphics_fancy,
            VideoSetting::RenderDistance => self.render_distance = (self.render_distance + 1) & 3,
            VideoSetting::AmbientOcclusion => self.ambient_occlusion = !self.ambient_occlusion,
            VideoSetting::FramerateLimit => {
                self.framerate_limit = (self.framerate_limit + 1 + 3) % 3;
            }
            VideoSetting::Anaglyph => self.anaglyph = !self.anaglyph,
            VideoSetting::ViewBobbing => self.view_bobbing = !self.view_bobbing,
            VideoSetting::GuiScale => self.gui_scale = (self.gui_scale + 1) & 3,
            VideoSetting::AdvancedOpengl => self.advanced_opengl = !self.advanced_opengl,
        }
    }

    pub fn clamp(&mut self) {
        for setting in VideoSetting::ALL {
            let (low, high) = Self::range(setting);
            let clamped = self.value(setting).clamp(low, high);
            // `clamped` is inside the domain, so this cannot fail.
            let _ = self.set(setting, clamped);
        }
    }

    /// Native `kv.c(ht)` label for the current value.
    pub fn label(self, setting: VideoSetting) -> String {
        let base = match setting {
            VideoSetting::Graphics => "Graphics",
            VideoSetting::RenderDistance => "Render Distance",
            VideoSetting::AmbientOcclusion => "Smooth Lighting",
            VideoSetting::FramerateLimit => "Performance",
            VideoSetting::Anaglyph => "3D Anaglyph",
            VideoSetting::ViewBobbing => "View Bobbing",
            VideoSetting::GuiScale => "GUI Scale",
            VideoSetting::AdvancedOpengl => "Advanced OpenGL",
        };
        let suffix = match setting {
            VideoSetting::Graphics => {
                if self.graphics_fancy {
                    "Fancy"
                } else {
                    "Fast"
                }
            }
            VideoSetting::RenderDistance => {
                ["Far", "Normal", "Short", "Tiny"][usize::from(self.render_distance.min(3))]
            }
            VideoSetting::FramerateLimit => {
                ["Max FPS", "Balanced", "Power saver"][usize::from(self.framerate_limit.min(2))]
            }
            VideoSetting::GuiScale => {
                ["Auto", "Small", "Normal", "Large"][usize::from(self.gui_scale.min(3))]
            }
            VideoSetting::AmbientOcclusion => {
                if self.ambient_occlusion {
                    "ON"
                } else {
                    "OFF"
                }
            }
            VideoSetting::Anaglyph => {
                if self.anaglyph {
                    "ON"
                } else {
                    "OFF"
                }
            }
            VideoSetting::ViewBobbing => {
                if self.view_bobbing {
                    "ON"
                } else {
                    "OFF"
                }
            }
            VideoSetting::AdvancedOpengl => {
                if self.advanced_opengl {
                    "ON"
                } else {
                    "OFF"
                }
            }
        };
        format!("{base}: {suffix}")
    }
}

/// `kv.w` key codes in native order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyBindings {
    codes: [i32; 10],
}

impl Default for KeyBindings {
    fn default() -> Self {
        let mut codes = [0; 10];
        for binding in KeyBinding::ALL {
            codes[binding.index()] = binding.default_code();
        }
        Self { codes }
    }
}

impl KeyBindings {
    pub const MIN_CODE: i32 = 0;
    pub const MAX_CODE: i32 = 255;

    pub fn code(self, binding: KeyBinding) -> i32 {
        self.codes[binding.index()]
    }

    pub fn key_name(self, binding: KeyBinding) -> String {
        key_name(self.code(binding))
    }

    /// Validated write: an out-of-range code is rejected and nothing changes.
    pub fn set(&mut self, binding: KeyBinding, code: i32) -> Result<(), String> {
        if !(Self::MIN_CODE..=Self::MAX_CODE).contains(&code) {
            return Err(format!(
                "key code must be {}..={}, got {code}",
                Self::MIN_CODE,
                Self::MAX_CODE
            ));
        }
        self.codes[binding.index()] = code;
        Ok(())
    }

    /// Restores the pinned `qb` constructor defaults.
    pub fn reset(&mut self) {
        *self = Self::default();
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
    pub video: VideoValues,
    pub keys: KeyBindings,
}

impl Default for GameSettings {
    // Pinned defaults: music:1.0, sound:1.0, invertYMouse:false,
    // mouseSensitivity:0.5, difficulty:2, plus the video/key defaults above.
    fn default() -> Self {
        Self {
            music: 1.0,
            sound: 1.0,
            invert_mouse: false,
            sensitivity: 0.5,
            difficulty: 2,
            video: VideoValues::default(),
            keys: KeyBindings::default(),
        }
    }
}

impl GameSettings {
    pub fn clamp(&mut self) {
        self.music = self.music.clamp(0.0, 1.0);
        self.sound = self.sound.clamp(0.0, 1.0);
        self.sensitivity = self.sensitivity.clamp(0.0, 1.0);
        self.difficulty = self.difficulty.min(3);
        self.video.clamp();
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

/// One modeled `kv` field. `NATIVE_FIELDS` is the `kv.b()` write order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Setting(Setting),
    Video(VideoSetting),
    Key(KeyBinding),
}

/// The 23 modeled fields in native `kv.b()` order (skin and lastServer are
/// preserved as raw lines but not modeled).
const NATIVE_FIELDS: [Field; 23] = [
    Field::Setting(Setting::Music),
    Field::Setting(Setting::Sound),
    Field::Setting(Setting::InvertMouse),
    Field::Setting(Setting::Sensitivity),
    Field::Video(VideoSetting::RenderDistance),
    Field::Video(VideoSetting::GuiScale),
    Field::Video(VideoSetting::ViewBobbing),
    Field::Video(VideoSetting::Anaglyph),
    Field::Video(VideoSetting::AdvancedOpengl),
    Field::Video(VideoSetting::FramerateLimit),
    Field::Setting(Setting::Difficulty),
    Field::Video(VideoSetting::Graphics),
    Field::Video(VideoSetting::AmbientOcclusion),
    Field::Key(KeyBinding::Forward),
    Field::Key(KeyBinding::Left),
    Field::Key(KeyBinding::Back),
    Field::Key(KeyBinding::Right),
    Field::Key(KeyBinding::Jump),
    Field::Key(KeyBinding::Sneak),
    Field::Key(KeyBinding::Drop),
    Field::Key(KeyBinding::Inventory),
    Field::Key(KeyBinding::Chat),
    Field::Key(KeyBinding::Fog),
];

#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Known(Field),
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
            entries: NATIVE_FIELDS.into_iter().map(Entry::Known).collect(),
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
            let field = if let Some(setting) = Setting::from_key(name) {
                match setting {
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
                }
                .map(|()| Field::Setting(setting))
            } else if let Some(video) = VideoSetting::from_key(name) {
                parse_video_value(video, value).and_then(|value| {
                    let (low, high) = VideoValues::range(video);
                    settings
                        .video
                        .set(video, value.clamp(low, high))
                        .ok()
                        .map(|()| Field::Video(video))
                })
            } else if let Some(binding) = KeyBinding::from_options_key(name) {
                value.parse::<i32>().ok().and_then(|code| {
                    settings
                        .keys
                        .set(binding, code)
                        .ok()
                        .map(|()| Field::Key(binding))
                })
            } else {
                None
            };
            if let Some(field) = field {
                settings.clamp();
                entries.retain(|entry| *entry != Entry::Known(field));
                entries.push(Entry::Known(field));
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
                Entry::Known(field) => write_field(&mut out, self.settings, *field),
                Entry::Raw(line) => {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
        // `kv.b()` always writes every modeled field; append ones the file
        // did not contain in the native order.
        for field in NATIVE_FIELDS {
            if !self.entries.contains(&Entry::Known(field)) {
                write_field(&mut out, self.settings, field);
            }
        }
        out
    }

    /// Validated video write: the value is rejected atomically when out of
    /// range; the field is appended to the file model when it was absent.
    pub fn set_video(&mut self, setting: VideoSetting, value: i32) -> Result<(), String> {
        let mut video = self.settings.video;
        video.set(setting, value)?;
        self.settings.video = video;
        let field = Field::Video(setting);
        if !self.entries.contains(&Entry::Known(field)) {
            self.entries.push(Entry::Known(field));
        }
        Ok(())
    }

    /// Viewer extension: restore the native default key codes.
    pub fn reset_keys(&mut self) {
        self.settings.keys.reset();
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

fn format_video_value(video: VideoValues, setting: VideoSetting) -> String {
    if setting.is_boolean() {
        (video.value(setting) != 0).to_string()
    } else {
        video.value(setting).to_string()
    }
}

/// Native booleans are written as `true`/`false`; the other video fields are
/// integers.  Anything else is malformed and stays a raw line.
fn parse_video_value(setting: VideoSetting, value: &str) -> Option<i32> {
    if setting.is_boolean() {
        match value {
            "true" => Some(1),
            "false" => Some(0),
            _ => None,
        }
    } else {
        value.parse().ok()
    }
}

fn write_field(out: &mut String, settings: GameSettings, field: Field) {
    match field {
        Field::Setting(setting) => out.push_str(&format!(
            "{}:{}\n",
            setting.key(),
            format_value(settings, setting)
        )),
        Field::Video(video) => out.push_str(&format!(
            "{}:{}\n",
            video.key(),
            format_video_value(settings.video, video)
        )),
        Field::Key(binding) => out.push_str(&format!(
            "key_{}:{}\n",
            binding.name(),
            settings.keys.code(binding)
        )),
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

    #[test]
    fn video_defaults_and_labels_match_the_pinned_kv_strings() {
        let video = VideoValues::default();
        let expected = [
            (VideoSetting::Graphics, "Graphics: Fancy"),
            (VideoSetting::RenderDistance, "Render Distance: Far"),
            (VideoSetting::AmbientOcclusion, "Smooth Lighting: ON"),
            (VideoSetting::FramerateLimit, "Performance: Balanced"),
            (VideoSetting::Anaglyph, "3D Anaglyph: OFF"),
            (VideoSetting::ViewBobbing, "View Bobbing: ON"),
            (VideoSetting::GuiScale, "GUI Scale: Auto"),
            (VideoSetting::AdvancedOpengl, "Advanced OpenGL: OFF"),
        ];
        for (setting, label) in expected {
            assert_eq!(video.label(setting), label);
        }
        assert_eq!(
            VideoSetting::ALL.map(VideoSetting::id),
            [10, 4, 11, 8, 6, 5, 12, 7]
        );
    }

    #[test]
    fn video_activate_cycles_like_kv() {
        let mut video = VideoValues::default();
        video.activate(VideoSetting::Graphics);
        assert!(!video.graphics_fancy);
        video.activate(VideoSetting::RenderDistance);
        assert_eq!(video.render_distance, 1);
        for _ in 0..3 {
            video.activate(VideoSetting::RenderDistance);
        }
        assert_eq!(video.render_distance, 0);
        video.activate(VideoSetting::FramerateLimit);
        assert_eq!(video.framerate_limit, 2);
        video.activate(VideoSetting::FramerateLimit);
        assert_eq!(video.framerate_limit, 0);
        video.activate(VideoSetting::GuiScale);
        assert_eq!(video.gui_scale, 1);
        video.activate(VideoSetting::AmbientOcclusion);
        assert!(!video.ambient_occlusion);
        video.activate(VideoSetting::Anaglyph);
        assert!(video.anaglyph);
        video.activate(VideoSetting::ViewBobbing);
        assert!(!video.view_bobbing);
        video.activate(VideoSetting::AdvancedOpengl);
        assert!(video.advanced_opengl);
    }

    #[test]
    fn video_set_rejects_invalid_values_atomically() {
        let mut video = VideoValues::default();
        for (setting, value) in [
            (VideoSetting::RenderDistance, 4),
            (VideoSetting::GuiScale, -1),
            (VideoSetting::FramerateLimit, 3),
            (VideoSetting::Graphics, 2),
        ] {
            let before = video;
            assert!(video.set(setting, value).is_err());
            assert_eq!(video, before);
        }
        assert!(video.set(VideoSetting::GuiScale, 3).is_ok());
        assert_eq!(video.gui_scale, 3);
        assert_eq!(video.label(VideoSetting::GuiScale), "GUI Scale: Large");
    }

    #[test]
    fn key_bindings_have_native_defaults_and_validated_codes() {
        let mut keys = KeyBindings::default();
        assert_eq!(
            KeyBinding::ALL.map(|binding| keys.code(binding)),
            [17, 30, 31, 32, 57, 42, 16, 18, 20, 33]
        );
        assert_eq!(
            KeyBinding::ALL.map(|binding| keys.key_name(binding)),
            ["W", "A", "S", "D", "SPACE", "LSHIFT", "Q", "E", "T", "F"]
        );
        let before = keys;
        assert!(keys.set(KeyBinding::Jump, 256).is_err());
        assert!(keys.set(KeyBinding::Jump, -1).is_err());
        assert_eq!(keys, before);
        assert!(keys.set(KeyBinding::Jump, 12).is_ok());
        assert_eq!(keys.code(KeyBinding::Jump), 12);
        keys.reset();
        assert_eq!(keys.code(KeyBinding::Jump), 57);
        assert_eq!(key_name(999), "KEY999");
    }

    #[test]
    fn default_options_serialize_every_modeled_field_in_native_order() {
        let text = Options::default().serialize();
        let expected = [
            "music:1.0",
            "sound:1.0",
            "invertYMouse:false",
            "mouseSensitivity:0.5",
            "viewDistance:0",
            "guiScale:0",
            "bobView:true",
            "anaglyph3d:false",
            "advancedOpengl:false",
            "fpsLimit:1",
            "difficulty:2",
            "fancyGraphics:true",
            "ao:true",
            "key_key.forward:17",
            "key_key.left:30",
            "key_key.back:31",
            "key_key.right:32",
            "key_key.jump:57",
            "key_key.sneak:42",
            "key_key.drop:16",
            "key_key.inventory:18",
            "key_key.chat:20",
            "key_key.fog:33",
        ];
        assert_eq!(text.lines().collect::<Vec<_>>(), expected);
        assert_eq!(Options::parse(&text).serialize(), text);
    }

    #[test]
    fn parse_applies_video_and_key_lines_and_preserves_file_order() {
        let options = Options::parse(
            "music:0.5\nviewDistance:2\nfancyGraphics:false\nkey_key.forward:44\nunknown:1\n",
        );
        assert_eq!(options.settings.video.render_distance, 2);
        assert!(!options.settings.video.graphics_fancy);
        assert_eq!(options.settings.keys.code(KeyBinding::Forward), 44);
        let text = options.serialize();
        assert!(text.starts_with(
            "music:0.5\nviewDistance:2\nfancyGraphics:false\nkey_key.forward:44\nunknown:1\n"
        ));
        assert_eq!(Options::parse(&text).serialize(), text);
    }

    #[test]
    fn out_of_range_video_clamps_and_bad_key_lines_stay_raw() {
        let options = Options::parse("viewDistance:9\nkey_key.forward:999\nbobView:maybe\n");
        assert_eq!(options.settings.video.render_distance, 3);
        assert_eq!(options.settings.keys.code(KeyBinding::Forward), 17);
        let text = options.serialize();
        assert!(text.contains("viewDistance:3\n"));
        assert!(text.contains("key_key.forward:999\n"));
        assert!(text.contains("bobView:maybe\n"));
        // The modeled default is appended next to the preserved bad line.
        assert!(text.contains("key_key.forward:17\n"));
        assert!(text.contains("bobView:true\n"));
    }

    #[test]
    fn options_set_video_and_reset_keys_are_validated() {
        let mut options = Options::default();
        assert!(options.set_video(VideoSetting::GuiScale, 4).is_err());
        assert_eq!(options.settings.video.gui_scale, 0);
        assert!(options.set_video(VideoSetting::GuiScale, 3).is_ok());
        assert_eq!(options.settings.video.gui_scale, 3);
        assert_eq!(options.serialize().matches("guiScale:").count(), 1);
        options.settings.keys.set(KeyBinding::Chat, 1).unwrap();
        options.reset_keys();
        assert_eq!(options.settings.keys.code(KeyBinding::Chat), 20);
    }
}
