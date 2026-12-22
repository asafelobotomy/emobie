//! On-disk preference reads used before the webview / plugin-store is ready,
//! plus a durable cross-install mirror under ~/.local/share/emobie/.

use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

/// Serializes the read-rev → write sequence within this process.
static SAVE_LOCK: Mutex<()> = Mutex::new(());

const APP_IDENTIFIER: &str = "io.github.asafelobotomy.emobie";
/// Pre-0.6.7 native store path (Tauri identifier was com.emobie.app).
const LEGACY_APP_IDENTIFIER: &str = "com.emobie.app";
const PREFERENCES_FILE: &str = "emobie-preferences.json";
const FLATPAK_APP_ID: &str = "io.github.asafelobotomy.emobie";
const DURABLE_FILE: &str = "preferences.json";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferenceSnapshot {
    pub source: String,
    pub preferences: Value,
}

pub fn store_path() -> Option<PathBuf> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share"))
        })?;
    Some(data_home.join(APP_IDENTIFIER).join(PREFERENCES_FILE))
}

/// Stable path under `$XDG_DATA_HOME/emobie` (Flatpak finish-args mount
/// `xdg-data/emobie`) or `~/.local/share/emobie` on native installs.
pub fn durable_path() -> Option<PathBuf> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share"))
        })?;
    Some(data_home.join("emobie").join(DURABLE_FILE))
}

pub(crate) fn host_store_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join(APP_IDENTIFIER)
            .join(PREFERENCES_FILE),
    )
}

fn legacy_host_store_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join(LEGACY_APP_IDENTIFIER)
            .join(PREFERENCES_FILE),
    )
}

pub(crate) fn flatpak_store_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".var")
            .join("app")
            .join(FLATPAK_APP_ID)
            .join("data")
            .join(APP_IDENTIFIER)
            .join(PREFERENCES_FILE),
    )
}

fn preferences_from_file(path: &std::path::Path) -> Option<Value> {
    let raw = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&raw).ok()?;
    if let Some(prefs) = value.get("preferences").cloned() {
        if prefs.is_object() {
            return Some(prefs);
        }
    }
    if value.is_object() {
        return Some(value);
    }
    None
}

fn preferences_value() -> Option<Value> {
    // Active Tauri store first; durable mirror for early startup before store exists.
    if let Some(path) = store_path() {
        if let Some(prefs) = preferences_from_file(&path) {
            return Some(prefs);
        }
    }
    durable_path().and_then(|path| preferences_from_file(&path))
}

fn pref_bool(key: &str) -> bool {
    preferences_value()
        .as_ref()
        .and_then(|prefs| prefs.get(key))
        .and_then(|flag| flag.as_bool())
        .unwrap_or(false)
}

/// Defaults to single-instance (false = enforce single instance).
pub fn allow_multiple_instances() -> bool {
    pref_bool("allowMultipleInstances")
}

pub fn start_minimized_to_tray() -> bool {
    pref_bool("startMinimizedToTray")
}

/// The theme setting: "system" (the default), "light" or "dark".
pub fn theme() -> String {
    preferences_value()
        .as_ref()
        .and_then(|prefs| prefs.get("theme"))
        .and_then(|theme| theme.as_str())
        .unwrap_or("system")
        .to_owned()
}

pub fn pinned() -> bool {
    pref_bool("pinned")
}

/// Snapshots from durable mirror + host/Flatpak Tauri stores (deduped by path).
#[tauri::command]
pub fn load_preference_snapshots() -> Vec<PreferenceSnapshot> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::<String>::new();

    let candidates: [(&str, Option<PathBuf>); 5] = [
        ("durable", durable_path()),
        ("app-data", store_path()),
        ("host", host_store_path()),
        ("host-legacy", legacy_host_store_path()),
        ("flatpak", flatpak_store_path()),
    ];

    for (source, path) in candidates {
        let Some(path) = path else { continue };
        let key = path.to_string_lossy().to_string();
        if !seen.insert(key) {
            continue;
        }
        if let Some(preferences) = preferences_from_file(&path) {
            out.push(PreferenceSnapshot {
                source: source.into(),
                preferences,
            });
        }
    }
    out
}

#[tauri::command]
pub fn save_durable_preferences(preferences: Value, write_rev: u64) -> Result<(), String> {
    if !preferences.is_object() {
        return Err("preferences must be a JSON object".into());
    }
    let _guard = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = durable_path().ok_or_else(|| "HOME is not set".to_string())?;
    let mut stored_rev = 0u64;
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(existing) = serde_json::from_str::<Value>(&raw) {
            stored_rev = existing
                .get("writeRev")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
        }
    }
    // write_rev == 0: mirror refresh — update preferences body but never reset
    // writeRev to 0 (that would let a stale concurrent writer win later).
    // write_rev > 0: reject if older than disk.
    let effective_rev = if write_rev == 0 {
        stored_rev
    } else if write_rev < stored_rev {
        return Ok(());
    } else {
        write_rev
    };
    if let Some(parent) = path.parent() {
        // Macros can hold personal text: keep the directory private.
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(parent).map_err(|e| e.to_string())?;
    }
    let wrapped = serde_json::json!({
        "preferences": preferences,
        "writeRev": effective_rev,
    });
    let body = serde_json::to_string_pretty(&wrapped).map_err(|e| e.to_string())?;
    // Unique temp name so concurrent instances cannot clobber each other's
    // partial write; 0600 like emobie-inputd's state file; fsync before rename.
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let write = || -> std::io::Result<()> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        fs::rename(&tmp, &path)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}
