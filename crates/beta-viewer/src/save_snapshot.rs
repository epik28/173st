//! Explicit, immutable copies of world trees into caller-selected staging.
//!
//! This module is not called by the game loop. It writes to a new staging
//! directory and requires the source and destination parents to remain stable.
//! On Unix, traversal and creation use held directory
//! descriptors and uses `O_NOFOLLOW`; Windows currently reports Unsupported.
//! Selected parent paths are resolved once with `canonicalize` so platform
//! aliases such as macOS `/tmp` work; the final source/destination leaf is not
//! followed, and every component of the resolved path is then opened with
//! `O_NOFOLLOW` relative to a held descriptor. Callers should keep these parent
//! directories stable while the operation runs.
//! Directory-identity checks reject a staging parent that aliases a source
//! directory, including a direct bind-mounted alias. The filesystem is not
//! locked as a whole: hashes detect ordinary concurrent edits but cannot
//! provide a point-in-time snapshot against reverted edits or hostile mount
//! table changes.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
mod unix_impl {
    use super::*;
    use rustix::fd::OwnedFd;
    use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, fstat, mkdirat, openat, statat};
    use sha2::{Digest, Sha256};
    use std::collections::HashSet;
    use std::ffi::{CString, OsStr};
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Component, PathBuf};

    const MAX_TOTAL_BYTES: u64 = 16 * 1024 * 1024 * 1024;
    const MAX_ENTRIES: usize = 1_000_000;
    const MAX_DEPTH: usize = 256;
    const DIR_FLAGS: OFlags = OFlags::RDONLY
        .union(OFlags::DIRECTORY)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);
    const READ_FLAGS: OFlags = OFlags::RDONLY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::NONBLOCK)
        .union(OFlags::CLOEXEC);

    #[derive(Clone, Debug, Eq, PartialEq)]
    enum TreeEntry {
        Directory(PathBuf),
        File(SnapshotFile),
    }

    type DirectoryIdentities = HashSet<(u64, u64)>;
    type ScannedTree = (Vec<TreeEntry>, DirectoryIdentities);

    pub(super) fn copy_world_snapshot(
        source: &Path,
        destination: &Path,
    ) -> Result<SnapshotManifest, SnapshotError> {
        let source_requested = absolute_normalized(source)?;
        let source_path = canonical_parent_and_leaf(&source_requested)?;
        let destination_requested = absolute_normalized(destination)?;
        let destination_path = canonical_parent_and_leaf(&destination_requested)?;
        let destination_name = destination_path
            .file_name()
            .filter(|name| *name != OsStr::new("."))
            .ok_or(SnapshotError::InvalidPath(
                "destination must name a new directory",
            ))?;
        let source_parent = &source_path;
        let destination_parent = destination_path.parent().ok_or(SnapshotError::InvalidPath(
            "destination needs an existing parent",
        ))?;
        if destination_path.starts_with(source_parent)
            || source_parent.starts_with(&destination_path)
        {
            return Err(SnapshotError::InvalidPath("source and destination overlap"));
        }

        let source_fd = open_absolute_directory(&source_path)?;
        let parent_fd = open_absolute_directory(destination_parent)?;
        let (before, source_directories) = scan_tree(&source_fd)?;
        let parent_stat = fstat(&parent_fd)?;
        if source_directories.contains(&(parent_stat.st_dev as u64, parent_stat.st_ino as u64)) {
            return Err(SnapshotError::InvalidPath(
                "destination parent aliases a source-world directory",
            ));
        }

        match mkdirat(&parent_fd, destination_name, Mode::from_raw_mode(0o700)) {
            Ok(()) => {}
            Err(error) if error == rustix::io::Errno::EXIST => {
                return Err(SnapshotError::DestinationExists(destination_path));
            }
            Err(error) => return Err(error.into()),
        }
        let destination_fd = openat(&parent_fd, destination_name, DIR_FLAGS, Mode::empty())?;
        // On failure, retain the partial staging tree for explicit
        // inspection/recovery. Path-based recursive cleanup could race an
        // external replacement of the destination.
        copy_and_verify(&source_fd, &destination_fd, &before)
    }

    fn canonical_parent_and_leaf(path: &Path) -> Result<PathBuf, SnapshotError> {
        if path == Path::new("/") {
            return Ok(path.to_path_buf());
        }
        let leaf = path
            .file_name()
            .ok_or(SnapshotError::InvalidPath("path must name a directory"))?;
        let parent = path
            .parent()
            .ok_or(SnapshotError::InvalidPath("path needs a parent"))?;
        Ok(std::fs::canonicalize(parent)?.join(leaf))
    }

    fn absolute_normalized(path: &Path) -> Result<PathBuf, SnapshotError> {
        let joined = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()?.join(path)
        };
        let mut normalized = PathBuf::from("/");
        for component in joined.components() {
            match component {
                Component::RootDir | Component::CurDir => {}
                Component::Normal(part) => normalized.push(part),
                Component::ParentDir => {
                    return Err(SnapshotError::InvalidPath(
                        "parent-directory components are not accepted",
                    ));
                }
                Component::Prefix(_) => {
                    return Err(SnapshotError::InvalidPath("unsupported path prefix"));
                }
            }
        }
        Ok(normalized)
    }

    fn open_absolute_directory(path: &Path) -> Result<OwnedFd, SnapshotError> {
        let mut current = openat(rustix::fs::CWD, "/", DIR_FLAGS, Mode::empty())?;
        for component in path.components() {
            let Component::Normal(name) = component else {
                continue;
            };
            current = openat(&current, name, DIR_FLAGS, Mode::empty())?;
        }
        if FileType::from_raw_mode(fstat(&current)?.st_mode) != FileType::Directory {
            return Err(SnapshotError::InvalidPath("path is not a directory"));
        }
        Ok(current)
    }

    fn scan_tree(root: &OwnedFd) -> Result<ScannedTree, SnapshotError> {
        let mut entries = Vec::new();
        let mut directories = HashSet::new();
        let root_stat = fstat(root)?;
        directories.insert((root_stat.st_dev as u64, root_stat.st_ino as u64));
        let mut total = 0_u64;
        scan_directory(
            root,
            Path::new(""),
            0,
            &mut total,
            &mut entries,
            &mut directories,
        )?;
        entries.sort_by(|left, right| entry_path(left).cmp(entry_path(right)));
        Ok((entries, directories))
    }

    fn scan_directory(
        directory: &OwnedFd,
        relative: &Path,
        depth: usize,
        total: &mut u64,
        entries: &mut Vec<TreeEntry>,
        directories: &mut HashSet<(u64, u64)>,
    ) -> Result<(), SnapshotError> {
        if depth > MAX_DEPTH {
            return Err(SnapshotError::LimitExceeded("directory nesting limit"));
        }
        let mut listing = Dir::read_from(directory)?;
        while let Some(item) = listing.read() {
            let item = item?;
            let name = item.file_name();
            if name.to_bytes() == b"." || name.to_bytes() == b".." {
                continue;
            }
            let name_path = PathBuf::from(OsStr::from_bytes(name.to_bytes()));
            let path = relative.join(&name_path);
            if entries.len() >= MAX_ENTRIES {
                return Err(SnapshotError::LimitExceeded("entry count limit"));
            }

            let metadata = statat(directory, name, AtFlags::SYMLINK_NOFOLLOW)?;
            match FileType::from_raw_mode(metadata.st_mode) {
                FileType::Symlink => return Err(SnapshotError::UnsafeEntry(path)),
                FileType::Directory => {
                    let child = openat(directory, name, DIR_FLAGS, Mode::empty())?;
                    if FileType::from_raw_mode(fstat(&child)?.st_mode) != FileType::Directory {
                        return Err(SnapshotError::UnsafeEntry(path));
                    }
                    let stat = fstat(&child)?;
                    directories.insert((stat.st_dev as u64, stat.st_ino as u64));
                    entries.push(TreeEntry::Directory(path.clone()));
                    scan_directory(&child, &path, depth + 1, total, entries, directories)?;
                }
                FileType::RegularFile => {
                    if relative.as_os_str().is_empty() && name.to_bytes() == b"session.lock" {
                        continue;
                    }
                    let file = openat(directory, name, READ_FLAGS, Mode::empty())?;
                    let stat = fstat(&file)?;
                    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
                        return Err(SnapshotError::UnsafeEntry(path));
                    }
                    let (size, sha256) = hash_fd(file)?;
                    *total = total
                        .checked_add(size)
                        .filter(|size| *size <= MAX_TOTAL_BYTES)
                        .ok_or(SnapshotError::LimitExceeded("world byte limit"))?;
                    entries.push(TreeEntry::File(SnapshotFile {
                        relative_path: path,
                        size,
                        sha256,
                    }));
                }
                _ => return Err(SnapshotError::UnsafeEntry(path)),
            }
        }
        Ok(())
    }

    fn hash_fd(fd: OwnedFd) -> Result<(u64, String), SnapshotError> {
        let mut file = File::from(fd);
        let mut hasher = Sha256::new();
        let mut size = 0_u64;
        let mut buffer = [0_u8; 32 * 1024];
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            size = size
                .checked_add(count as u64)
                .filter(|size| *size <= MAX_TOTAL_BYTES)
                .ok_or(SnapshotError::LimitExceeded("file byte limit"))?;
            hasher.update(&buffer[..count]);
        }
        Ok((size, format!("{:x}", hasher.finalize())))
    }

    fn copy_and_verify(
        source: &OwnedFd,
        destination: &OwnedFd,
        before: &[TreeEntry],
    ) -> Result<SnapshotManifest, SnapshotError> {
        for entry in before {
            match entry {
                TreeEntry::Directory(relative) => {
                    let (parent, leaf) = open_relative_parent(destination, relative)?;
                    mkdirat(&parent, &leaf, Mode::from_raw_mode(0o700))?;
                    let dir = openat(&parent, leaf, DIR_FLAGS, Mode::empty())?;
                    if FileType::from_raw_mode(fstat(&dir)?.st_mode) != FileType::Directory {
                        return Err(SnapshotError::UnsafeEntry(relative.clone()));
                    }
                }
                TreeEntry::File(expected) => {
                    let (source_parent, source_leaf) =
                        open_relative_parent(source, &expected.relative_path)?;
                    let source_file =
                        openat(&source_parent, source_leaf, READ_FLAGS, Mode::empty())?;
                    if FileType::from_raw_mode(fstat(&source_file)?.st_mode)
                        != FileType::RegularFile
                    {
                        return Err(SnapshotError::UnsafeEntry(expected.relative_path.clone()));
                    }

                    let (destination_parent, destination_leaf) =
                        open_relative_parent(destination, &expected.relative_path)?;
                    let destination_file = openat(
                        &destination_parent,
                        destination_leaf,
                        OFlags::WRONLY
                            .union(OFlags::CREATE)
                            .union(OFlags::EXCL)
                            .union(OFlags::NOFOLLOW)
                            .union(OFlags::CLOEXEC),
                        Mode::from_raw_mode(0o600),
                    )?;
                    let (size, sha256) = copy_hash(source_file, destination_file)?;
                    if size != expected.size || sha256 != expected.sha256 {
                        return Err(SnapshotError::SourceChanged(expected.relative_path.clone()));
                    }
                }
            }
        }

        let (after_source, _) = scan_tree(source)?;
        if after_source != before {
            return Err(SnapshotError::SourceChanged(PathBuf::from("<source tree>")));
        }
        let (copied, _) = scan_tree(destination)?;
        let expected_files = before
            .iter()
            .filter_map(|entry| match entry {
                TreeEntry::File(file) => Some(file.clone()),
                TreeEntry::Directory(_) => None,
            })
            .collect::<Vec<_>>();
        let copied_files = copied
            .iter()
            .filter_map(|entry| match entry {
                TreeEntry::File(file) => Some(file.clone()),
                TreeEntry::Directory(_) => None,
            })
            .collect::<Vec<_>>();
        if copied != before || copied_files != expected_files {
            return Err(SnapshotError::SourceChanged(PathBuf::from(
                "<destination verification>",
            )));
        }
        Ok(SnapshotManifest {
            files: copied_files,
        })
    }

    fn copy_hash(source: OwnedFd, destination: OwnedFd) -> Result<(u64, String), SnapshotError> {
        let mut reader = File::from(source);
        let mut writer = File::from(destination);
        let mut hasher = Sha256::new();
        let mut size = 0_u64;
        let mut buffer = [0_u8; 32 * 1024];
        loop {
            let count = reader.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            size = size
                .checked_add(count as u64)
                .filter(|size| *size <= MAX_TOTAL_BYTES)
                .ok_or(SnapshotError::LimitExceeded("file byte limit"))?;
            writer.write_all(&buffer[..count])?;
            hasher.update(&buffer[..count]);
        }
        writer.flush()?;
        Ok((size, format!("{:x}", hasher.finalize())))
    }

    fn open_relative_parent(
        root: &OwnedFd,
        relative: &Path,
    ) -> Result<(OwnedFd, CString), SnapshotError> {
        let components = relative
            .components()
            .map(|component| match component {
                Component::Normal(name) => Ok(name),
                _ => Err(SnapshotError::InvalidPath(
                    "world entries must be relative normal paths",
                )),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (leaf, parents) = components
            .split_last()
            .ok_or(SnapshotError::InvalidPath("empty relative entry path"))?;
        let mut parent = openat(root, ".", DIR_FLAGS, Mode::empty())?;
        for component in parents {
            parent = openat(&parent, *component, DIR_FLAGS, Mode::empty())?;
            if FileType::from_raw_mode(fstat(&parent)?.st_mode) != FileType::Directory {
                return Err(SnapshotError::UnsafeEntry(relative.to_path_buf()));
            }
        }
        let leaf = CString::new(leaf.as_bytes())
            .map_err(|_| SnapshotError::InvalidPath("entry name contains NUL"))?;
        Ok((parent, leaf))
    }

    fn entry_path(entry: &TreeEntry) -> &Path {
        match entry {
            TreeEntry::Directory(path) => path,
            TreeEntry::File(file) => &file.relative_path,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SnapshotFile {
    pub relative_path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SnapshotManifest {
    pub files: Vec<SnapshotFile>,
}

#[derive(Debug)]
pub enum SnapshotError {
    Io(io::Error),
    InvalidPath(&'static str),
    DestinationExists(PathBuf),
    UnsafeEntry(PathBuf),
    SourceChanged(PathBuf),
    LimitExceeded(&'static str),
    Unsupported,
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "snapshot I/O failed: {error}"),
            Self::InvalidPath(reason) => write!(f, "invalid snapshot path: {reason}"),
            Self::DestinationExists(path) => {
                write!(f, "snapshot destination already exists: {}", path.display())
            }
            Self::UnsafeEntry(path) => write!(f, "unsafe world entry: {}", path.display()),
            Self::SourceChanged(path) => {
                write!(f, "world changed during snapshot: {}", path.display())
            }
            Self::LimitExceeded(reason) => write!(f, "snapshot limit exceeded: {reason}"),
            Self::Unsupported => write!(f, "safe world snapshots are unsupported on this platform"),
        }
    }
}

impl std::error::Error for SnapshotError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for SnapshotError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[cfg(unix)]
impl From<rustix::io::Errno> for SnapshotError {
    fn from(error: rustix::io::Errno) -> Self {
        Self::Io(error.into())
    }
}

/// Copies a world to a new direct child of an existing staging directory.
///
/// Unix traversal is fd-relative and rejects symlinks in the world tree, a
/// symlink source leaf, and special files. Parent path symlinks are resolved
/// before opening directories. The destination is never overwritten. The root `session.lock` file is omitted;
/// other regular files and directories are copied. Source hashes are checked before,
/// during, and after copying; destination hashes and tree shape are verified
/// before a manifest is returned. Lexical overlap and source-directory identity
/// are checked; bind-mounted ancestry that does not share a source directory
/// inode and concurrent mount-table changes are outside the guarantee. A
/// point-in-time atomic snapshot is not provided. Failed copies may leave a
/// partial staging tree for the caller to inspect or remove.
#[cfg(unix)]
pub fn copy_world_snapshot(
    source: &Path,
    destination: &Path,
) -> Result<SnapshotManifest, SnapshotError> {
    unix_impl::copy_world_snapshot(source, destination)
}

#[cfg(not(unix))]
pub fn copy_world_snapshot(
    _source: &Path,
    _destination: &Path,
) -> Result<SnapshotManifest, SnapshotError> {
    Err(SnapshotError::Unsupported)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "beta-viewer-save-snapshot-{}-{id}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn copies_complete_tree_verifies_hashes_and_omits_session_lock() {
        let temp = TempDir::new();
        let source = temp.path().join("world");
        let destination = temp.path().join("stage").join("copy");
        let stage = destination.parent().unwrap();
        fs::create_dir(&source).unwrap();
        fs::create_dir(source.join("region")).unwrap();
        fs::create_dir(source.join("playerdata")).unwrap();
        fs::create_dir(stage).unwrap();
        fs::write(source.join("level.dat"), b"level bytes").unwrap();
        fs::write(source.join("region/r.0.0.mca"), b"region bytes").unwrap();
        fs::write(source.join("playerdata/player.dat"), b"player bytes").unwrap();
        fs::write(source.join("session.lock"), b"volatile root lock").unwrap();
        fs::write(
            source.join("playerdata/session.lock"),
            b"volatile nested lock",
        )
        .unwrap();

        let manifest = copy_world_snapshot(&source, &destination).unwrap();

        assert_eq!(
            fs::read(destination.join("level.dat")).unwrap(),
            b"level bytes"
        );
        assert_eq!(
            fs::read(destination.join("region/r.0.0.mca")).unwrap(),
            b"region bytes"
        );
        assert_eq!(
            fs::read(destination.join("playerdata/player.dat")).unwrap(),
            b"player bytes"
        );
        assert!(!destination.join("session.lock").exists());
        assert_eq!(
            fs::read(destination.join("playerdata/session.lock")).unwrap(),
            b"volatile nested lock"
        );
        assert!(source.join("session.lock").exists());
        assert_eq!(manifest.files.len(), 4);
        let expected = [
            ("level.dat", b"level bytes".as_slice()),
            ("playerdata/player.dat", b"player bytes".as_slice()),
            (
                "playerdata/session.lock",
                b"volatile nested lock".as_slice(),
            ),
            ("region/r.0.0.mca", b"region bytes".as_slice()),
        ]
        .into_iter()
        .map(|(path, bytes)| SnapshotFile {
            relative_path: PathBuf::from(path),
            size: bytes.len() as u64,
            sha256: format!("{:x}", Sha256::digest(bytes)),
        })
        .collect::<Vec<_>>();
        assert_eq!(manifest.files, expected);
        assert_eq!(fs::read(source.join("level.dat")).unwrap(), b"level bytes");
    }

    #[test]
    fn refuses_existing_destination_and_preserves_its_contents() {
        let temp = TempDir::new();
        let source = temp.path().join("world");
        let destination = temp.path().join("stage").join("existing");
        fs::create_dir(&source).unwrap();
        fs::create_dir(destination.parent().unwrap()).unwrap();
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("keep"), b"keep me").unwrap();

        assert!(matches!(
            copy_world_snapshot(&source, &destination),
            Err(SnapshotError::DestinationExists(_))
        ));
        assert_eq!(fs::read(destination.join("keep")).unwrap(), b"keep me");
    }

    #[test]
    fn refuses_both_path_overlap_directions() {
        let temp = TempDir::new();
        let source = temp.path().join("world");
        fs::create_dir(&source).unwrap();
        let stage = temp.path().join("stage");
        fs::create_dir(&stage).unwrap();

        assert!(matches!(
            copy_world_snapshot(&source, &source.join("nested-copy")),
            Err(SnapshotError::InvalidPath(_))
        ));
        assert!(matches!(
            copy_world_snapshot(&source.join("nested"), &source),
            Err(SnapshotError::InvalidPath(_))
        ));
        assert!(!source.join("nested-copy").exists());
    }

    #[test]
    fn rejects_parent_components_instead_of_normalizing_through_symlinks() {
        let temp = TempDir::new();
        let source = temp.path().join("world");
        let stage = temp.path().join("stage");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&stage).unwrap();

        assert!(matches!(
            copy_world_snapshot(&source.join(".."), &stage.join("copy")),
            Err(SnapshotError::InvalidPath(_))
        ));
        assert!(matches!(
            copy_world_snapshot(&source, &stage.join("..").join("copy")),
            Err(SnapshotError::InvalidPath(_))
        ));
        assert!(!temp.path().join("copy").exists());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_source_and_nested_symlinks_without_copying_through_them() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new();
        let real = temp.path().join("real-world");
        let linked_root = temp.path().join("linked-world");
        let destination = temp.path().join("stage").join("copy");
        fs::create_dir(&real).unwrap();
        fs::create_dir(destination.parent().unwrap()).unwrap();
        fs::write(real.join("outside.dat"), b"must remain external").unwrap();
        symlink(&real, &linked_root).unwrap();

        assert!(matches!(
            copy_world_snapshot(&linked_root, &destination),
            Err(SnapshotError::Io(_)) | Err(SnapshotError::UnsafeEntry(_))
        ));
        assert!(!destination.exists());

        let source = temp.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("safe.dat"), b"safe").unwrap();
        symlink(real.join("outside.dat"), source.join("linked.dat")).unwrap();
        assert!(matches!(
            copy_world_snapshot(&source, &destination),
            Err(SnapshotError::UnsafeEntry(_))
        ));
        assert!(!destination.exists());
        assert_eq!(
            fs::read(real.join("outside.dat")).unwrap(),
            b"must remain external"
        );
    }

    #[test]
    fn resolves_selected_symlinked_ancestors_but_opens_final_leaves_nofollow() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new();
        let source_parent = temp.path().join("source-parent");
        let source_alias = temp.path().join("source-alias");
        let stage_parent = temp.path().join("stage-parent");
        let stage_alias = temp.path().join("stage-alias");
        fs::create_dir(&source_parent).unwrap();
        fs::create_dir(source_parent.join("world")).unwrap();
        fs::write(source_parent.join("world/level.dat"), b"level").unwrap();
        fs::create_dir(&stage_parent).unwrap();
        symlink(&source_parent, &source_alias).unwrap();
        symlink(&stage_parent, &stage_alias).unwrap();

        let manifest =
            copy_world_snapshot(&source_alias.join("world"), &stage_alias.join("copy")).unwrap();

        assert_eq!(
            fs::read(stage_parent.join("copy/level.dat")).unwrap(),
            b"level"
        );
        assert_eq!(manifest.files.len(), 1);
    }

    #[test]
    fn rejects_fifo_entries_without_blocking() {
        use rustix::fs::{Mode, mkfifoat};

        let temp = TempDir::new();
        let source = temp.path().join("world");
        let destination = temp.path().join("stage").join("copy");
        fs::create_dir(&source).unwrap();
        fs::create_dir(destination.parent().unwrap()).unwrap();
        mkfifoat(
            rustix::fs::CWD,
            source.join("pipe"),
            Mode::from_raw_mode(0o600),
        )
        .unwrap();

        assert!(matches!(
            copy_world_snapshot(&source, &destination),
            Err(SnapshotError::UnsafeEntry(_))
        ));
        assert!(!destination.exists());
    }
}
