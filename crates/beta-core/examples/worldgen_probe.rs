//! Strict WORLDGEN-001 probe: reads bounded TSV from stdin and emits the
//! frozen native capture format only after the complete input has been parsed.

use beta_core::worldgen::{WorldType, generate_chunk_detail};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;
const HEX: &[u8; 16] = b"0123456789abcdef";

struct Case {
    id: String,
    seed: i64,
    cx: i32,
    cz: i32,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("worldgen_probe: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut input = Vec::new();
    io::stdin()
        .read_to_end(&mut input)
        .map_err(|error| format!("cannot read stdin: {error}"))?;
    let cases = parse_input(&input)?;
    let output = render(&cases);
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(output.as_bytes())
        .map_err(|error| format!("cannot write stdout: {error}"))?;
    stdout
        .flush()
        .map_err(|error| format!("cannot flush stdout: {error}"))
}

fn parse_input(input: &[u8]) -> Result<Vec<Case>, String> {
    if input.is_empty() || input.len() > MAX_BYTES || input.last() != Some(&b'\n') {
        return Err("input must be nonempty, <=8MiB and LF terminated".into());
    }
    if input.iter().any(|&byte| byte >= 0x80 || byte == b'\r') {
        return Err("input must be ASCII with LF endings".into());
    }
    let text = std::str::from_utf8(&input[..input.len() - 1])
        .map_err(|_| "input must be ASCII".to_string())?;
    let rows: Vec<&str> = text.split('\n').collect();
    if rows.len() > MAX_ROWS {
        return Err(format!("row limit {MAX_ROWS} exceeded"));
    }
    let mut cases = Vec::with_capacity(rows.len());
    let mut ids = std::collections::HashSet::new();
    for (index, row) in rows.iter().enumerate() {
        let fields: Vec<&str> = row.split('\t').collect();
        if fields.len() != 4 {
            return Err(format!("row {}: expected four columns", index + 1));
        }
        if !valid_id(fields[0]) || !ids.insert(fields[0]) {
            return Err(format!("row {}: invalid or duplicate id", index + 1));
        }
        let seed = decimal(fields[1], i64::MIN, i64::MAX)
            .ok_or_else(|| format!("row {}: invalid seed", index + 1))?;
        let cx = decimal(fields[2], i32::MIN as i64, i32::MAX as i64)
            .ok_or_else(|| format!("row {}: invalid cx", index + 1))? as i32;
        let cz = decimal(fields[3], i32::MIN as i64, i32::MAX as i64)
            .ok_or_else(|| format!("row {}: invalid cz", index + 1))? as i32;
        cases.push(Case {
            id: fields[0].to_string(),
            seed,
            cx,
            cz,
        });
    }
    if cases.is_empty() {
        return Err("input contains no cases".into());
    }
    Ok(cases)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b':' | b'-'))
}

fn decimal(text: &str, min: i64, max: i64) -> Option<i64> {
    let canonical = text == "0"
        || (text.starts_with('-')
            && text.len() > 1
            && text.as_bytes()[1] != b'0'
            && text[1..].bytes().all(|byte| byte.is_ascii_digit()))
        || (!text.starts_with('-')
            && text.as_bytes()[0] != b'0'
            && text.bytes().all(|byte| byte.is_ascii_digit()));
    if !canonical {
        return None;
    }
    let value = text.parse::<i64>().ok()?;
    (value >= min && value <= max).then_some(value)
}

fn render(cases: &[Case]) -> String {
    let mut out = String::new();
    for case in cases {
        let detail = generate_chunk_detail(case.seed, case.cx, case.cz, WorldType::Normal)
            .expect("the normal world type is always supported");
        let chunk = &detail.chunk;
        let noise = &detail.noise;

        let hex = vec![
            hex_bytes(by_slice(&chunk.blocks)),
            hex_bytes(&chunk.metadata[..]),
            hex_bytes(&chunk.height_map),
            hex_bytes(&chunk.biomes),
            hex_f64(&chunk.temperature),
            hex_f64(&chunk.rainfall),
            hex_f64(&chunk.mixing),
        ];

        out.push_str(&case.id);
        out.push('\t');
        out.push_str(&case.seed.to_string());
        out.push('\t');
        out.push_str(&case.cx.to_string());
        out.push('\t');
        out.push_str(&case.cz.to_string());
        for value in &hex {
            out.push('\t');
            out.push_str(value);
        }
        out.push('\t');

        let mut digest = Sha256::new();
        for value in &hex {
            digest.update(hex_to_bytes(value));
        }
        for array in [
            &noise.g[..],
            &noise.h[..],
            &noise.d[..],
            &noise.e[..],
            &noise.f[..],
        ] {
            digest.update(f64_be_bytes(array));
        }
        push_hex(&mut out, &digest.finalize());
        out.push('\n');

        for (label, array) in [
            ("g", &noise.g[..]),
            ("h", &noise.h[..]),
            ("d", &noise.d[..]),
            ("e", &noise.e[..]),
            ("f", &noise.f[..]),
        ] {
            let bits = f64_be_bytes(array);
            out.push_str(&case.id);
            out.push_str("\tnoise\t");
            out.push_str(label);
            out.push('\t');
            push_hex(&mut out, &bits);
            out.push('\t');
            let row_digest = Sha256::digest(&bits);
            push_hex(&mut out, &row_digest);
            out.push('\n');
        }
    }
    out
}

fn by_slice(value: &[u8; 32_768]) -> &[u8] {
    value
}

fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 15) as usize] as char);
    }
    out
}

fn hex_f64(values: &[f64]) -> String {
    hex_bytes(&f64_be_bytes(values))
}

fn f64_be_bytes(values: &[f64]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 8);
    for &value in values {
        out.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    out
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        out.push((hex_digit(pair[0]) << 4) | hex_digit(pair[1]));
    }
    out
}

fn hex_digit(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        _ => unreachable!("generated hex is lowercase"),
    }
}

fn push_hex(out: &mut String, bytes: &[u8]) {
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 15) as usize] as char);
    }
}
