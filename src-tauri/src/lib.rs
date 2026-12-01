use tauri::{AppHandle, Manager, State, WindowEvent};

pub mod cli;
mod autostart;
mod input_helper;
mod pin;
mod prefs;
mod prefs_watch;
mod tray;
mod updates;
mod uq_desktop;
#[rustfmt::skip]
mod uq_consts; // uQ's native/uq-consts, vendored unchanged
mod uq_tokens;
/// uQ's log format and crash records (uQ's `native/uq-diag`, vendored unchanged).
#[rustfmt::skip]
pub mod uq_diag;
mod uq_fs; // uQ's native/uq-fs, vendored unchanged

const FLATPAK_APP_ID: &str = "io.github.asafelobotomy.emobie";

pub struct TrayAvailable(pub tray::TrayStatus);

#[tauri::command]
fn tray_status(tray: State<'_, TrayAvailable>) -> tray::TrayStatus {
    tray.0.clone()
}

#[tauri::command]
fn release_single_instance_lock(app: AppHandle) {
    tauri_plugin_single_instance::destroy(&app);
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

fn apply_startup_visibility(app: &tauri::App, tray_ok: bool) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let start_minimized = prefs::start_minimized_to_tray();
    if start_minimized && tray_ok {
        let _ = window.hide();
    } else {
        let _ = window.show();
        // Focus before pin — see the matching comment in tray.rs.
        let _ = window.set_focus();
        // Off the setup/main thread: on GNOME Wayland this can shell out to
        // gsettings/systemctl and bootstrap emobie-inputd, which can take
        // several seconds and must not block the window from becoming
        // interactive (see src-tauri/src/input_helper/unix/lifecycle.rs).
        let window_for_pin = window.clone();
        std::thread::spawn(move || {
            pin::apply_from_prefs(&window_for_pin);
        });
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let allow_multiple = prefs::allow_multiple_instances();

    let mut builder = tauri::Builder::default();

    if !allow_multiple {
        let mut single = tauri_plugin_single_instance::Builder::new().callback(
            |app, _argv, _cwd| {
                tray::show_main_window(app);
            },
        );
        if std::env::var_os("FLATPAK_ID").is_some() {
            single = single.dbus_id(FLATPAK_APP_ID);
        }
        builder = builder.plugin(single.build());
    }

    builder
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            #[cfg(desktop)]
            {
                autostart::repair_stale_autostart();
                uq_tokens::watch_tokens(app.handle());
                prefs_watch::watch(app.handle());
                let status = tray::setup(app, allow_multiple);
                let tray_ok = status.available;
                app.manage(TrayAvailable(status));
                apply_startup_visibility(app, tray_ok);
            }
            #[cfg(not(desktop))]
            {
                app.manage(TrayAvailable(tray::TrayStatus {
                    available: false,
                    detail: "Tray is desktop-only.".into(),
                }));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let tray_ok = window
                    .app_handle()
                    .try_state::<TrayAvailable>()
                    .map(|state| state.0.available)
                    .unwrap_or(false);
                if tray_ok {
                    api.prevent_close();
                    let _ = window.hide();
                    pin::note_window_hidden();
                } else {
                    window.app_handle().exit(0);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            autostart::set_launch_on_startup,
            autostart::is_launch_on_startup,
            tray_status,
            release_single_instance_lock,
            quit_app,
            pin::apply_window_pin,
            pin::pin_capability,
            pin::pin_gnome_setup,
            input_helper::input_helper_status,
            input_helper::input_helper_ensure_started,
            input_helper::input_helper_set_enabled,
            input_helper::input_helper_sync_matches,
            input_helper::input_helper_set_options,
            input_helper::input_helper_inject_paste,
            input_helper::input_helper_run_access_setup,
            input_helper::input_helper_set_keyboard_read,
            updates::check_for_updates,
            updates::open_release_page,
            updates::apply_update,
            prefs::load_preference_snapshots,
            prefs::save_durable_preferences,
            uq_desktop::uq_desktop_active,
            uq_tokens::uq_tokens,
        ])
        .run(tauri::generate_context!())
        .expect("error while running emobie");
}
