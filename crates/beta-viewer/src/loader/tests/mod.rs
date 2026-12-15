use std::fs;

use super::sha256_hex;
use crate::loader::strict::validate_copy;

mod preview;
mod registry;
mod scene;
mod selected_world;

#[test]
fn sha256_matches_standard_vector() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn marker_or_copy_without_all_members_fails() {
    let p = std::env::temp_dir().join(format!("view-copy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir(&p).unwrap();
    assert!(validate_copy(&p).is_err());
    let _ = fs::remove_dir_all(p);
}
