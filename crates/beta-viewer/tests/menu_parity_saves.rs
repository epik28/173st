//! Codex MENU-PARITY-001-C01 Rust-side checks for the parity save fixture.
//!
//! Generate the saves with
//! `python3 tools/oracle/native_menu_capture.py --prepare-only --save-set parity ...`
//! and point `MENU_PARITY_SAVES` at `<runtime>/home/.minecraft/saves`.
//! Without that variable the tests are skipped, following the repository's
//! opt-in live-test convention.

use beta_viewer::world_select::{WorldEntry, discover, snapshot};
use std::path::PathBuf;

fn saves_root() -> Option<PathBuf> {
    std::env::var_os("MENU_PARITY_SAVES").map(PathBuf::from)
}

fn entry<'a>(entries: &'a [WorldEntry], folder: &str) -> &'a WorldEntry {
    entries
        .iter()
        .find(|entry| entry.folder == folder)
        .unwrap_or_else(|| panic!("missing world {folder}"))
}

#[test]
fn parity_saves_are_launchable_with_spawn_centered_region() {
    let Some(root) = saves_root() else {
        return;
    };
    let entries = discover(&root).expect("discover parity saves");
    let folders = entries
        .iter()
        .map(|entry| entry.folder.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        folders,
        ["MenuConvert", "MenuCurrent", "MenuFallback", "MenuInvalid"]
    );
    // MenuFallback becomes launchable only with the level.dat_old fallback (AGY R4b).
    for folder in ["MenuConvert", "MenuCurrent"] {
        let entry = entry(&entries, folder);
        assert_eq!(entry.launch_reason, None, "{folder} must be launchable");
        assert_eq!(
            entry.regions,
            ["r.-1.-1.mcr", "r.-1.0.mcr", "r.0.-1.mcr", "r.0.0.mcr"]
        );
        assert!(entry.pins.iter().any(|pin| pin.name == "level.dat"));
        assert!(entry.pins.iter().any(|pin| pin.name == "r.0.0.mcr"));
    }
}

#[test]
fn unavailable_saves_are_rust_safety_state_not_native_parity() {
    let Some(root) = saves_root() else {
        return;
    };
    let entries = discover(&root).expect("discover parity saves");
    let invalid = entry(&entries, "MenuInvalid");
    assert!(invalid.launch_reason.is_some());
    let destination = root.parent().expect("saves parent").join("snapshot-output");
    let error = snapshot(invalid, &root, &destination).unwrap_err();
    assert!(error.to_string().contains("not launchable"), "{error}");

    // A metadata-valid world without its required region is refused, not playable.
    let saves = root.parent().unwrap().join("missing-region");
    let world = saves.join("MenuCurrent");
    std::fs::create_dir_all(&world).unwrap();
    std::fs::copy(root.join("MenuCurrent/level.dat"), world.join("level.dat")).unwrap();
    let entries = discover(&saves).expect("discover world without region");
    let refused = entry(&entries, "MenuCurrent");
    assert!(
        refused
            .launch_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("region directory")),
        "{:?}",
        refused.launch_reason
    );
    std::fs::remove_dir_all(saves).unwrap();
}
