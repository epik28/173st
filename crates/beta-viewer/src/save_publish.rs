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
