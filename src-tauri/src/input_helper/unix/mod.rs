mod lifecycle;
mod socket;

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;

use super::{InputHelperStatus, InputMatch};

pub use lifecycle::{ensure_started, restart_helper};
pub use socket::{request, DaemonResponse};

pub fn offline_status(detail: &str) -> InputHelperStatus {
    InputHelperStatus {
        daemon: false,
        can_inject: false,
        can_listen: false,
        detail: detail.to_string(),
        flatpak: false,
        access_configured: false,
        keyboard_read_configured: false,
        suppress_jobs: None,
        restore_clipboard: None,
        last_inject_backend: None,
        paste_chord: None,
    }
}

fn status_from_resp(resp: DaemonResponse) -> InputHelperStatus {
    InputHelperStatus {
        daemon: true,
        can_inject: resp.can_inject,
        can_listen: resp.can_listen,
        detail: resp.detail,
        flatpak: false,
        access_configured: false,
        keyboard_read_configured: false,
        suppress_jobs: resp.suppress_jobs,
        restore_clipboard: resp.restore_clipboard,
        last_inject_backend: resp.last_inject_backend,
        paste_chord: resp.paste_chord,
    }
}

pub fn status() -> InputHelperStatus {
    match request(serde_json::json!({ "cmd": "status" })) {
        Ok(resp) => status_from_resp(resp),
        Err(err) => offline_status(&err),
    }
}

#[cfg(target_os = "linux")]
pub fn native_inject_paste() -> Result<(), String> {
    match catch_unwind(AssertUnwindSafe(|| {
        let mut enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
        enigo
            .key(Key::Control, Direction::Press)
            .map_err(|e| e.to_string())?;
        enigo
            .key(Key::Unicode('v'), Direction::Click)
            .map_err(|e| e.to_string())?;
        enigo
            .key(Key::Control, Direction::Release)
            .map_err(|e| e.to_string())?;
        Ok(())
    })) {
        Ok(inner) => inner,
        Err(_) => Err("input injection backend panicked".into()),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn native_inject_paste() -> Result<(), String> {
    Err("paste injection is only supported on Linux".into())
}

/// Ctrl+Alt+Super+F12 — must match `crate::pin::linux::gnome::TOGGLE_ABOVE_BINDING`
/// and emobie-inputd's `UInputKeyboard::toggle_above_gnome`.
#[cfg(target_os = "linux")]
pub fn native_inject_pin_toggle() -> Result<(), String> {
    match catch_unwind(AssertUnwindSafe(|| {
        let mut enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
        for key in [Key::Control, Key::Alt, Key::Meta] {
            enigo
                .key(key, Direction::Press)
                .map_err(|e| e.to_string())?;
        }
        let typed = enigo
            .key(Key::F12, Direction::Click)
            .map_err(|e| e.to_string());
        for key in [Key::Meta, Key::Alt, Key::Control] {
            let _ = enigo.key(key, Direction::Release);
        }
        typed
    })) {
        Ok(inner) => inner,
        Err(_) => Err("input injection backend panicked".into()),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn native_inject_pin_toggle() -> Result<(), String> {
    Err("pin toggle injection is only supported on Linux".into())
}

pub fn set_enabled(enabled: bool) -> Result<InputHelperStatus, String> {
    if enabled {
        let _ = ensure_started();
    }
    match request(serde_json::json!({ "cmd": "set_enabled", "enabled": enabled })) {
        Ok(resp) if resp.ok => Ok(status_from_resp(resp)),
        Ok(resp) => {
            if enabled {
                Err(resp.error.unwrap_or(resp.detail))
            } else {
                Ok(status_from_resp(resp))
            }
        }
        Err(err) => {
            if enabled {
                Err(err)
            } else {
                Ok(offline_status(&err))
            }
        }
    }
}

pub fn sync_matches(matches: Vec<InputMatch>) -> Result<InputHelperStatus, String> {
    let _ = ensure_started();
    match socket::request_with_timeout(
        serde_json::json!({
            "cmd": "sync_matches",
            "matches": matches,
        }),
        Duration::from_secs(8),
    ) {
        Ok(resp) if resp.ok => Ok(status_from_resp(resp)),
        Ok(resp) => Err(resp.error.unwrap_or(resp.detail)),
        Err(err) => Err(err),
    }
}

pub fn set_options(
    restore_clipboard: Option<bool>,
    paste_chord: Option<String>,
    exclude_apps: Option<Vec<String>>,
) -> Result<InputHelperStatus, String> {
    let _ = ensure_started();
    match request(serde_json::json!({
        "cmd": "set_options",
        "restore_clipboard": restore_clipboard,
        "paste_chord": paste_chord,
        "exclude_apps": exclude_apps,
    })) {
        Ok(resp) if resp.ok => Ok(status_from_resp(resp)),
        Ok(resp) => Err(resp.error.unwrap_or(resp.detail)),
        Err(err) => Err(err),
    }
}

pub fn inject_paste() -> Result<(), String> {
    let _ = ensure_started();
    match socket::request_with_timeout(
        serde_json::json!({ "cmd": "inject_paste" }),
        Duration::from_secs(3),
    ) {
        Ok(resp) if resp.ok => Ok(()),
        Ok(resp) => Err(resp.error.unwrap_or(resp.detail)),
        Err(_) => {
            if std::env::var_os("FLATPAK_ID").is_some() {
                return Err("emobie-inputd required inside Flatpak".into());
            }
            native_inject_paste()
        }
    }
}

/// See `crate::pin::linux::gnome::toggle_pin` — the caller is responsible
/// for the emobie window having focus before this fires.
pub fn inject_pin_toggle() -> Result<(), String> {
    let _ = ensure_started();
    match socket::request_with_timeout(
        serde_json::json!({ "cmd": "inject_pin_toggle" }),
        Duration::from_secs(3),
    ) {
        Ok(resp) if resp.ok => Ok(()),
        Ok(resp) => Err(resp.error.unwrap_or(resp.detail)),
        Err(_) => {
            if std::env::var_os("FLATPAK_ID").is_some() {
                return Err("emobie-inputd required inside Flatpak".into());
            }
            native_inject_pin_toggle()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::socket::{current_uid, trusted_socket_path};
    use std::path::Path;

    #[test]
    fn trusts_tmp_emobie_fallback() {
        let uid = current_uid();
        // The trust check inspects the directory, so the fixture must exist
        // (CI runners start without it).
        let dir = format!("/tmp/emobie-{uid}");
        std::fs::create_dir_all(&dir).unwrap();
        let path = format!("{dir}/emobie-inputd.sock");
        assert!(trusted_socket_path(Path::new(&path)));
    }

    #[test]
    fn dir_owner_rules_match_daemon() {
        use super::socket::dir_owner_acceptable;
        assert!(dir_owner_acceptable(1000, 1000, 0o700));
        assert!(dir_owner_acceptable(0, 1000, 0o755));
        assert!(!dir_owner_acceptable(0, 1000, 0o777));
        assert!(!dir_owner_acceptable(1001, 1000, 0o755));
    }

    #[test]
    fn rejects_untrusted_socket() {
        assert!(!trusted_socket_path(Path::new(
            "/tmp/evil/emobie-inputd.sock"
        )));
    }
}
