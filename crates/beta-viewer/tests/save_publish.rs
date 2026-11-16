#![cfg(target_os = "linux")]
use beta_viewer::{
    save_snapshot,
    save_transaction::{self, SaveCandidate},
};
#[path = "../src/save_publish.rs"]
mod save_publish;
use beta_core::{
    nbt::{NamedTag, Tag},
    world::{self, WorldLimits},
};
use save_publish::{PublishError, SaveBaseline, publish_copy};
use std::{collections::BTreeMap, ffi::OsStr, fs, path::PathBuf};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        for n in 0..100 {
            let p = std::env::temp_dir().join(format!("beta-publish-{}-{n}", std::process::id()));
            match fs::create_dir(&p) {
                Ok(()) => return Self(p),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => panic!("temp: {e}"),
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
fn candidate() -> SaveCandidate {
    SaveCandidate {
        level: NamedTag {
            name: String::new(),
            value: Tag::Compound(vec![(
                "Data".into(),
                Tag::Compound(vec![("RandomSeed".into(), Tag::Long(101))]),
            )]),
        },
        regions: BTreeMap::from([((0, 0), b"new region".to_vec())]),
    }
}
fn fixture() -> (Temp, PathBuf, PathBuf) {
    let tmp = Temp::new();
    let source = tmp.0.join("source");
    let parent = tmp.0.join("private");
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("region")).unwrap();
    fs::create_dir(&parent).unwrap();
    fs::write(source.join("level.dat"), b"old level").unwrap();
    fs::write(source.join("region/r.0.0.mcr"), b"old region").unwrap();
    fs::write(source.join("keep"), b"retained").unwrap();
    (tmp, source, parent)
}
fn baseline() -> SaveBaseline<'static> {
    SaveBaseline {
        level_gzip: b"old level",
        regions: BTreeMap::from([((0, 0), b"old region".as_slice())]),
    }
}
#[test]
fn publishes_new_directory_and_leaves_source_unchanged() {
    let (_tmp, source, parent) = fixture();
    let dest = publish_copy(
        &source,
        &parent,
        OsStr::new(".stage"),
        OsStr::new("published"),
        &baseline(),
        &candidate(),
    )
    .unwrap();
    assert!(!parent.join(".stage").exists());
    assert_eq!(
        fs::read(dest.join("region/r.0.0.mcr")).unwrap(),
        b"new region"
    );
    assert_eq!(fs::read(dest.join("keep")).unwrap(), b"retained");
    assert_eq!(
        world::load_level_gzip(
            &fs::read(dest.join("level.dat")).unwrap(),
            WorldLimits::default()
        )
        .unwrap()
        .seed,
        101
    );
    assert_eq!(fs::read(source.join("level.dat")).unwrap(), b"old level");
    assert_eq!(
        fs::read(source.join("region/r.0.0.mcr")).unwrap(),
        b"old region"
    );
}
#[test]
fn refuses_existing_destination_without_overwriting_and_retains_stage() {
    let (_tmp, source, parent) = fixture();
    let dest = parent.join("published");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("keep"), b"original").unwrap();
    assert!(matches!(
        publish_copy(
            &source,
            &parent,
            OsStr::new(".stage"),
            OsStr::new("published"),
            &baseline(),
            &candidate()
        ),
        Err(PublishError::Io(_))
    ));
    assert_eq!(fs::read(dest.join("keep")).unwrap(), b"original");
    assert!(parent.join(".stage").is_dir());
}
#[test]
fn rejects_stale_input_and_unsafe_names_before_publishing() {
    let (_tmp, source, parent) = fixture();
    let stale = SaveBaseline {
        level_gzip: b"wrong",
        ..baseline()
    };
    assert!(matches!(
        publish_copy(
            &source,
            &parent,
            OsStr::new(".stage"),
            OsStr::new("published"),
            &stale,
            &candidate()
        ),
        Err(PublishError::Invalid(_))
    ));
    assert!(!parent.join("published").exists());
    assert_eq!(
        fs::read(parent.join(".stage/level.dat")).unwrap(),
        b"old level"
    );
    assert!(matches!(
        publish_copy(
            &source,
            &parent,
            OsStr::new("../bad"),
            OsStr::new("published"),
            &baseline(),
            &candidate()
        ),
        Err(PublishError::Invalid(_))
    ));
}
