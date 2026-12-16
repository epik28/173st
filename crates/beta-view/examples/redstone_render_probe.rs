//! Probe for the frozen REDSTONE-RENDER-001 redstone geometry corpus.
//!
//! Reads the same `input.tsv` suite line the native C01 oracle used, renders
//! every listed block state through `beta_view::redstone`, and prints the
//! native `case`/`vertex` record format. Output is buffered and printed only
//! after every case succeeded.
//!
//! ```text
//! cargo run -p beta-view --example redstone_render_probe -- \
//!     tests/fixtures/redstone_render/input.tsv
//! ```

use std::fmt::Write as _;
use std::fs;
use std::process::ExitCode;

use beta_view::redstone::{self, RedstoneError, WireConnections};

const DEFAULT_INPUT: &str = "tests/fixtures/redstone_render/input.tsv";
const ORIGIN: [i32; 3] = [0, 64, 0];

#[derive(Debug)]
struct Matrix {
    ids: Vec<u8>,
    metas: Vec<u8>,
    sides: Vec<String>,
}

#[derive(Debug)]
struct Suite {
    raw: String,
    wire: Matrix,
    torch: Matrix,
    lever: Matrix,
    button: Matrix,
    repeater: Matrix,
    piston: Matrix,
    head: Matrix,
    dispenser: Matrix,
    chest: Matrix,
}

#[derive(Debug)]
struct Case {
    name: String,
    block: u8,
    metadata: u8,
    connections: WireConnections,
}

fn parse_ids(text: &str) -> Result<Vec<u8>, String> {
    let ids = text
        .split(',')
        .map(|id| {
            id.parse::<u8>()
                .map_err(|error| format!("invalid block id {id:?}: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if ids.is_empty() {
        return Err("empty block id list".into());
    }
    Ok(ids)
}

fn parse_metas(text: &str) -> Result<Vec<u8>, String> {
    let mut metas = Vec::new();
    for part in text.split(',') {
        let (first, last) = match part.split_once("..") {
            Some((first, last)) => (first, last),
            None => (part, part),
        };
        let first = first
            .parse::<u8>()
            .map_err(|error| format!("invalid metadata {first:?}: {error}"))?;
        let last = last
            .parse::<u8>()
            .map_err(|error| format!("invalid metadata {last:?}: {error}"))?;
        if first > last {
            return Err(format!("metadata range {first}..{last} is reversed"));
        }
        metas.extend(first..=last);
    }
    if metas.is_empty() {
        return Err("empty metadata list".into());
    }
    Ok(metas)
}

fn parse_matrix(value: &str) -> Result<Matrix, String> {
    let (ids, spec) = if let Some(spec) = value.strip_prefix("meta") {
        (Vec::new(), spec)
    } else {
        let (ids, spec) = value
            .split_once('x')
            .ok_or_else(|| format!("matrix {value:?} has no 'x'"))?;
        let spec = spec
            .strip_prefix("meta")
            .ok_or_else(|| format!("matrix {value:?} does not start with meta"))?;
        (parse_ids(ids)?, spec)
    };
    let (metas, sides) = match spec.split_once('x') {
        Some((metas, sides)) => {
            let sides = sides
                .strip_prefix('{')
                .and_then(|sides| sides.strip_suffix('}'))
                .ok_or_else(|| format!("wire side list {sides:?} is not braced"))?;
            let sides = sides.split(',').map(str::to_owned).collect::<Vec<_>>();
            if sides.is_empty() {
                return Err("empty wire side list".into());
            }
            (metas, sides)
        }
        None => (spec, Vec::new()),
    };
    Ok(Matrix {
        ids,
        metas: parse_metas(metas)?,
        sides,
    })
}

fn parse_suite(line: &str) -> Result<Suite, String> {
    let fields = line.split('\t').collect::<Vec<_>>();
    let (name, rest) = fields
        .split_first()
        .ok_or_else(|| "empty input.tsv".to_string())?;
    if *name != "REDSTONE-RENDER-001-C01" {
        return Err(format!("unexpected suite name {name:?}"));
    }
    let mut values = std::collections::BTreeMap::new();
    for field in rest {
        let (key, value) = field
            .split_once('=')
            .ok_or_else(|| format!("suite field {field:?} has no '='"))?;
        if values.insert(key, value).is_some() {
            return Err(format!("duplicate suite field {key:?}"));
        }
    }
    let mut take = |key: &str| -> Result<Matrix, String> {
        let value = values
            .remove(key)
            .ok_or_else(|| format!("suite field {key:?} is missing"))?;
        parse_matrix(value)
    };
    let wire = take("wire")?;
    let torch = take("torch")?;
    let lever = take("lever")?;
    let button = take("button")?;
    let repeater = take("repeater")?;
    let piston = take("piston")?;
    let head = take("head")?;
    let dispenser = take("dispenser")?;
    let chest = take("chest")?;
    if values.remove("ids").is_none() {
        return Err("suite field \"ids\" is missing".into());
    }
    if let Some((key, _)) = values.first_key_value() {
        return Err(format!("unknown suite field {key:?}"));
    }
    Ok(Suite {
        raw: line.to_owned(),
        wire,
        torch,
        lever,
        button,
        repeater,
        piston,
        head,
        dispenser,
        chest,
    })
}

fn single_id(matrix: &Matrix, what: &str) -> Result<u8, String> {
    match matrix.ids.as_slice() {
        [id] => Ok(*id),
        ids => Err(format!("{what} expects one block id, got {ids:?}")),
    }
}

fn wire_connections(side: &str) -> Result<WireConnections, String> {
    let mut connections = WireConnections::NONE;
    match side {
        "isolated" => {}
        "north" => connections.north = true,
        "east" => connections.east = true,
        "south" => connections.south = true,
        "west" => connections.west = true,
        "cross-wire" | "cross-solid" => {
            connections = WireConnections {
                north: true,
                east: true,
                south: true,
                west: true,
            };
        }
        other => return Err(format!("unknown wire side {other:?}")),
    }
    Ok(connections)
}

fn cases(suite: &Suite) -> Result<Vec<Case>, String> {
    let mut cases = Vec::new();
    let wire_id = if suite.wire.ids.is_empty() {
        55
    } else {
        single_id(&suite.wire, "wire")?
    };
    for &metadata in &suite.wire.metas {
        for side in &suite.wire.sides {
            cases.push(Case {
                name: format!("wire-{metadata}-{side}"),
                block: wire_id,
                metadata,
                connections: wire_connections(side)?,
            });
        }
    }
    fn push(cases: &mut Vec<Case>, matrix: &Matrix, name: &str) {
        for &block in &matrix.ids {
            for &metadata in &matrix.metas {
                cases.push(Case {
                    name: format!("{name}-{block}-{metadata}"),
                    block,
                    metadata,
                    connections: WireConnections::NONE,
                });
            }
        }
    }
    push(&mut cases, &suite.torch, "torch");
    let lever_id = single_id(&suite.lever, "lever")?;
    let button_id = single_id(&suite.button, "button")?;
    if suite.lever.metas.len() != suite.button.metas.len() {
        return Err("lever and button matrices must have the same metadata count".into());
    }
    for (&lever_meta, &button_meta) in suite.lever.metas.iter().zip(&suite.button.metas) {
        cases.push(Case {
            name: format!("lever-{lever_meta}"),
            block: lever_id,
            metadata: lever_meta,
            connections: WireConnections::NONE,
        });
        cases.push(Case {
            name: format!("button-{button_meta}"),
            block: button_id,
            metadata: button_meta,
            connections: WireConnections::NONE,
        });
    }
    push(&mut cases, &suite.repeater, "repeater");
    push(&mut cases, &suite.piston, "piston");
    push(&mut cases, &suite.head, "head");
    let dispenser_id = single_id(&suite.dispenser, "dispenser")?;
    for &metadata in &suite.dispenser.metas {
        cases.push(Case {
            name: format!("dispenser-{metadata}"),
            block: dispenser_id,
            metadata,
            connections: WireConnections::NONE,
        });
    }
    let chest_id = single_id(&suite.chest, "chest")?;
    for &metadata in &suite.chest.metas {
        cases.push(Case {
            name: format!("chest-{metadata}"),
            block: chest_id,
            metadata,
            connections: WireConnections::NONE,
        });
    }
    Ok(cases)
}

fn render(suite: &Suite) -> Result<String, String> {
    let cases = cases(suite)?;
    let mut output = String::new();
    writeln!(output, "#input\t{}", suite.raw).unwrap();
    writeln!(
        output,
        "#setup\tRust redstone geometry probe; no native World/Chunk; no GL draw/flush"
    )
    .unwrap();
    writeln!(output, "#cases\t{}", cases.len()).unwrap();
    for case in &cases {
        let mesh = redstone::render_at(case.block, case.metadata, case.connections, ORIGIN)
            .map_err(|error: RedstoneError| format!("{}: {error}", case.name))?;
        writeln!(
            output,
            "case\t{}\t{}\t{}\t{}\t{}",
            case.name,
            case.block,
            case.metadata,
            u8::from(mesh.rendered),
            mesh.vertices.len()
        )
        .unwrap();
        for (index, vertex) in mesh.vertices.iter().enumerate() {
            writeln!(
                output,
                "vertex\t{}\t{}\t{:08x}\t{:08x}\t{:08x}\t{:08x}\t{:08x}\t{:08x}\t00000000\t00000000",
                case.name,
                index,
                vertex.position[0].to_bits(),
                vertex.position[1].to_bits(),
                vertex.position[2].to_bits(),
                vertex.uv[0].to_bits(),
                vertex.uv[1].to_bits(),
                vertex.color,
            )
            .unwrap();
        }
    }
    writeln!(
        output,
        "#probe_calls\tredstone::render_at={}\tgl_draw=0\tgl_flush=0\tworld_native_loads=0",
        cases.len()
    )
    .unwrap();
    Ok(output)
}

fn main() -> ExitCode {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| DEFAULT_INPUT.to_owned());
    let result = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {path}: {error}"))
        .and_then(|input| {
            let line = input
                .strip_suffix('\n')
                .ok_or_else(|| "input.tsv must end with one newline".to_string())?;
            if line.contains('\n') {
                return Err("input.tsv must contain exactly one suite line".into());
            }
            parse_suite(line).and_then(|suite| render(&suite))
        });
    match result {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("redstone_render_probe: {error}");
            ExitCode::from(2)
        }
    }
}
