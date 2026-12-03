//! Back, forward and home for app windows, which have no browser toolbar. WebView2 already reloads on F5
//! and Ctrl+R, but does not go back or forward on Alt+Left/Right or the mouse's back and forward buttons.
//! Alt+Home goes to the app's start page, the way back from another site the app has wandered to.
//!
//! A script in the top-level document handles them. It runs after the page's own handlers and does
//! nothing when the page already used the event (`preventDefault`), so apps that bind these keys keep them.

/// The script for an app whose start page is `home`.
pub(crate) fn script(home: &str) -> String {
    // A JSON string is a valid JavaScript string literal, quotes and all.
    let home = serde_json::to_string(home).unwrap_or_else(|_| "\"/\"".into());
    SCRIPT.replace("HOME_URL", &home)
}

const SCRIPT: &str = r#"(() => {
  if (window.top !== window) return;
  const home = HOME_URL;
  const actionFor = (e) => {
    if (e.key === "BrowserBack") return -1;
    if (e.key === "BrowserForward") return 1;
    if (!e.altKey || e.ctrlKey || e.shiftKey || e.metaKey) return 0;
    if (e.key === "ArrowLeft") return -1;
    if (e.key === "ArrowRight") return 1;
    if (e.key === "Home") return "home";
    return 0;
  };
  addEventListener("keydown", (e) => {
    const action = actionFor(e);
    if (!action || e.defaultPrevented || e.repeat) return;
    e.preventDefault();
    if (action === "home") location.href = home;
    else history.go(action);
  });
  addEventListener("mouseup", (e) => {
    if ((e.button !== 3 && e.button !== 4) || e.defaultPrevented) return;
    e.preventDefault();
    history.go(e.button === 3 ? -1 : 1);
  });
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_page_is_a_safe_string_literal() {
        let script = script(r#"https://example.test/?q="x"</script>"#);
        assert!(script.contains(r#"const home = "https://example.test/?q=\"x\"</script>";"#));
        assert!(!script.contains("HOME_URL"));
    }
}
