//! Launch-on-startup: an entry in `~/.config/autostart`.

use std::fs;
use std::path::{Path, PathBuf};

const APP_NAME: &str = "emobie";
const APP_ID: &str = "io.github.asafelobotomy.emobie";
const LEGACY_DESKTOP: &str = "emobie.desktop";

fn autostart_dir() -> Result<PathBuf, String> {
    let home = std::env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    Ok(PathBuf::from(home).join(".config").join("autostart"))
}

fn desktop_path() -> Result<PathBuf, String> {
    Ok(autostart_dir()?.join(LEGACY_DESKTOP))
}

/// Quote one `Exec=` argument per the Desktop Entry spec: wrap in double
/// quotes, backslash-escape `"`, `` ` ``, `$` and `\` (the backslash itself is
/// doubled again by the file's string escaping), and double `%` so it is not
/// read as a field code.
pub(crate) fn quote_exec_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for c in arg.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn native_autostart_exec() -> Result<String, String> {
    fn escape_desktop_path(path: &Path) -> String {
        quote_exec_arg(&path.display().to_string())
    }

    // A source build's launcher in ~/.local/bin, when there is one.
    if let Ok(home) = std::env::var("HOME") {
        let launcher = PathBuf::from(&home).join(".local/bin/emobie");
        if launcher.is_file() {
            return Ok(escape_desktop_path(&launcher));
        }
    }
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let exe = exe.canonicalize().unwrap_or(exe);
    Ok(escape_desktop_path(&exe))
}

fn native_desktop_contents() -> Result<String, String> {
    let exe = native_autostart_exec()?;
    Ok(format!(
        "\
[Desktop Entry]
Type=Application
Version=1.0
Name={APP_NAME}
Comment={APP_NAME} startup script
Exec={exe}
Icon={APP_ID}
StartupWMClass={APP_ID}
StartupNotify=false
Terminal=false
"
    ))
}

fn remove_legacy_entries(dir: &Path) {
    let _ = fs::remove_file(dir.join(LEGACY_DESKTOP));
    // What a Flatpak build of emobie (no longer made) wrote.
    let _ = fs::remove_file(dir.join(format!("{APP_ID}.desktop")));
}

fn write_desktop_file(enabled: bool) -> Result<(), String> {
    let dir = autostart_dir()?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    remove_legacy_entries(&dir);
    let path = desktop_path()?;
    if enabled {
        fs::write(&path, native_desktop_contents()?).map_err(|e| e.to_string())?;
    } else {
        let _ = fs::remove_file(&path);
    }
    Ok(())
}

/// The program an `Exec=` line starts: the first word, or the first non-`NAME=value` word after
/// `env`. Handles the double-quoted form `quote_exec_arg` writes.
fn exec_program(exec: &str) -> Option<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut started, mut chars) = (false, false, exec.trim().chars());
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(cur);
    }
    let mut it = words.into_iter().map(|w| w.replace("%%", "%"));
    let first = it.next()?;
    if first == "env" || first.ends_with("/env") {
        return it.find(|w| !w.contains('='));
    }
    Some(first)
}

/// An autostart entry written for an install path that has since moved (a source build
/// replaced by the package, say) starts nothing at login. Rewrite it for where emobie runs from now.
pub fn repair_stale_autostart() {
    let Ok(path) = desktop_path() else { return };
    let Ok(contents) = fs::read_to_string(&path) else { return };
    let Some(program) = contents
        .lines()
        .find_map(|l| l.strip_prefix("Exec="))
        .and_then(exec_program)
    else {
        return;
    };
    let found = if program.contains('/') {
        Path::new(&program).exists()
    } else {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(&program).exists()))
    };
    if !found {
        let _ = write_desktop_file(true);
    }
}

fn desktop_file_enabled() -> Result<bool, String> {
    Ok(desktop_path()?.is_file())
}

#[tauri::command]
pub fn is_launch_on_startup() -> Result<bool, String> {
    desktop_file_enabled()
}

/// Async so the file write never blocks the main thread.
#[tauri::command]
pub async fn set_launch_on_startup(enabled: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || set_launch_on_startup_blocking(enabled))
        .await
        .map_err(|err| format!("autostart task failed: {err}"))?
}

/// For the command line, which has no async runtime.
pub(crate) fn set_launch_on_startup_now(enabled: bool) -> Result<(), String> {
    set_launch_on_startup_blocking(enabled)
}

fn set_launch_on_startup_blocking(enabled: bool) -> Result<(), String> {
    write_desktop_file(enabled)
}

#[cfg(test)]
mod tests {
    use super::{exec_program, quote_exec_arg};

    #[test]
    fn finds_the_program_an_exec_line_starts() {
        assert_eq!(exec_program("\"/home/a b/emobie\"").as_deref(), Some("/home/a b/emobie"));
        assert_eq!(exec_program("/usr/bin/emobie --x").as_deref(), Some("/usr/bin/emobie"));
        assert_eq!(exec_program("env A=1 \"/h/e.AppImage\"").as_deref(), Some("/h/e.AppImage"));
        assert_eq!(exec_program("  "), None);
    }

    #[test]
    fn quotes_paths_for_desktop_exec() {
        assert_eq!(quote_exec_arg("/usr/bin/emobie"), "\"/usr/bin/emobie\"");
        assert_eq!(quote_exec_arg("/home/a b/emobie"), "\"/home/a b/emobie\"");
        assert_eq!(quote_exec_arg("/x/100%/e"), "\"/x/100%%/e\"");
        assert_eq!(quote_exec_arg("/x/$y"), "\"/x/\\\\$y\"");
        assert_eq!(quote_exec_arg("/x/\"q\""), "\"/x/\\\\\"q\\\\\"\"");
    }
}
