use beta_core::entities::registry::MobKind;

use super::{FIXTURE, bits, fixture_parts, hex};
use crate::mob::{CORNERS_PER_QUAD, QUADS_PER_PART, model};

#[test]
fn raw_table_matches_native_fixture_bit_for_bit() {
    let flat = fixture_parts();
    assert_eq!(flat.len(), 28);
    let (mut cases, mut parts, mut vertices) = (0, 0, 0);
    for line in FIXTURE.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[0] {
            "case" => {
                let kind = MobKind::ALL[cases];
                let native = model(kind);
                assert_eq!(fields[1], kind.as_str());
                assert_eq!(fields[2], native.native_class);
                assert_eq!(
                    fields[3..9].join("\t"),
                    "00000000\t00000000\t00000000\t00000000\t00000000\t3d800000"
                );
                assert_eq!(fields[9].parse::<usize>().unwrap(), native.parts.len());
                assert_eq!(
                    fields[10].parse::<usize>().unwrap(),
                    native.parts.len() * QUADS_PER_PART * CORNERS_PER_QUAD
                );
                cases += 1;
            }
            "part" => {
                let (kind, part) = flat[parts];
                assert_eq!(fields[1], kind.as_str());
                assert_eq!(fields[2], model(kind).native_class);
                assert_eq!(fields[3].parse::<usize>().unwrap(), parts);
                assert_eq!(fields[4], part.field);
                assert_eq!(
                    bits(&part.rotation_point),
                    [hex(fields[5]), hex(fields[6]), hex(fields[7])],
                    "{}",
                    part.field
                );
                assert_eq!(
                    bits(&part.angles),
                    [hex(fields[8]), hex(fields[9]), hex(fields[10])],
                    "{}",
                    part.field
                );
                assert_eq!(fields[11] == "1", part.mirror, "{}", part.field);
                assert_eq!(fields[12] == "1", part.show, "{}", part.field);
                assert_eq!(fields[13] == "1", part.hidden, "{}", part.field);
                assert_eq!(fields[14] == "1", part.rendered, "{}", part.field);
                parts += 1;
            }
            "vertex" => {
                let (kind, part) = flat[fields[3].parse::<usize>().unwrap()];
                let quad = fields[4].parse::<usize>().unwrap();
                let corner = fields[5].parse::<usize>().unwrap();
                assert_eq!(fields[1], kind.as_str());
                assert_eq!(fields[2], model(kind).native_class);
                let vertex = part.quads[quad].corners[corner];
                assert_eq!(
                    bits(&vertex.position),
                    [hex(fields[6]), hex(fields[7]), hex(fields[8])],
                    "{} quad {quad} corner {corner}",
                    part.field
                );
                assert_eq!(
                    bits(&vertex.uv),
                    [hex(fields[9]), hex(fields[10])],
                    "{} quad {quad} corner {corner}",
                    part.field
                );
                vertices += 1;
            }
            row if row.starts_with('#') => {}
            other => panic!("unexpected native row {other}"),
        }
    }
    assert_eq!((cases, parts, vertices), (4, 28, 672));
}

#[test]
fn negative_zero_is_preserved() {
    let mut rotation_zeros = 0;
    for (_, part) in fixture_parts() {
        for value in part.rotation_point.into_iter().chain(part.angles) {
            if value.to_bits() == 0x8000_0000 {
                assert!(value.is_sign_negative());
                assert_eq!(value, 0.0);
                rotation_zeros += 1;
            }
        }
    }
    // Native `-0.0` occurs in part angles and in fh.e's rotation point.
    assert_eq!(rotation_zeros, 8);
    assert_ne!((-0.0f32).to_bits(), 0.0f32.to_bits());
}

#[test]
fn v2_mob_kinds_are_explicitly_not_rendered() {
    for kind in MobKind::V2_CORPUS {
        let native = model(kind);
        assert!(!native.is_rendered(), "{}", kind.as_str());
        assert_eq!(native.native_class, "not_rendered");
        assert!(native.parts.is_empty());
    }
    for kind in MobKind::ALL {
        assert!(model(kind).is_rendered(), "{}", kind.as_str());
    }
}

#[test]
fn rendered_mask_matches_native_counts() {
    for (kind, count) in [
        (MobKind::Creeper, 6),
        (MobKind::Pig, 6),
        (MobKind::Sheep, 6),
        (MobKind::Zombie, 7),
    ] {
        let native = model(kind);
        assert_eq!(
            native.parts.iter().filter(|part| part.rendered).count(),
            count,
            "{}",
            kind.as_str()
        );
        assert!(native.parts.iter().all(|part| part.show && !part.hidden));
    }
    assert!(!model(MobKind::Creeper).parts[1].rendered);
    let zombie = model(MobKind::Zombie);
    assert!(zombie.parts[6].rendered);
    assert!(!zombie.parts[7].rendered);
    assert!(!zombie.parts[8].rendered);
}
