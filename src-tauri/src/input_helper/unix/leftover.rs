//! Retire a helper left behind by the old in-app installer.
//!
//! Before 0.11.4, Grant could copy `emobie-inputd` into `~/.local/bin` and write
//! a user unit in `~/.config/systemd/user` that runs it. That unit shadows the
//! one the package installs in `/usr/lib/systemd/user`, so every package update
//! left the old helper running: the version check restarted it, but the restart
//! ran the same old copy again. When the package's helper exists, the user unit
//! and the copies it pointed at are removed so systemd falls back to the
//! package's unit.

use std::fs;
use std::path::{Path, PathBuf};

const PACKAGED_HELPER: &str = "/usr/bin/emobie-inputd";
const UNIT_NAME: &str = "emobie-inputd.service";

/// What `retire` found and removed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Retired {
    pub unit: PathBuf,
    pub removed: Vec<PathBuf>,
}

/// `ExecStart=` of a unit file, without systemd's `-`/`@`/`!`/`+`/`:` prefixes.
fn exec_start(unit: &str) -> Option<String> {
    unit.lines().find_map(|line| {
        let value = line.trim().strip_prefix("ExecStart=")?;
        let value = value.trim_start_matches(['-', '@', '!', '+', ':']);
        value.split_whitespace().next().map(str::to_string)
    })
}

/// A user unit shadows the package's when it runs anything other than the
/// packaged helper.
fn shadows_package(unit: &str) -> bool {
    exec_start(unit).is_some_and(|exe| exe != PACKAGED_HELPER)
}

/// Copies the old installer put in place, by their paths under `home`.
fn old_copies(home: &Path, exe: Option<&str>) -> Vec<PathBuf> {
    let mut paths = vec![
        home.join(".local/share/emobie/emobie-inputd"),
        home.join(".local/share/emobie/bootstrap-inputd-host.sh"),
    ];
    // Only the helper the unit ran, and only when it is in the user's own
    // bin folder: never a path the unit happened to name elsewhere.
    if let Some(exe) = exe.map(PathBuf::from) {
        if exe.parent() == Some(&home.join(".local/bin"))
            && exe.file_name().is_some_and(|n| n == "emobie-inputd")
        {
            paths.push(exe);
        }
    }
    paths
}

/// Remove the shadowing unit (and its enable link) and the old copies.
/// `None` when there is nothing to retire.
pub fn retire_in(home: &Path, config: &Path, packaged: &Path) -> Option<Retired> {
    if !packaged.is_file() {
        return None;
    }
    let unit_dir = config.join("systemd/user");
    let unit = unit_dir.join(UNIT_NAME);
    let text = fs::read_to_string(&unit).ok()?;
    if !shadows_package(&text) {
        return None;
    }
    let mut removed = Vec::new();
    let wants = unit_dir.join("graphical-session.target.wants").join(UNIT_NAME);
    if fs::symlink_metadata(&wants).is_ok() && fs::remove_file(&wants).is_ok() {
        removed.push(wants);
    }
    fs::remove_file(&unit).ok()?;
    removed.push(unit.clone());
    for path in old_copies(home, exec_start(&text).as_deref()) {
        if path.is_file() && fs::remove_file(&path).is_ok() {
            removed.push(path);
        }
    }
    Some(Retired { unit, removed })
}

/// `retire_in` for this user and the real package path.
pub fn retire() -> Option<Retired> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let config = crate::uq_fs::config_home()?;
    retire_in(&home, &config, Path::new(PACKAGED_HELPER))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD_UNIT: &str = "[Service]\nType=simple\nExecStart=/home/u/.local/bin/emobie-inputd\n";

    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn tree() -> (TempDir, PathBuf, PathBuf, PathBuf) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "emobie-leftover-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let home = root.join("home");
        let config = home.join(".config");
        let packaged = root.join("usr-bin-emobie-inputd");
        fs::create_dir_all(config.join("systemd/user/graphical-session.target.wants")).unwrap();
        fs::create_dir_all(home.join(".local/bin")).unwrap();
        fs::create_dir_all(home.join(".local/share/emobie")).unwrap();
        fs::write(&packaged, b"new").unwrap();
        (TempDir(root), home, config, packaged)
    }

    #[test]
    fn reads_exec_start() {
        assert_eq!(exec_start(OLD_UNIT).as_deref(), Some("/home/u/.local/bin/emobie-inputd"));
        assert_eq!(exec_start("ExecStart=-/usr/bin/emobie-inputd --x").as_deref(), Some(PACKAGED_HELPER));
        assert!(!shadows_package("ExecStart=/usr/bin/emobie-inputd"));
        assert!(shadows_package(OLD_UNIT));
    }

    #[test]
    fn retires_old_unit_and_copies() {
        let (_dir, home, config, packaged) = tree();
        let bin = home.join(".local/bin/emobie-inputd");
        let unit_dir = config.join("systemd/user");
        let unit = format!("[Service]\nExecStart={}\n", bin.display());
        fs::write(unit_dir.join(UNIT_NAME), unit).unwrap();
        std::os::unix::fs::symlink(
            unit_dir.join(UNIT_NAME),
            unit_dir.join("graphical-session.target.wants").join(UNIT_NAME),
        )
        .unwrap();
        fs::write(&bin, b"old").unwrap();
        fs::write(home.join(".local/share/emobie/emobie-inputd"), b"old").unwrap();
        fs::write(home.join(".local/share/emobie/preferences.json"), b"{}").unwrap();
        fs::write(home.join(".local/bin/other-tool"), b"x").unwrap();

        let retired = retire_in(&home, &config, &packaged).expect("retired");
        assert_eq!(retired.removed.len(), 4);
        assert!(!unit_dir.join(UNIT_NAME).exists());
        assert!(!bin.exists());
        assert!(!home.join(".local/share/emobie/emobie-inputd").exists());
        // Everything else stays.
        assert!(home.join(".local/share/emobie/preferences.json").exists());
        assert!(home.join(".local/bin/other-tool").exists());
    }

    #[test]
    fn leaves_things_alone_without_package_or_override() {
        let (_dir, home, config, packaged) = tree();
        assert_eq!(retire_in(&home, &config, &packaged), None);
        let unit = config.join("systemd/user").join(UNIT_NAME);
        fs::write(&unit, "[Service]\nExecStart=/usr/bin/emobie-inputd\n").unwrap();
        assert_eq!(retire_in(&home, &config, &packaged), None);
        assert!(unit.exists());
        fs::write(&unit, OLD_UNIT).unwrap();
        assert_eq!(retire_in(&home, &config, &home.join("missing")), None);
        assert!(unit.exists());
    }

    #[test]
    fn never_removes_a_helper_outside_local_bin() {
        let home = Path::new("/home/u");
        let copies = old_copies(home, Some("/opt/x/emobie-inputd"));
        assert!(!copies.iter().any(|p| p.starts_with("/opt")));
    }
}
