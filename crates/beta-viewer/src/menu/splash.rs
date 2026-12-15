//! Native splash text selection, date overrides and animation math.

use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The 48-bit LCG behind `java.util.Random`.
pub struct JavaRandom {
    seed: u64,
}

impl JavaRandom {
    pub fn new(seed: u64) -> Self {
        Self {
            seed: (seed ^ 0x0005_deec_e66d) & ((1 << 48) - 1),
        }
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(0x0005_deec_e66d).wrapping_add(0xb) & ((1 << 48) - 1);
        (self.seed >> (48 - bits)) as i32
    }

    /// `java.util.Random.nextInt(int)`, including the power-of-two path and
    /// the rejection loop.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive");
        if bound & bound.wrapping_neg() == bound {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits - value + (bound - 1) >= 0 {
                return value;
            }
        }
    }
}

pub(super) fn splash_seed() -> u64 {
    // Native `new Random()` seeds from a static uniquifier XOR nanoTime. The
    // exact seed is intentionally nondeterministic; the nextInt distribution
    // is what has to match.
    static UNIQUIFIER: AtomicU64 = AtomicU64::new(0x9e37_79b9_7f4a_7c15);
    let unique = UNIQUIFIER.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    unique ^ nanos
}

pub fn parse_splashes(resource: &str) -> Vec<String> {
    resource
        .lines()
        // java.lang.String.trim removes UTF-16 code units <= U+0020 rather
        // than applying Unicode whitespace normalization.
        .map(|line| line.trim_matches(|character: char| character <= '\u{20}'))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Native `fu` picks `lines.get(random.nextInt(lines.size()))` with an
/// unseeded `java.util.Random`.
pub fn choose_splash(lines: &[String], seed: u64) -> String {
    if lines.is_empty() {
        return "missingno".to_owned();
    }
    let mut random = JavaRandom::new(seed);
    lines[random.next_int(lines.len() as i32) as usize].clone()
}

pub fn date_override(month: u32, day: u32) -> Option<&'static str> {
    match (month, day) {
        (11, 9) => Some("Happy birthday, ez!"),
        (6, 1) => Some("Happy birthday, Notch!"),
        (12, 24) => Some("Merry X-mas!"),
        (1, 1) => Some("Happy new year!"),
        _ => None,
    }
}

pub fn splash_for_date(random: String, month: u32, day: u32) -> String {
    date_override(month, day).unwrap_or(&random).to_owned()
}

pub(super) fn parse_month_day(output: &str) -> Option<(u32, u32)> {
    let mut fields = output.split_whitespace();
    let month = fields.next()?.parse::<u32>().ok()?;
    let day = fields.next()?.parse::<u32>().ok()?;
    if fields.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((month, day))
}

pub(super) fn local_month_day() -> Option<(u32, u32)> {
    #[cfg(unix)]
    let output = Command::new("date").arg("+%m %d").output().ok()?;
    #[cfg(windows)]
    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[DateTime]::Now.ToString('MM dd')",
        ])
        .output()
        .ok()?;
    #[cfg(not(any(unix, windows)))]
    return None;

    #[cfg(any(unix, windows))]
    {
        if !output.status.success() {
            return None;
        }
        parse_month_day(std::str::from_utf8(&output.stdout).ok()?)
    }
}

pub fn splash_scale(text_width: u32, epoch_millis: u128) -> f32 {
    let phase = (epoch_millis % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
    (100.0 / (text_width as f32 + 32.0)) * (1.8 - 0.1 * phase.sin().abs())
}

pub fn splash_transform(width: u32, text_width: u32, epoch_millis: u128) -> ([f32; 2], f32) {
    (
        // Native `fu.a`: glTranslatef(width / 2 + 90, 70, 0) with Java int
        // division before the int-to-float conversion.
        [(width / 2) as f32 + 90.0, 70.0],
        splash_scale(text_width, epoch_millis),
    )
}

#[allow(dead_code)]
pub fn system_epoch_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
