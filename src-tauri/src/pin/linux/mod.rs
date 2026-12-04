use super::{PinApplyResult, PinCapability};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use tauri::WebviewWindow;

pub(super) mod gnome;

const FLATPAK_APP_ID: &str = "io.github.asafelobotomy.emobie";

pub(super) fn in_flatpak() -> bool {
    std::env::var_os("FLATPAK_ID").is_some()
}

fn on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

fn desktop_is_plasma() -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    desktop
        .split(':')
        .any(|part| part.eq_ignore_ascii_case("KDE") || part.eq_ignore_ascii_case("Plasma"))
}

pub fn capability() -> PinCapability {
    let wayland = on_wayland();
    // On GNOME the KWin probe always fails and costs several host spawns.
    let plasma = desktop_is_plasma() || (!gnome::desktop_is_gnome() && kwin_reachable());

    if wayland && !plasma && gnome::desktop_is_gnome() {
        return match gnome::binding_status() {
            gnome::BindingStatus::Ready => PinCapability {
                wayland,
                plasma,
                reliable: true,
                detail: "Pin uses a GNOME toggle-above shortcut.".into(),
                gnome_setup_needed: false,
            },
            gnome::BindingStatus::Unconfigured => PinCapability {
                wayland,
                plasma,
                reliable: false,
                detail: "Pin needs a one-time shortcut setup on GNOME Wayland.".into(),
                gnome_setup_needed: true,
            },
            gnome::BindingStatus::Conflict(existing) => PinCapability {
                wayland,
                plasma,
                reliable: false,
                detail: format!(
                    "GNOME's toggle-above shortcut is already bound to {existing} — \
emobie will not override it. Use GNOME's own Super+right-click window menu instead."
                ),
                gnome_setup_needed: false,
            },
            gnome::BindingStatus::NotGnome => unreachable!("checked desktop_is_gnome above"),
        };
    }

    let reliable = !wayland || plasma;
    let detail = if !wayland {
        "Pin uses always-on-top (X11).".into()
    } else if plasma {
        "Pin uses KWin keep-above on Plasma Wayland.".into()
    } else {
        "Pin may not stay above other windows on this Wayland compositor \
(works on X11 and Plasma). Use X11 session or Plasma for reliable pin."
            .into()
    };
    PinCapability {
        wayland,
        plasma,
        reliable,
        detail,
        gnome_setup_needed: false,
    }
}

/// The GNOME toggle is a synthetic keypress that lands on whatever window has
/// focus, so wait (bounded) for *our* window to be focused before sending it.
/// Must not be called on the main thread — `is_focused` round-trips to it.
fn wait_for_focus(window: &WebviewWindow) -> bool {
    for _ in 0..30 {
        if window.is_focused().unwrap_or(false) {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

/// Shift, Control, Alt (Mod1) and Super/Meta. NumLock (Mod2) and CapsLock are
/// latched states, not held keys, so they are ignored.
const HELD_MODIFIER_MASK: u32 = gtk::gdk::ModifierType::SHIFT_MASK.bits()
    | gtk::gdk::ModifierType::CONTROL_MASK.bits()
    | gtk::gdk::ModifierType::MOD1_MASK.bits()
    | gtk::gdk::ModifierType::MOD4_MASK.bits()
    | gtk::gdk::ModifierType::SUPER_MASK.bits()
    | gtk::gdk::ModifierType::META_MASK.bits();

fn modifiers_held(window: &WebviewWindow) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let queued = window.run_on_main_thread(move || {
        let state = gtk::gdk::Display::default()
            .and_then(|display| gtk::gdk::Keymap::for_display(&display))
            .map(|keymap| keymap.modifier_state())
            .unwrap_or(0);
        let _ = tx.send(state & HELD_MODIFIER_MASK != 0);
    });
    queued.is_ok() && rx.recv_timeout(Duration::from_millis(200)).unwrap_or(false)
}

/// Mutter merges modifier state across keyboards, so a still-held summon
/// hotkey (e.g. Ctrl+Shift) turns our chord into one that matches nothing.
fn wait_for_modifiers_released(window: &WebviewWindow) -> bool {
    for _ in 0..40 {
        if !modifiers_held(window) {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

pub fn apply_compositor_pin(window: &WebviewWindow, pinned: bool) -> PinApplyResult {
    if !on_wayland() {
        return PinApplyResult {
            applied: true,
            limited: false,
            detail: if pinned {
                "Pinned above other windows.".into()
            } else {
                "Unpinned.".into()
            },
        };
    }

    // Unconfigured/conflict falls through to the same "limited" result
    // Plasma-less Wayland already returns below, so the user still gets an
    // honest explanation instead of silent failure.
    if gnome::desktop_is_gnome()
        && !desktop_is_plasma()
        && matches!(gnome::binding_status(), gnome::BindingStatus::Ready)
    {
        // Already in the requested state: nothing will be sent, so no focus needed.
        if !gnome::is_noop(pinned) {
            if !wait_for_focus(window) {
                return PinApplyResult {
                    applied: false,
                    limited: false,
                    detail: "emobie is not focused yet — click it to apply the pin.".into(),
                };
            }
            if !wait_for_modifiers_released(window) {
                return PinApplyResult {
                    applied: false,
                    limited: false,
                    detail: "Release all keys to apply the pin.".into(),
                };
            }
        }
        return gnome::toggle_pin(pinned);
    }

    if gnome::desktop_is_gnome() && !desktop_is_plasma() {
        return PinApplyResult {
            applied: !pinned,
            limited: true,
            detail: if pinned {
                "Pin needs the one-time GNOME shortcut setup in Settings.".into()
            } else {
                "Unpinned.".into()
            },
        };
    }

    match plasma_keep_above(pinned) {
        Ok(()) => PinApplyResult {
            applied: true,
            limited: false,
            detail: if pinned {
                "Pinned via KWin keep-above.".into()
            } else {
                "Unpinned.".into()
            },
        },
        Err(err) => {
            if pinned {
                // Retry once after map (common right after show).
                let err2 = {
                    thread::sleep(Duration::from_millis(150));
                    plasma_keep_above(true)
                };
                if err2.is_ok() {
                    return PinApplyResult {
                        applied: true,
                        limited: false,
                        detail: "Pinned via KWin keep-above.".into(),
                    };
                }
                PinApplyResult {
                    applied: false,
                    limited: true,
                    detail: format!(
                        "Pin may not stay above on this Wayland compositor ({err}). \
Works on X11 and Plasma."
                    ),
                }
            } else {
                PinApplyResult {
                    applied: true,
                    limited: false,
                    detail: "Unpinned.".into(),
                }
            }
        }
    }
}

fn kwin_reachable() -> bool {
    zbus::block_on(async {
        let conn = kwin_bus().await?;
        kwin_call::<_, ()>(&conn, "/KWin", "org.freedesktop.DBus.Peer", "Ping", &()).await
    })
    .is_ok()
}

fn plasma_keep_above(pinned: bool) -> Result<(), String> {
    let keep = if pinned { "true" } else { "false" };
    // Inside Flatpak our PID is namespaced (e.g. 2) and never equals the host
    // PID KWin sees, so match the Wayland app id instead.
    let matcher = if in_flatpak() {
        format!(
            r#"w.desktopFileName === "{FLATPAK_APP_ID}" || w.resourceClass === "{FLATPAK_APP_ID}""#
        )
    } else {
        format!("w.pid === {}", std::process::id())
    };
    let script = format!(
        r#"const wins = workspace.windowList();
for (const w of wins) {{
  if ({matcher}) {{
    w.keepAbove = {keep};
  }}
}}
"#
    );

    // Only the per-user runtime dir: a predictable file under a shared /tmp
    // could be pre-created or symlinked by another user.
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| "XDG_RUNTIME_DIR is not set".to_string())?
        .join("emobie");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("kwin-pin.js");
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| e.to_string())?;
        file.write_all(script.as_bytes())
            .map_err(|e| e.to_string())?;
    }

    // Flatpak sandbox: script must be readable by host KWin — use a path under
    // XDG_RUNTIME_DIR which is shared. KWin is called over the session bus
    // directly (the Flatpak has --talk-name=org.kde.KWin), so no host qdbus.
    let plugin = "emobie-pin";
    let path_str = path.to_string_lossy().to_string();
    zbus::block_on(async {
        let conn = kwin_bus().await?;
        let unload = &(plugin,);
        let _ = kwin_call::<_, bool>(
            &conn,
            "/Scripting",
            "org.kde.kwin.Scripting",
            "unloadScript",
            unload,
        )
        .await;
        let id: i32 = kwin_call(
            &conn,
            "/Scripting",
            "org.kde.kwin.Scripting",
            "loadScript",
            &(path_str.as_str(), plugin),
        )
        .await?;
        let script_path = format!("/Scripting/Script{id}");
        kwin_call::<_, ()>(&conn, &script_path, "org.kde.kwin.Script", "run", &()).await?;
        let _ = kwin_call::<_, bool>(
            &conn,
            "/Scripting",
            "org.kde.kwin.Scripting",
            "unloadScript",
            unload,
        )
        .await;
        Ok(())
    })
}

// zbus 6 has no blocking API: `zbus::block_on` drives the connection on the calling thread.
// Pin code runs on `spawn_blocking` threads (see `pin/mod.rs`), never inside an async task.
async fn kwin_bus() -> Result<zbus::Connection, String> {
    zbus::Connection::session()
        .await
        .map_err(|e| format!("session bus unavailable ({e})"))
}

async fn kwin_call<B, R>(
    conn: &zbus::Connection,
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> Result<R, String>
where
    B: serde::Serialize + zbus::DynamicType,
    R: for<'d> zbus::wire::DynamicDeserialize<'d>,
{
    conn.call_method(Some("org.kde.KWin"), path, Some(interface), method, body)
        .await
        .and_then(|reply| reply.body().deserialize::<R>())
        .map_err(|e| format!("KWin {method} failed ({e})"))
}
