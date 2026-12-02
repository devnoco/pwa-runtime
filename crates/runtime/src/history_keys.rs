//! Back and forward for app windows, which have no browser toolbar. WebView2 already reloads on F5 and
//! Ctrl+R, but does not go back or forward on Alt+Left/Right or the mouse's back and forward buttons.
//!
//! A script in the top-level document handles them. It runs after the page's own handlers and does
//! nothing when the page already used the event (`preventDefault`), so apps that bind these keys keep them.

pub(crate) const SCRIPT: &str = r#"(() => {
  if (window.top !== window) return;
  const stepFor = (e) => {
    if (e.key === "BrowserBack") return -1;
    if (e.key === "BrowserForward") return 1;
    if (!e.altKey || e.ctrlKey || e.shiftKey || e.metaKey) return 0;
    if (e.key === "ArrowLeft") return -1;
    if (e.key === "ArrowRight") return 1;
    return 0;
  };
  addEventListener("keydown", (e) => {
    const step = stepFor(e);
    if (!step || e.defaultPrevented || e.repeat) return;
    e.preventDefault();
    history.go(step);
  });
  addEventListener("mouseup", (e) => {
    if ((e.button !== 3 && e.button !== 4) || e.defaultPrevented) return;
    e.preventDefault();
    history.go(e.button === 3 ? -1 : 1);
  });
})();"#;
