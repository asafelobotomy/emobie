//! Start/stop emobie-inputd via systemd or a detached binary.

use super::socket::{request, DaemonResponse};
use super::{offline_status, status_from_resp};
use crate::input_helper::InputHelperStatus;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// Parse `x.y.z` (optional leading text) into comparable triple.
fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let token = raw
        .split_whitespace()
        .find(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let mut parts = token.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts
        .next()
        .unwrap_or("0")
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()?;
    Some((major, minor, patch))
}

fn version_lt(installed: &str, current: &str) -> Option<bool> {
    Some(parse_semver(installed)? < parse_semver(current)?)
}

/// Poll until the daemon socket accepts Status (does not require can_inject).
fn wait_until_running(attempts: u32) -> Option<InputHelperStatus> {
    for _ in 0..attempts {
        thread::sleep(Duration::from_millis(150));
        if let Ok(resp) = request(serde_json::json!({ "cmd": "status" })) {
            return Some(status_from_resp(resp));
        }
    }
    None
}

fn run_host_program(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn systemctl_user(args: &[&str]) -> bool {
    let mut full: Vec<&str> = vec!["--user"];
    full.extend_from_slice(args);
    run_host_program("systemctl", &full)
}

fn try_systemctl_start() -> bool {
    systemctl_user(&["enable", "--now", "emobie-inputd.service"])
        || systemctl_user(&["start", "emobie-inputd.service"])
}

fn trusted_inputd_paths() -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from("/usr/bin/emobie-inputd")];
    if let Ok(home) = std::env::var("HOME") {
        paths.push(PathBuf::from(home).join(".local/bin/emobie-inputd"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("emobie-inputd"));
        }
    }
    paths
}

fn try_spawn_detached() -> bool {
    for path in trusted_inputd_paths() {
        if !path.is_file() {
            continue;
        }
        if Command::new(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
        {
            return true;
        }
    }
    false
}

fn stop_all_helpers() {
    let _ = systemctl_user(&["stop", "emobie-inputd.service"]);
    // Wait for the unit to go inactive before touching sockets.
    for _ in 0..40 {
        if !systemctl_user(&["is-active", "--quiet", "emobie-inputd.service"]) {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    // Only clear detached leftovers; prefer systemd for managed instances.
    let _ = run_host_program("pkill", &["-x", "emobie-inputd"]);
    for _ in 0..20 {
        if request(serde_json::json!({ "cmd": "status" })).is_err() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Serializes start/restart. `ensure_started` is reachable from several
/// commands at once (status polling, sync, options, Grant); without this two
/// callers can both `systemctl start`, or one can start the daemon while
/// another is stopping it. Waiters re-probe status once they get the lock, so
/// a helper started meanwhile is simply reused.
static START_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Cap on the whole start chain below. It shells out to systemctl with no
/// timeout of its own, so a wedged command must not be able to hang callers
/// indefinitely — callers already run this off the UI thread, but should
/// still get an answer in bounded time.
const ENSURE_STARTED_BUDGET: Duration = Duration::from_secs(12);

pub fn ensure_started() -> InputHelperStatus {
    let (tx, rx) = std::sync::mpsc::channel();
    // Detached: if this outruns the budget it keeps trying in the background
    // (harmless — the daemon may still end up running for the next call) and
    // is simply dropped once it eventually finishes.
    thread::spawn(move || {
        let _ = tx.send(ensure_started_inner());
    });
    rx.recv_timeout(ENSURE_STARTED_BUDGET).unwrap_or_else(|_| {
        offline_status("emobie-inputd start timed out — systemctl may be stuck")
    })
}

/// The running-helper version check happens once per app session.
static VERSION_CHECKED: AtomicBool = AtomicBool::new(false);

fn helper_outdated(resp: &DaemonResponse) -> bool {
    match resp.version.as_deref() {
        Some(running) => {
            version_lt(running, env!("CARGO_PKG_VERSION")).unwrap_or(false)
        }
        None => true,
    }
}

/// A helper left running from before a package update is older than the app
/// (the user service is not restarted by the update): restart it once so the
/// installed one takes over.
fn upgrade_running_helper(current: DaemonResponse) -> InputHelperStatus {
    let restarted = restart_locked();
    if restarted.daemon {
        restarted
    } else {
        status_from_resp(current)
    }
}

/// The leftover check happens once per app session.
static LEFTOVER_CHECKED: AtomicBool = AtomicBool::new(false);

/// A user unit from the old installer shadows the package's: remove it, then
/// restart so the packaged helper takes over (see `leftover`).
fn retire_leftover_helper() -> Option<InputHelperStatus> {
    if LEFTOVER_CHECKED.swap(true, Ordering::AcqRel) {
        return None;
    }
    let retired = super::leftover::retire()?;
    crate::uq_problem::warn("emobie", &format!(
        "[EMOBIE-009] removed an old input helper the package's update could not replace ({} and {} other file(s))",
        retired.unit.display(),
        retired.removed.len().saturating_sub(1)
    ));
    let _ = systemctl_user(&["daemon-reload"]);
    // The packaged helper is current: no version restart needed after this.
    VERSION_CHECKED.store(true, Ordering::Release);
    Some(restart_locked())
}

fn ensure_started_inner() -> InputHelperStatus {
    let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(status) = retire_leftover_helper() {
        return status;
    }
    if let Ok(resp) = request(serde_json::json!({ "cmd": "status" })) {
        if !VERSION_CHECKED.swap(true, Ordering::AcqRel) && helper_outdated(&resp) {
            return upgrade_running_helper(resp);
        }
        // Enigo re-detects Wayland each inject — do not restart solely because
        // can_inject is false (burns heal and thrash on headless/early boot).
        return status_from_resp(resp);
    }
    if try_systemctl_start() {
        if let Some(status) = wait_until_running(34) {
            return InputHelperStatus {
                detail: format!("started via systemd — {}", status.detail),
                ..status
            };
        }
    }
    if try_spawn_detached() {
        if let Some(status) = wait_until_running(34) {
            return InputHelperStatus {
                detail: format!("started helper — {}", status.detail),
                ..status
            };
        }
    }
    offline_status("emobie-inputd is not running and could not be started")
}

/// Restart so can_listen re-opens devices after ACL/udev changes.
pub fn restart_helper() -> InputHelperStatus {
    let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    restart_locked()
}

/// `restart_helper` for a caller that already holds `START_LOCK`.
fn restart_locked() -> InputHelperStatus {
    stop_all_helpers();
    if try_systemctl_start() {
        if let Some(status) = wait_until_running(34) {
            return status;
        }
    }
    if try_spawn_detached() {
        if let Some(status) = wait_until_running(34) {
            return status;
        }
    }
    offline_status("could not restart emobie-inputd")
}

#[cfg(test)]
mod tests {
    use super::{helper_outdated, parse_semver, version_lt, DaemonResponse};

    #[test]
    fn parses_version_line() {
        assert_eq!(parse_semver("emobie-inputd 0.6.14"), Some((0, 6, 14)));
        assert_eq!(parse_semver("0.6.14"), Some((0, 6, 14)));
    }

    #[test]
    fn compares_versions() {
        assert_eq!(version_lt("emobie-inputd 0.6.14", "0.6.14"), Some(false));
        assert_eq!(version_lt("0.7.0", "0.6.14"), Some(false));
        assert_eq!(version_lt("0.6.13", "0.6.14"), Some(true));
    }

    fn resp(version: Option<&str>) -> DaemonResponse {
        let mut value = serde_json::json!({
            "ok": true,
            "can_inject": true,
            "can_listen": false,
            "detail": "",
            "error": null,
        });
        if let Some(v) = version {
            value["version"] = v.into();
        }
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn helper_without_version_is_outdated() {
        assert!(helper_outdated(&resp(None)));
    }

    #[test]
    fn compares_running_version_to_app() {
        assert!(helper_outdated(&resp(Some("0.0.1"))));
        assert!(!helper_outdated(&resp(Some(env!("CARGO_PKG_VERSION")))));
        assert!(!helper_outdated(&resp(Some("99.0.0"))));
    }
}
