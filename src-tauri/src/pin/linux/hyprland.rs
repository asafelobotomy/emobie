//! Hyprland (uQ's compositor): "pin" keeps a floating window above the rest on every workspace.
//! Asked for over Hyprland's own socket, so no `hyprctl` is needed.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use super::super::PinApplyResult;

const IPC_TIMEOUT: Duration = Duration::from_millis(800);

#[derive(Debug, PartialEq, serde::Deserialize)]
pub(super) struct Client {
    address: String,
    pid: i64,
    #[serde(default)]
    floating: bool,
    #[serde(default)]
    pinned: bool,
}

#[derive(Debug, PartialEq)]
pub(super) enum Plan {
    /// Already as asked.
    Nothing,
    /// Hyprland only pins windows that float.
    NeedsFloating,
    Toggle(String),
}

fn socket_path() -> Option<PathBuf> {
    let signature = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join("hypr").join(signature).join(".socket.sock"))
}

pub(super) fn running() -> bool {
    socket_path().is_some_and(|path| path.exists())
}

fn send(request: &str) -> Result<String, String> {
    let path = socket_path().ok_or("Hyprland isn't running")?;
    let mut stream = UnixStream::connect(path).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(IPC_TIMEOUT)).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(IPC_TIMEOUT)).map_err(|e| e.to_string())?;
    stream.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).map_err(|e| e.to_string())?;
    Ok(answer.trim().to_string())
}

/// What to do so that the window of process `pid` is pinned, or isn't. None: it has no window yet.
pub(super) fn plan(clients: &[Client], pid: i64, pinned: bool) -> Option<Plan> {
    let window = clients.iter().find(|client| client.pid == pid)?;
    Some(if window.pinned == pinned {
        Plan::Nothing
    } else if !window.floating {
        Plan::NeedsFloating
    } else {
        Plan::Toggle(window.address.clone())
    })
}

/// Hyprland 0.57 takes Lua through `eval`; one with an older style of config takes `dispatch`.
fn toggle(address: &str) -> Result<(), String> {
    let lua = format!("hl.dispatch(hl.dsp.window.pin({{ window = \"address:{address}\" }}))");
    let answer = send(&format!("/eval {lua}"))?;
    if answer == "ok" {
        return Ok(());
    }
    if answer != "unknown request" && !answer.starts_with("eval is only supported") {
        return Err(answer);
    }
    match send(&format!("/dispatch pin address:{address}"))?.as_str() {
        "ok" => Ok(()),
        other => Err(other.to_string()),
    }
}

fn clients() -> Result<Vec<Client>, String> {
    serde_json::from_str(&send("j/clients")?).map_err(|e| e.to_string())
}

pub(super) fn apply(pinned: bool) -> PinApplyResult {
    let result = |applied: bool, detail: &str| PinApplyResult {
        applied,
        limited: !applied,
        detail: detail.to_string(),
    };
    let pid = i64::from(std::process::id());
    let step = clients().map(|all| plan(&all, pid, pinned));
    match step {
        Ok(Some(Plan::Nothing)) => result(true, if pinned { "Pinned." } else { "Unpinned." }),
        Ok(Some(Plan::NeedsFloating)) => {
            result(false, "Only a floating window can be pinned. Make emobie float, then pin it again.")
        }
        Ok(Some(Plan::Toggle(address))) => match toggle(&address) {
            Ok(()) => result(true, if pinned { "Pinned." } else { "Unpinned." }),
            Err(err) => {
                eprintln!("[EMOBIE-012] Hyprland did not pin the window: {err}");
                result(false, "Hyprland did not pin the window.")
            }
        },
        Ok(None) => result(!pinned, "emobie's window isn't open yet. Pin it again."),
        Err(err) => {
            eprintln!("[EMOBIE-012] Hyprland did not list its windows: {err}");
            result(!pinned, "Hyprland did not answer. Try the pin again.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENTS: &str = r#"[
        {"address":"0x1","pid":10,"floating":false,"pinned":false,"title":"a"},
        {"address":"0x2","pid":20,"floating":true,"pinned":false},
        {"address":"0x3","pid":30,"floating":true,"pinned":true}
    ]"#;

    fn plan_for(pid: i64, pinned: bool) -> Option<Plan> {
        plan(&serde_json::from_str::<Vec<Client>>(CLIENTS).unwrap(), pid, pinned)
    }

    #[test]
    fn toggles_only_when_it_changes_something() {
        assert_eq!(plan_for(20, true), Some(Plan::Toggle("0x2".into())));
        assert_eq!(plan_for(30, true), Some(Plan::Nothing));
        assert_eq!(plan_for(30, false), Some(Plan::Toggle("0x3".into())));
        assert_eq!(plan_for(20, false), Some(Plan::Nothing));
    }

    #[test]
    fn a_tiled_window_has_to_float_first() {
        assert_eq!(plan_for(10, true), Some(Plan::NeedsFloating));
        assert_eq!(plan_for(10, false), Some(Plan::Nothing));
    }

    #[test]
    fn no_window_yet() {
        assert_eq!(plan_for(99, true), None);
    }
}
