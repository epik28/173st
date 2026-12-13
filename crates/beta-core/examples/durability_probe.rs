//! Strict native durability probe for the frozen SURVIVAL-001 corpus.
//!
//! Reads the `durability-v1` matrix input from stdin and emits exactly the
//! native TSV record format consumed by `tools/parity/durability_run.py`.
//! Output is staged: any error, including a late one, produces no partial
//! stdout.

use std::io::{self, Read, Write};

use beta_core::items::{DamageHolder, DamageOutcome, ItemKind, ItemStack};

const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const INPUT_KEYS: [&str; 8] = [
    "schema",
    "jar_sha256",
    "ids",
    "counts",
    "damages",
    "amounts",
    "holders",
    "repeat_until_break",
];
const NATIVE_HEADER: &str = "case\tid\tevent\tcount_before\tdamage_before\tcount_after\t\
damage_after\tmax_damage\tdamageable\tstat_event";

struct Config {
    ids: Vec<u16>,
    counts: Vec<u8>,
    damages: Vec<String>,
    amounts: Vec<String>,
    holders: Vec<DamageHolder>,
    repeat: u8,
}

fn canonical_decimal(text: &str) -> bool {
    if text == "0" {
        return true;
    }
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && !digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit())
}

fn decimal(text: &str, low: i64, high: i64, context: &str) -> Result<i64, String> {
    if !canonical_decimal(text) {
        return Err(format!("{context}: noncanonical decimal {text:?}"));
    }
    let value: i64 = text
        .parse()
        .map_err(|_| format!("{context}: decimal {text:?} is out of range"))?;
    if !(low..=high).contains(&value) {
        return Err(format!("{context}: decimal {value} outside {low}..={high}"));
    }
    Ok(value)
}

fn token_list<'a>(text: &'a str, label: &str) -> Result<Vec<&'a str>, String> {
    if text.is_empty() {
        return Err(format!("{label} list is empty"));
    }
    let parts: Vec<_> = text.split(',').collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Err(format!("{label} list has an empty element"));
    }
    Ok(parts)
}

fn sha256_text(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn parse_input(data: &[u8]) -> Result<Config, String> {
    if data.is_empty() || data.len() > MAX_INPUT_BYTES {
        return Err("input must be nonempty and within the byte limit".to_owned());
    }
    let text = std::str::from_utf8(data).map_err(|_| "input must be UTF-8".to_owned())?;
    if !text.is_ascii() {
        return Err("input must be ASCII".to_owned());
    }
    if !text.ends_with('\n') || text.contains('\r') {
        return Err("input requires LF line endings and a final LF".to_owned());
    }
    let rows: Vec<&str> = text[..text.len() - 1].split('\n').collect();
    if rows.len() != INPUT_KEYS.len() {
        return Err(format!(
            "durability input must have exactly {} rows",
            INPUT_KEYS.len()
        ));
    }
    let mut values = [""; INPUT_KEYS.len()];
    for (index, row) in rows.iter().enumerate() {
        let parts: Vec<&str> = row.split('\t').collect();
        if parts.len() != 2 || parts[0] != INPUT_KEYS[index] {
            return Err(format!(
                "input row {}: expected key {}",
                index + 1,
                INPUT_KEYS[index]
            ));
        }
        values[index] = parts[1];
    }
    if values[0] != "durability-v1" {
        return Err("unsupported durability schema".to_owned());
    }
    if !sha256_text(values[1]) {
        return Err("input JAR hash must be 64 lowercase hex digits".to_owned());
    }

    let mut ids = Vec::new();
    for part in token_list(values[2], "ids")? {
        let id = u16::try_from(decimal(part, 0, 31999, "ids")?)
            .map_err(|_| "ids: item ID out of range".to_owned())?;
        if ids.last().is_some_and(|previous| *previous >= id) {
            return Err("ids must be strictly increasing".to_owned());
        }
        ids.push(id);
    }
    let mut counts = Vec::new();
    for part in token_list(values[3], "counts")? {
        counts.push(
            u8::try_from(decimal(part, 1, 64, "counts")?)
                .map_err(|_| "counts: count out of range".to_owned())?,
        );
    }
    let damages: Vec<String> = token_list(values[4], "damages")?
        .into_iter()
        .map(str::to_owned)
        .collect();
    let amounts: Vec<String> = token_list(values[5], "amounts")?
        .into_iter()
        .map(str::to_owned)
        .collect();
    for token in damages.iter().chain(&amounts) {
        resolve(token, 0)?;
    }
    let mut holders = Vec::new();
    for part in token_list(values[6], "holders")? {
        let holder = match part {
            "none" => DamageHolder::None,
            "player" => DamageHolder::Player,
            _ => return Err(format!("holders: unknown holder {part:?}")),
        };
        if holders.contains(&holder) {
            return Err("holders must be unique".to_owned());
        }
        holders.push(holder);
    }
    let repeat = u8::try_from(decimal(values[7], 0, 64, "repeat_until_break")?)
        .map_err(|_| "repeat_until_break out of range".to_owned())?;
    Ok(Config {
        ids,
        counts,
        damages,
        amounts,
        holders,
        repeat,
    })
}

fn resolve(token: &str, maximum: i32) -> Result<i32, String> {
    match token {
        "max" => Ok(maximum),
        "max-1" => maximum
            .checked_sub(1)
            .ok_or_else(|| "max-1 overflows".to_owned()),
        "max+1" => maximum
            .checked_add(1)
            .ok_or_else(|| "max+1 overflows".to_owned()),
        _ => {
            let value = decimal(token, i64::from(i32::MIN), i64::from(i32::MAX), "token")?;
            i32::try_from(value).map_err(|_| "token out of range".to_owned())
        }
    }
}

fn matrix_case(id: u16, count: u8, damage: i32, amount: i32, holder: DamageHolder) -> String {
    let holder = match holder {
        DamageHolder::None => "none",
        DamageHolder::Player => "player",
    };
    format!("i{id}_c{count}_d{damage}_a{amount}_h{holder}")
}

fn emit_row(
    output: &mut String,
    case: &str,
    stack: ItemStack,
    count_before: u8,
    damage_before: i32,
    outcome: DamageOutcome,
) {
    let stat_event = outcome
        .stat_item
        .map_or_else(|| "-".to_owned(), |id| id.to_string());
    output.push_str(&format!(
        "{case}\t{}\t{}\t{count_before}\t{damage_before}\t{}\t{}\t{}\t{}\t{stat_event}\n",
        stack.id(),
        u8::from(stack.damaged()),
        stack.count(),
        stack.signed_damage(),
        stack.max_damage(),
        u8::from(stack.damageable()),
    ));
}

/// Compute the full native record stream for one `durability-v1` input.
pub fn run_probe(input: &[u8]) -> Result<String, String> {
    let config = parse_input(input)?;
    let mut output = String::from(NATIVE_HEADER);
    output.push('\n');
    for &id in &config.ids {
        let kind = ItemKind::from_native_id(id).map_err(|error| error.to_string())?;
        let maximum = i32::from(kind.max_damage());
        for &count in &config.counts {
            for damage_token in &config.damages {
                let damage = resolve(damage_token, maximum)?;
                if !(0..=maximum).contains(&damage) {
                    return Err(format!(
                        "damage {damage} outside 0..={maximum} for item {id}"
                    ));
                }
                let damage_value = u16::try_from(damage)
                    .map_err(|_| "damage does not fit the native field".to_owned())?;
                for amount_token in &config.amounts {
                    let amount = resolve(amount_token, maximum)?;
                    for &holder in &config.holders {
                        let mut stack = ItemStack::from_native_fields(id, count, damage_value)
                            .map_err(|error| error.to_string())?;
                        let count_before = stack.count();
                        let damage_before = stack.signed_damage();
                        let outcome = stack.apply_damage(amount, holder);
                        emit_row(
                            &mut output,
                            &matrix_case(id, count, damage, amount, holder),
                            stack,
                            count_before,
                            damage_before,
                            outcome,
                        );
                    }
                }
            }
        }
    }
    if config.repeat > 0 {
        for &id in &config.ids {
            let kind = ItemKind::from_native_id(id).map_err(|error| error.to_string())?;
            let mut stack = ItemStack::from_native_fields(id, config.repeat, 0)
                .map_err(|error| error.to_string())?;
            let bound = u32::from(config.repeat) * (u32::from(kind.max_damage()) + 2);
            for step in 1..=bound {
                let count_before = stack.count();
                let damage_before = stack.signed_damage();
                let outcome = stack.apply_damage(1, DamageHolder::Player);
                emit_row(
                    &mut output,
                    &format!("i{id}_repeat_s{step}"),
                    stack,
                    count_before,
                    damage_before,
                    outcome,
                );
                if stack.count() == 0 {
                    break;
                }
            }
            if stack.count() != 0 {
                return Err(format!("repeat_until_break for item {id} did not finish"));
            }
        }
    }
    Ok(output)
}

fn run() -> Result<(), String> {
    let mut input = Vec::new();
    io::stdin()
        .take((MAX_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut input)
        .map_err(|error| format!("read stdin: {error}"))?;
    if input.len() > MAX_INPUT_BYTES {
        return Err("input exceeds the byte limit".to_owned());
    }
    let output = run_probe(&input)?;
    io::stdout()
        .lock()
        .write_all(output.as_bytes())
        .map_err(|error| format!("write stdout: {error}"))
}

fn main() {
    if let Err(error) = run() {
        let _ = writeln!(io::stderr().lock(), "durability_probe: {error}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: &str = include_str!("../../../tests/fixtures/durability/input.tsv");
    const NATIVE: &str = include_str!("../../../tests/fixtures/durability/native.tsv");

    #[test]
    fn frozen_input_reproduces_all_2591_native_rows() {
        let output = run_probe(INPUT.as_bytes()).unwrap();
        assert_eq!(output, NATIVE);
    }

    #[test]
    fn late_invalid_rows_produce_no_output() {
        let mut input = INPUT.as_bytes().to_vec();
        input.extend_from_slice(b"extra\trow\n");
        assert!(run_probe(&input).is_err());
        for (from, to) in [
            ("counts\t1,2", "counts\t1,0"),
            ("holders\tnone,player", "holders\tnone,bogus"),
            ("ids\t256,267,276,359", "ids\t256,267,267,359"),
            ("repeat_until_break\t1", "repeat_until_break\t65"),
            ("schema\tdurability-v1", "schema\tdurability-v2"),
        ] {
            let text = INPUT.replace(from, to);
            assert!(run_probe(text.as_bytes()).is_err(), "accepted {to:?}");
        }
        assert!(run_probe(INPUT.trim_end_matches('\n').as_bytes()).is_err());
        assert!(run_probe(INPUT.replace('\n', "\r\n").as_bytes()).is_err());
    }

    #[test]
    fn noncanonical_tokens_are_rejected() {
        for token in ["01", "-0", "+1", " 1", "1 ", "--1", ""] {
            assert!(!canonical_decimal(token), "accepted {token:?}");
        }
        for token in ["0", "-1", "1", "2147483647", "-2147483648"] {
            assert!(canonical_decimal(token), "rejected {token:?}");
        }
    }
}
