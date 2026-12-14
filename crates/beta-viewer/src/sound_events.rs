//! Beta 1.7.3 sound-pool normalization, deterministic selection and sound events.
//!
//! This mirrors the observable behaviour of the original `hr` (SoundPool),
//! `bh` (SoundPoolEntry) and the sound path of `yo` (SoundManager) from the
//! pinned client JAR:
//!
//! * `hr.a(String, File)` normalizes a file name, then appends one `bh` to the
//!   per-key list in `hr.d` and to the global list `hr.e`;
//! * `hr.a(String)` picks one entry of a key list with `hr.c.nextInt(size)` and
//!   `hr.a()` does the same on the global list;
//! * `yo.b(String, ...)` looks the key up, picks an entry, then drops the event
//!   when the volume is not positive and clamps the volume to `1.0` for the
//!   source.
//!
//! Normalization is reproduced on UTF-16 code units, exactly like Java
//! `String.charAt`: cut at the first `.`, then while `hr.b` is set strip a last
//! code unit accepted by `Character.isDigit(char)`, then replace `/` with `.`.
//! A name without a dot, or a digit-strip that runs past the start, throws
//! `StringIndexOutOfBoundsException` in the original and is
//! [`SoundError::InvalidName`] here; nothing is registered in that case. Case
//! is preserved.
//!
//! The random stream is [`JavaRandom`], the same LCG as `java.util.Random`.
//! Seeding it is a replay protocol, not the game's unseeded random order.
//! There is no mixer, no audio output, no streaming and no distance
//! attenuation in this module.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use beta_core::java_random::JavaRandom;

/// A rejected sound-pool operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundError {
    /// Native `hr` throws `StringIndexOutOfBoundsException`: the name has no
    /// `.`, or the digit-stripping loop reached an empty prefix.
    InvalidName,
    /// Rust-side event validation: the volume must be finite and non-negative.
    InvalidVolume,
    /// Rust-side event validation: the pitch must be finite and positive.
    InvalidPitch,
    /// `hr.d`/`hr.e` are Java lists, limited to `Integer.MAX_VALUE` entries.
    PoolFull,
}

impl fmt::Display for SoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName => f.write_str("sound name cannot be normalized"),
            Self::InvalidVolume => f.write_str("sound volume must be finite and non-negative"),
            Self::InvalidPitch => f.write_str("sound pitch must be finite and positive"),
            Self::PoolFull => f.write_str("sound pool exceeds the Java list limit"),
        }
    }
}

impl Error for SoundError {}

/// `Character.isDigit(char)` for one UTF-16 code unit (Java 17, BMP ranges).
///
/// Only decimal digits (Unicode category `Nd`) stored in one BMP code unit are
/// digits for Java's `char` overload. Supplementary digits are seen by
/// `String.charAt` as a lone surrogate, so the native loop does not strip
/// them; keeping the check on code units reproduces that.
fn is_java_digit(unit: u16) -> bool {
    matches!(
        unit,
        0x0030..=0x0039
            | 0x0660..=0x0669
            | 0x06F0..=0x06F9
            | 0x07C0..=0x07C9
            | 0x0966..=0x096F
            | 0x09E6..=0x09EF
            | 0x0A66..=0x0A6F
            | 0x0AE6..=0x0AEF
            | 0x0B66..=0x0B6F
            | 0x0BE6..=0x0BEF
            | 0x0C66..=0x0C6F
            | 0x0CE6..=0x0CEF
            | 0x0D66..=0x0D6F
            | 0x0DE6..=0x0DEF
            | 0x0E50..=0x0E59
            | 0x0ED0..=0x0ED9
            | 0x0F20..=0x0F29
            | 0x1040..=0x1049
            | 0x1090..=0x1099
            | 0x17E0..=0x17E9
            | 0x1810..=0x1819
            | 0x1946..=0x194F
            | 0x19D0..=0x19D9
            | 0x1A80..=0x1A89
            | 0x1A90..=0x1A99
            | 0x1B50..=0x1B59
            | 0x1BB0..=0x1BB9
            | 0x1C40..=0x1C49
            | 0x1C50..=0x1C59
            | 0xA620..=0xA629
            | 0xA8D0..=0xA8D9
            | 0xA900..=0xA909
            | 0xA9D0..=0xA9D9
            | 0xA9F0..=0xA9F9
            | 0xAA50..=0xAA59
            | 0xABF0..=0xABF9
            | 0xFF10..=0xFF19
    )
}

/// Normalizes one registered file name exactly like native `hr.a(String, File)`.
///
/// `strip_digits` is the public `hr.b` flag. The result is the `hr.d` map key;
/// the original name is kept by the caller and stored in [`SoundEntry::name`].
pub fn normalize_name(name: &str, strip_digits: bool) -> Result<String, SoundError> {
    let dot = name.find('.').ok_or(SoundError::InvalidName)?;
    let mut prefix = &name[..dot];
    if strip_digits {
        loop {
            let Some(last) = prefix.chars().next_back() else {
                // Native `charAt(length - 1)` throws once the prefix is empty.
                return Err(SoundError::InvalidName);
            };
            let mut units = [0_u16; 2];
            let encoded = last.encode_utf16(&mut units);
            if !is_java_digit(encoded[encoded.len() - 1]) {
                break;
            }
            prefix = &prefix[..prefix.len() - last.len_utf8()];
        }
    }
    Ok(prefix.replace('/', "."))
}

/// One `bh` (SoundPoolEntry) plus the map key it was filed under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundEntry {
    /// `bh.a`: the name as registered, before normalization.
    pub name: String,
    /// The normalized `hr.d` key that owns this entry (derived, not a `bh` field).
    pub key: String,
    /// Registration order in `hr.e` (the oracle's `ordinal` column).
    pub ordinal: usize,
}

/// One sound event: pool key plus the native volume and pitch arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundEvent {
    /// Pool key, already normalized (native `yo` does not normalize on lookup).
    pub name: String,
    /// Native volume argument.
    pub volume: f32,
    /// Native pitch argument.
    pub pitch: f32,
}

impl SoundEvent {
    /// Builds a validated event.
    pub fn new(name: impl Into<String>, volume: f32, pitch: f32) -> Result<Self, SoundError> {
        let event = Self {
            name: name.into(),
            volume,
            pitch,
        };
        event.validate()?;
        Ok(event)
    }

    /// Rust-side validation; the native `yo` path does not check these values.
    fn validate(&self) -> Result<(), SoundError> {
        if self.name.is_empty() {
            return Err(SoundError::InvalidName);
        }
        if !self.volume.is_finite() || self.volume < 0.0 {
            return Err(SoundError::InvalidVolume);
        }
        if !self.pitch.is_finite() || self.pitch <= 0.0 {
            return Err(SoundError::InvalidPitch);
        }
        Ok(())
    }
}

/// One resolved sound event.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedSound {
    /// `bh.a` of the selected entry: the original file name.
    pub name: String,
    /// Volume handed to the source; native clamps it to `1.0`.
    pub volume: f32,
    /// Pitch handed to the source unchanged.
    pub pitch: f32,
}

/// The original sound pool: normalized map, global list and its `Random`.
#[derive(Debug, Clone)]
pub struct SoundPool {
    /// `hr.b`: strip trailing digits during normalization.
    strips_digits: bool,
    /// `hr.e`: every registered entry in registration order.
    entries: Vec<SoundEntry>,
    /// `hr.d`: normalized key to entry ordinals, in registration order.
    by_key: BTreeMap<String, Vec<usize>>,
    /// `hr.c`: the pool's own random stream.
    random: JavaRandom,
}

impl Default for SoundPool {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundPool {
    /// Empty pool with digit stripping enabled (`hr.b`) and seed 0.
    ///
    /// Native `hr.<init>` uses an unseeded `new Random()`; the deterministic
    /// default seed is a Rust-side choice for replayable tests.
    #[must_use]
    pub fn new() -> Self {
        Self {
            strips_digits: true,
            entries: Vec::new(),
            by_key: BTreeMap::new(),
            random: JavaRandom::new(0),
        }
    }

    /// Empty pool seeded like `hr.c.setSeed(seed)`.
    #[must_use]
    pub fn with_seed(seed: i64) -> Self {
        let mut pool = Self::new();
        pool.set_seed(seed);
        pool
    }

    /// Re-seeds the pool's random stream (`java.util.Random.setSeed`).
    pub fn set_seed(&mut self, seed: i64) {
        self.random.set_seed(seed);
    }

    /// Sets the native `hr.b` digit-stripping flag.
    pub fn set_digit_stripping(&mut self, enabled: bool) {
        self.strips_digits = enabled;
    }

    /// Returns the native `hr.b` digit-stripping flag.
    #[must_use]
    pub fn digit_stripping(&self) -> bool {
        self.strips_digits
    }

    /// `hr.a(String, File)`: normalizes `name`, then files the entry under its
    /// key and appends it to the global list.
    ///
    /// Returns the registration ordinal. An invalid name changes neither list,
    /// nor the registration counter, nor the random state.
    pub fn register(&mut self, name: &str) -> Result<usize, SoundError> {
        let key = normalize_name(name, self.strips_digits)?;
        if self.entries.len() >= i32::MAX as usize {
            return Err(SoundError::PoolFull);
        }
        let ordinal = self.entries.len();
        self.by_key.entry(key.clone()).or_default().push(ordinal);
        self.entries.push(SoundEntry {
            name: name.to_owned(),
            key,
            ordinal,
        });
        Ok(ordinal)
    }

    /// `hr.a(String)`: one uniformly chosen entry of a key list.
    ///
    /// An absent key returns `None` without touching the random stream, like
    /// the native map lookup followed by its null check.
    pub fn select(&mut self, key: &str) -> Option<&SoundEntry> {
        let indices = self.by_key.get(key)?;
        let bound = indices.len() as i32;
        debug_assert!(bound > 0);
        let index = self.random.next_int_bound(bound).ok()?;
        let ordinal = indices[index as usize];
        self.entries.get(ordinal)
    }

    /// `hr.a()`: one uniformly chosen entry of the global list.
    ///
    /// An empty pool returns `None` without touching the random stream.
    pub fn select_any(&mut self) -> Option<&SoundEntry> {
        if self.entries.is_empty() {
            return None;
        }
        let bound = self.entries.len() as i32;
        debug_assert!(bound > 0);
        let index = self.random.next_int_bound(bound).ok()?;
        self.entries.get(index as usize)
    }

    /// Resolves one sound event through the pool.
    ///
    /// Validation happens before any random draw, so an invalid event is
    /// rejected atomically. An absent key returns `Ok(None)` without touching
    /// the random stream. Otherwise one entry is selected first and a
    /// non-positive volume then returns `Ok(None)`, matching `yo`'s order
    /// (selection precedes the volume check). The returned volume is clamped to
    /// `1.0` like the native source volume.
    pub fn resolve(&mut self, event: &SoundEvent) -> Result<Option<ResolvedSound>, SoundError> {
        event.validate()?;
        let Some(entry) = self.select(&event.name) else {
            return Ok(None);
        };
        let name = entry.name.clone();
        if event.volume <= 0.0 {
            return Ok(None);
        }
        Ok(Some(ResolvedSound {
            name,
            volume: event.volume.min(1.0),
            pitch: event.pitch,
        }))
    }

    /// Number of registered entries (`hr.a`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing has been registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every registered entry in registration order (`hr.e`).
    #[must_use]
    pub fn entries(&self) -> &[SoundEntry] {
        &self.entries
    }

    /// Number of entries filed under one normalized key (`hr.d` list size).
    #[must_use]
    pub fn key_count(&self, key: &str) -> usize {
        self.by_key.get(key).map_or(0, Vec::len)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    const NATIVE_TSV: &str = include_str!("../../../tests/fixtures/sound_pool/native.tsv");
    const SELECT_KEY: &str = "sound.mob.pig.say";
    const ABSENT_KEY: &str = "sound.mob.pig.absent";

    #[derive(Debug, Clone, Copy)]
    struct Row<'a> {
        kind: &'a str,
        input: &'a str,
        seed: &'a str,
        call: &'a str,
        output: &'a str,
        normalized: &'a str,
        ordinal: &'a str,
    }

    fn fixture_rows() -> Vec<Row<'static>> {
        let mut lines = NATIVE_TSV.lines();
        let header = lines.next().expect("native.tsv header");
        assert!(header.starts_with("#SOUND_POOL_NATIVE 1 "));
        assert_eq!(
            lines.next(),
            Some("#row kind input seed call output normalized ordinal")
        );
        let rows: Vec<Row<'static>> = lines
            .map(|line| {
                let parts: Vec<&str> = line.split('\t').collect();
                assert_eq!(parts.len(), 7, "native row: {line}");
                Row {
                    kind: parts[0],
                    input: parts[1],
                    seed: parts[2],
                    call: parts[3],
                    output: parts[4],
                    normalized: parts[5],
                    ordinal: parts[6],
                }
            })
            .collect();
        assert_eq!(rows.len(), 69, "the pinned fixture has 69 rows");
        rows
    }

    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    struct Counts {
        total: usize,
        norm: usize,
        reject: usize,
        no_strip: usize,
        probe: usize,
        select: usize,
        global: usize,
    }

    /// A deliberately wrong driver; each variant must make the replay fail.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Mutation {
        None,
        /// Seed every block one higher.
        Seed,
        /// Look up an absent key for every select row.
        SelectKey,
        /// Register the first two files in swapped order.
        RegistrationOrder,
        /// Keep digit stripping enabled for the no-strip registration.
        DigitStripping,
        /// Swap the first two entries of the selected key list.
        MapOrder,
        /// Swap the first two entries of the global list.
        GlobalOrder,
    }

    /// Replays the exact oracle scenario against [`SoundPool`].
    fn replay(mutation: Mutation) -> Result<Counts, String> {
        let rows = fixture_rows();
        let mut pool = SoundPool::with_seed(0);
        let mut counts = Counts::default();
        let mut registered = 0_usize;
        let mut expected_sizes: BTreeMap<String, usize> = BTreeMap::new();
        let mut call = 0_usize;
        for (position, row) in rows.iter().enumerate() {
            let line = position + 3;
            counts.total += 1;
            match row.kind {
                "probe_empty_global" => {
                    counts.probe += 1;
                    if pool.select_any().is_some() {
                        return Err(format!("line {line}: empty global pool returned an entry"));
                    }
                }
                "probe_empty_select" => {
                    counts.probe += 1;
                    if pool.select(row.input).is_some() {
                        return Err(format!("line {line}: empty map returned an entry"));
                    }
                }
                "norm" => {
                    counts.norm += 1;
                    let name = if mutation == Mutation::RegistrationOrder {
                        match registered {
                            0 => "sound/mob/pig/say2.ogg",
                            1 => "sound/mob/pig/say1.ogg",
                            _ => row.input,
                        }
                    } else {
                        row.input
                    };
                    let ordinal = pool
                        .register(name)
                        .map_err(|error| format!("line {line}: register failed: {error}"))?;
                    if ordinal != registered {
                        return Err(format!("line {line}: ordinal {ordinal} != {registered}"));
                    }
                    let entry = &pool.entries()[ordinal];
                    if entry.name != row.input {
                        return Err(format!(
                            "line {line}: entry name {} != {}",
                            entry.name, row.input
                        ));
                    }
                    if entry.key != row.normalized {
                        return Err(format!(
                            "line {line}: key {} != {}",
                            entry.key, row.normalized
                        ));
                    }
                    *expected_sizes.entry(row.normalized.to_owned()).or_default() += 1;
                    registered += 1;
                }
                "reject" => {
                    counts.reject += 1;
                    let before = (pool.len(), pool.digit_stripping());
                    match pool.register(row.input) {
                        Err(SoundError::InvalidName) => {}
                        other => {
                            return Err(format!(
                                "line {line}: expected InvalidName, got {other:?}"
                            ));
                        }
                    }
                    if (pool.len(), pool.digit_stripping()) != before {
                        return Err(format!(
                            "line {line}: rejected registration changed the pool"
                        ));
                    }
                }
                "norm_no_strip" => {
                    counts.no_strip += 1;
                    if mutation != Mutation::DigitStripping {
                        pool.set_digit_stripping(false);
                    }
                    let result = pool.register(row.input);
                    pool.set_digit_stripping(true);
                    let ordinal = result.map_err(|error| {
                        format!("line {line}: no-strip register failed: {error}")
                    })?;
                    let entry = &pool.entries()[ordinal];
                    if entry.key != row.normalized {
                        return Err(format!(
                            "line {line}: no-strip key {} != {}",
                            entry.key, row.normalized
                        ));
                    }
                    *expected_sizes.entry(row.normalized.to_owned()).or_default() += 1;
                    registered += 1;
                }
                "probe_missing" => {
                    counts.probe += 1;
                    if pool.select(row.input).is_some() {
                        return Err(format!("line {line}: absent key returned an entry"));
                    }
                    match mutation {
                        Mutation::MapOrder => {
                            pool.by_key
                                .get_mut(SELECT_KEY)
                                .expect("select key is registered")
                                .swap(0, 1);
                        }
                        Mutation::GlobalOrder => pool.entries.swap(0, 1),
                        _ => {}
                    }
                }
                "select" | "global" => {
                    let is_select = row.kind == "select";
                    if is_select {
                        counts.select += 1;
                    } else {
                        counts.global += 1;
                    }
                    if row.call == "0" {
                        call = 0;
                        let seed: i64 = row
                            .seed
                            .parse()
                            .map_err(|_| format!("line {line}: malformed seed"))?;
                        pool.set_seed(if mutation == Mutation::Seed {
                            seed + 1
                        } else {
                            seed
                        });
                    }
                    if row.call.parse::<usize>().ok() != Some(call) {
                        return Err(format!("line {line}: call {} != {call}", row.call));
                    }
                    let entry = if is_select {
                        let key = if mutation == Mutation::SelectKey {
                            ABSENT_KEY
                        } else {
                            SELECT_KEY
                        };
                        pool.select(key)
                    } else {
                        pool.select_any()
                    };
                    let entry =
                        entry.ok_or_else(|| format!("line {line}: selection returned None"))?;
                    if entry.name != row.output {
                        return Err(format!(
                            "line {line}: selected {} != {}",
                            entry.name, row.output
                        ));
                    }
                    if entry.ordinal.to_string() != row.ordinal {
                        return Err(format!(
                            "line {line}: ordinal {} != {}",
                            entry.ordinal, row.ordinal
                        ));
                    }
                    call += 1;
                }
                other => return Err(format!("line {line}: unknown kind {other}")),
            }
        }
        if registered != pool.len() {
            return Err(format!("{registered} registered != {} entries", pool.len()));
        }
        for (key, size) in expected_sizes {
            if pool.key_count(&key) != size {
                return Err(format!(
                    "key {key}: {} entries != {size}",
                    pool.key_count(&key)
                ));
            }
        }
        Ok(counts)
    }

    #[test]
    fn native_fixture_replays_every_row() {
        let counts = replay(Mutation::None).expect("native replay");
        assert_eq!(
            counts,
            Counts {
                total: 69,
                norm: 14,
                reject: 3,
                no_strip: 1,
                probe: 3,
                select: 24,
                global: 24,
            }
        );
    }

    #[test]
    fn wrong_seed_name_or_index_fails_the_replay() {
        for mutation in [
            Mutation::Seed,
            Mutation::SelectKey,
            Mutation::RegistrationOrder,
            Mutation::DigitStripping,
            Mutation::MapOrder,
            Mutation::GlobalOrder,
        ] {
            assert!(
                replay(mutation).is_err(),
                "{mutation:?} must be rejected by the native rows"
            );
        }
    }

    #[test]
    fn normalization_matches_the_native_rule() {
        assert_eq!(
            normalize_name("sound/mob/pig/say1.ogg", true).unwrap(),
            "sound.mob.pig.say"
        );
        assert_eq!(
            normalize_name("sound/mob/pig/say12.ogg", true).unwrap(),
            "sound.mob.pig.say"
        );
        assert_eq!(
            normalize_name("sound/mob/pig/say1x.ogg", true).unwrap(),
            "sound.mob.pig.say1x"
        );
        assert_eq!(
            normalize_name("Sound/Mob/Pig/Say1.OGG", true).unwrap(),
            "Sound.Mob.Pig.Say"
        );
        assert_eq!(normalize_name("foo.bar.ogg", true).unwrap(), "foo");
        assert_eq!(
            normalize_name("sound//double.ogg", true).unwrap(),
            "sound..double"
        );
        assert_eq!(
            normalize_name("sound/mob/pig/say9.ogg", false).unwrap(),
            "sound.mob.pig.say9"
        );
        assert_eq!(normalize_name("123.ogg", false).unwrap(), "123");
        assert_eq!(normalize_name(".ogg", false).unwrap(), "");
        for name in ["sound/mob/pig/noext", "123.ogg", ".ogg"] {
            assert_eq!(normalize_name(name, true), Err(SoundError::InvalidName));
        }
    }

    #[test]
    fn digit_check_uses_java_char_semantics() {
        // BMP decimal digits are digits for Character.isDigit(char) ...
        for unit in [u16::from(b'0'), 0x0663, 0xFF19] {
            assert!(is_java_digit(unit), "{unit:#06x}");
        }
        // ... while non-Nd characters and surrogate halves are not.
        for unit in [0x00B2, 0xD835] {
            assert!(!is_java_digit(unit), "{unit:#06x}");
        }
        // charAt sees a supplementary digit as its low surrogate, so it stays.
        let math_zero = '\u{1D7D8}';
        assert_eq!(
            normalize_name(&format!("a/{math_zero}.ogg"), true).unwrap(),
            format!("a.{math_zero}")
        );
        // A BMP Arabic-Indic digit is stripped like an ASCII one.
        assert_eq!(normalize_name("a/say\u{0663}.ogg", true).unwrap(), "a.say");
    }

    #[test]
    fn rejected_registration_is_atomic() {
        let mut pool = SoundPool::with_seed(7);
        pool.register("sound/mob/pig/say1.ogg").unwrap();
        let before = (pool.len(), pool.key_count(SELECT_KEY), pool.random.state());
        for name in ["123.ogg", "sound/mob/pig/noext", ".ogg"] {
            assert_eq!(pool.register(name), Err(SoundError::InvalidName));
        }
        assert_eq!(
            (pool.len(), pool.key_count(SELECT_KEY), pool.random.state(),),
            before
        );
    }

    #[test]
    fn colliding_names_share_one_key_in_registration_order() {
        let mut pool = SoundPool::new();
        for name in [
            "sound/mob/pig/say1.ogg",
            "sound/mob/pig/say2.ogg",
            "sound/mob/pig/say12.ogg",
        ] {
            pool.register(name).unwrap();
        }
        assert_eq!(pool.key_count(SELECT_KEY), 3);
        assert_eq!(pool.by_key[SELECT_KEY], [0, 1, 2]);
        let mut seen = BTreeSet::new();
        for seed in 0..64 {
            pool.set_seed(seed);
            seen.insert(pool.select(SELECT_KEY).unwrap().ordinal);
        }
        assert_eq!(seen, BTreeSet::from([0, 1, 2]));
    }

    #[test]
    fn absent_and_empty_selections_do_not_advance_the_random_stream() {
        let mut pool = SoundPool::with_seed(42);
        let state = pool.random.state();
        assert!(pool.select(SELECT_KEY).is_none());
        assert!(pool.select_any().is_none());
        assert_eq!(pool.random.state(), state);
        pool.register("sound/random/click.ogg").unwrap();
        assert!(pool.select(ABSENT_KEY).is_none());
        assert_eq!(pool.random.state(), state);
    }

    #[test]
    fn event_resolves_to_the_selected_entry_and_native_volume() {
        let mut pool = SoundPool::with_seed(0);
        pool.register("sound/mob/pig/say1.ogg").unwrap();
        let event = SoundEvent::new(SELECT_KEY, 1.5, 0.8).unwrap();
        let resolved = pool.resolve(&event).unwrap().expect("event resolves");
        assert_eq!(resolved.name, "sound/mob/pig/say1.ogg");
        assert_eq!(resolved.volume, 1.0);
        assert_eq!(resolved.pitch, 0.8);
    }

    #[test]
    fn absent_event_key_returns_none_without_drawing() {
        let mut pool = SoundPool::with_seed(5);
        pool.register("sound/mob/pig/say1.ogg").unwrap();
        let state = pool.random.state();
        let event = SoundEvent::new(ABSENT_KEY, 1.0, 1.0).unwrap();
        assert!(pool.resolve(&event).unwrap().is_none());
        assert_eq!(pool.random.state(), state);
    }

    #[test]
    fn zero_volume_selects_first_then_returns_no_sound() {
        let mut pool = SoundPool::with_seed(0);
        pool.register("sound/mob/pig/say1.ogg").unwrap();
        let event = SoundEvent::new(SELECT_KEY, 0.0, 1.0).unwrap();
        assert!(pool.resolve(&event).unwrap().is_none());
        // Native calls hr.a(String) before the volume check, so the draw is spent.
        let mut shadow = JavaRandom::new(0);
        shadow.next_int_bound(1).unwrap();
        assert_eq!(pool.random.state(), shadow.state());
    }

    #[test]
    fn invalid_events_are_rejected_without_drawing_randomness() {
        let mut pool = SoundPool::with_seed(9);
        pool.register("sound/mob/pig/say1.ogg").unwrap();
        let state = pool.random.state();
        let cases = [
            ("", 1.0, 1.0, SoundError::InvalidName),
            (SELECT_KEY, f32::NAN, 1.0, SoundError::InvalidVolume),
            (SELECT_KEY, -1.0, 1.0, SoundError::InvalidVolume),
            (SELECT_KEY, f32::INFINITY, 1.0, SoundError::InvalidVolume),
            (SELECT_KEY, 1.0, 0.0, SoundError::InvalidPitch),
            (SELECT_KEY, 1.0, f32::NAN, SoundError::InvalidPitch),
            (SELECT_KEY, 1.0, -1.0, SoundError::InvalidPitch),
        ];
        for (name, volume, pitch, expected) in cases {
            let event = SoundEvent {
                name: name.to_owned(),
                volume,
                pitch,
            };
            assert_eq!(
                pool.resolve(&event),
                Err(expected),
                "{name} {volume} {pitch}"
            );
            assert_eq!(pool.random.state(), state);
        }
        assert_eq!(
            SoundEvent::new(SELECT_KEY, f32::NAN, 1.0),
            Err(SoundError::InvalidVolume)
        );
        assert_eq!(
            SoundEvent::new(SELECT_KEY, 1.0, 0.0),
            Err(SoundError::InvalidPitch)
        );
    }
}
