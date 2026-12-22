// uq-diag 1.1.2
//! uQ's log lines and crash records for a Rust command-line tool or small daemon, with the
//! standard library alone. The same lines and the same `crash.json` as `uq_diag.rs`, without
//! tracing: vendor this one when the program has no tracing of its own (tracing-subscriber adds
//! about half a megabyte to a binary). Copy it unchanged to `src/uq_problem.rs`; see uQ's
//! `native/uq-diag/README.md`.
//!
//! ```ignore
//! #[rustfmt::skip]
//! #[allow(dead_code)]
//! mod uq_problem;
//!
//! fn main() {
//!     uq_problem::install_panic_hook("crumbs", env!("CARGO_PKG_VERSION"));
//!     uq_problem::warn("crumbs", "[CRUMBS-002] couldn't tidy the history: …");
//! }
//! ```
//!
//! Start every problem with your app's code in brackets and list the codes in
//! `uq/diag/<app>.toml`.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The version of this file; `check-uq-native.sh` compares it with the one a repo pins.
pub const VERSION: &str = "1.1.2";

/// How serious a line is: the syslog priority journald stores for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error = 3,
    Warn = 4,
    Info = 6,
}

/// Whether stderr is the journal stream `JOURNAL_STREAM` names (`device:inode`). A program whose
/// stderr another one reads inherits the variable too, but not the stream: it writes for people.
pub fn journal() -> bool {
    use std::os::unix::fs::MetadataExt;
    let named = std::env::var("JOURNAL_STREAM").unwrap_or_default();
    std::fs::metadata("/proc/self/fd/2").is_ok_and(|m| named == format!("{}:{}", m.dev(), m.ino()))
}

/// The line for `msg`: `<4>crumbs: [CRUMBS-002] …` for the journal, `crumbs: [CRUMBS-002] …` for
/// a person. Later lines are indented, so one problem stays one journal entry's worth of text.
pub fn line(level: Level, program: &str, msg: &str, journal: bool) -> String {
    let head = if journal {
        format!("<{}>", level as u8)
    } else {
        String::new()
    };
    let sep = if journal {
        format!("\n{head}  ")
    } else {
        "\n  ".to_string()
    };
    format!("{head}{program}: {}", msg.trim_end().replace('\n', &sep))
}

/// Write a problem to stderr. Never panics: a closed stderr drops the line.
pub fn problem(level: Level, program: &str, msg: &str) {
    let _ = writeln!(
        std::io::stderr().lock(),
        "{}",
        line(level, program, msg, journal())
    );
}

/// [`problem`] at `error`: something asked for didn't happen.
pub fn error(program: &str, msg: &str) {
    problem(Level::Error, program, msg);
}

/// [`problem`] at `warn`: the program carried on, but it may need a look.
pub fn warn(program: &str, msg: &str) {
    problem(Level::Warn, program, msg);
}

/// `$XDG_STATE_HOME/uq/crashes` (only an absolute `XDG_STATE_HOME` counts), else
/// `~/.local/state/uq/crashes`.
pub fn crash_dir() -> PathBuf {
    crash_dir_from(&|k| std::env::var(k).ok())
}

/// [`crash_dir`] from an environment lookup.
pub fn crash_dir_from(get: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    let state = get("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(get("HOME").unwrap_or_else(|| "/tmp".into())).join(".local/state")
        });
    state.join("uq/crashes")
}

/// Whether the program has a home folder to keep records in. systemd gives a system service that
/// runs as root none, and its private /tmp is gone when it stops: such a crash goes to the log whole.
fn has_home(get: &dyn Fn(&str) -> Option<String>) -> bool {
    ["XDG_STATE_HOME", "HOME"]
        .iter()
        .any(|k| get(k).is_some_and(|v| Path::new(&v).is_absolute()))
}

/// What a panic leaves behind, as `crash.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrashRecord {
    pub program: String,
    pub version: String,
    /// Seconds since the epoch.
    pub time: u64,
    pub pid: u32,
    pub thread: String,
    pub message: String,
    /// `file:line`.
    pub location: String,
    pub backtrace: String,
}

fn quoted(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

impl CrashRecord {
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"program\": {},\n  \"version\": {},\n  \"time\": {},\n  \"pid\": {},\n  \
             \"thread\": {},\n  \"message\": {},\n  \"location\": {},\n  \"backtrace\": {}\n}}\n",
            quoted(&self.program),
            quoted(&self.version),
            self.time,
            self.pid,
            quoted(&self.thread),
            quoted(&self.message),
            quoted(&self.location),
            quoted(&self.backtrace),
        )
    }
}

/// Write `rec` as `<dir>/<program>-<time>-<pid>/crash.json` (through a temporary file, so uQ
/// never reads half of one); the folder's path.
pub fn save_crash(dir: &Path, rec: &CrashRecord) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let folder = dir.join(format!("{}-{}-{}", rec.program, rec.time, rec.pid));
    // Only for their owner: a message or a path may say more than others should read.
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    let tmp = folder.join(".crash.json.tmp");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(rec.to_json().as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, folder.join("crash.json"))?;
    Ok(folder)
}

/// On a panic: save a [`CrashRecord`] and log it as `[CRASH-004]` (uQ's code for "a program
/// stopped on an internal error"), then run the default hook, which prints the message as
/// before. Installed once per process; call it first thing in `main`.
pub fn install_panic_hook(program: &'static str, version: &'static str) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
                s.to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "(no message)".to_string()
            };
            let rec = CrashRecord {
                program: program.to_string(),
                version: version.to_string(),
                time: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
                pid: std::process::id(),
                thread: std::thread::current().name().unwrap_or("?").to_string(),
                message,
                location: info
                    .location()
                    .map(|l| format!("{}:{}", l.file(), l.line()))
                    .unwrap_or_default(),
                backtrace: std::backtrace::Backtrace::force_capture().to_string(),
            };
            if !has_home(&|k| std::env::var(k).ok()) {
                error(
                    program,
                    &format!(
                        "[CRASH-004] {program} stopped on an internal error at {}: {}\n{}",
                        rec.location, rec.message, rec.backtrace
                    ),
                );
                return default(info);
            }
            let said = match save_crash(&crash_dir(), &rec) {
                Ok(p) => format!(
                    "[CRASH-004] {program} stopped on an internal error at {}: {}; report in {}",
                    rec.location,
                    rec.message,
                    p.display()
                ),
                Err(e) => format!(
                    "[CRASH-005] {program} stopped on an internal error ({}); its crash record couldn't be saved: {e}",
                    rec.message
                ),
            };
            error(program, &said);
            default(info);
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_follow_the_output() {
        assert_eq!(
            line(Level::Warn, "crumbs", "[CRUMBS-002] a\nb\n", true),
            "<4>crumbs: [CRUMBS-002] a\n<4>  b"
        );
        assert_eq!(
            line(Level::Error, "crumbs", "[CRUMBS-001] a\nb", false),
            "crumbs: [CRUMBS-001] a\n  b"
        );
    }

    #[test]
    fn crash_records_are_json_uq_can_read() {
        let get = |k: &str| match k {
            "XDG_STATE_HOME" => Some("relative".to_string()),
            "HOME" => Some("/home/a".to_string()),
            _ => None,
        };
        assert_eq!(
            crash_dir_from(&get),
            PathBuf::from("/home/a/.local/state/uq/crashes")
        );
        let rec = CrashRecord {
            program: "demo".into(),
            version: "1.2.3".into(),
            time: 1_700_000_000,
            pid: 42,
            message: "a \"b\"\\\n\u{1}é".into(),
            ..CrashRecord::default()
        };
        assert!(
            rec.to_json()
                .contains("\"message\": \"a \\\"b\\\"\\\\\\n\\u0001é\"")
        );
        let dir = std::env::temp_dir().join(format!("uq-problem-{}", std::process::id()));
        let folder = save_crash(&dir, &rec).unwrap();
        assert!(folder.ends_with("demo-1700000000-42"));
        let text = std::fs::read_to_string(folder.join("crash.json")).unwrap();
        assert_eq!(text, rec.to_json());
        // Only its owner can read it.
        use std::os::unix::fs::MetadataExt;
        let mode = |p: PathBuf| std::fs::metadata(p).unwrap().mode() & 0o777;
        assert_eq!(
            (mode(folder.clone()), mode(folder.join("crash.json"))),
            (0o700, 0o600)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_root_service_has_no_folder_for_records() {
        assert!(!has_home(&|_| None));
        assert!(has_home(&|k| (k == "HOME").then(|| "/home/a".into())));
    }
}
