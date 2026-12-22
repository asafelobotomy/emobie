//! What the window reports as not working: logged with the app's other problems, so uQ's
//! Settings › Problems can explain it. Before, it reached only the web view's console.

/// Longer reports are cut: a message is a line or two, never a dump.
const MAX: usize = 500;

/// `message` if it starts with one of emobie's codes (`[EMOBIE-012] …`), cut to [`MAX`]
/// characters. The window sends nothing else.
fn accepted(message: &str) -> Option<String> {
    let (number, rest) = message.strip_prefix("[EMOBIE-")?.split_once("] ")?;
    let coded = number.len() == 3 && number.bytes().all(|b| b.is_ascii_digit());
    (coded && !rest.trim().is_empty()).then(|| message.chars().take(MAX).collect())
}

#[tauri::command]
pub fn log_problem(message: String) {
    if let Some(message) = accepted(&message) {
        // The code is the window's (src/lib/problem.ts). uq-diag: passed on
        crate::uq_problem::warn("emobie", &message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_coded_messages_are_logged() {
        assert_eq!(
            accepted("[EMOBIE-012] could not quit: busy").as_deref(),
            Some("[EMOBIE-012] could not quit: busy")
        );
        for bad in ["", "busy", "[EMOBIE-012]", "[EMOBIE-012] ", "[EMOBIE-1x2] a", "[OTHER-001] a"] {
            assert_eq!(accepted(bad), None, "{bad}");
        }
        let long = format!("[EMOBIE-012] {}", "é".repeat(2 * MAX));
        assert_eq!(accepted(&long).map(|m| m.chars().count()), Some(MAX));
    }
}
