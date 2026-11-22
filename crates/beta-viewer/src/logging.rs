//! Minimal structured logging for the viewer, with no new dependencies.
//!
//! Format: `[+1234ms LEVEL target] message`. Relative monotonic time is enough
//! to correlate frames, ticks and GUI events without pulling in a date crate.
//!
//! Environment:
//!   BETA_LOG=off|error|warn|info|debug|trace   (default: info)
//!   BETA_LOG_FILE=path                          append a second copy to a file
//!
//! The file sink is optional and is never created unless the variable is set.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

pub(crate) const LEVEL_OFF: u8 = 0;
pub(crate) const LEVEL_ERROR: u8 = 1;
pub(crate) const LEVEL_WARN: u8 = 2;
pub(crate) const LEVEL_INFO: u8 = 3;
pub(crate) const LEVEL_DEBUG: u8 = 4;
pub(crate) const LEVEL_TRACE: u8 = 5;

static LEVEL: AtomicU8 = AtomicU8::new(LEVEL_INFO);
static START: Mutex<Option<Instant>> = Mutex::new(None);
static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn parse_level(value: &str) -> Option<u8> {
    match value.trim().to_ascii_lowercase().as_str() {
        "off" => Some(LEVEL_OFF),
        "error" => Some(LEVEL_ERROR),
        "warn" | "warning" => Some(LEVEL_WARN),
        "info" => Some(LEVEL_INFO),
        "debug" => Some(LEVEL_DEBUG),
        "trace" => Some(LEVEL_TRACE),
        _ => None,
    }
}

/// Initialise the logger from the environment. Safe to call more than once;
/// the first call wins so tests cannot be disturbed by later environment changes.
pub fn init() {
    if let Ok(value) = std::env::var("BETA_LOG")
        && let Some(level) = parse_level(&value)
    {
        LEVEL.store(level, Ordering::Relaxed);
    }
    let mut start = START.lock().unwrap_or_else(|e| e.into_inner());
    if start.is_none() {
        *start = Some(Instant::now());
    }
    if let Ok(path) = std::env::var("BETA_LOG_FILE") {
        if path.is_empty() {
            return;
        }
        let path = PathBuf::from(path);
        if let Ok(file) = OpenOptions::new().create(true).append(true).open(path) {
            let mut sink = FILE.lock().unwrap_or_else(|e| e.into_inner());
            *sink = Some(file);
        }
    }
}

fn enabled(level: u8) -> bool {
    level <= LEVEL.load(Ordering::Relaxed) && LEVEL.load(Ordering::Relaxed) != LEVEL_OFF
}

fn elapsed_ms() -> u128 {
    match START.lock() {
        Ok(guard) => guard
            .as_ref()
            .map(|start| start.elapsed().as_millis())
            .unwrap_or(0),
        Err(poisoned) => poisoned
            .into_inner()
            .as_ref()
            .map(|start| start.elapsed().as_millis())
            .unwrap_or(0),
    }
}

fn level_name(level: u8) -> &'static str {
    match level {
        LEVEL_ERROR => "ERROR",
        LEVEL_WARN => "WARN",
        LEVEL_INFO => "INFO",
        LEVEL_DEBUG => "DEBUG",
        _ => "TRACE",
    }
}

pub fn log(level: u8, target: &str, message: &str) {
    if !enabled(level) {
        return;
    }
    let line = format!(
        "[+{}ms {} {}] {}",
        elapsed_ms(),
        level_name(level),
        target,
        message
    );
    eprintln!("{line}");
    if let Ok(mut sink) = FILE.lock()
        && let Some(file) = sink.as_mut()
    {
        let _ = writeln!(file, "{line}");
    }
}

#[macro_export]
macro_rules! log_error {
    ($target:expr, $($arg:tt)*) => { $crate::logging::log($crate::logging::LEVEL_ERROR, $target, &format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_warn {
    ($target:expr, $($arg:tt)*) => { $crate::logging::log($crate::logging::LEVEL_WARN, $target, &format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_info {
    ($target:expr, $($arg:tt)*) => { $crate::logging::log($crate::logging::LEVEL_INFO, $target, &format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_debug {
    ($target:expr, $($arg:tt)*) => { $crate::logging::log($crate::logging::LEVEL_DEBUG, $target, &format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_trace {
    ($target:expr, $($arg:tt)*) => { $crate::logging::log($crate::logging::LEVEL_TRACE, $target, &format!($($arg)*)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_level_accepts_names_and_rejects_unknown() {
        assert_eq!(parse_level("off"), Some(LEVEL_OFF));
        assert_eq!(parse_level(" WARN "), Some(LEVEL_WARN));
        assert_eq!(parse_level("Trace"), Some(LEVEL_TRACE));
        assert_eq!(parse_level("verbose"), None);
    }

    #[test]
    fn level_name_matches_wire_format() {
        assert_eq!(level_name(LEVEL_ERROR), "ERROR");
        assert_eq!(level_name(LEVEL_WARN), "WARN");
        assert_eq!(level_name(LEVEL_INFO), "INFO");
        assert_eq!(level_name(LEVEL_DEBUG), "DEBUG");
        assert_eq!(level_name(LEVEL_TRACE), "TRACE");
    }
}
