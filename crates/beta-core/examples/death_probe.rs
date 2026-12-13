//! Strict native death/respawn probe for the frozen SURVIVAL-001-C02 corpus.
//!
//! Reads `tests/fixtures/death_respawn/input.tsv` from stdin and emits
//! exactly the native TSV consumed by `tools/parity/death_respawn_run.py`.
//! Output is staged in memory: any error, including a late one, produces
//! no partial stdout.

use std::collections::HashSet;
use std::io::{self, Read, Write};

use beta_core::death::{
    Attacker, DeathEvent, DeathSession, DeathWorld, PlayerInit, PlayerRole, PlayerState, Screen,
    click_respawn_button, damage_player, drop_equipment, on_death, respawn, tick_player,
    transition_screen,
};
use beta_core::items::ItemStack;

const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;
const MAX_CASES: usize = 4096;
const MAX_TICKS: i32 = 200;
const INPUT_HEADER: &str = "case\tscenario\thealth\tmax_health\thurt_resistant\tlast_damage\t\
hurt_time\tattack_time\tdeath_time\tamount\tarmor\tmain\tcursor\tticks\tkeep_bed\tdimension\t\
bed\tbed_block";
const OUTPUT_PREFIX: &str =
    "#DEATH_RESPAWN_NATIVE 1 af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
const OUTPUT_HEADER: &str = "case\tseq\tkind\tpayload";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Damage,
    Timers,
    Drop,
    Equipment,
    Respawn,
    Screen,
    ScreenArg,
    Button,
}

#[derive(Debug, Clone)]
struct Case {
    id: String,
    scenario: Scenario,
    amount: i32,
    init: PlayerInit,
    ticks: i32,
    keep_bed: bool,
    dimension: i32,
    bed_block_valid: bool,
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

fn decimal_i32(text: &str, low: i32, high: i32, context: &str) -> Result<i32, String> {
    i32::try_from(decimal(text, i64::from(low), i64::from(high), context)?)
        .map_err(|_| format!("{context}: decimal {text:?} is out of range"))
}

fn valid_case_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 96
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

fn parse_stack(text: &str, context: &str) -> Result<Option<ItemStack>, String> {
    if text == "-" {
        return Ok(None);
    }
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 3 {
        return Err(format!("{context}: malformed stack {text:?}"));
    }
    let id = decimal(parts[0], 0, 31999, context)?;
    let count = decimal(parts[1], 1, 64, context)?;
    let damage = decimal(parts[2], 0, i64::from(i32::MAX), context)?;
    let id = u16::try_from(id).map_err(|_| format!("{context}: item ID out of range"))?;
    let count = u8::try_from(count).map_err(|_| format!("{context}: count out of range"))?;
    let damage =
        u16::try_from(damage).map_err(|_| format!("{context}: stack damage out of range"))?;
    ItemStack::from_native_fields(id, count, damage)
        .map(Some)
        .map_err(|error| format!("{context}: {error}"))
}

fn parse_armor(text: &str, context: &str) -> Result<[Option<ItemStack>; 4], String> {
    if text == "-" {
        return Ok([None; 4]);
    }
    let parts: Vec<&str> = text.split(';').collect();
    if parts.len() != 4 {
        return Err(format!("{context}: armor must be '-' or four slots"));
    }
    let mut armor = [None; 4];
    for (slot, part) in armor.iter_mut().zip(parts) {
        *slot = parse_stack(part, context)?;
    }
    Ok(armor)
}

fn parse_main(text: &str, context: &str) -> Result<[Option<ItemStack>; 36], String> {
    let mut inventory = [None; 36];
    if text == "-" {
        return Ok(inventory);
    }
    let mut seen = HashSet::new();
    for entry in text.split(';') {
        let fields: Vec<&str> = entry.split(':').collect();
        if fields.len() != 4 {
            return Err(format!("{context}: malformed main entry {entry:?}"));
        }
        let slot = decimal_i32(fields[0], 0, 35, context)? as usize;
        if !seen.insert(slot) {
            return Err(format!("{context}: duplicate main slot {slot}"));
        }
        inventory[slot] = parse_stack(&fields[1..].join(","), context)?;
    }
    Ok(inventory)
}

fn parse_bed(text: &str, context: &str) -> Result<Option<(i32, i32, i32)>, String> {
    if text == "-" {
        return Ok(None);
    }
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 3 {
        return Err(format!("{context}: malformed bed {text:?}"));
    }
    Ok(Some((
        decimal_i32(parts[0], -30_000_000, 30_000_000, context)?,
        decimal_i32(parts[1], 0, 255, context)?,
        decimal_i32(parts[2], -30_000_000, 30_000_000, context)?,
    )))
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
        if parts.len() != 18 {
            return Err(format!("{context}: wrong column count"));
        }
        if !valid_case_id(parts[0]) || !seen_ids.insert(parts[0].to_owned()) {
            return Err(format!("{context}: invalid or duplicate case ID"));
        }
        let scenario = match parts[1] {
            "damage" => Scenario::Damage,
            "timers" => Scenario::Timers,
            "drop" => Scenario::Drop,
            "equipment" => Scenario::Equipment,
            "respawn" => Scenario::Respawn,
            "screen" => Scenario::Screen,
            "screen_arg" => Scenario::ScreenArg,
            "button" => Scenario::Button,
            other => return Err(format!("{context}: unknown scenario {other:?}")),
        };
        let init = PlayerInit {
            health: decimal_i32(parts[2], -100, 100, &context)?,
            max_health: decimal_i32(parts[3], 1, 100, &context)?,
            hurt_resistant: decimal_i32(parts[4], 0, 1000, &context)?,
            last_damage: decimal_i32(parts[5], -100, 100, &context)?,
            hurt_time: decimal_i32(parts[6], 0, 1000, &context)?,
            attack_time: decimal_i32(parts[7], 0, 1000, &context)?,
            death_time: decimal_i32(parts[8], 0, 10_000, &context)?,
            armor: parse_armor(parts[10], &context)?,
            inventory: parse_main(parts[11], &context)?,
            cursor: parse_stack(parts[12], &context)?,
            bed: parse_bed(parts[16], &context)?,
            dimension: 0,
        };
        let amount = decimal_i32(parts[9], -100, 100, &context)?;
        let ticks = decimal_i32(parts[13], 0, MAX_TICKS, &context)?;
        let keep_bed = decimal_i32(parts[14], 0, 1, &context)?;
        let dimension = decimal_i32(parts[15], -1, 1, &context)?;
        let bed = init.bed;
        let bed_block = decimal_i32(parts[17], 0, 1, &context)?;

        if init.health > init.max_health {
            return Err(format!("{context}: health exceeds max_health"));
        }
        if !matches!(scenario, Scenario::Respawn | Scenario::Button)
            && (keep_bed != 0 || dimension != 0 || bed.is_some() || bed_block != 0)
        {
            return Err(format!(
                "{context}: bed respawn fields are only valid for respawn/button"
            ));
        }
        if scenario == Scenario::Button && (keep_bed != 0 || dimension != 0) {
            return Err(format!(
                "{context}: button respawn is fixed at keep_bed=0, dimension=0"
            ));
        }
        if scenario != Scenario::Damage && amount != 0 {
            return Err(format!("{context}: amount is only valid for damage"));
        }
        if !matches!(scenario, Scenario::Damage | Scenario::Timers) && ticks != 0 {
            return Err(format!("{context}: ticks are only valid for damage/timers"));
        }

        cases.push(Case {
            id: parts[0].to_owned(),
            scenario,
            amount,
            init,
            ticks,
            keep_bed: keep_bed == 1,
            dimension,
            bed_block_valid: bed_block == 1,
        });
    }
    Ok(cases)
}

fn flag(value: bool) -> i32 {
    i32::from(value)
}

fn stack_text(stack: Option<ItemStack>) -> String {
    match stack {
        None => "-".to_owned(),
        Some(stack) => format!("{},{},{}", stack.id(), stack.count(), stack.signed_damage()),
    }
}

fn colon_stack_text(stack: ItemStack) -> String {
    format!("{}:{}:{}", stack.id(), stack.count(), stack.signed_damage())
}

fn armor_text(armor: &[Option<ItemStack>; 4]) -> String {
    armor
        .iter()
        .map(|slot| match slot {
            None => "-".to_owned(),
            Some(stack) => colon_stack_text(*stack),
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn inventory_text(inventory: &[Option<ItemStack>; 36]) -> String {
    let entries: Vec<String> = inventory
        .iter()
        .enumerate()
        .filter_map(|(slot, stack)| {
            stack.map(|stack| format!("{slot}:{}", colon_stack_text(stack)))
        })
        .collect();
    if entries.is_empty() {
        "-".to_owned()
    } else {
        entries.join("|")
    }
}

fn bed_text(bed: Option<(i32, i32, i32)>) -> String {
    match bed {
        None => "-".to_owned(),
        Some((x, y, z)) => format!("{x},{y},{z}"),
    }
}

fn dhex(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn fhex(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

fn format_event(event: &DeathEvent) -> (&'static str, String) {
    match event {
        DeathEvent::DamageBegin {
            amount,
            health,
            hurt_resistant,
            last_damage,
            death_time,
            dead,
        } => (
            "damage_begin",
            format!(
                "amount={amount};Y={health};by={hurt_resistant};au={last_damage};ad={death_time};ah={}",
                flag(*dead)
            ),
        ),
        DeathEvent::DamageEnd {
            result,
            health,
            hurt_resistant,
            last_damage,
            death_time,
            dead,
            removed,
            prev_health,
        } => (
            "damage_end",
            format!(
                "result={};Y={health};by={hurt_resistant};au={last_damage};ad={death_time};ah={};be={};Z={prev_health}",
                flag(*result),
                flag(*dead),
                flag(*removed),
            ),
        ),
        DeathEvent::ArmorBegin {
            amount,
            health,
            remainder,
            points,
            armor,
        } => (
            "armor_begin",
            format!(
                "amount={amount};Y={health};bO={remainder};points={points};armor={}",
                armor_text(armor)
            ),
        ),
        DeathEvent::ArmorEnd {
            health,
            remainder,
            armor,
        } => (
            "armor_end",
            format!("Y={health};bO={remainder};armor={}", armor_text(armor)),
        ),
        DeathEvent::DeathBegin {
            health,
            death_time,
            dead,
            removed,
            source,
        } => (
            "death_begin",
            format!(
                "Y={health};ad={death_time};ah={};be={};source={}",
                flag(*dead),
                flag(*removed),
                source.name()
            ),
        ),
        DeathEvent::DeathEnd {
            health,
            death_time,
            dead,
            removed,
            inventory,
            armor,
            cursor,
        } => (
            "death_end",
            format!(
                "Y={health};ad={death_time};ah={};be={};inv={};armor={};cursor={}",
                flag(*dead),
                flag(*removed),
                inventory_text(inventory),
                armor_text(armor),
                stack_text(*cursor),
            ),
        ),
        DeathEvent::Stat {
            index,
            amount,
            role,
        } => (
            "stat",
            format!("index={index};amount={amount};role={}", role.name()),
        ),
        DeathEvent::AttackerHurt { amount, target } => (
            "attacker_hurt",
            format!("amount={amount};target={}", target.name()),
        ),
        DeathEvent::AttackerSee { target } => ("attacker_see", format!("target={}", target.name())),
        DeathEvent::WorldParticles { particle_type } => {
            ("world_particles", format!("type={particle_type}"))
        }
        DeathEvent::WorldSound {
            name,
            volume,
            pitch,
        } => (
            "world_sound",
            format!(
                "name={name};volume={};pitch={}",
                fhex(*volume),
                fhex(*pitch)
            ),
        ),
        DeathEvent::WorldSpawn { item } => (
            "world_spawn",
            format!("class=hl;item={}", stack_text(Some(*item))),
        ),
        DeathEvent::WorldParticle {
            x,
            y,
            z,
            dx,
            dy,
            dz,
        } => (
            "world_particle",
            format!(
                "name=explode;x={};y={};z={};dx={};dy={};dz={}",
                dhex(*x),
                dhex(*y),
                dhex(*z),
                dhex(*dx),
                dhex(*dy),
                dhex(*dz)
            ),
        ),
        DeathEvent::ContainerDrop { name, cursor } => (
            "container_drop",
            format!("name={name};cursor={}", stack_text(*cursor)),
        ),
        DeathEvent::EquipmentBegin { cursor, removed } => (
            "equipment_begin",
            format!("cursor={};be={}", stack_text(*cursor), flag(*removed)),
        ),
        DeathEvent::EquipmentEnd { cursor, removed } => (
            "equipment_end",
            format!("cursor={};be={}", stack_text(*cursor), flag(*removed)),
        ),
        DeathEvent::RespawnRequest {
            keep_bed,
            dimension,
        } => (
            "respawn_request",
            format!("keep_bed={};dimension={dimension}", flag(*keep_bed)),
        ),
        DeathEvent::RespawnDone {
            role,
            health,
            screen,
        } => (
            "respawn_done",
            format!("h_role={};Y={health};screen={}", role.name(), screen.name()),
        ),
        DeathEvent::RespawnButtonBegin { screen } => {
            ("respawn_button_begin", format!("screen={}", screen.name()))
        }
        DeathEvent::RespawnButtonEnd { screen } => {
            ("respawn_button_end", format!("screen={}", screen.name()))
        }
        DeathEvent::BedQuery { bed } => ("bed_query", format!("bed={}", bed_text(*bed))),
        DeathEvent::BedSet { bed } => ("bed_set", format!("bed={}", bed_text(*bed))),
        DeathEvent::PlayerMessage { text } => ("player_message", format!("text={text}")),
        DeathEvent::WorldSpawnPoint { x, y, z } => {
            ("world_spawn_point", format!("x={x};y={y};z={z}"))
        }
        DeathEvent::WorldProvider { class } => ("world_provider", format!("class={class}")),
        DeathEvent::ChunkLoad { x, z } => ("chunk_load", format!("x={x};z={z}")),
        DeathEvent::WorldCall { name } => ("world_call", format!("name={name}")),
        DeathEvent::WorldRemove { class, role } => (
            "world_remove",
            format!("class={class};role={}", role.name()),
        ),
        DeathEvent::ControllerCreate { world_class } => {
            ("controller_create", format!("world={world_class}"))
        }
        DeathEvent::PlayerTick {
            health_before,
            death_time_before,
            health_after,
            death_time_after,
        } => (
            "player_tick",
            format!(
                "Y_before={health_before};ad_before={death_time_before};Y_after={health_after};ad_after={death_time_after}"
            ),
        ),
        DeathEvent::PosSet {
            x,
            y,
            z,
            yaw,
            pitch,
        } => (
            "pos_set",
            format!(
                "x={};y={};z={};yaw={};pitch={}",
                dhex(*x),
                dhex(*y),
                dhex(*z),
                fhex(*yaw),
                fhex(*pitch)
            ),
        ),
        DeathEvent::ControllerPlayer { method, role } => (
            "controller_player",
            format!("method={method};role={}", role.name()),
        ),
        DeathEvent::WorldAddPlayer { role } => {
            ("world_add_player", format!("role={}", role.name()))
        }
        DeathEvent::PlayerV => ("player_v", "-".to_owned()),
        DeathEvent::LoadingTitle { text } => ("loading_title", format!("text={text}")),
        DeathEvent::LoadingText { text } => ("loading_text", format!("text={text}")),
        DeathEvent::ScreenBefore { arg, current } => (
            "screen_before",
            format!("arg={};current={}", arg.name(), current.name()),
        ),
        DeathEvent::ScreenAfter { current } => {
            let buttons = if *current == Screen::GameOver {
                "1:Respawn:true|2:Title menu:false"
            } else {
                "-"
            };
            (
                "screen_after",
                format!("current={};buttons={buttons}", current.name()),
            )
        }
        DeathEvent::ScreenInit { width, height } => {
            ("screen_init", format!("width={width};height={height}"))
        }
        DeathEvent::StatsCall { call } => ("stats", format!("call={call}")),
        DeathEvent::MinecraftFocus => ("minecraft_focus", "-".to_owned()),
    }
}

fn emit(output: &mut String, case_id: &str, seq: &mut usize, kind: &str, payload: &str) {
    output.push_str(&format!("{case_id}\t{seq}\t{kind}\t{payload}\n"));
    *seq += 1;
}

fn emit_event(output: &mut String, case_id: &str, seq: &mut usize, event: &DeathEvent) {
    let (kind, payload) = format_event(event);
    emit(output, case_id, seq, kind, &payload);
}

fn emit_timer(
    output: &mut String,
    case_id: &str,
    seq: &mut usize,
    tick: i32,
    player: &PlayerState,
) {
    emit(
        output,
        case_id,
        seq,
        "timer",
        &format!(
            "tick={tick};Y={};ad={};ae={};aa={};by={};ah={};be={}",
            player.health,
            player.death_time,
            player.attack_time,
            player.hurt_time,
            player.hurt_resistant_time,
            flag(player.dead),
            flag(player.removed),
        ),
    );
}

fn state_payload(
    result: &str,
    player: &PlayerState,
    session: &DeathSession,
    h_role: PlayerRole,
) -> String {
    format!(
        "result={result};Y={};Z={};E={};by={};aa={};ab={};ad={};ae={};au={};ah={};be={};bO={};m={};x={};y={};z={};bed={};screen={};h_role={};inv={};armor={};cursor={}",
        player.health,
        player.prev_health,
        player.max_health,
        player.hurt_resistant_time,
        player.hurt_time,
        player.hurt_time_max,
        player.death_time,
        player.attack_time,
        player.last_damage,
        flag(player.dead),
        flag(player.removed),
        player.armor_remainder,
        player.dimension,
        dhex(player.position.0),
        dhex(player.position.1),
        dhex(player.position.2),
        bed_text(player.bed),
        session.screen.name(),
        h_role.name(),
        inventory_text(&player.inventory),
        armor_text(&player.armor),
        stack_text(player.cursor),
    )
}

/// Compute the full native record stream for one frozen corpus input.
pub fn run_probe(input: &[u8]) -> Result<String, String> {
    let cases = parse_input(input)?;
    let mut output = String::from(OUTPUT_PREFIX);
    output.push('\n');
    output.push_str(OUTPUT_HEADER);
    output.push('\n');

    for case in &cases {
        let mut seq = 0usize;
        let world = DeathWorld::new((0, 64, 0), 3, case.init.bed, case.bed_block_valid)
            .map_err(|error| error.to_string())?;
        let mut player = PlayerState::new(case.init).map_err(|error| error.to_string())?;
        let attacker = Attacker::oracle_default();
        let mut session = DeathSession::default();
        let mut result = "-";

        match case.scenario {
            Scenario::Damage => {
                let outcome = damage_player(&mut player, &attacker, case.amount)
                    .map_err(|error| error.to_string())?;
                result = if outcome.accepted { "1" } else { "0" };
                for event in &outcome.events {
                    emit_event(&mut output, &case.id, &mut seq, event);
                }
                for tick in 1..=case.ticks {
                    let events =
                        tick_player(&mut player, &world).map_err(|error| error.to_string())?;
                    for event in &events {
                        emit_event(&mut output, &case.id, &mut seq, event);
                    }
                    emit_timer(&mut output, &case.id, &mut seq, tick, &player);
                }
            }
            Scenario::Timers => {
                for tick in 1..=case.ticks {
                    let events =
                        tick_player(&mut player, &world).map_err(|error| error.to_string())?;
                    for event in &events {
                        emit_event(&mut output, &case.id, &mut seq, event);
                    }
                    emit_timer(&mut output, &case.id, &mut seq, tick, &player);
                }
            }
            Scenario::Drop => {
                for event in on_death(&mut player, &attacker) {
                    emit_event(&mut output, &case.id, &mut seq, &event);
                }
            }
            Scenario::Equipment => {
                for event in drop_equipment(&mut player) {
                    emit_event(&mut output, &case.id, &mut seq, &event);
                }
            }
            Scenario::Respawn => {
                let outcome = respawn(&mut session, &player, &world, case.keep_bed, case.dimension)
                    .map_err(|error| error.to_string())?;
                for event in &outcome.events {
                    emit_event(&mut output, &case.id, &mut seq, event);
                }
                player = outcome.player;
            }
            Scenario::Screen => {
                for event in transition_screen(&mut session, player.health, Screen::None) {
                    emit_event(&mut output, &case.id, &mut seq, &event);
                }
            }
            Scenario::ScreenArg => {
                for event in transition_screen(&mut session, player.health, Screen::Custom) {
                    emit_event(&mut output, &case.id, &mut seq, &event);
                }
            }
            Scenario::Button => {
                session.screen = Screen::GameOver;
                let outcome = click_respawn_button(&mut session, &player, &world)
                    .map_err(|error| error.to_string())?;
                for event in &outcome.events {
                    emit_event(&mut output, &case.id, &mut seq, event);
                }
                player = outcome.player;
            }
        }

        let h_role = if matches!(case.scenario, Scenario::Respawn | Scenario::Button) {
            PlayerRole::New
        } else {
            PlayerRole::Old
        };
        emit(
            &mut output,
            &case.id,
            &mut seq,
            "state",
            &state_payload(result, &player, &session, h_role),
        );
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
        let _ = writeln!(io::stderr().lock(), "death_probe: {error}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: &str = include_str!("../../../tests/fixtures/death_respawn/input.tsv");
    const NATIVE: &str = include_str!("../../../tests/fixtures/death_respawn/native.tsv");

    #[test]
    fn frozen_input_reproduces_all_native_rows_byte_for_byte() {
        let output = run_probe(INPUT.as_bytes()).unwrap();
        assert_eq!(output, NATIVE);
        assert_eq!(output.lines().count(), 581);
    }

    #[test]
    fn late_invalid_rows_produce_no_output() {
        assert!(run_probe(INPUT.trim_end_matches('\n').as_bytes()).is_err());
        assert!(run_probe(INPUT.replace('\n', "\r\n").as_bytes()).is_err());
        let duplicate = format!("{INPUT}{}", INPUT.lines().nth(1).unwrap());
        // Rebuild with a trailing LF: the appended row is a full duplicate.
        let duplicate = format!("{duplicate}\n");
        assert!(run_probe(duplicate.as_bytes()).is_err());
        for (from, to) in [
            ("dmg_plain_1\tdamage\t20", "dmg_plain_1\tdamage\t21"),
            ("dmg_plain_1\tdamage\t20", "dmg_plain_1\tdamage\t01"),
            ("dmg_plain_1\tdamage", "dmg_plain_1\tbogus"),
            (
                "timers_alive_decay\ttimers\t10\t20\t3\t0\t4\t5\t0\t0\t-\t-\t-\t3",
                "timers_alive_decay\ttimers\t10\t20\t3\t0\t4\t5\t0\t0\t-\t-\t-\t201",
            ),
            (
                "dmg_lethal_ticks\tdamage\t1\t20\t0\t0\t0\t0\t0\t1\t-\t0:1:1:0;5:267:1:10",
                "dmg_lethal_ticks\tdamage\t1\t20\t0\t0\t0\t0\t0\t1\t-\t0:1:1:0;0:1:1:0",
            ),
            (
                "respawn_keep_bed\trespawn\t0\t20\t0\t0\t0\t0\t0\t0\t-\t-\t-\t0\t1\t0",
                "respawn_keep_bed\trespawn\t0\t20\t0\t0\t0\t0\t0\t0\t-\t-\t-\t1\t1\t0",
            ),
        ] {
            let mutated = INPUT.replace(from, to);
            assert!(run_probe(mutated.as_bytes()).is_err(), "accepted {to:?}");
        }
    }

    #[test]
    fn noncanonical_tokens_are_rejected() {
        for token in ["01", "-0", "+1", " 1", "1 ", "--1", ""] {
            assert!(!canonical_decimal(token), "accepted {token:?}");
        }
        for token in ["0", "-1", "1", "2147483647"] {
            assert!(canonical_decimal(token), "rejected {token:?}");
        }
    }
}
