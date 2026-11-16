//! Adversarial tests using synthetic files only. No crash/fsync fault injector:
//! post-rename sync error handling remains unverified.
#![cfg(target_os = "linux")]
use beta_viewer::{
    save_snapshot,
    save_transaction::{self, SaveCandidate},
};
#[path = "../src/save_publish.rs"]
mod save_publish;
use beta_core::nbt::{NamedTag, Tag, TagType};
use save_publish::{PublishError, SaveBaseline, publish_copy};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::{Arc, Barrier},
    thread,
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        for n in 0..100 {
            let p = std::env::temp_dir()
                .join(format!("beta-publish-faults-{}-{n}", std::process::id()));
            match fs::create_dir(&p) {
                Ok(()) => return Self(p),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => panic!("{e}"),
            }
        }
        panic!("no temp")
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn setup() -> (Temp, PathBuf, PathBuf) {
    let temp = Temp::new();
    let source = temp.0.join("source");
    let parent = temp.0.join("parent");
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("region")).unwrap();
    fs::create_dir(&parent).unwrap();
    fs::write(source.join("level.dat"), b"old level").unwrap();
    fs::write(source.join("region/r.0.0.mcr"), b"old region").unwrap();
    (temp, source, parent)
}
fn baseline() -> SaveBaseline<'static> {
    SaveBaseline {
        level_gzip: b"old level",
        regions: BTreeMap::from([((0, 0), b"old region".as_slice())]),
    }
}
fn candidate() -> SaveCandidate {
    SaveCandidate {
        level: NamedTag {
            name: String::new(),
            value: Tag::Compound(vec![]),
        },
        regions: BTreeMap::from([((0, 0), b"new region".to_vec())]),
    }
}
fn publish(
    source: &Path,
    parent: &Path,
    stage: &str,
    dest: &str,
    value: &SaveCandidate,
) -> Result<PathBuf, PublishError> {
    publish_copy(
        source,
        parent,
        OsStr::new(stage),
        OsStr::new(dest),
        &baseline(),
        value,
    )
}
#[test]
fn malformed_candidate_fails_after_snapshot_before_publish() {
    let (_temp, source, parent) = setup();
    let mut invalid = candidate();
    invalid.level.value = Tag::List {
        element_type: TagType::Int,
        values: vec![Tag::String("mismatched".into())],
    };
    assert!(matches!(
        publish(&source, &parent, "stage", "published", &invalid),
        Err(PublishError::Nbt(_))
    ));
    assert!(!parent.join("published").exists());
    assert_eq!(
        fs::read(parent.join("stage/level.dat")).unwrap(),
        b"old level"
    );
    assert_eq!(fs::read(source.join("level.dat")).unwrap(), b"old level");
}
#[test]
fn symlink_in_source_or_stage_and_destination_are_never_followed() {
    let (_temp, source, parent) = setup();
    let outside = parent.join("sentinel");
    fs::write(&outside, b"unchanged").unwrap();
    symlink(&outside, source.join("evil")).unwrap();
    assert!(matches!(
        publish(&source, &parent, "stage", "published", &candidate()),
        Err(PublishError::Snapshot(_))
    ));
    fs::remove_file(source.join("evil")).unwrap();
    symlink(&outside, parent.join("stage")).unwrap();
    assert!(matches!(
        publish(&source, &parent, "stage", "published", &candidate()),
        Err(PublishError::Snapshot(_))
    ));
    fs::remove_file(parent.join("stage")).unwrap();
    symlink(&outside, parent.join("published")).unwrap();
    assert!(matches!(
        publish(&source, &parent, "stage2", "published", &candidate()),
        Err(PublishError::Io(_))
    ));
    assert_eq!(fs::read(outside).unwrap(), b"unchanged");
    assert_eq!(
        fs::read(source.join("region/r.0.0.mcr")).unwrap(),
        b"old region"
    );
}
#[test]
fn changing_region_baseline_refuses_all_changes_before_mutating_stage() {
    let (_temp, source, parent) = setup();
    fs::write(source.join("region/r.0.0.mcr"), b"changed").unwrap();
    assert!(matches!(
        publish(&source, &parent, "stage", "published", &candidate()),
        Err(PublishError::Invalid(_))
    ));
    assert!(!parent.join("published").exists());
    assert_eq!(
        fs::read(parent.join("stage/level.dat")).unwrap(),
        b"old level"
    );
    assert_eq!(
        fs::read(parent.join("stage/region/r.0.0.mcr")).unwrap(),
        b"changed"
    );
}
#[test]
fn competing_no_replace_renames_publish_exactly_once() {
    let (_temp, source, parent) = setup();
    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|i| {
            let source = source.clone();
            let parent = parent.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                publish(
                    &source,
                    &parent,
                    &format!("stage{i}"),
                    "published",
                    &candidate(),
                )
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(PublishError::Io(_))))
            .count(),
        1
    );
    assert_eq!(
        fs::read(parent.join("published/region/r.0.0.mcr")).unwrap(),
        b"new region"
    );
    assert_eq!(
        fs::read(source.join("region/r.0.0.mcr")).unwrap(),
        b"old region"
    );
}
