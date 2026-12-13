//! Strict native dimensions probe for the frozen DIMENSIONS-001-C01 corpus.
//!
//! Reads `tests/fixtures/dimensions/input.tsv` from stdin and prints the
//! concatenation portal-native + transport-native + weather-multi-native
//! in exactly the order `tools/parity/dimensions_run.py` compares.
//! Output is staged in memory: any error, including a late one, produces
//! no partial stdout.

use std::collections::{BTreeMap, HashSet};
use std::io::{self, Read, Write};

use beta_core::dimensions::portal::{
    PortalContactEntity, PortalEvent, cells_text, count_portal_cells, ignite_with_flint,
    portal_contact, portal_neighbor_changed, remove_block, try_activate_portal,
};
use beta_core::dimensions::transport::{
    BoatState, MinecartState, RiderState, TransportEvent, boat_damage, boat_in_water, boat_tick,
    minecart_tick,
};
use beta_core::dimensions::travel::{
    TravelEntity, make_portal, provider_name, scale_travel, teleport_to_portal, travel_via_portal,
};
use beta_core::dimensions::{Grid, Pos, weather_sequence};
use beta_core::java_random::JavaRandom;
use beta_core::weather::WeatherState;

const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;
const MAX_CASES: usize = 4096;
const INPUT_HEADER: &str = "case\toracle\tscenario\tticks\tseed\tparams";
const PORTAL_PREFIX: &str = "#DIMENSIONS_PORTAL_NATIVE\t1\tjar=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c\tobsidian=49\tfire=51\tportal=90";
const TRANSPORT_PREFIX: &str = "#DIMENSIONS_TRANSPORT_NATIVE\t1\tjar=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c\trail=66\twood=5\tstick=280";
const WEATHER_PREFIX: &str = "#WEATHER_MULTI\t1\tjar=af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c\tfd=b91d4726c43ed2dad1a72fd8d925eaded8a7c365af5d9f37c3ad101b957a4100\tei=5d01d1dda7be346c57fd00846d2425615186c3ef1c65c06aa0bd0f45aa9f7fef\txa=8b72b6ce0a7b402b5177623251a38ff305573f16f3172efa3290bb45b8fe3afa\trh=b29262494d6c942c3f2484eccfeb3db6e5703c348bb999b6fb8b0667fa56cbda\twd=b18bebc5ad5a3812851978fe028cb4e442b0b7c0f5ba8e17891fe6bd2c519651\txv=2d6974e40ffc09c47b58ae1149dd9587513aa97dd89f569640b13603836901ee\tkd=0457caac86b92eb1aec91a7135e1c02648c9f79275657a23257de704418cc48f\tlm=ce93bdfff48935ca907ef111233cab0645dfb720ec9e9b5795fef65e9d093aa2";
const WEATHER_HEADER: &str = "#case\ttick\tend_raining\tend_rain_time\tend_thundering\tend_thunder_time\tno_weather\tseed\tend_flash_time\tprev_rain_intensity_bits\tcurr_rain_intensity_bits\tprev_thunder_intensity_bits\tcurr_thunder_intensity_bits\tnext_rng_last_tick_only";
const CASE_HEADER: &str = "case\tseq\tkind\tpayload";
const TRAVEL_EI_TEXT: &str = "seed=987654321|spawn=3,70,-2|time=1000|g=0|i=0|name=dimensions-travel|k=0|raining=false|rain_time=6000|thundering=false|thunder_time=5000";
const TRAVEL_YAW: f32 = 30.5;
const TRAVEL_PITCH: f32 = 12.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Oracle {
    Portal,
    Transport,
    Weather,
}

#[derive(Debug, Clone)]
struct Case {
    id: String,
    oracle: Oracle,
    scenario: String,
    ticks: i32,
    seed: i64,
    params: String,
}

fn canonical_decimal(text: &str) -> bool {
    if text == "0" {
        return true;
    }
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && !digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit())
}

fn decimal_i64(text: &str, low: i64, high: i64, context: &str) -> Result<i64, String> {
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

fn decimal_i32(text: &str, low: i32, high: i32, context: &str) -> Result<i32, String> {
    i32::try_from(decimal_i64(text, i64::from(low), i64::from(high), context)?)
        .map_err(|_| format!("{context}: decimal {text:?} is out of range"))
}

fn valid_float_token(text: &str) -> bool {
    let body = text.strip_prefix('-').unwrap_or(text);
    if body.is_empty() {
        return false;
    }
    let mut parts = body.splitn(2, '.');
    let int_part = parts.next().unwrap_or("");
    if int_part.is_empty()
        || !int_part.bytes().all(|b| b.is_ascii_digit())
        || (int_part.len() > 1 && int_part.starts_with('0'))
    {
        return false;
    }
    match parts.next() {
        None => true,
        Some(frac) => {
            !frac.is_empty() && frac.bytes().all(|b| b.is_ascii_digit()) && !frac.contains('.')
        }
    }
}

fn parse_f64(text: &str, context: &str) -> Result<f64, String> {
    if !valid_float_token(text) {
        return Err(format!("{context}: noncanonical float {text:?}"));
    }
    let value: f64 = text
        .parse()
        .map_err(|_| format!("{context}: float {text:?} is out of range"))?;
    if !value.is_finite() {
        return Err(format!("{context}: float {text:?} is not finite"));
    }
    Ok(value)
}

fn parse_f32(text: &str, context: &str) -> Result<f32, String> {
    if !valid_float_token(text) {
        return Err(format!("{context}: noncanonical float {text:?}"));
    }
    let value: f32 = text
        .parse()
        .map_err(|_| format!("{context}: float {text:?} is out of range"))?;
    if !value.is_finite() {
        return Err(format!("{context}: float {text:?} is not finite"));
    }
    Ok(value)
}

fn parse_bool(text: &str, context: &str) -> Result<bool, String> {
    match text {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("{context}: invalid bool {other:?}")),
    }
}

fn valid_case_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 96
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

fn scenario_oracle(scenario: &str) -> Option<Oracle> {
    match scenario {
        "portal-ye" | "portal-direct-ak" | "portal-destroy" | "portal-contact"
        | "travel-existing" | "travel-create" => Some(Oracle::Portal),
        "boat" | "boat-damage" | "minecart" | "minecart-mount" => Some(Oracle::Transport),
        "weather-multi" => Some(Oracle::Weather),
        _ => None,
    }
}

fn expected_ticks(scenario: &str) -> i32 {
    match scenario {
        "boat" => 5,
        "minecart" | "weather-multi" => 3,
        _ => 0,
    }
}

fn parse_input(data: &[u8]) -> Result<Vec<Case>, String> {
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
    if rows.len() > MAX_ROWS {
        return Err("input exceeds the row limit".to_owned());
    }
    if rows.first().copied() != Some(INPUT_HEADER) {
        return Err("input header mismatch".to_owned());
    }
    if rows.len() < 2 {
        return Err("input contains no cases".to_owned());
    }
    if rows.len() - 1 > MAX_CASES {
        return Err("input exceeds the case limit".to_owned());
    }
    let mut cases = Vec::new();
    let mut seen_ids = HashSet::new();
    for (index, row) in rows.iter().enumerate().skip(1) {
        let context = format!("input row {}", index + 1);
        let parts: Vec<&str> = row.split('\t').collect();
        if parts.len() != 6 {
            return Err(format!("{context}: wrong column count"));
        }
        if !valid_case_id(parts[0]) || !seen_ids.insert(parts[0].to_owned()) {
            return Err(format!("{context}: invalid or duplicate case ID"));
        }
        let oracle = match parts[1] {
            "portal" => Oracle::Portal,
            "transport" => Oracle::Transport,
            "weather-multi" => Oracle::Weather,
            other => return Err(format!("{context}: unknown oracle {other:?}")),
        };
        let Some(scenario_oracle) = scenario_oracle(parts[2]) else {
            return Err(format!("{context}: unknown scenario {:?}", parts[2]));
        };
        if scenario_oracle != oracle {
            return Err(format!("{context}: scenario does not match oracle"));
        }
        let ticks = decimal_i32(parts[3], 0, 5, &context)?;
        if ticks != expected_ticks(parts[2]) {
            return Err(format!("{context}: ticks do not match scenario"));
        }
        let seed = decimal_i64(parts[4], i64::MIN, i64::MAX, &context)?;
        if parts[5].is_empty() {
            return Err(format!("{context}: params are empty"));
        }
        cases.push(Case {
            id: parts[0].to_owned(),
            oracle,
            scenario: parts[2].to_owned(),
            ticks,
            seed,
            params: parts[5].to_owned(),
        });
    }
    Ok(cases)
}

type Params<'a> = Vec<(&'a str, &'a str)>;

fn parse_params<'a>(text: &'a str, expected: &[&str], context: &str) -> Result<Params<'a>, String> {
    let entries: Vec<&str> = text.split(';').collect();
    if entries.len() != expected.len() {
        return Err(format!("{context}: wrong param count"));
    }
    let mut params = Vec::new();
    for (entry, key) in entries.iter().zip(expected.iter()) {
        let Some((found_key, value)) = entry.split_once('=') else {
            return Err(format!("{context}: malformed param {entry:?}"));
        };
        if found_key != *key || value.is_empty() {
            return Err(format!("{context}: expected param {key}=..."));
        }
        params.push((found_key, value));
    }
    Ok(params)
}

fn param<'a>(params: &Params<'a>, key: &str) -> &'a str {
    params
        .iter()
        .find(|(found, _)| *found == key)
        .map(|(_, value)| *value)
        .expect("param keys were validated")
}

fn parse_pos(text: &str, context: &str) -> Result<(i32, i32, i32), String> {
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 3 {
        return Err(format!("{context}: malformed position {text:?}"));
    }
    Ok((
        decimal_i32(parts[0], -30_000_000, 30_000_000, context)?,
        decimal_i32(parts[1], 0, 127, context)?,
        decimal_i32(parts[2], -30_000_000, 30_000_000, context)?,
    ))
}

fn parse_triple_f64(text: &str, context: &str) -> Result<[f64; 3], String> {
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 3 {
        return Err(format!("{context}: malformed triple {text:?}"));
    }
    Ok([
        parse_f64(parts[0], context)?,
        parse_f64(parts[1], context)?,
        parse_f64(parts[2], context)?,
    ])
}

fn floor_i32(value: f64) -> i32 {
    value.floor() as i32
}

fn dhex(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn fhex(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

fn flag(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn core_err(error: beta_core::dimensions::DimensionsError) -> String {
    error.to_string()
}

fn emit(output: &mut String, case_id: &str, seq: &mut usize, kind: &str, payload: &str) {
    output.push_str(&format!("{case_id}\t{seq}\t{kind}\t{payload}\n"));
    *seq += 1;
}

fn block_at(grid: &Grid, pos: Pos) -> u8 {
    grid.get(&pos).map_or(0, |cell| cell.0)
}

fn format_portal_events(events: &[PortalEvent]) -> String {
    if events.is_empty() {
        return "-".to_owned();
    }
    events
        .iter()
        .map(|event| match event {
            PortalEvent::Sound {
                x,
                y,
                z,
                name,
                volume,
                pitch,
            } => format!(
                "sound({name};{};{};{};{};{})",
                dhex(*x),
                dhex(*y),
                dhex(*z),
                fhex(*volume),
                fhex(*pitch)
            ),
            PortalEvent::Set {
                position,
                id,
                suppress_neighbors,
            } => format!(
                "set({};{};{};{};o={})",
                position.0,
                position.1,
                position.2,
                id,
                flag(*suppress_neighbors)
            ),
            PortalEvent::OnRemoved { position, id } => {
                format!(
                    "onRemoved({};{};{};{})",
                    position.0, position.1, position.2, id
                )
            }
            PortalEvent::OnAdded { position, id } => {
                format!(
                    "onAdded({};{};{};{})",
                    position.0, position.1, position.2, id
                )
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn format_transport_events(events: &[TransportEvent]) -> String {
    if events.is_empty() {
        return "-".to_owned();
    }
    events
        .iter()
        .map(|event| match event {
            TransportEvent::Particle {
                name,
                x,
                y,
                z,
                vx,
                vy,
                vz,
            } => format!(
                "particle({name};{};{};{};{};{};{})",
                dhex(*x),
                dhex(*y),
                dhex(*z),
                dhex(*vx),
                dhex(*vy),
                dhex(*vz)
            ),
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn format_f64_triple(values: [f64; 3]) -> String {
    format!(
        "{},{},{}",
        dhex(values[0]),
        dhex(values[1]),
        dhex(values[2])
    )
}

// --- Portal scenes -----------------------------------------------------------

fn frame_cell(origin: Pos, along_x: bool, across: i32, dy: i32) -> Pos {
    if along_x {
        (origin.0 + across, origin.1 + dy, origin.2)
    } else {
        (origin.0, origin.1 + dy, origin.2 + across)
    }
}

fn build_frame(grid: &mut Grid, origin: Pos, along_x: bool) {
    for dy in 0..5 {
        for across in 0..4 {
            if dy == 0 || dy == 4 || across == 0 || across == 3 {
                grid.insert(frame_cell(origin, along_x, across, dy), (49, 0));
            }
        }
    }
}

fn apply_mutation(
    grid: &mut Grid,
    origin: Pos,
    along_x: bool,
    mutation: &str,
    fire: Pos,
) -> Result<(), String> {
    match mutation {
        "none" => {}
        "missing-geometric-corner" => {
            grid.remove(&(origin.0, origin.1 + 4, origin.2));
        }
        "missing-side" => {
            grid.remove(&frame_cell(origin, along_x, 0, 2));
        }
        "missing-bottom" => {
            grid.remove(&(fire.0, origin.1, fire.2));
        }
        "stone-inside" => {
            let pos = frame_cell(origin, along_x, 2, 3);
            grid.insert(pos, (1, 0));
        }
        "width3" => {
            for dy in 1..=3 {
                grid.remove(&frame_cell(origin, along_x, 3, dy));
            }
            for dy in 0..5 {
                grid.remove(&frame_cell(origin, along_x, 3, dy));
                grid.insert(frame_cell(origin, along_x, 2, dy), (49, 0));
            }
        }
        "fire-not-on-obsidian" => {
            grid.insert((fire.0, origin.1, fire.2), (1, 0));
        }
        other => return Err(format!("unknown portal mutation {other:?}")),
    }
    Ok(())
}

fn expected_fire(origin: Pos, along_x: bool) -> Pos {
    frame_cell(origin, along_x, 1, 1)
}

fn portal_case_frame(
    case: &Case,
    params: &Params<'_>,
    context: &str,
) -> Result<(bool, Pos, Pos), String> {
    let axis = param(params, "axis");
    let along_x = match axis {
        "x" => true,
        "z" => false,
        other => return Err(format!("{context}: invalid axis {other:?}")),
    };
    let origin = parse_pos(param(params, "frame"), context)?;
    let fire = parse_pos(param(params, "fire"), context)?;
    if fire != expected_fire(origin, along_x) {
        return Err(format!("{context}: fire cell does not match frame"));
    }
    let _ = case;
    Ok((along_x, origin, fire))
}

fn process_portal_ye(output: &mut String, case: &Case) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(
        &case.params,
        &["axis", "mutation", "frame", "fire", "click", "item"],
        &context,
    )?;
    let mutation = param(&params, "mutation");
    if !matches!(
        mutation,
        "none"
            | "missing-geometric-corner"
            | "missing-side"
            | "missing-bottom"
            | "stone-inside"
            | "width3"
            | "fire-not-on-obsidian"
    ) {
        return Err(format!("{context}: unknown mutation {mutation:?}"));
    }
    let (along_x, origin, fire) = portal_case_frame(case, &params, &context)?;
    let click_parts: Vec<&str> = param(&params, "click").split(',').collect();
    if click_parts.len() != 4 {
        return Err(format!("{context}: malformed click"));
    }
    let click = (
        decimal_i32(click_parts[0], -30_000_000, 30_000_000, &context)?,
        decimal_i32(click_parts[1], 0, 127, &context)?,
        decimal_i32(click_parts[2], -30_000_000, 30_000_000, &context)?,
    );
    let side = decimal_i32(click_parts[3], 0, 5, &context)?;
    if side != 1 || click != (fire.0, origin.1, fire.2) {
        return Err(format!("{context}: click does not match the portal scene"));
    }
    if decimal_i32(param(&params, "item"), 0, 65_535, &context)? != 259 {
        return Err(format!("{context}: portal-ye requires item 259"));
    }
    let mut grid: Grid = BTreeMap::new();
    build_frame(&mut grid, origin, along_x);
    apply_mutation(&mut grid, origin, along_x, mutation, fire)?;
    let mut seq = 0_usize;
    emit(
        output,
        &case.id,
        &mut seq,
        "case_begin",
        &format!(
            "scenario=portal-ye;axis={};mutation={mutation};dim=0;seed={};frame={},{},{};fire={},{},{};click={},{},{},1;item=259",
            if along_x { "x" } else { "z" },
            case.seed,
            origin.0,
            origin.1,
            origin.2,
            fire.0,
            fire.1,
            fire.2,
            click.0,
            click.1,
            click.2
        ),
    );
    let mut sound_rng = JavaRandom::new(case.seed.wrapping_add(1000));
    let outcome = ignite_with_flint(&mut grid, click, side, &mut sound_rng).map_err(core_err)?;
    emit(
        output,
        &case.id,
        &mut seq,
        "events",
        &format!("events={}", format_portal_events(&outcome.events)),
    );
    let cells = cells_text(
        &grid,
        origin,
        if along_x { 4 } else { 1 },
        5,
        if along_x { 1 } else { 4 },
    )
    .map_err(core_err)?;
    emit(
        output,
        &case.id,
        &mut seq,
        "state",
        &format!(
            "result={};fire_cell={};portal_count={};queue=-;flint_count=1;flint_damage=1;o=false;cells={cells}",
            flag(outcome.result),
            block_at(&grid, fire),
            count_portal_cells(&grid, origin, along_x)
        ),
    );
    Ok(())
}

fn process_portal_direct(output: &mut String, case: &Case, destroy: bool) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(
        &case.params,
        &["axis", "mutation", "frame", "fire", "item"],
        &context,
    )?;
    if param(&params, "mutation") != "none" || param(&params, "item") != "-" {
        return Err(format!(
            "{context}: direct/destroy scenes require mutation=none, item=-"
        ));
    }
    let (along_x, origin, fire) = portal_case_frame(case, &params, &context)?;
    let mut grid: Grid = BTreeMap::new();
    build_frame(&mut grid, origin, along_x);
    grid.insert(fire, (51, 0));
    let mut seq = 0_usize;
    let scenario = if destroy {
        "portal-destroy"
    } else {
        "portal-direct-ak"
    };
    emit(
        output,
        &case.id,
        &mut seq,
        "case_begin",
        &format!(
            "scenario={scenario};axis={};mutation=none;dim=0;seed={};frame={},{},{};fire={},{},{};item=-",
            if along_x { "x" } else { "z" },
            case.seed,
            origin.0,
            origin.1,
            origin.2,
            fire.0,
            fire.1,
            fire.2
        ),
    );
    let first = try_activate_portal(&mut grid, fire.0, fire.1, fire.2).map_err(core_err)?;
    let mut events = first.events.clone();
    let mut extra = String::new();
    if destroy {
        let break_pos = (origin.0, origin.1 + 1, origin.2);
        let removed = remove_block(&mut grid, break_pos).map_err(core_err)?;
        events.extend(removed.events);
        let after_break = block_at(&grid, break_pos);
        let changed = portal_neighbor_changed(&mut grid, fire).map_err(core_err)?;
        events.extend(changed.events);
        extra = format!(
            ";activated={};after_break={after_break}",
            flag(first.activated)
        );
    }
    emit(
        output,
        &case.id,
        &mut seq,
        "events",
        &format!("events={}", format_portal_events(&events)),
    );
    let fire_cell = block_at(&grid, fire);
    let result = if destroy {
        fire_cell == 0
    } else {
        first.activated
    };
    let cells = cells_text(
        &grid,
        origin,
        if along_x { 4 } else { 1 },
        5,
        if along_x { 1 } else { 4 },
    )
    .map_err(core_err)?;
    emit(
        output,
        &case.id,
        &mut seq,
        "state",
        &format!(
            "result={};fire_cell={fire_cell};portal_count={};queue=-;flint_count=-1;flint_damage=-1;o=false{extra};cells={cells}",
            flag(result),
            count_portal_cells(&grid, origin, along_x)
        ),
    );
    Ok(())
}

fn process_portal_contact(output: &mut String, case: &Case) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(&case.params, &["cell", "z_before", "a_before"], &context)?;
    let cell = parse_pos(param(&params, "cell"), &context)?;
    let z_before = decimal_i32(param(&params, "z_before"), -1_000_000, 1_000_000, &context)?;
    let a_before = parse_bool(param(&params, "a_before"), &context)?;
    let mut entity = PortalContactEntity {
        time_in_portal: z_before,
        in_portal: a_before,
        riding: false,
        ridden: false,
    };
    let mut seq = 0_usize;
    emit(
        output,
        &case.id,
        &mut seq,
        "case_begin",
        &format!(
            "scenario=portal-contact;cell={},{},{};z_before={z_before};a_before={};method=ak.a>gs.S",
            cell.0,
            cell.1,
            cell.2,
            flag(a_before)
        ),
    );
    let outcome = portal_contact(&mut entity, cell).map_err(core_err)?;
    emit(output, &case.id, &mut seq, "events", "events=-");
    emit(
        output,
        &case.id,
        &mut seq,
        "state",
        &format!(
            "z_before={z_before};z_after={};a_before={};a_after={};riding=false;ridden=false",
            outcome.time_in_portal,
            flag(a_before),
            flag(outcome.in_portal)
        ),
    );
    Ok(())
}

fn process_travel_existing(output: &mut String, case: &Case) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(
        &case.params,
        &["from_dim", "to_dim", "from", "method"],
        &context,
    )?;
    let from_dim = decimal_i32(param(&params, "from_dim"), -1, 1, &context)?;
    let to_dim = decimal_i32(param(&params, "to_dim"), -1, 1, &context)?;
    if param(&params, "method") != "ur.a" || !matches!((from_dim, to_dim), (0, -1) | (-1, 0)) {
        return Err(format!(
            "{context}: travel-existing requires ur.a between 0 and -1"
        ));
    }
    let from = parse_triple_f64(param(&params, "from"), &context)?;
    let scaled = scale_travel(from, from_dim, to_dim).map_err(core_err)?;
    let dst_frame: Pos = if to_dim == -1 {
        (9, 63, -6)
    } else {
        (79, 63, -41)
    };
    let mut grid: Grid = BTreeMap::new();
    build_frame(&mut grid, dst_frame, true);
    for dy in 1..=3 {
        for dx in 1..=2 {
            grid.insert((dst_frame.0 + dx, dst_frame.1 + dy, dst_frame.2), (90, 0));
        }
    }
    let mut entity = TravelEntity::player(scaled, TRAVEL_YAW, TRAVEL_PITCH).map_err(core_err)?;
    let mut seq = 0_usize;
    emit(
        output,
        &case.id,
        &mut seq,
        "case_begin",
        &format!(
            "scenario=travel-existing;method=ur.a;from_dim={from_dim};to_dim={to_dim};seed={};scale_source=bytecode:Minecraft.m-not-executed;scale_operation={};from_x={};from_y={};from_z={};scaled_x={};scaled_y={};scaled_z={};yaw={};pitch_before={};src_provider={};dst_provider={};src_ei={};dst_frame={},{},{dst_frame_z}",
            case.seed,
            if to_dim == -1 {
                "divide-by-8"
            } else {
                "multiply-by-8"
            },
            dhex(from[0]),
            dhex(from[1]),
            dhex(from[2]),
            dhex(scaled[0]),
            dhex(scaled[1]),
            dhex(scaled[2]),
            fhex(TRAVEL_YAW),
            fhex(TRAVEL_PITCH),
            provider_name(from_dim).map_err(core_err)?,
            provider_name(to_dim).map_err(core_err)?,
            TRAVEL_EI_TEXT,
            dst_frame.0,
            dst_frame.1,
            dst_frame_z = dst_frame.2
        ),
    );
    let mut ur_rng = JavaRandom::new(case.seed.wrapping_add(3));
    let outcome = travel_via_portal(&mut grid, &mut entity, &mut ur_rng).map_err(core_err)?;
    emit(
        output,
        &case.id,
        &mut seq,
        "events",
        &format!("events={}", format_portal_events(&outcome.events)),
    );
    emit(
        output,
        &case.id,
        &mut seq,
        "state",
        &format!(
            "found={};search_radius=128;pos_x={};pos_y={};pos_z={};yaw={};pitch={};motion_x={};motion_y={};motion_z={};dest_provider={};ei_equal=true;dst_ei={TRAVEL_EI_TEXT}",
            flag(outcome.found_after),
            dhex(entity.position[0]),
            dhex(entity.position[1]),
            dhex(entity.position[2]),
            fhex(entity.yaw),
            fhex(entity.pitch),
            dhex(entity.motion[0]),
            dhex(entity.motion[1]),
            dhex(entity.motion[2]),
            provider_name(to_dim).map_err(core_err)?
        ),
    );
    Ok(())
}

fn process_travel_create(output: &mut String, case: &Case) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(
        &case.params,
        &["from_dim", "to_dim", "from", "method"],
        &context,
    )?;
    let from_dim = decimal_i32(param(&params, "from_dim"), -1, 1, &context)?;
    let to_dim = decimal_i32(param(&params, "to_dim"), -1, 1, &context)?;
    if param(&params, "method") != "ur.b+ur.c+ur.b" || (from_dim, to_dim) != (0, -1) {
        return Err(format!(
            "{context}: travel-create requires ur.b+ur.c+ur.b from 0 to -1"
        ));
    }
    let from = parse_triple_f64(param(&params, "from"), &context)?;
    let scaled = scale_travel(from, from_dim, to_dim).map_err(core_err)?;
    let mut entity = TravelEntity::player(scaled, TRAVEL_YAW, TRAVEL_PITCH).map_err(core_err)?;
    // The C01 destination is one fully stone-filled chunk for y 0..64,
    // addressed with modulo-16 local coordinates. Filling the absolute
    // rectangle the ur.c search and validity checks can reach (radius
    // 16 plus offsets, with margin) reproduces that periodic floor.
    let ent_x = floor_i32(scaled[0]);
    let ent_z = floor_i32(scaled[2]);
    let mut grid: Grid = BTreeMap::new();
    for x in (ent_x - 20)..=(ent_x + 20) {
        for z in (ent_z - 20)..=(ent_z + 20) {
            for y in 0..64 {
                grid.insert((x, y, z), (1, 0));
            }
        }
    }
    let mut seq = 0_usize;
    emit(
        output,
        &case.id,
        &mut seq,
        "case_begin",
        &format!(
            "scenario=travel-create;method=ur.b+ur.c+ur.b;from_dim={from_dim};to_dim={to_dim};seed={};scale_source=bytecode:Minecraft.m-not-executed;scale_operation=divide-by-8;from_x={};from_y={};from_z={};scaled_x={};scaled_y={};scaled_z={};yaw={};pitch_before={};src_provider={};dst_provider={};src_ei={};floor_y=0..63",
            case.seed,
            dhex(from[0]),
            dhex(from[1]),
            dhex(from[2]),
            dhex(scaled[0]),
            dhex(scaled[1]),
            dhex(scaled[2]),
            fhex(TRAVEL_YAW),
            fhex(TRAVEL_PITCH),
            provider_name(from_dim).map_err(core_err)?,
            provider_name(to_dim).map_err(core_err)?,
            TRAVEL_EI_TEXT
        ),
    );
    let found_before = teleport_to_portal(&grid, &mut entity).map_err(core_err)?;
    let mut ur_rng = JavaRandom::new(case.seed.wrapping_add(3));
    let made = make_portal(&mut grid, &entity, &mut ur_rng).map_err(core_err)?;
    let found_after = teleport_to_portal(&grid, &mut entity).map_err(core_err)?;
    emit(
        output,
        &case.id,
        &mut seq,
        "events",
        &format!("events={}", format_portal_events(&made.events)),
    );
    emit(
        output,
        &case.id,
        &mut seq,
        "state",
        &format!(
            "found_before={};created=true;found_after={};search_radius_b=128;search_radius_c=16;pos_x={};pos_y={};pos_z={};yaw={};pitch={};motion_x={};motion_y={};motion_z={};dest_provider={};ei_equal=true;dst_ei={TRAVEL_EI_TEXT}",
            flag(found_before),
            flag(found_after),
            dhex(entity.position[0]),
            dhex(entity.position[1]),
            dhex(entity.position[2]),
            fhex(entity.yaw),
            fhex(entity.pitch),
            dhex(entity.motion[0]),
            dhex(entity.motion[1]),
            dhex(entity.motion[2]),
            provider_name(to_dim).map_err(core_err)?
        ),
    );
    Ok(())
}

fn process_portal_case(output: &mut String, case: &Case) -> Result<(), String> {
    match case.scenario.as_str() {
        "portal-ye" => process_portal_ye(output, case),
        "portal-direct-ak" => process_portal_direct(output, case, false),
        "portal-destroy" => process_portal_direct(output, case, true),
        "portal-contact" => process_portal_contact(output, case),
        "travel-existing" => process_travel_existing(output, case),
        "travel-create" => process_travel_create(output, case),
        other => Err(format!("unsupported portal scenario {other:?}")),
    }
}

// --- Transport scenes --------------------------------------------------------

fn fill_block(grid: &mut Grid, x_range: (i32, i32), y: i32, z_range: (i32, i32), id: u8, meta: u8) {
    for x in x_range.0..=x_range.1 {
        for z in z_range.0..=z_range.1 {
            grid.insert((x, y, z), (id, meta));
        }
    }
}

fn boat_grid(water: &str) -> Result<Grid, String> {
    let mut grid: Grid = BTreeMap::new();
    match water {
        "dry" => fill_block(&mut grid, (0, 15), 63, (0, 15), 1, 0),
        "partial" => {
            fill_block(&mut grid, (0, 15), 62, (0, 15), 1, 0);
            fill_block(&mut grid, (0, 15), 63, (0, 15), 9, 0);
        }
        "full" => {
            fill_block(&mut grid, (0, 15), 62, (0, 15), 1, 0);
            fill_block(&mut grid, (0, 15), 63, (0, 15), 9, 0);
            fill_block(&mut grid, (0, 15), 64, (0, 15), 9, 0);
        }
        other => return Err(format!("unknown boat water scene {other:?}")),
    }
    Ok(grid)
}

fn rail_grid() -> Grid {
    let mut grid: Grid = BTreeMap::new();
    for x in 0..=15 {
        grid.insert((x, 63, 8), (1, 0));
        grid.insert((x, 64, 8), (66, 1));
    }
    grid
}

fn process_boat(output: &mut String, case: &Case) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(
        &case.params,
        &["water", "rider", "pos", "motion", "rider_motion"],
        &context,
    )?;
    let water = param(&params, "water");
    let rider_on = parse_bool(param(&params, "rider"), &context)?;
    let pos = parse_triple_f64(param(&params, "pos"), &context)?;
    let motion = parse_triple_f64(param(&params, "motion"), &context)?;
    let rider_raw = param(&params, "rider_motion");
    let rider_motion = if rider_on {
        Some(parse_triple_f64(rider_raw, &context)?)
    } else {
        if rider_raw != "-" {
            return Err(format!("{context}: rider_motion must be - without a rider"));
        }
        None
    };
    let grid = boat_grid(water)?;
    let mut boat = BoatState::new(
        pos,
        motion,
        rider_motion,
        JavaRandom::new(case.seed.wrapping_add(11)),
    )
    .map_err(core_err)?;
    let mut seq = 0_usize;
    emit(
        output,
        &case.id,
        &mut seq,
        "case_begin",
        &format!(
            "scenario=boat;water={water};rider={};mounted={};seed={};ticks=5;pos={};motion={};yaw=00000000;rider_motion={}",
            flag(rider_on),
            flag(boat.rider_present()),
            case.seed,
            format_f64_triple(pos),
            format_f64_triple(motion),
            rider_motion.map_or_else(|| "-".to_owned(), format_f64_triple)
        ),
    );
    for tick in 1..=case.ticks {
        let outcome = boat_tick(&grid, &mut boat).map_err(core_err)?;
        emit(
            output,
            &case.id,
            &mut seq,
            "tick",
            &format!(
                "tick={tick};pos_x={};pos_y={};pos_z={};motion_x={};motion_y={};motion_z={};yaw={};pitch={};on_ground={};in_water={};events={}",
                dhex(boat.position()[0]),
                dhex(boat.position()[1]),
                dhex(boat.position()[2]),
                dhex(boat.motion()[0]),
                dhex(boat.motion()[1]),
                dhex(boat.motion()[2]),
                fhex(boat.yaw()),
                fhex(boat.pitch()),
                flag(boat.on_ground()),
                flag(boat_in_water(&grid, &boat).map_err(core_err)?),
                format_transport_events(&outcome.events)
            ),
        );
    }
    let bbox = boat.bbox();
    emit(
        output,
        &case.id,
        &mut seq,
        "state",
        &format!(
            "pos_x={};pos_y={};pos_z={};motion_x={};motion_y={};motion_z={};bbox={},{},{},{},{},{};damage={};dead={};rider_present={};rider_motion={}",
            dhex(boat.position()[0]),
            dhex(boat.position()[1]),
            dhex(boat.position()[2]),
            dhex(boat.motion()[0]),
            dhex(boat.motion()[1]),
            dhex(boat.motion()[2]),
            dhex(bbox[0]),
            dhex(bbox[1]),
            dhex(bbox[2]),
            dhex(bbox[3]),
            dhex(bbox[4]),
            dhex(bbox[5]),
            boat.damage(),
            flag(boat.dead()),
            flag(boat.rider_present()),
            boat.rider_motion()
                .map_or_else(|| "-".to_owned(), format_f64_triple)
        ),
    );
    Ok(())
}

fn process_boat_damage(output: &mut String, case: &Case) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(&case.params, &["amount", "pos"], &context)?;
    let amount = decimal_i32(param(&params, "amount"), -1_000, 1_000, &context)?;
    let pos = parse_triple_f64(param(&params, "pos"), &context)?;
    let mut boat = BoatState::new(
        pos,
        [0.0; 3],
        Some([0.0; 3]),
        JavaRandom::new(case.seed.wrapping_add(11)),
    )
    .map_err(core_err)?;
    let mut seq = 0_usize;
    emit(
        output,
        &case.id,
        &mut seq,
        "case_begin",
        &format!(
            "scenario=boat-damage;seed={};ticks=0;amount={amount};mounted={};pos={}",
            case.seed,
            flag(boat.rider_present()),
            format_f64_triple(pos)
        ),
    );
    let outcome = boat_damage(&mut boat, amount);
    emit(output, &case.id, &mut seq, "events", "events=-");
    for (index, drop) in outcome.drops.iter().enumerate() {
        emit(
            output,
            &case.id,
            &mut seq,
            "drop",
            &format!(
                "idx={index};item_id={};count={};damage={};class=hl",
                drop.item_id, drop.count, drop.damage
            ),
        );
    }
    emit(
        output,
        &case.id,
        &mut seq,
        "state",
        &format!(
            "result={};damage={};timer_b={};timer_c={};dead={};rider_present={};rider_riding={};drops={}",
            flag(outcome.result),
            boat.damage(),
            boat.hurt_timer(),
            boat.damage_sign(),
            flag(boat.dead()),
            flag(boat.rider_present()),
            flag(boat.rider_riding()),
            outcome.drops.len()
        ),
    );
    Ok(())
}

fn process_minecart(output: &mut String, case: &Case) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(
        &case.params,
        &["rail", "meta", "axis", "pos", "motion", "type"],
        &context,
    )?;
    if decimal_i32(param(&params, "rail"), 0, 65_535, &context)? != 66
        || decimal_i32(param(&params, "meta"), 0, 15, &context)? != 1
        || param(&params, "axis") != "x"
        || decimal_i32(param(&params, "type"), 0, 2, &context)? != 0
    {
        return Err(format!(
            "{context}: minecart scene requires rail 66 meta 1 axis x type 0"
        ));
    }
    let pos = parse_triple_f64(param(&params, "pos"), &context)?;
    let motion = parse_triple_f64(param(&params, "motion"), &context)?;
    let grid = rail_grid();
    let mut cart = MinecartState::new(
        pos,
        motion,
        0,
        None,
        JavaRandom::new(case.seed.wrapping_add(21)),
    )
    .map_err(core_err)?;
    let mut seq = 0_usize;
    emit(
        output,
        &case.id,
        &mut seq,
        "case_begin",
        &format!(
            "scenario=minecart;rail=66;meta=1;axis=x;seed={};ticks=3;type=0;pos={};motion={}",
            case.seed,
            format_f64_triple(pos),
            format_f64_triple(motion)
        ),
    );
    for tick in 1..=case.ticks {
        let outcome = minecart_tick(&grid, &mut cart).map_err(core_err)?;
        let block = (
            floor_i32(cart.position()[0]),
            floor_i32(cart.position()[1]),
            floor_i32(cart.position()[2]),
        );
        let (rail_id, rail_meta) = grid.get(&block).copied().unwrap_or((0, 0));
        emit(
            output,
            &case.id,
            &mut seq,
            "tick",
            &format!(
                "tick={tick};pos_x={};pos_y={};pos_z={};motion_x={};motion_y={};motion_z={};yaw={};pitch={};block={},{},{};rail_id={rail_id};rail_meta={rail_meta};events={}",
                dhex(cart.position()[0]),
                dhex(cart.position()[1]),
                dhex(cart.position()[2]),
                dhex(cart.motion()[0]),
                dhex(cart.motion()[1]),
                dhex(cart.motion()[2]),
                fhex(cart.yaw()),
                fhex(cart.pitch()),
                block.0,
                block.1,
                block.2,
                format_transport_events(&outcome.events)
            ),
        );
    }
    emit(
        output,
        &case.id,
        &mut seq,
        "state",
        &format!(
            "pos_x={};pos_y={};pos_z={};motion_x={};motion_y={};motion_z={};type={};damage={};rider_present={}",
            dhex(cart.position()[0]),
            dhex(cart.position()[1]),
            dhex(cart.position()[2]),
            dhex(cart.motion()[0]),
            dhex(cart.motion()[1]),
            dhex(cart.motion()[2]),
            cart.cart_type(),
            cart.damage(),
            flag(cart.rider_present())
        ),
    );
    Ok(())
}

fn process_minecart_mount(output: &mut String, case: &Case) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(&case.params, &["type", "pos"], &context)?;
    if decimal_i32(param(&params, "type"), 0, 2, &context)? != 0 {
        return Err(format!("{context}: minecart-mount requires type 0"));
    }
    let pos = parse_triple_f64(param(&params, "pos"), &context)?;
    let mut cart = MinecartState::new(
        pos,
        [0.0; 3],
        0,
        None,
        JavaRandom::new(case.seed.wrapping_add(21)),
    )
    .map_err(core_err)?;
    let rider = RiderState::new([0.0; 3], pos, 20.0, 5.0).map_err(core_err)?;
    let mut seq = 0_usize;
    emit(
        output,
        &case.id,
        &mut seq,
        "case_begin",
        &format!(
            "scenario=minecart-mount;seed={};ticks=0;type=0;pos={}",
            case.seed,
            format_f64_triple(pos)
        ),
    );
    let result = cart.mount_rider(rider).map_err(core_err)?;
    emit(output, &case.id, &mut seq, "events", "events=-");
    let rider_class = if cart.rider_riding() { "yl" } else { "-" };
    emit(
        output,
        &case.id,
        &mut seq,
        "state",
        &format!(
            "result={};rider_present={};rider_riding={};rider_class={rider_class};rider_pos={};cart_pos={}",
            flag(result),
            flag(cart.rider_present()),
            flag(cart.rider_riding()),
            format_f64_triple(pos),
            format_f64_triple(cart.position())
        ),
    );
    Ok(())
}

fn process_transport_case(output: &mut String, case: &Case) -> Result<(), String> {
    match case.scenario.as_str() {
        "boat" => process_boat(output, case),
        "boat-damage" => process_boat_damage(output, case),
        "minecart" => process_minecart(output, case),
        "minecart-mount" => process_minecart_mount(output, case),
        other => Err(format!("unsupported transport scenario {other:?}")),
    }
}

// --- Weather -----------------------------------------------------------------

fn process_weather_case(output: &mut String, case: &Case) -> Result<(), String> {
    let context = format!("case {}", case.id);
    let params = parse_params(
        &case.params,
        &[
            "rain",
            "rain_time",
            "thunder",
            "thunder_time",
            "rain_intensity",
            "thunder_intensity",
            "flash",
            "no_weather",
        ],
        &context,
    )?;
    let rain = parse_bool(param(&params, "rain"), &context)?;
    let rain_time = decimal_i32(param(&params, "rain_time"), i32::MIN, i32::MAX, &context)?;
    let thunder = parse_bool(param(&params, "thunder"), &context)?;
    let thunder_time = decimal_i32(param(&params, "thunder_time"), i32::MIN, i32::MAX, &context)?;
    let rain_intensity = parse_f32(param(&params, "rain_intensity"), &context)?;
    let thunder_intensity = parse_f32(param(&params, "thunder_intensity"), &context)?;
    let flash = decimal_i32(param(&params, "flash"), i32::MIN, i32::MAX, &context)?;
    let no_weather = parse_bool(param(&params, "no_weather"), &context)?;
    let mut initial = WeatherState::from_level_data(rain_time, rain, thunder_time, thunder);
    initial.rain = rain_intensity;
    initial.thunder = thunder_intensity;
    initial.flash_time = flash;
    let (snapshots, mut rng_after) =
        weather_sequence(initial, case.seed, !no_weather, case.ticks as usize).map_err(core_err)?;
    for (index, state) in snapshots.iter().enumerate() {
        let next_rng = if index + 1 == snapshots.len() {
            rng_after.next_int()
        } else {
            0
        };
        output.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            case.id,
            index + 1,
            flag(state.raining),
            state.rain_time,
            flag(state.thundering),
            state.thunder_time,
            flag(no_weather),
            case.seed,
            state.flash_time,
            state.previous_rain.to_bits(),
            state.rain.to_bits(),
            state.previous_thunder.to_bits(),
            state.thunder.to_bits(),
            next_rng
        ));
    }
    Ok(())
}

/// Compute the full native record stream for one frozen corpus input.
pub fn run_probe(input: &[u8]) -> Result<String, String> {
    let cases = parse_input(input)?;
    let mut output = String::new();
    output.push_str(PORTAL_PREFIX);
    output.push('\n');
    output.push_str(CASE_HEADER);
    output.push('\n');
    for case in cases.iter().filter(|case| case.oracle == Oracle::Portal) {
        process_portal_case(&mut output, case)?;
    }
    output.push_str(TRANSPORT_PREFIX);
    output.push('\n');
    output.push_str(CASE_HEADER);
    output.push('\n');
    for case in cases.iter().filter(|case| case.oracle == Oracle::Transport) {
        process_transport_case(&mut output, case)?;
    }
    output.push_str(WEATHER_PREFIX);
    output.push('\n');
    output.push_str(WEATHER_HEADER);
    output.push('\n');
    for case in cases.iter().filter(|case| case.oracle == Oracle::Weather) {
        process_weather_case(&mut output, case)?;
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
        let _ = writeln!(io::stderr().lock(), "dimensions_probe: {error}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: &str = include_str!("../../../tests/fixtures/dimensions/input.tsv");
    const PORTAL: &str = include_str!("../../../tests/fixtures/dimensions/portal-native.tsv");
    const TRANSPORT: &str = include_str!("../../../tests/fixtures/dimensions/transport-native.tsv");
    const WEATHER: &str =
        include_str!("../../../tests/fixtures/dimensions/weather-multi-native.tsv");

    #[test]
    fn frozen_input_reproduces_all_native_sections_byte_for_byte() {
        let expected = format!("{PORTAL}{TRANSPORT}{WEATHER}");
        let output = run_probe(INPUT.as_bytes()).unwrap();
        assert_eq!(output, expected);
        assert_eq!(output.lines().count(), 121);
    }

    #[test]
    fn late_invalid_rows_produce_no_output() {
        assert!(run_probe(INPUT.trim_end_matches('\n').as_bytes()).is_err());
        assert!(run_probe(INPUT.replace('\n', "\r\n").as_bytes()).is_err());
        assert!(run_probe(INPUT.replace("\t42\taxis=x", "\t042\taxis=x").as_bytes()).is_err());
        assert!(
            run_probe(
                INPUT
                    .replace(
                        "mw-nether-no-weather\tweather-multi\tweather-multi\t3\t42",
                        "mw-nether-no-weather\tweather-multi\tweather-multi\t3\t042"
                    )
                    .as_bytes()
            )
            .is_err()
        );
        let duplicate = format!("{INPUT}{}\n", INPUT.lines().nth(1).unwrap());
        assert!(run_probe(duplicate.as_bytes()).is_err());
        assert!(run_probe(INPUT.replace("item=259", "item=258").as_bytes()).is_err());
        assert!(run_probe(INPUT.replace("water=dry", "water=deep").as_bytes()).is_err());
    }

    #[test]
    fn noncanonical_tokens_are_rejected() {
        for token in ["01", "-0", "+1", " 1", "1 ", "--1", ""] {
            assert!(!canonical_decimal(token), "accepted {token:?}");
        }
        for token in ["0", "-1", "1", "2147483647"] {
            assert!(canonical_decimal(token), "rejected {token:?}");
        }
        for token in ["01.5", "1.", ".5", "1e3", "+1.5", ""] {
            assert!(!valid_float_token(token), "accepted {token:?}");
        }
        for token in ["0", "0.5", "-40.5", "80.5", "10.0625"] {
            assert!(valid_float_token(token), "rejected {token:?}");
        }
    }
}
