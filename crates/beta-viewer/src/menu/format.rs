//! Native world-list row text: Java date, float size and summary.

/// `java.util.Date` rendered by `new SimpleDateFormat()` with en_US data on
/// the Java 8 runtime Beta 1.7.3 ships against: pattern `M/d/yy h:mm a`.
/// The parity capture pins `TZ=UTC`; the native JVM would otherwise use its
/// own default timezone.
pub fn format_last_played(epoch_millis: i64) -> String {
    let seconds = epoch_millis.div_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = day_seconds / 3600;
    let minute = (day_seconds % 3600) / 60;
    let (hour, suffix) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    format!(
        "{}/{}/{:02} {}:{:02} {}",
        month,
        day,
        year.rem_euclid(100),
        hour,
        minute,
        suffix
    )
}

/// Howard Hinnant's `civil_from_days`, for proleptic Gregorian UTC dates.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = (days - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Native `mg.a`: `((SizeOnDisk / 1024) * 100 / 1024) / 100.0f` printed with
/// `Float.toString`.
pub fn format_size_mb(size_on_disk: i64) -> String {
    let hundredths = size_on_disk / 1024 * 100 / 1024;
    let value = hundredths as f32 / 100.0;
    let mut text = format!("{value}");
    if !text.contains(['.', 'e', 'E']) {
        text.push_str(".0");
    }
    text
}

/// Native `mg.a` summary line: `folder (date, X MB)`.
pub fn world_summary(entry: &beta_viewer::world_select::WorldEntry) -> String {
    format!(
        "{} ({}, {} MB)",
        entry.folder,
        format_last_played(entry.last_played),
        format_size_mb(entry.size_on_disk)
    )
}
