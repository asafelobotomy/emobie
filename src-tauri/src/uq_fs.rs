//! uq-fs 1.0.0
//!
//! The small file helpers uQ's Rust programs kept writing again: an all-or-nothing file write,
//! "is this program installed", the per-user XDG folders and percent-decoding. Vendor this file
//! unchanged (see uQ's `native/uq-fs/README.md`) and declare it with `mod uq_fs;`. No
//! dependencies beyond `std`; Unix only; builds on editions 2021 and 2024.
#![allow(dead_code)]

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The version of this file; `check-uq-native.sh` compares it with the one a repo pins.
pub const VERSION: &str = "1.0.0";

// ---- All-or-nothing writes ------------------------------------------------------------------

/// Makes each temp file name in this process unique, so concurrent writers never share one.
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// `EINVAL`: what a filesystem that can't sync a directory answers.
const EINVAL: i32 = 22;

/// A new, empty temp file next to `path`: `.<name>.tmp-<pid>-<n>`, created with `O_EXCL`, so it
/// is always a new regular file of ours, never something (or a symlink) already there.
fn create_temp(path: &Path, mode: u32) -> io::Result<(PathBuf, File)> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no file name", path.display()),
        )
    })?;
    let mut tries = 0;
    loop {
        let n = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut tmp_name = OsString::from(".");
        tmp_name.push(name);
        tmp_name.push(format!(".tmp-{}-{n}", std::process::id()));
        let tmp = path.with_file_name(tmp_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&tmp)
        {
            Ok(file) => return Ok((tmp, file)),
            // Left over from an earlier process with our pid: take the next number.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 100 => tries += 1,
            Err(e) => return Err(e),
        }
    }
}

/// fsync a directory, so a rename in it survives a crash. A filesystem that can't sync a
/// directory says `EINVAL`; that is not a failed write.
fn sync_dir(dir: &Path) -> io::Result<()> {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    match File::open(dir).and_then(|d| d.sync_all()) {
        Err(e) if e.raw_os_error() == Some(EINVAL) => Ok(()),
        r => r,
    }
}

fn replace(path: &Path, bytes: &[u8], create_mode: u32, exact_mode: Option<u32>) -> io::Result<()> {
    let parent = path.parent().unwrap_or(Path::new(""));
    if !parent.as_os_str().is_empty() {
        fs::create_dir_all(parent)?;
    }
    let (tmp, mut file) = create_temp(path, create_mode)?;
    let written = file
        .write_all(bytes)
        .and_then(|()| match exact_mode {
            Some(mode) => file.set_permissions(fs::Permissions::from_mode(mode)),
            None => Ok(()),
        })
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&tmp, path));
    drop(file);
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    sync_dir(parent)
}

/// Write `bytes` to `path` so that a reader, a crash or a power cut sees either the old file or
/// the whole new one: a new temp file in the same folder, synced, renamed over `path`, then the
/// folder synced. Missing parent folders are created, and no temp file is left behind when the
/// write fails.
///
/// A file that is replaced keeps its permission bits; a new file gets the usual ones (`0666`
/// less the umask). When `path` is a symlink the link itself is replaced by a regular file and
/// the file it pointed to is left alone.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs::metadata(path) {
        Ok(meta) => {
            let mode = meta.permissions().mode() & 0o7777;
            replace(path, bytes, 0o600, Some(mode))
        }
        Err(_) => replace(path, bytes, 0o666, None),
    }
}

/// [`write_atomic`], with the file's permission bits set to exactly `mode` (`0o600` for a file
/// only its owner may read, say), whatever the umask and whatever the file had before. The
/// contents are never readable with wider bits than `mode` on the way.
pub fn write_atomic_mode(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    replace(path, bytes, mode & 0o600, Some(mode))
}

// ---- Programs on PATH -----------------------------------------------------------------------

fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// [`find_on_path`] in a given `PATH` value, for tests.
pub fn find_on_path_in(program: &str, path_var: &OsStr) -> Option<PathBuf> {
    if program.is_empty() {
        return None;
    }
    if program.contains('/') {
        let direct = PathBuf::from(program);
        return is_executable(&direct).then_some(direct);
    }
    std::env::split_paths(path_var)
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(program))
        .find(|candidate| is_executable(candidate))
}

/// Where `program` is, the way a shell would find it: the first folder of `$PATH` that holds an
/// executable file of that name. A `program` with a `/` in it is taken as a path and checked
/// itself. Nothing is run.
pub fn find_on_path(program: &str) -> Option<PathBuf> {
    find_on_path_in(program, &std::env::var_os("PATH")?)
}

/// Whether `program` is installed: [`find_on_path`] found it.
pub fn on_path(program: &str) -> bool {
    find_on_path(program).is_some()
}

// ---- XDG folders ----------------------------------------------------------------------------

/// The per-user base folders of the XDG Base Directory specification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    /// `$XDG_CONFIG_HOME`, else `~/.config`.
    Config,
    /// `$XDG_DATA_HOME`, else `~/.local/share`.
    Data,
    /// `$XDG_STATE_HOME`, else `~/.local/state`.
    State,
    /// `$XDG_CACHE_HOME`, else `~/.cache`.
    Cache,
}

impl Base {
    fn var(self) -> &'static str {
        match self {
            Base::Config => "XDG_CONFIG_HOME",
            Base::Data => "XDG_DATA_HOME",
            Base::State => "XDG_STATE_HOME",
            Base::Cache => "XDG_CACHE_HOME",
        }
    }

    fn home_rel(self) -> &'static str {
        match self {
            Base::Config => ".config",
            Base::Data => ".local/share",
            Base::State => ".local/state",
            Base::Cache => ".cache",
        }
    }
}

fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|p| p.is_absolute())
}

/// [`base_dir`] from an environment lookup, for tests.
pub fn base_dir_from(base: Base, get: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    absolute(get(base.var()))
        .or_else(|| absolute(get("HOME")).map(|home| home.join(base.home_rel())))
}

/// A per-user base folder: its variable when that holds an absolute path (the specification
/// says to ignore a relative one), else its place under `$HOME`. `None` only when neither is
/// usable. The folder is not created.
pub fn base_dir(base: Base) -> Option<PathBuf> {
    base_dir_from(base, &|key| std::env::var_os(key))
}

/// `$XDG_CONFIG_HOME`, else `~/.config`.
pub fn config_home() -> Option<PathBuf> {
    base_dir(Base::Config)
}

/// `$XDG_DATA_HOME`, else `~/.local/share`.
pub fn data_home() -> Option<PathBuf> {
    base_dir(Base::Data)
}

/// `$XDG_STATE_HOME`, else `~/.local/state`.
pub fn state_home() -> Option<PathBuf> {
    base_dir(Base::State)
}

/// `$XDG_CACHE_HOME`, else `~/.cache`.
pub fn cache_home() -> Option<PathBuf> {
    base_dir(Base::Cache)
}

/// [`runtime_dir`] from an environment lookup, for tests.
pub fn runtime_dir_from(get: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    absolute(get("XDG_RUNTIME_DIR"))
}

/// `$XDG_RUNTIME_DIR` (`/run/user/<uid>`), when it is set to an absolute path. There is no
/// fallback: the specification gives none, and a guessed folder would not be private.
pub fn runtime_dir() -> Option<PathBuf> {
    runtime_dir_from(&|key| std::env::var_os(key))
}

/// [`data_dirs`] from an environment lookup, for tests.
pub fn data_dirs_from(get: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let listed: Vec<PathBuf> = get("XDG_DATA_DIRS")
        .map(|value| {
            std::env::split_paths(&value)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default();
    let system = if listed.is_empty() {
        vec![
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ]
    } else {
        listed
    };
    let mut dirs: Vec<PathBuf> = base_dir_from(Base::Data, get).into_iter().collect();
    for dir in system {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Every folder data files are looked up in, most important first: [`data_home`], then
/// `$XDG_DATA_DIRS` (`/usr/local/share` and `/usr/share` when unset or empty). Relative entries
/// are ignored and a folder is listed once.
pub fn data_dirs() -> Vec<PathBuf> {
    data_dirs_from(&|key| std::env::var_os(key))
}

// ---- Percent-decoding -----------------------------------------------------------------------

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Decode `%XX` escapes (RFC 3986) to the bytes they stand for. A `%` that is not followed by
/// two hex digits is kept as it is, and `+` stays a plus (this is not form decoding).
pub fn percent_decode(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let escape = if text[i] == b'%' && i + 2 < text.len() {
            hex(text[i + 1]).zip(hex(text[i + 2]))
        } else {
            None
        };
        match escape {
            Some((high, low)) => {
                out.push(high << 4 | low);
                i += 3;
            }
            None => {
                out.push(text[i]);
                i += 1;
            }
        }
    }
    out
}

/// [`percent_decode`] for text: the decoded bytes as UTF-8, with anything that is not valid
/// UTF-8 replaced by U+FFFD.
pub fn percent_decode_str(text: &str) -> String {
    String::from_utf8_lossy(&percent_decode(text.as_bytes())).into_owned()
}
