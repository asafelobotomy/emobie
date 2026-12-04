//! The update notice: is there a newer release on GitHub? emobie only tells; the update itself
//! comes from where emobie was installed (pacman and the AUR, or a rebuild from source).

mod install_kind;

use serde::{Deserialize, Serialize};

pub use install_kind::InstallKind;

const REPO: &str = "asafelobotomy/emobie";
const USER_AGENT: &str = concat!("emobie/", env!("CARGO_PKG_VERSION"));
/// ureq's default agent has no timeouts, so a stalled connection would hang forever.
fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_send_request(Some(std::time::Duration::from_secs(30)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        .timeout_recv_body(Some(std::time::Duration::from_secs(60)))
        .build()
        .into()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current: String,
    pub latest: Option<String>,
    pub newer_available: bool,
    pub release_url: Option<String>,
    pub detail: String,
    pub install_kind: InstallKind,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    draft: bool,
    prerelease: bool,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches('v');
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts
        .next()
        .unwrap_or("0")
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()?;
    Some((major, minor, patch))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn offline_result(current: String, detail: &str, kind: InstallKind) -> UpdateCheckResult {
    UpdateCheckResult {
        current,
        latest: None,
        newer_available: false,
        release_url: None,
        detail: detail.into(),
        install_kind: kind,
    }
}

#[tauri::command]
pub async fn check_for_updates() -> UpdateCheckResult {
    tauri::async_runtime::spawn_blocking(check_for_updates_blocking)
        .await
        .unwrap_or_else(|_| {
            offline_result(
                env!("CARGO_PKG_VERSION").to_string(),
                "Update check failed.",
                install_kind::detect_install_kind(),
            )
        })
}

fn check_for_updates_blocking() -> UpdateCheckResult {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let kind = install_kind::detect_install_kind();
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");

    let response = http_agent()
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call();

    let Ok(response) = response else {
        return offline_result(current, "Could not reach GitHub Releases.", kind);
    };

    let Ok(release) = response.into_body().read_json::<GithubRelease>() else {
        return offline_result(current, "Unexpected GitHub Releases response.", kind);
    };

    if release.draft || release.prerelease {
        return offline_result(current, "No stable release found.", kind);
    }

    let latest = release.tag_name.trim_start_matches('v').to_string();
    let newer = is_newer(&latest, &current);
    UpdateCheckResult {
        newer_available: newer,
        release_url: Some(release.html_url),
        detail: if !newer {
            format!("Up to date (v{current})")
        } else if kind == InstallKind::System {
            format!(
                "Update available: v{latest}. It arrives with your system updates: run bindleup, or your AUR helper."
            )
        } else {
            format!("Update available: v{latest}")
        },
        install_kind: kind,
        latest: Some(latest),
        current,
    }
}

#[tauri::command]
pub fn open_release_page(url: String) -> Result<(), String> {
    const BASE: &str = "https://github.com/asafelobotomy/emobie";
    let allowed = url == BASE
        || url.strip_prefix(BASE).is_some_and(|rest| {
            rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('#')
        });
    if !allowed || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Refusing to open unexpected URL.".into());
    }
    open::that(url).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::{is_newer, parse_semver};

    #[test]
    fn parses_semver_tags() {
        assert_eq!(parse_semver("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_semver("0.6.4"), Some((0, 6, 4)));
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.7.0", "0.6.4"));
        assert!(!is_newer("0.6.4", "0.6.4"));
        assert!(!is_newer("0.6.3", "0.6.4"));
    }
}
