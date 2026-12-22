//! The window's first frames in the theme's colours.
//!
//! WebKit needs about half a second before the page is drawn, and the page asks for the theme
//! only once its script runs. Until then the window was grey, then white, then light, and only
//! then dark. So the window is created here, not from tauri.conf.json: with the theme's
//! background, and with a script that puts the theme on `<html>` before the page is read. The
//! front end (useTheme, useUqTokens) takes over from there and follows changes.

use serde_json::Value;
use tauri::window::Color;
use tauri::{App, Theme, WebviewWindow, WebviewWindowBuilder};

/// emobie's own `--bg`, light and dark (src/styles/tokens.css).
const LIGHT: Color = Color(0xf3, 0xf6, 0xf4, 255);
const DARK: Color = Color(0x10, 0x18, 0x16, 255);
/// The colours of `tokens.json` the page uses.
const COLOURS: [&str; 12] = [
    "bg", "surface", "surface_alt", "overlay", "text", "text_muted", "accent", "accent_text",
    "border", "success", "warning", "error",
];

/// A `#rrggbb` or `#rrggbbaa` value; anything else is left out, so a broken or hostile tokens
/// file can't put anything into the script.
fn colour(value: &Value) -> Option<(&str, Color)> {
    let text = value.as_str()?;
    let hex = text.strip_prefix('#')?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((text, Color(part(0)?, part(2)?, part(4)?, 255)))
}

/// uQ's tokens as far as the first frames need them.
struct Uq {
    dark: bool,
    background: Color,
    /// JavaScript that sets the colours on `r` (`<html>`), as `uq-tokens.js` does later.
    script: String,
}

fn uq(tokens: Option<&str>) -> Option<Uq> {
    let tokens: Value = serde_json::from_str(tokens?).ok()?;
    let variant = tokens.get("variant")?.as_str().filter(|v| matches!(*v, "dark" | "light"))?;
    let colours = tokens.get("colors")?;
    let (_, background) = colour(colours.get("bg")?)?;
    let mut script = format!("r.setAttribute('data-uq-variant','{variant}');");
    for key in COLOURS {
        if let Some((text, _)) = colours.get(key).and_then(colour) {
            script += &format!("r.style.setProperty('--uq-{}','{text}');", key.replace('_', "-"));
        }
    }
    Some(Uq { dark: variant == "dark", background, script })
}

/// What the window opens with: its background (None: the system's light or dark decides) and the
/// script. `pref` is the theme setting; only "system" follows uQ, as in src/lib/uqTheme.ts.
fn first_paint(tokens: Option<&str>, pref: &str) -> (Option<Color>, String) {
    let uq = uq(tokens);
    let (background, theme) = match (pref, &uq) {
        ("light", _) => (Some(LIGHT), "'light'"),
        ("dark", _) => (Some(DARK), "'dark'"),
        (_, Some(uq)) => (Some(uq.background), if uq.dark { "'dark'" } else { "'light'" }),
        _ => (None, "matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light'"),
    };
    let pref = if matches!(pref, "light" | "dark") { pref } else { "system" };
    let colours = uq.map(|uq| uq.script).unwrap_or_default();
    let script = format!(
        "(()=>{{const r=document.documentElement;if(!r)return;{colours}\
         r.dataset.themePref='{pref}';r.dataset.theme={theme};}})();"
    );
    (background, script)
}

/// Creates the window of tauri.conf.json (`"create": false` there), still hidden.
pub fn create_window(app: &App) -> tauri::Result<WebviewWindow> {
    let config = &app.config().app.windows[0];
    let (background, script) =
        first_paint(crate::uq_tokens::uq_tokens().as_deref(), &crate::prefs::theme());
    let mut builder = WebviewWindowBuilder::from_config(app, config)?.initialization_script(script);
    if let Some(background) = background {
        builder = builder.background_color(background);
    }
    let window = builder.build()?;
    if background.is_none() {
        let dark = matches!(window.theme(), Ok(Theme::Dark));
        let _ = window.set_background_color(Some(if dark { DARK } else { LIGHT }));
    }
    Ok(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKENS: &str = r##"{"variant":"dark","colors":{"bg":"#1b1b1d","text_muted":"#a0a0a0ff",
        "accent":"red');alert(1);('"}}"##;

    #[test]
    fn system_takes_uqs_colours_and_only_real_ones() {
        let (background, script) = first_paint(Some(TOKENS), "system");
        assert_eq!(background, Some(Color(0x1b, 0x1b, 0x1d, 255)));
        assert!(script.contains("setAttribute('data-uq-variant','dark')"));
        assert!(script.contains("'--uq-text-muted','#a0a0a0ff'"));
        assert!(script.contains("r.dataset.theme='dark'"));
        assert!(!script.contains("alert"));
    }

    #[test]
    fn a_picked_theme_wins_over_uqs() {
        let (background, script) = first_paint(Some(TOKENS), "light");
        assert_eq!(background, Some(LIGHT));
        assert!(script.contains("r.dataset.themePref='light';r.dataset.theme='light'"));
    }

    #[test]
    fn without_uq_the_system_decides() {
        for tokens in [None, Some("{"), Some(r##"{"variant":"dark","colors":{"bg":"blue"}}"##)] {
            let (background, script) = first_paint(tokens, "something else");
            assert_eq!(background, None);
            assert!(!script.contains("data-uq-variant"));
            assert!(script.contains("themePref='system'") && script.contains("matchMedia"));
        }
    }
}
