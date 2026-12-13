//! Strict ENTITIES-002-A01 mob model probe.
//!
//! Reads exactly four `<Mob>\t<native_model_class>` lines in the pinned
//! Creeper, Pig, Sheep, Zombie order and writes the frozen `native.tsv` protocol:
//! the header constants, four case rows, 28 part rows and 672 vertex rows.
//!
//! Any error leaves stdout empty and reports the diagnostic on stderr. The JAR and
//! class hashes are pinned protocol constants from ENTITIES-002-C01; the probe does
//! not open the client JAR.

use std::fmt::Write as _;
use std::io::Read;
use std::process::ExitCode;

use beta_core::entities::registry::MobKind;
use beta_view::mob::{self, MobVertex};

const JAR_SHA256: &str = "af1fa04b8006d3ef78c7e24f8de4aa56f439a74d7f314827529062d5bab6db4c";
const CLASS_SHA256: [(&str, &str); 14] = [
    (
        "ko",
        "8720a56ef568d66ba1d92da066d82a4ac3a715032b1d26dd1bafbcd728d7dcba",
    ),
    (
        "ps",
        "1eae70271f16e3f3a865263d6fe1c216ea18a4f8ec33449e770f5a6f30444397",
    ),
    (
        "tz",
        "001cabb527aff70f938083fd2ef0da730557151e64b657df5533ec68b85d2a0b",
    ),
    (
        "ib",
        "c8c4c3bcaf82d9a0e85015df1abeef6d4ce88da9891e8259f2b31e2ff4426db2",
    ),
    (
        "bt",
        "32018dcec6f1af1efa93baac09178456d9d2537367721875dae6547588a308f8",
    ),
    (
        "nw",
        "2facc45feb91d0fea0c5888ac6793a87ffa6e4cdf5b0cc4e418c6c162ca8bf33",
    ),
    (
        "ge",
        "4c302c844a8fae626f6ab56de47dc5b1032131e176e1fac7754869c472b57722",
    ),
    (
        "il",
        "69fdf86e81ad3d8022d67bcab3b5d93fdc6779f599b6fe7d9ee4005c6c79de96",
    ),
    (
        "eh",
        "4434e73057dc49f10219b77662e970ed1350650802f8ea8fbdc10ef6cfebe9bf",
    ),
    (
        "nn",
        "a882688b08321062e91682259b0e6dd1d2b7668e01b34fc2a0472e0318cc0f81",
    ),
    (
        "mw",
        "57bc569a99029a450f2d6130679c1772e26411771e18922549f917e74e1a3d83",
    ),
    (
        "ej",
        "d3883f66eaae1409b5f5c4240ea52258b6c4e47de2b18e4db0ad9c820b46a5cd",
    ),
    (
        "fh",
        "ea1aa5fcf53badf72b80701138bd9541759569ba44ac1ce58a8d82f73aa6d1a1",
    ),
    (
        "in",
        "8693f3179fb0ff1df382e1d3388d23ab688ad3e26415454655da88f10b054f63",
    ),
];
const ROW_HEADERS: [&str; 3] = [
    "#row case mob model pose_limb_swing pose_limb_yaw pose_age pose_head_yaw pose_head_pitch pose_scale part_count vertex_count",
    "#row part mob model part_index field_name rotation_x rotation_y rotation_z angle_x angle_y angle_z mirror show hidden rendered",
    "#row vertex mob model part_index quad_index corner x y z u v",
];

const POSE_BITS: [&str; 6] = [
    "00000000", "00000000", "00000000", "00000000", "00000000", "3d800000",
];
const MAX_INPUT_BYTES: usize = 1024;

fn main() -> ExitCode {
    match run() {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("mob_model_probe: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<String, String> {
    let mut input = Vec::new();
    std::io::stdin()
        .take(MAX_INPUT_BYTES as u64 + 1)
        .read_to_end(&mut input)
        .map_err(|error| format!("stdin: {error}"))?;
    if input.len() > MAX_INPUT_BYTES {
        return Err(format!("input exceeds {MAX_INPUT_BYTES} bytes"));
    }
    let text =
        std::str::from_utf8(&input).map_err(|error| format!("input is not UTF-8: {error}"))?;
    let kinds = parse_input(text)?;
    Ok(render(&kinds))
}

fn parse_input(text: &str) -> Result<[MobKind; 4], String> {
    if text.contains('\r') {
        return Err("input must use LF line endings".into());
    }
    let Some(body) = text.strip_suffix('\n') else {
        return Err("input must end with a newline".into());
    };
    let lines: Vec<&str> = body.split('\n').collect();
    if lines.len() != MobKind::ALL.len() {
        return Err(format!(
            "expected exactly {} lines, got {}",
            MobKind::ALL.len(),
            lines.len()
        ));
    }
    let mut kinds = MobKind::ALL;
    for (index, line) in lines.iter().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 2 || fields[1].is_empty() {
            return Err(format!(
                "line {}: expected '<Mob>\\t<native_model_class>'",
                index + 1
            ));
        }
        let kind = MobKind::parse(fields[0])
            .ok_or_else(|| format!("line {}: unknown mob '{}'", index + 1, fields[0]))?;
        let expected = MobKind::ALL[index];
        if kind != expected {
            return Err(format!(
                "line {}: expected {}, got {}",
                index + 1,
                expected.as_str(),
                kind.as_str()
            ));
        }
        let native_class = mob::model(kind).native_class;
        if fields[1] != native_class {
            return Err(format!(
                "line {}: native model class for {} is {native_class}, got {}",
                index + 1,
                kind.as_str(),
                fields[1]
            ));
        }
        kinds[index] = kind;
    }
    Ok(kinds)
}

fn render(kinds: &[MobKind; 4]) -> String {
    let mut out = String::new();
    writeln!(out, "#ENTITIES_RENDER_NATIVE 1 {JAR_SHA256}").unwrap();
    for (class, sha) in CLASS_SHA256 {
        writeln!(out, "#class_sha256 {class} {sha}").unwrap();
    }
    for header in ROW_HEADERS {
        writeln!(out, "{header}").unwrap();
    }
    for kind in kinds {
        let native = mob::model(*kind);
        let vertex_count = native.parts.len() * mob::QUADS_PER_PART * mob::CORNERS_PER_QUAD;
        writeln!(
            out,
            "case\t{}\t{}\t{}\t{}\t{}",
            kind.as_str(),
            native.native_class,
            POSE_BITS.join("\t"),
            native.parts.len(),
            vertex_count
        )
        .unwrap();
    }
    let mut part_index = 0;
    for kind in kinds {
        let native = mob::model(*kind);
        for part in native.parts {
            writeln!(
                out,
                "part\t{}\t{}\t{part_index}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                kind.as_str(),
                native.native_class,
                part.field,
                hex(part.rotation_point[0]),
                hex(part.rotation_point[1]),
                hex(part.rotation_point[2]),
                hex(part.angles[0]),
                hex(part.angles[1]),
                hex(part.angles[2]),
                u8::from(part.mirror),
                u8::from(part.show),
                u8::from(part.hidden),
                u8::from(part.rendered)
            )
            .unwrap();
            part_index += 1;
        }
    }
    part_index = 0;
    for kind in kinds {
        let native = mob::model(*kind);
        for part in native.parts {
            for (quad_index, quad) in part.quads.iter().enumerate() {
                for (corner_index, corner) in quad.corners.iter().enumerate() {
                    write_vertex(
                        &mut out,
                        *kind,
                        native.native_class,
                        part_index,
                        quad_index,
                        corner_index,
                        corner,
                    );
                }
            }
            part_index += 1;
        }
    }
    out
}

fn write_vertex(
    out: &mut String,
    kind: MobKind,
    native_class: &str,
    part_index: usize,
    quad_index: usize,
    corner_index: usize,
    vertex: &MobVertex,
) {
    writeln!(
        out,
        "vertex\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        kind.as_str(),
        native_class,
        part_index,
        quad_index,
        corner_index,
        hex(vertex.position[0]),
        hex(vertex.position[1]),
        hex(vertex.position[2]),
        hex(vertex.uv[0]),
        hex(vertex.uv[1])
    )
    .unwrap();
}

fn hex(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../tests/fixtures/entities_render/native.tsv");
    const INPUT: &str = "Creeper\til\nPig\teh\nSheep\tmw\nZombie\tej\n";

    #[test]
    fn probe_output_matches_frozen_native_tsv() {
        let kinds = parse_input(INPUT).unwrap();
        assert_eq!(render(&kinds), FIXTURE);
    }

    #[test]
    fn probe_rejects_wrong_order_class_and_shape() {
        for input in [
            "Pig\teh\nCreeper\til\nSheep\tmw\nZombie\tej\n",
            "Creeper\teh\nPig\til\nSheep\tmw\nZombie\tej\n",
            "Creeper\til\nPig\teh\nSheep\tmw\n",
            "Creeper\til\nPig\teh\nSheep\tmw\nZombie\tej\nZombie\tej\n",
            "Creeper\til\nPig\teh\nSheep\tmw\nZombie\tej",
            "Creeper\til\r\nPig\teh\r\nSheep\tmw\r\nZombie\tej\r\n",
            "Creeper\til\nPig\teh\nSheep\tmw\nZombie\tej\nextra\n",
            "Creeper\til\nPig\teh\nSheep\tmw\nZombie\n",
            "Creeper\til\nPig\teh\nSheep\tmw\nSkeleton\tej\n",
            "Creeper\til\nPig\teh\nSheep\tmw\nZombie\tej\textra\n",
            "\n",
            "",
        ] {
            assert!(parse_input(input).is_err(), "{input:?}");
        }
    }

    #[test]
    fn probe_accepts_every_valid_mob_once() {
        let kinds = parse_input(INPUT).unwrap();
        assert_eq!(kinds, MobKind::ALL);
        let output = render(&kinds);
        assert_eq!(
            output
                .lines()
                .filter(|line| line.starts_with("case\t"))
                .count(),
            4
        );
        assert_eq!(
            output
                .lines()
                .filter(|line| line.starts_with("part\t"))
                .count(),
            28
        );
        assert_eq!(
            output
                .lines()
                .filter(|line| line.starts_with("vertex\t"))
                .count(),
            672
        );
        assert!(output.ends_with('\n'));
    }
}
