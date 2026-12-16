//! Restricted, standalone staged save-copy publisher (Linux only).
//!
//! Caller must supply an exclusively controlled, stable private parent; no
//! other process may mutate, rename, mount over or inspect its staging entries.
//! `source` must be quiescent: snapshot detects normal concurrent modifications
//! but is not a filesystem-wide atomic snapshot. Candidate semantics, entities,
//! pending ticks and completeness remain the caller's responsibility. This is
//! not connected to the game; it never overwrites the source or an existing
//! destination. Filesystems must support renameat2 NOREPLACE and file/directory
//! fsync. Crash guarantees depend on the filesystem, hardware and mount options.

#[cfg(target_os = "linux")]
mod linux {
    use crate::{
        save_snapshot::{SnapshotError, copy_world_snapshot},
        save_transaction::SaveCandidate,
    };
    use beta_core::{
        nbt,
        save::{SaveError as CoreSaveError, gzip_nbt},
    };
    use rustix::fs::{RenameFlags, renameat_with};
    use std::{
        collections::BTreeMap,
        ffi::OsStr,
        fmt,
        fs::{self, File},
        io,
        path::{Component, Path, PathBuf},
    };

    #[derive(Debug)]
    pub enum PublishError {
        Invalid(&'static str),
        Snapshot(SnapshotError),
        Io(io::Error),
        Nbt(nbt::NbtError),
        CoreSave(CoreSaveError),
        /// Directory rename succeeded, but parent fsync failed. The destination
        /// exists; after a crash its survival cannot be guaranteed.
        PublishedNotDurable(io::Error),
    }
    impl fmt::Display for PublishError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::Invalid(s) => f.write_str(s),
                Self::Snapshot(e) => write!(f, "snapshot: {e}"),
                Self::Io(e) => write!(f, "I/O: {e}"),
                Self::Nbt(e) => write!(f, "NBT: {e}"),
                Self::CoreSave(e) => write!(f, "core save primitive: {e}"),
                Self::PublishedNotDurable(e) => write!(f, "published, but parent sync failed: {e}"),
            }
        }
    }
    impl std::error::Error for PublishError {}
    impl From<io::Error> for PublishError {
        fn from(value: io::Error) -> Self {
            Self::Io(value)
        }
    }
    impl From<SnapshotError> for PublishError {
        fn from(value: SnapshotError) -> Self {
            Self::Snapshot(value)
        }
    }
    impl From<nbt::NbtError> for PublishError {
        fn from(value: nbt::NbtError) -> Self {
            Self::Nbt(value)
        }
    }

    /// Exact source byte images to which the candidate applies. All touched
    /// files must exist already; creating new region files is unsupported.
    pub struct SaveBaseline<'a> {
        pub level_gzip: &'a [u8],
        pub regions: BTreeMap<(i32, i32), &'a [u8]>,
    }

    /// Stage in a new directory and publish it as a *new* sibling using a single
    /// NOREPLACE rename. `stage_name` and `destination_name` must be distinct
    /// simple names. On any pre-rename error a partial stage may remain and no
    /// destination was created. Once rename succeeds, an fsync error is reported
    /// separately as PublishedNotDurable so callers never assume it was rolled
    /// back. Existing destination and source are never intentionally modified.
    pub fn publish_copy(
        source: &Path,
        private_parent: &Path,
        stage_name: &OsStr,
        destination_name: &OsStr,
        baseline: &SaveBaseline<'_>,
        candidate: &SaveCandidate,
    ) -> Result<PathBuf, PublishError> {
        if !single_name(stage_name)
            || !single_name(destination_name)
            || stage_name == destination_name
        {
            return Err(PublishError::Invalid(
                "stage and destination must be distinct simple names",
            ));
        }
        if baseline.regions.keys().ne(candidate.regions.keys()) {
            return Err(PublishError::Invalid(
                "baseline and candidate region sets differ",
            ));
        }
        // Hold parent descriptor across the final rename and fsync. The exclusive
        // parent requirement is still necessary for snapshot's path traversal.
        let parent = File::open(private_parent)?;
        if !parent.metadata()?.is_dir() {
            return Err(PublishError::Invalid("parent is not a directory"));
        }
        let stage = private_parent.join(stage_name);
        let dest = private_parent.join(destination_name);
        copy_world_snapshot(source, &stage)?;
        if fs::read(stage.join("level.dat"))? != baseline.level_gzip {
            return Err(PublishError::Invalid(
                "level baseline differs from snapshot",
            ));
        }
        for (&(x, z), expected) in &baseline.regions {
            if fs::read(stage.join("region").join(format!("r.{x}.{z}.mcr")))? != *expected {
                return Err(PublishError::Invalid(
                    "region baseline differs from snapshot",
                ));
            }
        }
        let compressed = gzip_nbt(&candidate.level).map_err(|error| match error {
            CoreSaveError::Nbt(inner) => PublishError::Nbt(inner),
            other => PublishError::CoreSave(other),
        })?;
        fs::write(stage.join("level.dat"), compressed)?;
        for (&(x, z), bytes) in &candidate.regions {
            fs::write(stage.join("region").join(format!("r.{x}.{z}.mcr")), bytes)?;
        }
        // Snapshot contains regular files and directories only. With an exclusive
        // parent they cannot be replaced by a symlink between these operations.
        sync_tree(&stage)?;
        renameat_with(
            &parent,
            stage_name,
            &parent,
            destination_name,
            RenameFlags::NOREPLACE,
        )
        .map_err(|e| PublishError::Io(io::Error::from_raw_os_error(e.raw_os_error())))?;
        parent
            .sync_all()
            .map_err(PublishError::PublishedNotDurable)?;
        Ok(dest)
    }
    /// Full SAVE-002 publish: like [`publish_copy`], but the candidate
    /// region set may be a superset of the baseline (regions created by this
    /// save need no baseline entry and are created in the stage), and the
    /// level write performs the native `fm.a` rotation inside the stage:
    /// `level.dat_new` is written, the previous `level.dat` becomes
    /// `level.dat_old`, and `level.dat_new` becomes `level.dat`. Baseline
    /// regions must be a subset of the candidate; every baseline file must
    /// still match the snapshot byte for byte. The source tree is only read.
    #[allow(dead_code)]
    pub fn publish_full_copy(
        source: &Path,
        private_parent: &Path,
        stage_name: &OsStr,
        destination_name: &OsStr,
        baseline: &SaveBaseline<'_>,
        candidate: &SaveCandidate,
    ) -> Result<PathBuf, PublishError> {
        if !single_name(stage_name)
            || !single_name(destination_name)
            || stage_name == destination_name
        {
            return Err(PublishError::Invalid(
                "stage and destination must be distinct simple names",
            ));
        }
        if !baseline
            .regions
            .keys()
            .all(|key| candidate.regions.contains_key(key))
        {
            return Err(PublishError::Invalid(
                "baseline regions must be a subset of the candidate",
            ));
        }
        let parent = File::open(private_parent)?;
        if !parent.metadata()?.is_dir() {
            return Err(PublishError::Invalid("parent is not a directory"));
        }
        let stage = private_parent.join(stage_name);
        let dest = private_parent.join(destination_name);
        copy_world_snapshot(source, &stage)?;
        if fs::read(stage.join("level.dat"))? != baseline.level_gzip {
            return Err(PublishError::Invalid(
                "level baseline differs from snapshot",
            ));
        }
        for (&(x, z), expected) in &baseline.regions {
            if fs::read(stage.join("region").join(format!("r.{x}.{z}.mcr")))? != *expected {
                return Err(PublishError::Invalid(
                    "region baseline differs from snapshot",
                ));
            }
        }
        let compressed = gzip_nbt(&candidate.level).map_err(|error| match error {
            CoreSaveError::Nbt(inner) => PublishError::Nbt(inner),
            other => PublishError::CoreSave(other),
        })?;
        fs::create_dir_all(stage.join("region"))?;
        for (&(x, z), bytes) in &candidate.regions {
            fs::write(stage.join("region").join(format!("r.{x}.{z}.mcr")), bytes)?;
        }
        // Native fm.a rotation: level.dat_new -> level.dat_old <- level.dat.
        fs::write(stage.join("level.dat_new"), &compressed)?;
        let old_path = stage.join("level.dat_old");
        if old_path.exists() {
            fs::remove_file(&old_path)?;
        }
        fs::rename(stage.join("level.dat"), &old_path)?;
        fs::rename(stage.join("level.dat_new"), stage.join("level.dat"))?;
        sync_tree(&stage)?;
        renameat_with(
            &parent,
            stage_name,
            &parent,
            destination_name,
            RenameFlags::NOREPLACE,
        )
        .map_err(|e| PublishError::Io(io::Error::from_raw_os_error(e.raw_os_error())))?;
        parent
            .sync_all()
            .map_err(PublishError::PublishedNotDurable)?;
        Ok(dest)
    }

    /// One bare-layout file pin of a reopen snapshot, in the exact form the
    /// selected-world loader manifest expects (`name<TAB>size<TAB>sha256`).
    #[derive(Clone, Debug, PartialEq, Eq)]
    #[allow(dead_code)]
    pub struct ReopenPin {
        pub name: String,
        pub size: u64,
        pub sha256: String,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    #[allow(dead_code)]
    pub struct ReopenSnapshot {
        pub directory: PathBuf,
        pub pins: Vec<ReopenPin>,
    }

    /// Marker contents of the selected-world snapshot layout
    /// (`world_select::snapshot` / `world_create::snapshot_created_world`).
    #[allow(dead_code)]
    const REOPEN_WORLD_MARKER: &str = "WORLD-LOAD-001 copied inputs\n";
    #[allow(dead_code)]
    const REOPEN_REGION_MARKER: &str = "REGION-001 copied inputs\n";

    #[allow(dead_code)]
    fn read_regular_file(path: &Path) -> Result<Vec<u8>, PublishError> {
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(PublishError::Invalid(
                "published world entry is not a regular file",
            ));
        }
        Ok(fs::read(path)?)
    }

    #[allow(dead_code)]
    fn parse_region_name(name: &str) -> Option<(i32, i32)> {
        let body = name.strip_prefix("r.")?.strip_suffix(".mcr")?;
        let (x, z) = body.split_once('.')?;
        if x.contains('.') || z.contains('.') {
            return None;
        }
        let coords: (i32, i32) = (x.parse().ok()?, z.parse().ok()?);
        (name == format!("r.{}.{}.mcr", coords.0, coords.1)).then_some(coords)
    }

    /// Turn a published native-layout world (`level.dat` + `region/*.mcr`,
    /// plus its `level.dat_old` rotation artifact) into a loader-compatible
    /// reopen snapshot: a new sibling directory named
    /// `<prefix><stamp>` (`world-select-` for a selected world,
    /// `world-create-` for a created one — the prefixes
    /// `WorldOrigin::accepts_snapshot` accepts) holding bare `level.dat`
    /// and `r.*.mcr` files, the two input-copy markers and the
    /// `.preview-source-hashes.tsv` pin manifest the selected-world loader
    /// validates. `level.dat_old` is not copied (the loader rejects
    /// unexpected entries). The published directory is only read; an
    /// existing destination is never overwritten, and a failed preparation
    /// removes the partial snapshot directory it created.
    #[allow(dead_code)]
    pub fn prepare_reopen_snapshot(
        published: &Path,
        parent: &Path,
        prefix: &str,
        stamp: u128,
    ) -> Result<ReopenSnapshot, PublishError> {
        if prefix != "world-select-" && prefix != "world-create-" {
            return Err(PublishError::Invalid("unsupported reopen snapshot prefix"));
        }
        if !parent.is_dir() {
            return Err(PublishError::Invalid(
                "reopen snapshot parent is not a directory",
            ));
        }
        let destination = parent.join(format!("{prefix}{stamp}"));
        if destination.exists() {
            return Err(PublishError::Invalid(
                "reopen snapshot destination already exists",
            ));
        }
        let result = prepare_reopen_snapshot_inner(published, &destination);
        if result.is_err() {
            let _ = fs::remove_dir_all(&destination);
        }
        result
    }

    #[allow(dead_code)]
    fn prepare_reopen_snapshot_inner(
        published: &Path,
        destination: &Path,
    ) -> Result<ReopenSnapshot, PublishError> {
        let level = read_regular_file(&published.join("level.dat"))?;
        let region_dir = published.join("region");
        if !region_dir.is_dir() {
            return Err(PublishError::Invalid(
                "published world has no region directory",
            ));
        }
        let mut region_names: Vec<String> = Vec::new();
        for entry in fs::read_dir(&region_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if parse_region_name(&name).is_some() {
                let path = entry.path();
                let metadata = fs::symlink_metadata(&path)?;
                if metadata.file_type().is_symlink() || !metadata.is_file() {
                    return Err(PublishError::Invalid(
                        "published region entry is not a regular file",
                    ));
                }
                region_names.push(name);
            }
        }
        region_names.sort();
        if region_names.is_empty() {
            return Err(PublishError::Invalid("published world has no region files"));
        }
        fs::create_dir(destination)?;
        let mut pins = vec![ReopenPin {
            name: "level.dat".to_owned(),
            size: level.len() as u64,
            sha256: beta_core::save::sha256_hex(&level),
        }];
        fs::write(destination.join("level.dat"), &level)?;
        for name in &region_names {
            let bytes = read_regular_file(&region_dir.join(name))?;
            pins.push(ReopenPin {
                name: name.clone(),
                size: bytes.len() as u64,
                sha256: beta_core::save::sha256_hex(&bytes),
            });
            fs::write(destination.join(name), &bytes)?;
        }
        fs::write(destination.join(".world-input-copy"), REOPEN_WORLD_MARKER)?;
        fs::write(destination.join(".region-input-copy"), REOPEN_REGION_MARKER)?;
        let manifest = pins
            .iter()
            .map(|pin| format!("{}\t{}\t{}\n", pin.name, pin.size, pin.sha256))
            .collect::<String>();
        fs::write(destination.join(".preview-source-hashes.tsv"), manifest)?;
        for pin in &pins {
            let bytes = fs::read(destination.join(&pin.name))?;
            if bytes.len() as u64 != pin.size || beta_core::save::sha256_hex(&bytes) != pin.sha256 {
                return Err(PublishError::Invalid("reopen snapshot verification failed"));
            }
        }
        Ok(ReopenSnapshot {
            directory: destination.to_path_buf(),
            pins,
        })
    }

    fn single_name(s: &OsStr) -> bool {
        let mut components = Path::new(s).components();
        matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
    }
    fn sync_tree(path: &Path) -> io::Result<()> {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let metadata = fs::symlink_metadata(entry.path())?;
            if metadata.is_dir() {
                sync_tree(&entry.path())?;
            } else if metadata.is_file() {
                File::open(entry.path())?.sync_all()?;
            } else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "unexpected staging entry",
                ));
            }
        }
        File::open(path)?.sync_all()
    }
}
#[cfg(target_os = "linux")]
pub use linux::*;
