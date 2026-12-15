use beta_core::entities::registry::MobKind;

use crate::mob::MobPart;

mod geometry;
mod model;

const FIXTURE: &str = include_str!("../../../../../tests/fixtures/entities_render/native.tsv");

fn fixture_parts() -> Vec<(MobKind, &'static MobPart)> {
    MobKind::ALL
        .iter()
        .flat_map(|kind| native_parts(*kind).map(move |part| (*kind, part)))
        .collect()
}

fn native_parts(kind: MobKind) -> impl Iterator<Item = &'static MobPart> {
    crate::mob::model(kind).parts.iter()
}

fn hex(value: &str) -> u32 {
    u32::from_str_radix(value, 16).unwrap()
}

fn bits(values: &[f32]) -> Vec<u32> {
    values.iter().map(|value| value.to_bits()).collect()
}
