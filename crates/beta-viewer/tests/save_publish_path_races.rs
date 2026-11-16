//! Snapshot adversarial paths without modifying production code. Deterministic
//! pre-existing substitutions only; concurrent stage replacement is outside the
//! documented private-parent contract and is not proved safe by these tests.
#![cfg(target_os = "linux")]
use beta_viewer::{
    save_snapshot,
    save_transaction::{self, SaveCandidate},
};
#[path = "../src/save_publish.rs"]
mod save_publish;
use beta_core::nbt::{NamedTag, Tag};
use save_publish::{PublishError, SaveBaseline, publish_copy};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        for n in 0..100 {
            let path =
                std::env::temp_dir().join(format!("beta-publish-paths-{}-{n}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => panic!("{e}"),
            }
        }
        panic!("no temporary dir")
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
    let parent = temp.0.join("private");
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("region")).unwrap();
    fs::create_dir(&parent).unwrap();
    fs::write(source.join("level.dat"), b"level").unwrap();
    fs::write(source.join("region/r.0.0.mcr"), b"region").unwrap();
    (temp, source, parent)
}
fn baseline() -> SaveBaseline<'static> {
    SaveBaseline {
        level_gzip: b"level",
        regions: BTreeMap::from([((0, 0), b"region".as_slice())]),
    }
}
fn candidate() -> SaveCandidate {
    SaveCandidate {
        level: NamedTag {
            name: String::new(),
            value: Tag::Compound(vec![]),
        },
        regions: BTreeMap::from([((0, 0), b"updated".to_vec())]),
    }
}
fn publish(
    source: &Path,
    parent: &Path,
    stage: &str,
    target: &str,
) -> Result<PathBuf, PublishError> {
    publish_copy(
        source,
        parent,
        OsStr::new(stage),
        OsStr::new(target),
        &baseline(),
        &candidate(),
    )
}
#[test]
fn existing_stage_directory_is_rejected_without_reading_or_overwriting() {
    let (_temp, source, parent) = setup();
    let stage = parent.join("stage");
    fs::create_dir(&stage).unwrap();
    fs::write(stage.join("sentinel"), b"unchanged").unwrap();
    assert!(matches!(
        publish(&source, &parent, "stage", "target"),
        Err(PublishError::Snapshot(_))
    ));
    assert_eq!(fs::read(stage.join("sentinel")).unwrap(), b"unchanged");
    assert!(!parent.join("target").exists());
    assert_eq!(fs::read(source.join("level.dat")).unwrap(), b"level");
}
#[test]
fn existing_target_as_file_and_symlink_are_not_modified() {
    for link in [false, true] {
        let (_temp, source, parent) = setup();
        let outside = parent.join("sentinel");
        fs::write(&outside, b"unchanged").unwrap();
        let target = parent.join("target");
        if link {
            symlink(&outside, &target).unwrap()
        } else {
            fs::write(&target, b"destination").unwrap()
        };
        assert!(matches!(
            publish(&source, &parent, "stage", "target"),
            Err(PublishError::Io(_))
        ));
        assert_eq!(fs::read(&outside).unwrap(), b"unchanged");
        if !link {
            assert_eq!(fs::read(&target).unwrap(), b"destination")
        };
        assert!(parent.join("stage").is_dir());
    }
}
#[test]
fn source_overlap_and_dot_paths_are_rejected() {
    let (_temp, source, parent) = setup();
    assert!(matches!(
        publish(&source, &source, "stage", "target"),
        Err(PublishError::Snapshot(_))
    ));
    assert!(!source.join("stage").exists());
    for name in ["", ".", "..", "/", "x/y", "../target"] {
        assert!(
            matches!(
                publish(&source, &parent, name, "target"),
                Err(PublishError::Invalid(_))
            ),
            "stage {name:?}"
        );
        assert!(
            matches!(
                publish(&source, &parent, "stage", name),
                Err(PublishError::Invalid(_))
            ),
            "target {name:?}"
        );
    }
    assert!(matches!(
        publish(&source, &parent, "same", "same"),
        Err(PublishError::Invalid(_))
    ));
}
