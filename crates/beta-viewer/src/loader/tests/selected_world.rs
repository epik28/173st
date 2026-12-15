use std::{collections::BTreeSet, fs, path::PathBuf};

use crate::loader::{
    PreviewSourcePin, REGION_MARKER, WORLD_MARKER,
    scene::required_region_coords,
    selected_world::{parse_spawn_window, valid_region_filename, validate_selected_world_copy},
    sha256_hex,
};

fn make_selected_copy() -> (PathBuf, Vec<PreviewSourcePin>) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "view-selected-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join(".world-input-copy"), WORLD_MARKER).unwrap();
    fs::write(dir.join(".region-input-copy"), REGION_MARKER).unwrap();
    let pins = ["level.dat", "r.12.-3.mcr", "r.13.-3.mcr"]
        .into_iter()
        .map(|name| {
            let bytes = format!("selected snapshot bytes for {name}").into_bytes();
            fs::write(dir.join(name), &bytes).unwrap();
            PreviewSourcePin {
                name: name.to_owned(),
                size: bytes.len(),
                sha256: sha256_hex(&bytes),
            }
        })
        .collect::<Vec<_>>();
    let manifest = pins
        .iter()
        .map(|pin| format!("{}\t{}\t{}\n", pin.name, pin.size, pin.sha256))
        .collect::<String>();
    fs::write(dir.join(".preview-source-hashes.tsv"), manifest).unwrap();
    (dir, pins)
}

#[test]
fn selected_spawn_window_uses_floor_division_and_checked_edges() {
    let scene = parse_spawn_window([-1, 64, -17]).unwrap();
    assert_eq!((scene.min_x, scene.min_z), (-3, -4));
    assert_eq!(scene.chunks.len(), 25);
    assert!(scene.chunks.contains(&(-3, -4)));
    assert!(scene.chunks.contains(&(-3, 0)));
    assert!(scene.chunks.contains(&(1, 0)));
    let edge = parse_spawn_window([i32::MIN, 64, i32::MAX]).unwrap();
    assert_eq!((edge.min_x, edge.min_z), (-134_217_730, 134_217_725));
    let regions = required_region_coords(&scene);
    assert_eq!(
        regions,
        BTreeSet::from([(-1, -1), (-1, 0), (0, -1), (0, 0)])
    );
    let positive = required_region_coords(&parse_spawn_window([600, 64, 600]).unwrap());
    assert_eq!(positive, BTreeSet::from([(1, 1)]));
}

#[test]
fn selected_world_copy_accepts_dynamic_regions_and_rejects_unsafe_names() {
    assert!(valid_region_filename("r.12.-3.mcr"));
    assert!(valid_region_filename("r.-2147483648.2147483647.mcr"));
    for invalid in [
        "r.1.mcr",
        "r.1.2.mcr/../level.dat",
        "../r.1.2.mcr",
        "r.x.2.mcr",
        "r.1.2.mca",
    ] {
        assert!(!valid_region_filename(invalid), "{invalid}");
    }
    let (dir, pins) = make_selected_copy();
    let files = validate_selected_world_copy(&dir, &pins).unwrap();
    assert_eq!(files.len(), 3);
    assert!(files.contains_key("r.12.-3.mcr"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn selected_world_copy_rejects_manifest_mismatch_and_unexpected_entries() {
    let (dir, pins) = make_selected_copy();
    fs::write(dir.join("extra.mcr"), b"unexpected").unwrap();
    assert!(validate_selected_world_copy(&dir, &pins).is_err());
    let _ = fs::remove_file(dir.join("extra.mcr"));
    fs::write(dir.join(".preview-source-hashes.tsv"), "changed\n").unwrap();
    assert!(validate_selected_world_copy(&dir, &pins).is_err());
    let _ = fs::remove_dir_all(&dir);
}
