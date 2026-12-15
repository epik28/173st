use std::fs;

use crate::loader::scene::{light_dimension, parse_scene};

#[test]
fn viewer_light_dimension_accepts_only_overworld_and_nether() {
    assert_eq!(
        light_dimension(0).unwrap(),
        beta_core::light::LightDimension::Overworld
    );
    assert_eq!(
        light_dimension(-1).unwrap(),
        beta_core::light::LightDimension::Nether
    );
    let error = light_dimension(1).unwrap_err().to_string();
    assert!(error.contains("does not support saved dimension 1"));
    assert!(error.contains("0 and -1"));
}

#[test]
fn scene_coordinates_require_complete_fixed_rectangle() {
    let p = std::env::temp_dir().join(format!("view-scene-{}.tsv", std::process::id()));
    let good = (-3..=1)
        .flat_map(|z| (-3..=1).map(move |x| format!("{x}\t{z}\n")))
        .collect::<String>();
    fs::write(&p, good).unwrap();
    assert!(parse_scene(&p, [-9, 64, -5]).is_ok());
    fs::write(&p, "0\t0\n").unwrap();
    assert!(parse_scene(&p, [-9, 64, -5]).is_err());
    let _ = fs::remove_file(p);
}
