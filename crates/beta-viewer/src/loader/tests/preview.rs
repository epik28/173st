use std::{fs, path::PathBuf};

use crate::loader::{
    FILES, PreviewSourcePin, REGION_MARKER, WORLD_MARKER, preview::validate_preview_copy,
    sha256_hex,
};

fn make_preview_copy() -> (PathBuf, Vec<PreviewSourcePin>) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "view-preview-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join(".world-input-copy"), WORLD_MARKER).unwrap();
    fs::write(dir.join(".region-input-copy"), REGION_MARKER).unwrap();
    let pins: Vec<_> = FILES
        .iter()
        .map(|(name, _, _)| {
            let bytes = format!("preview bytes for {name}").into_bytes();
            fs::write(dir.join(name), &bytes).unwrap();
            PreviewSourcePin {
                name: (*name).to_owned(),
                size: bytes.len(),
                sha256: sha256_hex(&bytes),
            }
        })
        .collect();
    let manifest = pins
        .iter()
        .map(|pin| format!("{}\t{}\t{}\n", pin.name, pin.size, pin.sha256))
        .collect::<String>();
    fs::write(dir.join(".preview-source-hashes.tsv"), manifest).unwrap();
    (dir, pins)
}

#[test]
fn preview_copy_accepts_only_exact_machine_local_pins() {
    let (dir, pins) = make_preview_copy();
    let files = validate_preview_copy(&dir, &pins).unwrap();
    assert_eq!(files.len(), FILES.len());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn preview_copy_rejects_mutated_hash_manifest_and_unexpected_entries() {
    let (dir, mut pins) = make_preview_copy();
    let replacement = if pins[0].sha256.starts_with('0') {
        "1"
    } else {
        "0"
    };
    pins[0].sha256.replace_range(..1, replacement);
    assert!(validate_preview_copy(&dir, &pins).is_err());
    let _ = fs::remove_file(dir.join(".preview-source-hashes.tsv"));
    fs::write(dir.join(".preview-source-hashes.tsv"), "bad\n").unwrap();
    fs::write(dir.join("unexpected"), "x").unwrap();
    assert!(validate_preview_copy(&dir, &pins).is_err());
    let _ = fs::remove_dir_all(&dir);
}
