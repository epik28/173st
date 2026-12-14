//! Strict native network codec probe for the frozen NET-001-C01 corpus.
//!
//! Reads the frozen `input.tsv` from stdin, encodes/decodes every case with
//! the real `beta_protocol` codec, and emits exactly the native TSV schema
//! (`case \t status \t id \t side \t bytes \t fields_in \t fields_out`):
//! codec rows first, then stream rows, then reject/truncated rows, each in
//! input order — the grouping of the native capture. All output is staged
//! in memory: any validation or codec error, including a late one, produces
//! empty stdout and a nonzero exit. This probe never reads `native.tsv`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Write};

use beta_protocol::codec::{CodecError, Reader, decode_next, encode_packet};
use beta_protocol::packet::{JavaString, Packet};
use beta_protocol::registry::{Side, validate as validate_registry};

const INPUT_HEADER: &str = "case\tpacket\tkind\tside\tfields";
const OUTPUT_HEADER: &str = "case\tstatus\tid\tside\tbytes\tfields_in\tfields_out";
const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;
const MAX_STREAM_CASES: usize = 2;
const MAX_REJECT_CASES: usize = 8;
const MAX_EF_DIM: i32 = 16;
const MAX_EF_H: i32 = 4096;
const MAX_WU_F: i32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Codec,
    Stream,
    Reject,
    Truncated,
}

#[derive(Debug, Clone)]
struct Field {
    name: String,
    tag: String,
    value: String,
}

#[derive(Debug, Clone)]
struct Case {
    name: String,
    packet_text: String,
    packet_id: Option<u8>,
    kind: Kind,
    side: Side,
    fields_text: String,
    fields: Vec<Field>,
    refs: Vec<String>,
    raw: Vec<u8>,
}

/// Returns `(native class, [(field name, tag), ...])` in wire/schema order
/// for the 21 in-scope packets, or `None` outside the codec scope.
fn packet_spec(id: u8) -> Option<(&'static str, &'static [(&'static str, &'static str)])> {
    let spec = match id {
        0x00 => ("lz", &[][..]),
        0x01 => (
            "nz",
            &[("a", "i32"), ("b", "str16"), ("c", "i64"), ("d", "i8")][..],
        ),
        0x02 => ("mp", &[("a", "str16")][..]),
        0x03 => ("pe", &[("a", "str16")][..]),
        0x04 => ("hg", &[("a", "i64")][..]),
        0x05 => (
            "s",
            &[("a", "i32"), ("b", "i16"), ("c", "i16"), ("d", "i16")][..],
        ),
        0x06 => ("rc", &[("a", "i32"), ("b", "i32"), ("c", "i32")][..]),
        0x08 => ("eu", &[("a", "i16")][..]),
        0x09 => ("ox", &[("a", "i8")][..]),
        0x0A => ("ig", &[("g", "bool8")][..]),
        0x0B => (
            "af",
            &[
                ("a", "f64"),
                ("b", "f64"),
                ("d", "f64"),
                ("c", "f64"),
                ("g", "bool8"),
            ][..],
        ),
        0x0C => ("vh", &[("e", "f32"), ("f", "f32"), ("g", "bool8")][..]),
        0x0D => (
            "ev",
            &[
                ("a", "f64"),
                ("b", "f64"),
                ("d", "f64"),
                ("c", "f64"),
                ("e", "f32"),
                ("f", "f32"),
                ("g", "bool8"),
            ][..],
        ),
        0x0E => (
            "jv",
            &[
                ("e", "u8"),
                ("a", "i32"),
                ("b", "u8"),
                ("c", "i32"),
                ("d", "u8"),
            ][..],
        ),
        0x10 => ("ho", &[("a", "i16")][..]),
        0x32 => ("se", &[("a", "i32"), ("b", "i32"), ("c", "bool8")][..]),
        0x33 => (
            "ef",
            &[
                ("a", "i32"),
                ("b", "i16"),
                ("c", "i32"),
                ("d", "u8"),
                ("e", "u8"),
                ("f", "u8"),
                ("h", "i32"),
                ("g", "bytes"),
            ][..],
        ),
        0x34 => (
            "wu",
            &[
                ("a", "i32"),
                ("b", "i32"),
                ("f", "u16"),
                ("c", "i16s"),
                ("d", "bytes"),
                ("e", "bytes"),
            ][..],
        ),
        0x35 => (
            "tv",
            &[
                ("a", "i32"),
                ("b", "u8"),
                ("c", "i32"),
                ("d", "u8"),
                ("e", "u8"),
            ][..],
        ),
        0x65 => ("mn", &[("a", "i8")][..]),
        0xFF => ("yr", &[("a", "str16")][..]),
        _ => return None,
    };
    Some(spec)
}

fn string_max(id: u8, name: &str) -> Option<usize> {
    match (id, name) {
        (0x01, "b") => Some(16),
        (0x02, "a") => Some(32),
        (0x03, "a") => Some(119),
        (0xFF, "a") => Some(100),
        _ => None,
    }
}

fn is_byte_typed_i8(id: u8, name: &str) -> bool {
    matches!((id, name), (0x01, "d") | (0x09, "a"))
}

fn is_lower_hex(text: &str) -> bool {
    text.bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_canonical_decimal(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'))
}

fn parse_decimal_i64(text: &str) -> Result<i64, String> {
    if !is_canonical_decimal(text) {
        return Err(format!("non-canonical decimal value {text:?}"));
    }
    text.parse::<i64>()
        .map_err(|_| format!("decimal value outside i64 range {text:?}"))
}

fn parse_decimal_i32(text: &str) -> Result<i32, String> {
    let value = parse_decimal_i64(text)?;
    i32::try_from(value).map_err(|_| format!("decimal value outside i32 range {text:?}"))
}

fn parse_packet_hex(text: &str) -> Result<u8, String> {
    if text.len() != 2 || !is_lower_hex(text) {
        return Err(format!(
            "packet id must be 2 lowercase hex digits: {text:?}"
        ));
    }
    u8::from_str_radix(text, 16).map_err(|_| format!("malformed packet id {text:?}"))
}

fn valid_case_name(text: &str) -> bool {
    let mut bytes = text.bytes();
    match bytes.next() {
        Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit() => {}
        _ => return false,
    }
    text.bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn decode_hex_bytes(text: &str) -> Result<Vec<u8>, String> {
    if text.is_empty() || !text.len().is_multiple_of(2) || !is_lower_hex(text) {
        return Err(format!("malformed lowercase bytes hex {text:?}"));
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let mut index = 0;
    while index < text.len() {
        let byte = &text[index..index + 2];
        out.push(u8::from_str_radix(byte, 16).map_err(|_| format!("malformed hex byte {byte:?}"))?);
        index += 2;
    }
    Ok(out)
}

fn bytes_value(value: &str) -> Result<Vec<u8>, String> {
    if value == "-" {
        Ok(Vec::new())
    } else {
        decode_hex_bytes(value)
    }
}

fn hex_or_dash(data: &[u8]) -> String {
    if data.is_empty() {
        return "-".to_string();
    }
    let mut out = String::with_capacity(data.len() * 2);
    for byte in data {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn string_hex_or_dash(value: &JavaString) -> String {
    if value.is_empty() {
        return "-".to_string();
    }
    let mut out = String::with_capacity(value.len() * 4);
    for unit in value.units() {
        out.push_str(&format!("{unit:04x}"));
    }
    out
}

fn parse_fields(text: &str) -> Result<Vec<Field>, String> {
    if text == "-" {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for item in text.split(';') {
        let (name, rest) = item
            .split_once('=')
            .ok_or_else(|| format!("malformed field {item:?}"))?;
        let (tag, value) = rest
            .split_once(':')
            .ok_or_else(|| format!("malformed field {item:?}"))?;
        if name.is_empty() || tag.is_empty() {
            return Err(format!("malformed field {item:?}"));
        }
        out.push(Field {
            name: name.to_string(),
            tag: tag.to_string(),
            value: value.to_string(),
        });
    }
    Ok(out)
}

fn validate_value(case: &str, id: u8, field: &Field) -> Result<(), String> {
    let value = field.value.as_str();
    let fail = |message: String| format!("case {case} field {}: {message}", field.name);
    match field.tag.as_str() {
        "i32" => {
            parse_decimal_i32(value).map_err(fail)?;
        }
        "i64" => {
            parse_decimal_i64(value).map_err(fail)?;
        }
        "i16" | "u16" | "u8" => {
            // Java int fields: any i32 input is accepted; truncation is
            // performed by the codec itself.
            parse_decimal_i32(value).map_err(fail)?;
        }
        "i8" => {
            let number = parse_decimal_i32(value).map_err(fail)?;
            if is_byte_typed_i8(id, &field.name) && !(-128..=127).contains(&number) {
                return Err(fail(format!(
                    "byte-typed i8 value {number} outside -128..127"
                )));
            }
        }
        "bool8" => {
            if value != "0" && value != "1" {
                return Err(fail(format!("bool8 must be 0 or 1: {value:?}")));
            }
        }
        "f32" => {
            if value.len() != 8 || !is_lower_hex(value) {
                return Err(fail(format!("malformed f32 raw bits {value:?}")));
            }
        }
        "f64" => {
            if value.len() != 16 || !is_lower_hex(value) {
                return Err(fail(format!("malformed f64 raw bits {value:?}")));
            }
        }
        "str16" => {
            let maximum = string_max(id, &field.name)
                .ok_or_else(|| fail("str16 field without a packet maximum".to_string()))?;
            if value != "-" {
                if value.is_empty() || !value.len().is_multiple_of(4) || !is_lower_hex(value) {
                    return Err(fail(format!("malformed str16 hex {value:?}")));
                }
                if value.len() / 4 > maximum {
                    return Err(fail(format!(
                        "str16 of {} code units exceeds packet maximum {maximum}",
                        value.len() / 4
                    )));
                }
            }
        }
        "bytes" => {
            bytes_value(value).map_err(&fail)?;
        }
        "i16s" => {
            if value != "-" {
                for piece in value.split(',') {
                    let number = parse_decimal_i32(piece).map_err(fail)?;
                    if !(-32768..=32767).contains(&number) {
                        return Err(fail(format!("i16s entry {number} outside short range")));
                    }
                }
            }
        }
        other => return Err(fail(format!("unknown tag {other}"))),
    }
    Ok(())
}

fn field_value<'a>(fields: &'a [Field], name: &str) -> Result<&'a str, String> {
    fields
        .iter()
        .find(|field| field.name == name)
        .map(|field| field.value.as_str())
        .ok_or_else(|| format!("missing field {name}"))
}

fn validate_codec_limits(case: &Case, id: u8) -> Result<(), String> {
    if id == 0x33 {
        for name in ["d", "e", "f"] {
            let dim = parse_decimal_i32(field_value(&case.fields, name)?)
                .map_err(|e| format!("case {}: {e}", case.name))?;
            if !(1..=MAX_EF_DIM).contains(&dim) {
                return Err(format!(
                    "case {}: ef dimension {name}={dim} outside 1..={MAX_EF_DIM}",
                    case.name
                ));
            }
        }
        let h = parse_decimal_i32(field_value(&case.fields, "h")?)
            .map_err(|e| format!("case {}: {e}", case.name))?;
        if !(0..=MAX_EF_H).contains(&h) {
            return Err(format!(
                "case {}: ef h={h} outside 0..={MAX_EF_H}",
                case.name
            ));
        }
        let g_len = bytes_value(field_value(&case.fields, "g")?)
            .map_err(|e| format!("case {}: {e}", case.name))?
            .len();
        if usize::try_from(h).unwrap_or(usize::MAX) != g_len {
            return Err(format!(
                "case {}: ef input h must equal g length ({g_len})",
                case.name
            ));
        }
    }
    if id == 0x34 {
        let f = parse_decimal_i32(field_value(&case.fields, "f")?)
            .map_err(|e| format!("case {}: {e}", case.name))?;
        if !(0..=MAX_WU_F).contains(&f) {
            return Err(format!(
                "case {}: wu f={f} outside 0..={MAX_WU_F}",
                case.name
            ));
        }
        let c_value = field_value(&case.fields, "c")?;
        let c_count = if c_value == "-" {
            0
        } else {
            c_value.split(',').count()
        };
        if c_count != usize::try_from(f).unwrap_or(0) {
            return Err(format!(
                "case {}: wu |c|={c_count} must equal f={f}",
                case.name
            ));
        }
        for name in ["d", "e"] {
            let len = bytes_value(field_value(&case.fields, name)?)
                .map_err(|e| format!("case {}: {e}", case.name))?
                .len();
            if len != usize::try_from(f).unwrap_or(0) {
                return Err(format!(
                    "case {}: wu |{name}|={len} must equal f={f} in input",
                    case.name
                ));
            }
        }
    }
    Ok(())
}

fn parse_input(input: &[u8]) -> Result<Vec<Case>, String> {
    if input.len() > MAX_INPUT_BYTES {
        return Err(format!(
            "network input exceeds {MAX_INPUT_BYTES} bytes ({} bytes)",
            input.len()
        ));
    }
    if !input.iter().all(|byte| byte.is_ascii()) {
        return Err("network input is not ASCII".to_string());
    }
    let text = std::str::from_utf8(input).map_err(|_| "network input is not UTF-8".to_string())?;
    if !text.ends_with('\n') || text.contains('\r') {
        return Err("network input must use LF with a final LF".to_string());
    }
    let body = &text[..text.len() - 1];
    let lines: Vec<&str> = body.split('\n').collect();
    if lines.first() != Some(&INPUT_HEADER) {
        return Err("network input header changed".to_string());
    }
    let rows = &lines[1..];
    if rows.len() > MAX_ROWS {
        return Err(format!("network input exceeds {MAX_ROWS} rows"));
    }

    let mut cases: Vec<Case> = Vec::with_capacity(rows.len());
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut codec_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut stream_count = 0_usize;
    let mut reject_count = 0_usize;

    for (offset, line) in rows.iter().enumerate() {
        let row_number = offset + 2;
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 5 {
            return Err(format!("input row {row_number} needs 5 columns"));
        }
        let [case_name, packet_text, kind_text, side_text, fields_text] =
            [parts[0], parts[1], parts[2], parts[3], parts[4]];
        if !valid_case_name(case_name) {
            return Err(format!(
                "input row {row_number}: malformed case name {case_name:?}"
            ));
        }
        if !seen.insert(case_name.to_string()) {
            return Err(format!("duplicate case name {case_name}"));
        }
        let kind = match kind_text {
            "codec" => Kind::Codec,
            "stream" => Kind::Stream,
            "reject" => Kind::Reject,
            "truncated" => Kind::Truncated,
            other => return Err(format!("case {case_name}: unknown kind {other:?}")),
        };
        let side = Side::parse(side_text)
            .ok_or_else(|| format!("case {case_name}: bad side {side_text:?}"))?;
        let fields = parse_fields(fields_text).map_err(|e| format!("case {case_name}: {e}"))?;
        let mut case = Case {
            name: case_name.to_string(),
            packet_text: packet_text.to_string(),
            packet_id: None,
            kind,
            side,
            fields_text: fields_text.to_string(),
            fields,
            refs: Vec::new(),
            raw: Vec::new(),
        };

        match kind {
            Kind::Codec => {
                let id =
                    parse_packet_hex(packet_text).map_err(|e| format!("case {case_name}: {e}"))?;
                let (class, schema) = packet_spec(id).ok_or_else(|| {
                    format!(
                        "case {case_name}: codec packet {packet_text} outside the 21-packet scope"
                    )
                })?;
                let info =
                    validate_registry(id, side).map_err(|e| format!("case {case_name}: {e}"))?;
                if info.class != class {
                    return Err(format!(
                        "case {case_name}: registry class {} disagrees with packet spec {class}",
                        info.class
                    ));
                }
                if case.fields.len() != schema.len()
                    || case
                        .fields
                        .iter()
                        .zip(schema.iter())
                        .any(|(field, want)| field.name != want.0 || field.tag != want.1)
                {
                    return Err(format!(
                        "case {case_name}: codec fields do not match schema order for packet {packet_text}"
                    ));
                }
                for field in &case.fields {
                    validate_value(case_name, id, field)?;
                }
                validate_codec_limits(&case, id)?;
                codec_index.insert(case_name.to_string(), cases.len());
                case.packet_id = Some(id);
            }
            Kind::Stream => {
                stream_count += 1;
                if packet_text != "-" {
                    return Err(format!("case {case_name}: stream packet column must be -"));
                }
                if case.fields.len() != 1
                    || case.fields[0].name != "cases"
                    || case.fields[0].tag != "refs"
                {
                    return Err(format!(
                        "case {case_name}: stream fields must be cases=refs:..."
                    ));
                }
                let refs: Vec<String> = case.fields[0]
                    .value
                    .split(',')
                    .map(str::to_string)
                    .collect();
                if refs.is_empty() || refs.iter().any(|r| !valid_case_name(r)) {
                    return Err(format!("case {case_name}: malformed stream refs"));
                }
                case.refs = refs;
            }
            Kind::Reject | Kind::Truncated => {
                reject_count += 1;
                let id =
                    parse_packet_hex(packet_text).map_err(|e| format!("case {case_name}: {e}"))?;
                if kind == Kind::Truncated && packet_spec(id).is_none() {
                    return Err(format!(
                        "case {case_name}: truncated packet outside codec scope"
                    ));
                }
                if case.fields.len() != 1
                    || case.fields[0].name != "raw"
                    || case.fields[0].tag != "bytes"
                {
                    return Err(format!(
                        "case {case_name}: reject/truncated fields must be raw=bytes:..."
                    ));
                }
                let raw = bytes_value(&case.fields[0].value)
                    .map_err(|e| format!("case {case_name}: {e}"))?;
                if let Some(first) = raw.first()
                    && *first != id
                {
                    return Err(format!(
                        "case {case_name}: reject raw first byte disagrees with packet id"
                    ));
                }
                case.packet_id = Some(id);
                case.raw = raw;
            }
        }
        cases.push(case);
    }

    if stream_count > MAX_STREAM_CASES {
        return Err(format!(
            "more than {MAX_STREAM_CASES} stream cases ({stream_count})"
        ));
    }
    if reject_count > MAX_REJECT_CASES {
        return Err(format!(
            "more than {MAX_REJECT_CASES} reject/truncated cases ({reject_count})"
        ));
    }
    for case in &cases {
        if case.kind != Kind::Stream {
            continue;
        }
        for reference in &case.refs {
            let Some(&target_index) = codec_index.get(reference) else {
                return Err(format!(
                    "case {}: stream ref is not a codec case: {reference}",
                    case.name
                ));
            };
            let target_id = cases[target_index].packet_id.ok_or_else(|| {
                format!(
                    "case {}: stream ref {reference} has no packet id",
                    case.name
                )
            })?;
            validate_registry(target_id, case.side).map_err(|e| {
                format!(
                    "case {}: stream ref packet not allowed on stream side: {reference} ({e})",
                    case.name
                )
            })?;
        }
    }
    Ok(cases)
}

fn int_field(fields: &[Field], name: &str) -> Result<i32, String> {
    parse_decimal_i32(field_value(fields, name)?)
}

fn long_field(fields: &[Field], name: &str) -> Result<i64, String> {
    parse_decimal_i64(field_value(fields, name)?)
}

fn byte_field(fields: &[Field], name: &str) -> Result<i8, String> {
    let value = int_field(fields, name)?;
    i8::try_from(value).map_err(|_| format!("field {name} value {value} outside i8 range"))
}

fn bool_field(fields: &[Field], name: &str) -> Result<bool, String> {
    match field_value(fields, name)? {
        "1" => Ok(true),
        "0" => Ok(false),
        other => Err(format!("field {name} bool8 must be 0 or 1: {other:?}")),
    }
}

fn f32_field(fields: &[Field], name: &str) -> Result<f32, String> {
    let bits = u32::from_str_radix(field_value(fields, name)?, 16)
        .map_err(|_| format!("field {name} malformed f32 bits"))?;
    Ok(f32::from_bits(bits))
}

fn f64_field(fields: &[Field], name: &str) -> Result<f64, String> {
    let bits = u64::from_str_radix(field_value(fields, name)?, 16)
        .map_err(|_| format!("field {name} malformed f64 bits"))?;
    Ok(f64::from_bits(bits))
}

fn string_field(fields: &[Field], name: &str) -> Result<JavaString, String> {
    let value = field_value(fields, name)?;
    if value == "-" {
        return Ok(JavaString::default());
    }
    if !value.len().is_multiple_of(4) {
        return Err(format!("field {name} malformed str16 hex length"));
    }
    let mut units = Vec::with_capacity(value.len() / 4);
    let mut index = 0;
    while index < value.len() {
        let unit = u16::from_str_radix(&value[index..index + 4], 16)
            .map_err(|_| format!("field {name} malformed str16 unit"))?;
        units.push(unit);
        index += 4;
    }
    Ok(JavaString::new(units))
}

fn bytes_field(fields: &[Field], name: &str) -> Result<Vec<u8>, String> {
    bytes_value(field_value(fields, name)?)
}

fn i16s_field(fields: &[Field], name: &str) -> Result<Vec<i16>, String> {
    let value = field_value(fields, name)?;
    if value == "-" {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for piece in value.split(',') {
        let number = parse_decimal_i32(piece)?;
        out.push(
            i16::try_from(number)
                .map_err(|_| format!("field {name} entry {number} outside i16 range"))?,
        );
    }
    Ok(out)
}

fn construct_packet(case: &Case) -> Result<Packet, String> {
    let id = case
        .packet_id
        .ok_or_else(|| format!("case {}: missing packet id", case.name))?;
    let fields = &case.fields;
    let packet = match id {
        0x00 => Packet::KeepAlive,
        0x01 => Packet::Login {
            entity_id: int_field(fields, "a")?,
            username: string_field(fields, "b")?,
            seed: long_field(fields, "c")?,
            dimension: byte_field(fields, "d")?,
        },
        0x02 => Packet::PreLogin {
            username: string_field(fields, "a")?,
        },
        0x03 => Packet::Chat {
            message: string_field(fields, "a")?,
        },
        0x04 => Packet::SetTime {
            time: long_field(fields, "a")?,
        },
        0x05 => Packet::SetEquipment {
            entity_id: int_field(fields, "a")?,
            slot: int_field(fields, "b")?,
            item_id: int_field(fields, "c")?,
            damage: int_field(fields, "d")?,
        },
        0x06 => Packet::SpawnPosition {
            x: int_field(fields, "a")?,
            y: int_field(fields, "b")?,
            z: int_field(fields, "c")?,
        },
        0x08 => Packet::SetHealth {
            health: int_field(fields, "a")?,
        },
        0x09 => Packet::Respawn {
            dimension: byte_field(fields, "a")?,
        },
        0x0A => Packet::PlayerMovement {
            on_ground: bool_field(fields, "g")?,
        },
        0x0B => Packet::PlayerPosition {
            x: f64_field(fields, "a")?,
            y: f64_field(fields, "b")?,
            stance: f64_field(fields, "d")?,
            z: f64_field(fields, "c")?,
            on_ground: bool_field(fields, "g")?,
        },
        0x0C => Packet::PlayerRotation {
            yaw: f32_field(fields, "e")?,
            pitch: f32_field(fields, "f")?,
            on_ground: bool_field(fields, "g")?,
        },
        0x0D => Packet::PlayerPositionAndRotation {
            x: f64_field(fields, "a")?,
            y: f64_field(fields, "b")?,
            stance: f64_field(fields, "d")?,
            z: f64_field(fields, "c")?,
            yaw: f32_field(fields, "e")?,
            pitch: f32_field(fields, "f")?,
            on_ground: bool_field(fields, "g")?,
        },
        0x0E => Packet::MineBlock {
            status: int_field(fields, "e")?,
            x: int_field(fields, "a")?,
            y: int_field(fields, "b")?,
            z: int_field(fields, "c")?,
            face: int_field(fields, "d")?,
        },
        0x10 => Packet::SetHotbarSlot {
            slot: int_field(fields, "a")?,
        },
        0x32 => Packet::SetChunkVisibility {
            chunk_x: int_field(fields, "a")?,
            chunk_z: int_field(fields, "b")?,
            visible: bool_field(fields, "c")?,
        },
        0x33 => Packet::Chunk {
            x: int_field(fields, "a")?,
            y: int_field(fields, "b")?,
            z: int_field(fields, "c")?,
            size_x: int_field(fields, "d")?,
            size_y: int_field(fields, "e")?,
            size_z: int_field(fields, "f")?,
            compressed_length: int_field(fields, "h")?,
            compressed_data: bytes_field(fields, "g")?,
        },
        0x34 => Packet::SetMultipleBlocks {
            x: int_field(fields, "a")?,
            y: int_field(fields, "b")?,
            count: int_field(fields, "f")?,
            positions: i16s_field(fields, "c")?,
            block_ids: bytes_field(fields, "d")?,
            metadata: bytes_field(fields, "e")?,
        },
        0x35 => Packet::SetBlock {
            x: int_field(fields, "a")?,
            y: int_field(fields, "b")?,
            z: int_field(fields, "c")?,
            block_id: int_field(fields, "d")?,
            metadata: int_field(fields, "e")?,
        },
        0x65 => Packet::CloseContainer {
            window_id: int_field(fields, "a")?,
        },
        0xFF => Packet::Disconnect {
            reason: string_field(fields, "a")?,
        },
        other => {
            return Err(format!(
                "case {}: packet id {other:#04x} outside the 21-packet scope",
                case.name
            ));
        }
    };
    Ok(packet)
}

fn bool_text(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

/// Renders the decoded fields exactly like the native reflection formatter:
/// schema order, `name=tag:value`, raw float bits, `-` for empty values.
fn format_fields(packet: &Packet) -> String {
    match packet {
        Packet::KeepAlive => "-".to_string(),
        Packet::Login {
            entity_id,
            username,
            seed,
            dimension,
        } => format!(
            "a=i32:{entity_id};b=str16:{};c=i64:{seed};d=i8:{dimension}",
            string_hex_or_dash(username)
        ),
        Packet::PreLogin { username } => {
            format!("a=str16:{}", string_hex_or_dash(username))
        }
        Packet::Chat { message } => {
            format!("a=str16:{}", string_hex_or_dash(message))
        }
        Packet::SetTime { time } => format!("a=i64:{time}"),
        Packet::SetEquipment {
            entity_id,
            slot,
            item_id,
            damage,
        } => format!("a=i32:{entity_id};b=i16:{slot};c=i16:{item_id};d=i16:{damage}"),
        Packet::SpawnPosition { x, y, z } => format!("a=i32:{x};b=i32:{y};c=i32:{z}"),
        Packet::SetHealth { health } => format!("a=i16:{health}"),
        Packet::Respawn { dimension } => format!("a=i8:{dimension}"),
        Packet::PlayerMovement { on_ground } => {
            format!("g=bool8:{}", bool_text(*on_ground))
        }
        Packet::PlayerPosition {
            x,
            y,
            stance,
            z,
            on_ground,
        } => format!(
            "a=f64:{:016x};b=f64:{:016x};d=f64:{:016x};c=f64:{:016x};g=bool8:{}",
            x.to_bits(),
            y.to_bits(),
            stance.to_bits(),
            z.to_bits(),
            bool_text(*on_ground)
        ),
        Packet::PlayerRotation {
            yaw,
            pitch,
            on_ground,
        } => format!(
            "e=f32:{:08x};f=f32:{:08x};g=bool8:{}",
            yaw.to_bits(),
            pitch.to_bits(),
            bool_text(*on_ground)
        ),
        Packet::PlayerPositionAndRotation {
            x,
            y,
            stance,
            z,
            yaw,
            pitch,
            on_ground,
        } => format!(
            "a=f64:{:016x};b=f64:{:016x};d=f64:{:016x};c=f64:{:016x};e=f32:{:08x};f=f32:{:08x};g=bool8:{}",
            x.to_bits(),
            y.to_bits(),
            stance.to_bits(),
            z.to_bits(),
            yaw.to_bits(),
            pitch.to_bits(),
            bool_text(*on_ground)
        ),
        Packet::MineBlock {
            status,
            x,
            y,
            z,
            face,
        } => format!("e=u8:{status};a=i32:{x};b=u8:{y};c=i32:{z};d=u8:{face}"),
        Packet::SetHotbarSlot { slot } => format!("a=i16:{slot}"),
        Packet::SetChunkVisibility {
            chunk_x,
            chunk_z,
            visible,
        } => format!(
            "a=i32:{chunk_x};b=i32:{chunk_z};c=bool8:{}",
            bool_text(*visible)
        ),
        Packet::Chunk {
            x,
            y,
            z,
            size_x,
            size_y,
            size_z,
            compressed_length,
            compressed_data,
        } => format!(
            "a=i32:{x};b=i16:{y};c=i32:{z};d=u8:{size_x};e=u8:{size_y};f=u8:{size_z};h=i32:{compressed_length};g=bytes:{}",
            hex_or_dash(compressed_data)
        ),
        Packet::SetMultipleBlocks {
            x,
            y,
            count,
            positions,
            block_ids,
            metadata,
        } => {
            let positions_text = if positions.is_empty() {
                "-".to_string()
            } else {
                positions
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            };
            format!(
                "a=i32:{x};b=i32:{y};f=u16:{count};c=i16s:{positions_text};d=bytes:{};e=bytes:{}",
                hex_or_dash(block_ids),
                hex_or_dash(metadata)
            )
        }
        Packet::SetBlock {
            x,
            y,
            z,
            block_id,
            metadata,
        } => format!("a=i32:{x};b=u8:{y};c=i32:{z};d=u8:{block_id};e=u8:{metadata}"),
        Packet::CloseContainer { window_id } => format!("a=i8:{window_id}"),
        Packet::Disconnect { reason } => {
            format!("a=str16:{}", string_hex_or_dash(reason))
        }
    }
}

fn process_codec(case: &Case) -> Result<String, String> {
    let packet = construct_packet(case)?;
    let bytes =
        encode_packet(&packet).map_err(|e| format!("case {}: encode failed: {e}", case.name))?;
    let mut reader = Reader::new(&bytes);
    let decoded = decode_next(&mut reader, case.side)
        .map_err(|e| format!("case {}: decode failed: {e}", case.name))?
        .ok_or_else(|| format!("case {}: decode returned null", case.name))?;
    if !reader.is_empty() {
        return Err(format!(
            "case {}: decode left {} trailing bytes",
            case.name,
            reader.remaining_len()
        ));
    }
    Ok(format!(
        "{}\tok\t{:02x}\t{}\t{}\t{}\t{}",
        case.name,
        packet.id(),
        case.side.as_str(),
        hex_or_dash(&bytes),
        case.fields_text,
        format_fields(&decoded)
    ))
}

fn process_stream(
    case: &Case,
    cases: &[Case],
    codec_index: &BTreeMap<String, usize>,
) -> Result<String, String> {
    let mut joined: Vec<u8> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    let mut fields_in: Vec<String> = Vec::new();
    for reference in &case.refs {
        let Some(&target_index) = codec_index.get(reference) else {
            return Err(format!(
                "case {}: stream ref is not a codec case: {reference}",
                case.name
            ));
        };
        let target = &cases[target_index];
        let packet = construct_packet(target)?;
        let bytes = encode_packet(&packet)
            .map_err(|e| format!("case {}: encode of ref {reference} failed: {e}", case.name))?;
        ids.push(format!("{:02x}", packet.id()));
        fields_in.push(format!("{:02x}:{}", packet.id(), target.fields_text));
        joined.extend_from_slice(&bytes);
    }

    let mut reader = Reader::new(&joined);
    let mut fields_out: Vec<String> = Vec::new();
    while let Some(decoded) = decode_next(&mut reader, case.side)
        .map_err(|e| format!("case {}: stream decode failed: {e}", case.name))?
    {
        fields_out.push(format!("{:02x}:{}", decoded.id(), format_fields(&decoded)));
        if fields_out.len() > case.refs.len() {
            return Err(format!("case {}: stream produced extra packets", case.name));
        }
    }
    if fields_out.len() != case.refs.len() {
        return Err(format!(
            "case {}: stream packet count mismatch ({} of {})",
            case.name,
            fields_out.len(),
            case.refs.len()
        ));
    }
    Ok(format!(
        "{}\tok\t{}\t{}\t{}\t{}\t{}",
        case.name,
        ids.join("|"),
        case.side.as_str(),
        hex_or_dash(&joined),
        fields_in.join("|"),
        fields_out.join("|")
    ))
}

fn native_error_name(error: &CodecError) -> Result<&'static str, String> {
    match error {
        // The native decoder would read this packet with its own format;
        // the Rust codec scope is the 21 in-scope packets, so a reject row
        // naming one is a probe-level error rather than a native status.
        CodecError::UnsupportedPacketId(id) => Err(format!(
            "reject packet id {id:#04x} is registered but outside the codec scope"
        )),
        // Native `new byte[h]` with h < 0.
        CodecError::InvalidChunkLength { .. } => Ok("NegativeArraySizeException"),
        _ => Ok("IOException"),
    }
}

fn process_reject(case: &Case) -> Result<String, String> {
    let mut reader = Reader::new(&case.raw);
    let status = match decode_next(&mut reader, case.side) {
        Ok(Some(_)) => "ok".to_string(),
        Ok(None) => "ok:null".to_string(),
        Err(error) => format!("error:{}", native_error_name(&error)?),
    };
    Ok(format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t-",
        case.name,
        status,
        case.packet_text,
        case.side.as_str(),
        hex_or_dash(&case.raw),
        case.fields_text
    ))
}

fn run(input: &[u8]) -> Result<String, String> {
    let cases = parse_input(input)?;
    let mut codec_index: BTreeMap<String, usize> = BTreeMap::new();
    for (index, case) in cases.iter().enumerate() {
        if case.kind == Kind::Codec {
            codec_index.insert(case.name.clone(), index);
        }
    }

    let mut out = String::new();
    out.push_str(OUTPUT_HEADER);
    out.push('\n');
    for case in cases.iter().filter(|case| case.kind == Kind::Codec) {
        out.push_str(&process_codec(case)?);
        out.push('\n');
    }
    for case in cases.iter().filter(|case| case.kind == Kind::Stream) {
        out.push_str(&process_stream(case, &cases, &codec_index)?);
        out.push('\n');
    }
    for case in cases
        .iter()
        .filter(|case| matches!(case.kind, Kind::Reject | Kind::Truncated))
    {
        out.push_str(&process_reject(case)?);
        out.push('\n');
    }
    Ok(out)
}

fn main() {
    if std::env::args_os().len() > 1 {
        eprintln!("network_probe: unexpected arguments");
        std::process::exit(2);
    }
    let mut input = Vec::new();
    if let Err(error) = io::stdin().read_to_end(&mut input) {
        eprintln!("network_probe: failed to read stdin: {error}");
        std::process::exit(2);
    }
    match run(&input) {
        Ok(output) => {
            let mut stdout = io::stdout().lock();
            if let Err(error) = stdout.write_all(output.as_bytes()) {
                eprintln!("network_probe: failed to write stdout: {error}");
                std::process::exit(2);
            }
        }
        Err(error) => {
            eprintln!("network_probe: {error}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::run;
    use std::io::Write;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    const HEADER: &str = "case\tstatus\tid\tside\tbytes\tfields_in\tfields_out\n";

    fn run_text(input: &str) -> String {
        run(input.as_bytes()).expect("valid probe input")
    }

    #[test]
    fn keepalive_row_matches_native_schema_exactly() {
        let input = "case\tpacket\tkind\tside\tfields\nlz-keepalive\t00\tcodec\tclientbound\t-\n";
        let expected = format!("{HEADER}lz-keepalive\tok\t00\tclientbound\t00\t-\t-\n");
        assert_eq!(run_text(input), expected);
    }

    #[test]
    fn equipment_truncation_renders_decoded_fields() {
        let input = "case\tpacket\tkind\tside\tfields\n\
            s-equipment-truncate\t05\tcodec\tclientbound\ta=i32:-1;b=i16:74565;c=i16:65535;d=i16:-32769\n";
        let output = run_text(input);
        let expected = format!(
            "{HEADER}s-equipment-truncate\tok\t05\tclientbound\t05ffffffff2345ffff7fff\t\
             a=i32:-1;b=i16:74565;c=i16:65535;d=i16:-32769\t\
             a=i32:-1;b=i16:9029;c=i16:-1;d=i16:32767\n"
        );
        assert_eq!(output, expected);
    }

    #[test]
    fn chunk_tiny_row_shows_inflated_zero_padded_bytes() {
        let input = "case\tpacket\tkind\tside\tfields\n\
            ef-chunk-tiny\t33\tcodec\tclientbound\ta=i32:0;b=i16:0;c=i32:0;d=u8:1;e=u8:1;f=u8:1;h=i32:10;g=bytes:78da6364020000060004\n";
        let output = run_text(input);
        assert!(
            output.contains("\tok\t33\tclientbound\t33"),
            "unexpected row: {output}"
        );
        assert!(
            output.contains("h=i32:10;g=bytes:0102"),
            "inflated field missing: {output}"
        );
    }

    #[test]
    fn nan_bits_canonicalise_and_negative_zero_survives() {
        let input = "case\tpacket\tkind\tside\tfields\n\
            vh-nan\t0c\tcodec\tserverbound\te=f32:7fc00001;f=f32:80000000;g=bool8:1\n";
        let output = run_text(input);
        assert!(
            output.contains("\t0c7fc000008000000001\t"),
            "wire bytes not canonical: {output}"
        );
        assert!(
            output.contains("e=f32:7fc00000;f=f32:80000000"),
            "decoded bits not canonical: {output}"
        );
    }

    #[test]
    fn stream_row_joins_ids_and_fields_with_pipes() {
        let input = "case\tpacket\tkind\tside\tfields\n\
            hg-time\t04\tcodec\tclientbound\ta=i64:1234567890123\n\
            stream-clientbound\t-\tstream\tclientbound\tcases=refs:hg-time\n";
        let expected = format!(
            "{HEADER}hg-time\tok\t04\tclientbound\t040000011f71fb04cb\ta=i64:1234567890123\ta=i64:1234567890123\n\
             stream-clientbound\tok\t04\tclientbound\t040000011f71fb04cb\t04:a=i64:1234567890123\t04:a=i64:1234567890123\n"
        );
        assert_eq!(run_text(input), expected);
    }

    #[test]
    fn reject_and_truncated_rows_carry_native_statuses() {
        let input = "case\tpacket\tkind\tside\tfields\n\
            reject-unknown-id-1a\t1a\treject\tclientbound\traw=bytes:1a\n\
            reject-wrong-side-hg\t04\treject\tserverbound\traw=bytes:040000011f71fb04cb\n\
            reject-string-negative\t03\treject\tclientbound\traw=bytes:03ffff\n\
            reject-string-over-max\t03\treject\tclientbound\traw=bytes:030078\n\
            truncated-pe-payload\t03\ttruncated\tclientbound\traw=bytes:03000500410042\n";
        let output = run_text(input);
        let rows: Vec<&str> = output.lines().collect();
        assert_eq!(rows.len(), 6);
        assert_eq!(
            rows[1],
            "reject-unknown-id-1a\terror:IOException\t1a\tclientbound\t1a\traw=bytes:1a\t-"
        );
        assert_eq!(
            rows[2],
            "reject-wrong-side-hg\terror:IOException\t04\tserverbound\t040000011f71fb04cb\traw=bytes:040000011f71fb04cb\t-"
        );
        assert!(rows[3].contains("\terror:IOException\t03\tclientbound\t03ffff\t"));
        assert!(rows[4].contains("\terror:IOException\t03\tclientbound\t030078\t"));
        assert_eq!(
            rows[5],
            "truncated-pe-payload\tok:null\t03\tclientbound\t03000500410042\traw=bytes:03000500410042\t-"
        );
    }

    #[test]
    fn bad_zlib_reject_row_is_io_error() {
        let input = "case\tpacket\tkind\tside\tfields\n\
            reject-bad-zlib-ef\t33\treject\tclientbound\traw=bytes:330000000000400000000000000000000004deadbeef\n";
        let output = run_text(input);
        assert!(
            output.contains("\terror:IOException\t33\tclientbound\t"),
            "{output}"
        );
    }

    #[test]
    fn strict_validation_rejects_malformed_inputs() {
        let header = "case\tpacket\tkind\tside\tfields\n";
        let long_chat: String = "0041".repeat(120);
        let cases: Vec<String> = vec![
            // No final LF.
            "case\tpacket\tkind\tside\tfields\nlz\t00\tcodec\tclientbound\t-".to_string(),
            // CR.
            format!("{header}lz\t00\tcodec\tclientbound\t-\r\n"),
            // Bad header.
            "case\tpacket\n".to_string(),
            // Duplicate case name.
            format!("{header}lz\t00\tcodec\tclientbound\t-\nlz\t00\tcodec\tclientbound\t-\n"),
            // Wrong side for a codec case (hg is clientbound-only).
            format!("{header}hg\t04\tcodec\tserverbound\ta=i64:1\n"),
            // Non-canonical decimal.
            format!("{header}hg\t04\tcodec\tclientbound\ta=i64:007\n"),
            // Uppercase hex.
            format!("{header}pe\t03\tcodec\tclientbound\ta=str16:004A\n"),
            // String over the chat maximum of 119 code units.
            format!("{header}pe\t03\tcodec\tclientbound\ta=str16:{long_chat}\n"),
            // ef h != g length.
            format!(
                "{header}ef\t33\tcodec\tclientbound\ta=i32:0;b=i16:0;c=i32:0;d=u8:1;e=u8:1;f=u8:1;h=i32:9;g=bytes:78da6364020000060004\n"
            ),
            // Unknown stream ref.
            format!("{header}stream-x\t-\tstream\tclientbound\tcases=refs:nope\n"),
            // Reject raw first byte disagrees with packet column.
            format!("{header}rej\t04\treject\tclientbound\traw=bytes:05\n"),
            // Unknown kind.
            format!("{header}x\t00\tbogus\tclientbound\t-\n"),
            // Codec packet outside the 21-packet scope.
            format!("{header}x\t07\tcodec\tserverbound\t-\n"),
            // Field order swapped versus the schema.
            format!("{header}rc\t06\tcodec\tclientbound\tb=i32:2;a=i32:1;c=i32:3\n"),
        ];
        for input in &cases {
            assert!(
                run(input.as_bytes()).is_err(),
                "input must be rejected: {input:?}"
            );
        }
    }

    fn probe_binary() -> PathBuf {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps directory");
        let examples = deps
            .parent()
            .expect("target debug directory")
            .join("examples");
        let mut path = examples.join("network_probe");
        if cfg!(windows) {
            path.set_extension("exe");
        }
        path
    }

    fn run_binary(input: &[u8]) -> std::process::Output {
        let binary = probe_binary();
        assert!(
            binary.is_file(),
            "probe binary missing at {}",
            binary.display()
        );
        let mut child = Command::new(&binary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn network_probe");
        child
            .stdin
            .as_mut()
            .expect("probe stdin")
            .write_all(input)
            .expect("write probe stdin");
        child.wait_with_output().expect("wait for network_probe")
    }

    #[test]
    fn binary_writes_exact_output_and_no_partial_stdout_on_late_error() {
        let valid = b"case\tpacket\tkind\tside\tfields\nlz-keepalive\t00\tcodec\tclientbound\t-\n";
        let output = run_binary(valid);
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            output.stdout,
            run_text(std::str::from_utf8(valid).unwrap()).into_bytes()
        );

        // Second row is invalid (hg on the serverbound side): the whole
        // run must fail with empty stdout, even though row one is fine.
        let late_bad = b"case\tpacket\tkind\tside\tfields\n\
            lz-keepalive\t00\tcodec\tclientbound\t-\n\
            hg-time\t04\tcodec\tserverbound\ta=i64:1\n";
        let output = run_binary(late_bad);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty(), "late error leaked partial stdout");
        assert!(
            !output.stderr.is_empty(),
            "late error must diagnose on stderr"
        );
    }
}
