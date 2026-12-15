//! Native `fj` (GuiCreateWorld) geometry, text-field state and actions.
//!
//! Layout is pinned by `tests/fixtures/client_ui/layout.tsv`:
//! - Create id 0 and Cancel id 1 at `w/2-100`, `h/4+108`/`h/4+132`, `200x20`;
//! - name field `(w/2-100, 60, 200, 20)` max 32 and seed field
//!   `(w/2-100, 116, 200, 20)` without a limit;
//! - anchors: title `(w/2, h/4-40)`, name label `(w/2-100, 47)`, folder label
//!   `(w/2-100, 85)`, seed label `(w/2-100, 104)`, seed info `(w/2-100, 140)`.
//!
//! Beta 1.7.3 `ro` has no cursor movement: typing appends and backspace removes
//! the last character. Field focus switching by Tab is a documented viewer
//! extension because the pinned native screen has no keyboard focus walk.

use crate::world_create;

pub const CREATE_ID: u32 = 0;
pub const CANCEL_ID: u32 = 1;
pub const NAME_MAX_LENGTH: usize = world_create::NAME_MAX_LENGTH;
/// Native `ro.a(0)`: no limit on the seed field.
pub const SEED_MAX_LENGTH: usize = 0;

pub const TITLE: &str = "Create New World";
pub const NAME_LABEL: &str = "World Name";
pub const FOLDER_PREFIX: &str = "Will be saved in:";
pub const SEED_LABEL: &str = "Seed for the World Generator";
pub const SEED_INFO: &str = "Leave blank for a random seed";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Seed,
}

/// One native `ro` text field: text plus its max length in UTF-16 units
/// (0 means unlimited, `ro.a(0)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextField {
    text: String,
    max_length: usize,
}

impl TextField {
    pub fn new(text: &str, max_length: usize) -> Self {
        Self {
            text: text.to_owned(),
            max_length,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Native `ro.a(CI)`: append a printable character while below the limit.
    /// The limit counts UTF-16 units like Java `String.length()`.
    pub fn push(&mut self, character: char) -> bool {
        if character < ' ' || character == '\u{7f}' {
            return false;
        }
        let length = self.text.encode_utf16().count();
        if self.max_length != 0 && length + character.len_utf16() > self.max_length {
            return false;
        }
        self.text.push(character);
        true
    }

    /// Native backspace: remove the last character (there is no cursor).
    pub fn backspace(&mut self) -> bool {
        self.text.pop().is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateWorldState {
    pub name: TextField,
    pub seed: TextField,
    pub focus: Field,
}

impl CreateWorldState {
    pub fn new() -> Self {
        Self {
            name: TextField::new("New World", NAME_MAX_LENGTH),
            seed: TextField::new("", SEED_MAX_LENGTH),
            focus: Field::Name,
        }
    }

    fn focused_mut(&mut self) -> &mut TextField {
        match self.focus {
            Field::Name => &mut self.name,
            Field::Seed => &mut self.seed,
        }
    }

    pub fn type_char(&mut self, character: char) -> bool {
        self.focused_mut().push(character)
    }

    pub fn backspace(&mut self) -> bool {
        self.focused_mut().backspace()
    }

    /// Viewer extension: Tab moves focus between the two native fields.
    pub fn next_field(&mut self) {
        self.focus = match self.focus {
            Field::Name => Field::Seed,
            Field::Seed => Field::Name,
        };
    }
}

impl Default for CreateWorldState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub label: &'static str,
}

impl Button {
    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// Native `fj.b()` plain buttons: Create id 0 then Cancel id 1.
pub fn buttons(width: u32, height: u32) -> [Button; 2] {
    let x = (width / 2) as f32 - 100.0;
    let quarter = (height / 4) as f32;
    [
        Button {
            id: CREATE_ID,
            x,
            y: quarter + 108.0,
            width: 200.0,
            height: 20.0,
            label: TITLE,
        },
        Button {
            id: CANCEL_ID,
            x,
            y: quarter + 132.0,
            width: 200.0,
            height: 20.0,
            label: "Cancel",
        },
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldWidget {
    pub field: Field,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub max_length: usize,
}

impl FieldWidget {
    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// Native `fj.b()` text fields: name then seed.
pub fn fields(width: u32, _height: u32) -> [FieldWidget; 2] {
    let x = (width / 2) as f32 - 100.0;
    [
        FieldWidget {
            field: Field::Name,
            x,
            y: 60.0,
            width: 200.0,
            height: 20.0,
            max_length: NAME_MAX_LENGTH,
        },
        FieldWidget {
            field: Field::Seed,
            x,
            y: 116.0,
            width: 200.0,
            height: 20.0,
            max_length: SEED_MAX_LENGTH,
        },
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchors {
    pub title: [f32; 2],
    pub name_label: [f32; 2],
    pub folder_label: [f32; 2],
    pub seed_label: [f32; 2],
    pub seed_info: [f32; 2],
}

pub fn anchors(width: u32, height: u32) -> Anchors {
    let x = (width / 2) as f32 - 100.0;
    Anchors {
        title: [(width / 2) as f32, (height / 4) as f32 - 40.0],
        name_label: [x, 47.0],
        folder_label: [x, 85.0],
        seed_label: [x, 104.0],
        seed_info: [x, 140.0],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Focus(Field),
    Create,
    Cancel,
    None,
}

/// Native `fj.a(ke)` plus text-field focus on click.
pub fn click(state: &mut CreateWorldState, width: u32, height: u32, x: f32, y: f32) -> Action {
    if let Some(button) = buttons(width, height)
        .into_iter()
        .find(|button| button.contains(x, y))
    {
        return match button.id {
            CREATE_ID => Action::Create,
            CANCEL_ID => Action::Cancel,
            _ => Action::None,
        };
    }
    if let Some(widget) = fields(width, height)
        .into_iter()
        .find(|field| field.contains(x, y))
    {
        state.focus = widget.field;
        return Action::Focus(widget.field);
    }
    Action::None
}

/// Routing decision of one Create World action. `main` uses this directly so
/// Cancel always returns to the world list and Create starts the world load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageTransition {
    Stay,
    StartWorld,
    BackToWorldList,
}

pub fn transition(action: Action) -> PageTransition {
    match action {
        Action::Focus(_) | Action::None => PageTransition::Stay,
        Action::Create => PageTransition::StartWorld,
        Action::Cancel => PageTransition::BackToWorldList,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_geometry_matches_the_fixture_formulas() {
        let buttons = buttons(320, 240);
        assert_eq!(
            (
                buttons[0].id,
                buttons[0].x,
                buttons[0].y,
                buttons[0].width,
                buttons[0].height
            ),
            (0, 60.0, 168.0, 200.0, 20.0)
        );
        assert_eq!((buttons[1].id, buttons[1].y), (1, 192.0));
        let fields = fields(320, 240);
        assert_eq!((fields[0].y, fields[0].max_length), (60.0, 32));
        assert_eq!((fields[1].y, fields[1].max_length), (116.0, 0));
        assert_eq!(anchors(320, 240).title, [160.0, 20.0]);
        assert_eq!(anchors(854, 480).title, [427.0, 80.0]);
    }

    #[test]
    fn name_field_stops_at_32_utf16_units_while_seed_is_unlimited() {
        let mut state = CreateWorldState::new();
        state.name = TextField::new("", NAME_MAX_LENGTH);
        let accepted = (0..40).filter(|_| state.type_char('a')).count();
        assert_eq!(accepted, 32);
        assert_eq!(state.name.text().len(), 32);
        state.next_field();
        for _ in 0..400 {
            assert!(state.type_char('b'));
        }
        assert_eq!(state.seed.text().len(), 400);
        assert!(state.backspace());
        assert_eq!(state.seed.text().len(), 399);
    }

    #[test]
    fn click_focuses_fields_and_dispatches_buttons() {
        let mut state = CreateWorldState::new();
        let seed = fields(854, 480)[1];
        assert_eq!(
            click(&mut state, 854, 480, seed.x + 5.0, seed.y + 5.0),
            Action::Focus(Field::Seed)
        );
        assert_eq!(state.focus, Field::Seed);
        let cancel = buttons(854, 480)[1];
        assert_eq!(
            click(&mut state, 854, 480, cancel.x + 1.0, cancel.y + 1.0),
            Action::Cancel
        );
        let create = buttons(854, 480)[0];
        assert_eq!(
            click(&mut state, 854, 480, create.x + 1.0, create.y + 1.0),
            Action::Create
        );
        assert_eq!(click(&mut state, 854, 480, 0.0, 0.0), Action::None);
    }

    #[test]
    fn cancel_routes_back_to_the_world_list() {
        assert_eq!(transition(Action::Cancel), PageTransition::BackToWorldList);
        assert_eq!(transition(Action::Create), PageTransition::StartWorld);
        assert_eq!(transition(Action::Focus(Field::Name)), PageTransition::Stay);
        assert_eq!(transition(Action::None), PageTransition::Stay);
    }
}
