// Read-only Markdown traversal anchored to directory descriptors.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Component, Path, PathBuf};

use rustix::fs::{self, AtFlags, FileType, Mode, OFlags, Stat};
use rustix::io::Errno;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathError {
    Validation,
    FolderUnavailable,
    SourceChanged,
    Storage,
    IndexLimit,
}

#[derive(Clone, Copy)]
struct Limits {
    entries: usize,
    depth: usize,
    notes: usize,
    total_bytes: usize,
}

impl Limits {
    pub(crate) const DEFAULT: Self = Self {
        entries: 25_000,
        depth: 32,
        notes: 1_000,
        total_bytes: 32 * 1024 * 1024,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Identity {
    pub(crate) dev: u64,
    pub(crate) ino: u64,
}

#[derive(PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct Note {
    pub(crate) relative_path: String,
    pub(crate) text: String,
}

#[derive(PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct Scan {
    pub(crate) notes: Vec<Note>,
    /// Visited ignored entries; a pruned directory counts once, not its descendants.
    pub(crate) skipped_count: usize,
}

struct ScanState {
    result: Scan,
    limits: Limits,
    entries: usize,
    bytes: usize,
}

pub(crate) struct Root {
    canonical: PathBuf,
    identity: Identity,
}

const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
const NOTE: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);
const MAX_NOTE_BYTES: usize = 256 * 1024;

impl Root {
    /// Reopen the persisted identity without canonicalizing a possibly replaced path.
    pub(crate) fn restore(canonical: &Path, identity: Identity) -> Result<Self, PathError> {
        let normalized: PathBuf = canonical.components().collect();
        if !canonical.is_absolute()
            || normalized.as_os_str() != canonical.as_os_str()
            || canonical
                .components()
                .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
        {
            return Err(PathError::FolderUnavailable);
        }
        let root = Self {
            canonical: canonical.to_owned(),
            identity,
        };
        root.ensure_available()?;
        Ok(root)
    }

    pub(crate) fn identity(&self) -> Identity {
        self.identity
    }

    /// Authorize cached status/search against the current source directory first.
    pub(crate) fn ensure_available(&self) -> Result<(), PathError> {
        self.reopen().map(|_| ())
    }

    pub(crate) fn bind(selected: &Path) -> Result<Self, PathError> {
        // Remove terminal separators/dots so NOFOLLOW applies to the selected item.
        let selected: PathBuf = selected.components().collect();
        let selected_fd = fs::openat(fs::CWD, &selected, DIRECTORY, Mode::empty())
            .map_err(|_| PathError::FolderUnavailable)?;
        let identity =
            identity(&fs::fstat(&selected_fd).map_err(|_| PathError::FolderUnavailable)?);
        let canonical =
            std::fs::canonicalize(&selected).map_err(|_| PathError::FolderUnavailable)?;
        Self::restore(&canonical, identity)
    }

    pub(crate) fn canonical_path(&self) -> &Path {
        &self.canonical
    }

    fn reopen(&self) -> Result<OwnedFd, PathError> {
        let fd = open_canonical(&self.canonical)?;
        if identity(&fs::fstat(&fd).map_err(|_| PathError::FolderUnavailable)?) != self.identity {
            return Err(PathError::FolderUnavailable);
        }
        Ok(fd)
    }

    /// Collect all eligible notes or fail without exposing a partial scan.
    pub(crate) fn scan(&self) -> Result<Scan, PathError> {
        self.scan_with_limits(Limits::DEFAULT)
    }

    fn scan_with_limits(&self, limits: Limits) -> Result<Scan, PathError> {
        let directory = self.reopen()?;
        let mut state = ScanState {
            result: Scan {
                notes: Vec::new(),
                skipped_count: 0,
            },
            limits,
            entries: 0,
            bytes: 0,
        };
        self.walk(&directory, "", 1, &mut state)?;
        self.reopen()?;
        state
            .result
            .notes
            .sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
        Ok(state.result)
    }

    fn walk(
        &self,
        directory: &OwnedFd,
        relative: &str,
        depth: usize,
        state: &mut ScanState,
    ) -> Result<(), PathError> {
        let entries = fs::Dir::read_from(directory).map_err(|_| PathError::Storage)?;
        for entry in entries {
            let entry = entry.map_err(|_| PathError::Storage)?;
            let raw_name = entry.file_name();
            if raw_name.to_bytes() == b"." || raw_name.to_bytes() == b".." {
                continue;
            }
            if state.entries == state.limits.entries || depth > state.limits.depth {
                return Err(PathError::IndexLimit);
            }
            state.entries += 1;
            let Ok(name) = raw_name.to_str() else {
                state.result.skipped_count += 1;
                continue;
            };
            let stat =
                fs::statat(directory, raw_name, AtFlags::SYMLINK_NOFOLLOW).map_err(source_error)?;
            if identity(&stat).dev != self.identity.dev {
                state.result.skipped_count += 1;
                continue;
            }
            let path = if relative.is_empty() {
                name.to_owned()
            } else {
                format!("{relative}/{name}")
            };
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Directory if !excluded_directory(name) => {
                    let child = open_entry(directory.as_fd(), raw_name, &stat, DIRECTORY)?;
                    self.walk(&child, &path, depth + 1, state)?;
                    verify_entry(directory.as_fd(), raw_name, &stat, child.as_fd())?;
                }
                FileType::RegularFile if is_markdown(name) && stat.st_nlink == 1 => {
                    let file = File::from(open_entry(directory.as_fd(), raw_name, &stat, NOTE)?);
                    let text = read_text(&file, MAX_NOTE_BYTES)?;
                    verify_entry(directory.as_fd(), raw_name, &stat, file.as_fd())?;
                    match text {
                        Some(text) => {
                            state.bytes = state
                                .bytes
                                .checked_add(text.len())
                                .filter(|bytes| *bytes <= state.limits.total_bytes)
                                .ok_or(PathError::IndexLimit)?;
                            if state.result.notes.len() == state.limits.notes {
                                return Err(PathError::IndexLimit);
                            }
                            state.result.notes.push(Note {
                                relative_path: path,
                                text,
                            });
                        }
                        None => state.result.skipped_count += 1,
                    }
                }
                _ => state.result.skipped_count += 1,
            }
        }
        Ok(())
    }

    /// Read a relative index path; content-hash comparison belongs to the index layer.
    pub(crate) fn read(&self, relative: &str) -> Result<String, PathError> {
        validate_relative(relative)?;
        let mut directory = self.reopen()?;
        let mut parents = Vec::new();
        let mut components = relative.split('/').peekable();
        while let Some(component) = components.next() {
            let name = CString::new(component).map_err(|_| PathError::Validation)?;
            let stat = fs::statat(&directory, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW)
                .map_err(source_error)?;
            if identity(&stat).dev != self.identity.dev {
                return Err(PathError::FolderUnavailable);
            }
            let intermediate = components.peek().is_some();
            let expected_type = if intermediate {
                FileType::Directory
            } else {
                FileType::RegularFile
            };
            if FileType::from_raw_mode(stat.st_mode) != expected_type
                || (!intermediate && stat.st_nlink != 1)
            {
                return Err(PathError::SourceChanged);
            }
            let flags = if intermediate { DIRECTORY } else { NOTE };
            let child = open_entry(directory.as_fd(), &name, &stat, flags)?;
            parents.push((directory, name, stat));
            directory = child;
        }
        let file = File::from(directory);
        let text = read_text(&file, MAX_NOTE_BYTES)?.ok_or(PathError::SourceChanged)?;
        for (index, (parent, name, stat)) in parents.iter().enumerate() {
            let child = parents
                .get(index + 1)
                .map_or(file.as_fd(), |next| next.0.as_fd());
            verify_entry(parent.as_fd(), name, stat, child)?;
        }
        self.reopen()?;
        Ok(text)
    }
}

fn open_entry(
    directory: BorrowedFd<'_>,
    name: &CStr,
    before: &Stat,
    flags: OFlags,
) -> Result<OwnedFd, PathError> {
    #[cfg(target_os = "linux")]
    let fd = fs::openat2(
        directory,
        name,
        flags,
        Mode::empty(),
        fs::ResolveFlags::BENEATH | fs::ResolveFlags::NO_SYMLINKS | fs::ResolveFlags::NO_XDEV,
    )
    .map_err(source_error)?;
    #[cfg(not(target_os = "linux"))]
    let fd = fs::openat(directory, name, flags, Mode::empty()).map_err(source_error)?;
    verify_entry(directory, name, before, fd.as_fd())?;
    Ok(fd)
}

fn verify_entry(
    directory: BorrowedFd<'_>,
    name: &CStr,
    before: &Stat,
    fd: BorrowedFd<'_>,
) -> Result<(), PathError> {
    let current = fs::statat(directory, name, AtFlags::SYMLINK_NOFOLLOW).map_err(source_error)?;
    let opened = fs::fstat(fd).map_err(|_| PathError::Storage)?;
    if !same_source(before, &current) || !same_source(before, &opened) {
        return Err(PathError::SourceChanged);
    }
    #[cfg(target_vendor = "apple")]
    {
        let parent_mount = fs::fstatfs(directory).map_err(|_| PathError::FolderUnavailable)?;
        let child_mount = fs::fstatfs(fd).map_err(|_| PathError::FolderUnavailable)?;
        if !same_mount(&parent_mount, &child_mount) {
            return Err(PathError::FolderUnavailable);
        }
    }
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn same_mount(before: &fs::StatFs, after: &fs::StatFs) -> bool {
    before.f_mntonname == after.f_mntonname && before.f_mntfromname == after.f_mntfromname
}

fn same_source(before: &Stat, after: &Stat) -> bool {
    if identity(before) != identity(after) || before.st_mode != after.st_mode {
        return false;
    }
    match FileType::from_raw_mode(before.st_mode) {
        FileType::Directory => after.st_nlink > 0,
        FileType::RegularFile => {
            before.st_nlink == 1
                && after.st_nlink == 1
                && before.st_size == after.st_size
                && before.st_mtime == after.st_mtime
                && before.st_mtime_nsec == after.st_mtime_nsec
                && before.st_ctime == after.st_ctime
                && before.st_ctime_nsec == after.st_ctime_nsec
        }
        _ => false,
    }
}

fn read_text(file: &File, max_bytes: usize) -> Result<Option<String>, PathError> {
    let stat = fs::fstat(file).map_err(|_| PathError::Storage)?;
    if stat.st_size < 0 || stat.st_size as u64 > max_bytes as u64 {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| PathError::Storage)?;
    if bytes.len() > max_bytes {
        return Ok(None);
    }
    Ok(String::from_utf8(bytes).ok())
}

fn source_error(error: Errno) -> PathError {
    match error {
        Errno::NOENT | Errno::NOTDIR | Errno::LOOP => PathError::SourceChanged,
        Errno::XDEV | Errno::NOSYS => PathError::FolderUnavailable,
        _ => PathError::Storage,
    }
}

fn excluded_directory(name: &str) -> bool {
    name.starts_with('.') || name == "node_modules"
}

fn validate_relative(relative: &str) -> Result<(), PathError> {
    let components: Vec<_> = relative
        .split('/')
        .take(Limits::DEFAULT.depth + 1)
        .collect();
    if components.len() > Limits::DEFAULT.depth
        || relative.contains('\0')
        || components
            .iter()
            .any(|part| part.is_empty() || *part == "." || *part == "..")
        || components[..components.len() - 1]
            .iter()
            .any(|part| excluded_directory(part))
        || !is_markdown(components[components.len() - 1])
    {
        return Err(PathError::Validation);
    }
    Ok(())
}

fn is_markdown(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
}

#[allow(clippy::unnecessary_cast)] // POSIX dev_t/ino_t widths differ across Unix targets.
fn identity(stat: &Stat) -> Identity {
    Identity {
        dev: stat.st_dev as u64,
        ino: stat.st_ino as u64,
    }
}

fn open_canonical(path: &Path) -> Result<OwnedFd, PathError> {
    let mut directory = fs::openat(fs::CWD, "/", DIRECTORY, Mode::empty())
        .map_err(|_| PathError::FolderUnavailable)?;
    for component in path.components() {
        if let Component::Normal(name) = component {
            directory = fs::openat(&directory, name, DIRECTORY, Mode::empty())
                .map_err(|_| PathError::FolderUnavailable)?;
        }
    }
    Ok(directory)
}
