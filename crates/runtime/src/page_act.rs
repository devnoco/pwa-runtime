//! Acting in an app's page for an AI assistant (`pwa-runtime mcp` click, type_text, press_key, scroll,
//! navigate, run_script), for apps whose user allowed it.
//!
//! The assistant's server writes the action to `<token>.req.json` in the reply folder and asks the hub
//! over the usual IPC; the hub runs it through the WebView's DevTools protocol, so clicks and keys arrive
//! as real input, and writes the outcome to `<token>.json` (see `page_read`). Every action shows a
//! banner in the page saying an assistant is acting.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::HSTRING;
use wry::WebViewExtWindows;

use crate::page_read;

/// Where the request for `token` waits.
pub fn request_path(token: &str) -> Result<std::path::PathBuf> {
    if !page_read::is_valid_token(token) {
        bail!("invalid token");
    }
    Ok(page_read::reply_dir()?.join(format!("{token}.req.json")))
}

/// Shown at the top of the page for a few seconds after each action. It ignores the pointer, so it
/// never takes a click meant for the page.
const BANNER: &str = r#"(() => {
  const ID = "__pwaRuntimeAiBanner";
  let bar = document.getElementById(ID);
  if (!bar) {
    bar = document.createElement("div");
    bar.id = ID;
    bar.setAttribute("role", "status");
    bar.style.cssText = "position:fixed;top:0;left:0;right:0;z-index:2147483647;pointer-events:none;" +
      "padding:6px 12px;font:600 13px/1.4 system-ui,sans-serif;text-align:center;color:#fff;" +
      "background:rgba(49,130,246,.92);box-shadow:0 1px 4px rgba(0,0,0,.2)";
    (document.body || document.documentElement).appendChild(bar);
  }
  bar.textContent = (navigator.language || "").startsWith("ko")
    ? "AI 도우미가 이 앱을 조작하고 있어요"
    : "An AI assistant is acting in this app";
  clearTimeout(window.__pwaRuntimeAiBannerTimer);
  window.__pwaRuntimeAiBannerTimer = setTimeout(() => bar.remove(), 4000);
})()"#;

/// Finds the element a click or typing aims at, scrolls it into view and returns its center in CSS
/// pixels, or `{ error }`. `selector` is a CSS selector; `text` matches what a person reads on a
/// button or link (exact first, then contained).
fn locate_script(selector: Option<&str>, text: Option<&str>) -> String {
    format!(
        r#"(() => {{
  const selector = {selector};
  const text = {text};
  const visible = (el) => {{ const r = el.getBoundingClientRect(); const s = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none"; }};
  let el = null;
  if (selector) {{
    el = [...document.querySelectorAll(selector)].find(visible) || null;
    if (!el) return {{ error: "No visible element matches the selector " + selector }};
  }} else {{
    const want = text.trim().toLowerCase();
    const candidates = [...document.querySelectorAll(
      "a, button, input, textarea, select, label, summary, option, [role], [onclick], [tabindex], [contenteditable=true]"
    )].filter(visible);
    const label = (e) => (e.innerText || e.value || e.getAttribute("aria-label") || e.title || e.placeholder || "").trim().toLowerCase();
    el = candidates.find((e) => label(e) === want) || candidates.find((e) => label(e).includes(want));
    if (!el) return {{ error: "No visible button, link or field shows the text " + JSON.stringify(text) }};
  }}
  el.scrollIntoView({{ block: "center", inline: "center" }});
  const r = el.getBoundingClientRect();
  const what = (el.innerText || el.value || el.getAttribute("aria-label") || el.tagName).trim().slice(0, 80);
  return {{ x: r.left + r.width / 2, y: r.top + r.height / 2, tag: el.tagName.toLowerCase(), what }};
}})()"#,
        selector = serde_json::to_string(&selector).unwrap_or_else(|_| "null".into()),
        text = serde_json::to_string(&text).unwrap_or_else(|_| "null".into()),
    )
}

type Done = Box<dyn FnOnce(Result<Value>)>;

/// Calls one DevTools protocol method and hands its JSON result (or the failure) to `then`.
fn cdp(core: &ICoreWebView2, method: &str, params: Value, then: Done) {
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json| {
            then(
                result.map_err(anyhow::Error::from).and_then(|()| {
                    serde_json::from_str(&json).context("unreadable DevTools reply")
                }),
            );
            Ok(())
        }));
    // SAFETY: a call on the live WebView from its UI thread; the strings live through the call.
    let called = unsafe {
        core.CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &HSTRING::from(params.to_string()),
            &handler,
        )
    };
    if let Err(e) = called {
        // The handler never runs, so report the failure here.
        log::warn!("DevTools call {method} failed: {e}");
    }
}

/// Evaluates `expression` in the page and returns its value (`returnByValue`), or the page's exception.
fn evaluate(core: &ICoreWebView2, expression: &str, then: Done) {
    let params = json!({
        "expression": expression,
        "returnByValue": true,
        "awaitPromise": true,
        "userGesture": true,
    });
    cdp(
        core,
        "Runtime.evaluate",
        params,
        Box::new(move |reply| {
            then(reply.and_then(|r| {
                if let Some(details) = r.get("exceptionDetails") {
                    let message = details
                        .pointer("/exception/description")
                        .or_else(|| details.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or("the script threw an exception");
                    bail!("{message}");
                }
                Ok(r.pointer("/result/value").cloned().unwrap_or(Value::Null))
            }))
        }),
    );
}

/// Presses and releases the left button at (x, y) in CSS pixels, as real input.
fn click_at(core: ICoreWebView2, x: f64, y: f64, then: Done) {
    let event = move |kind: &str| json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 });
    let moved = json!({ "type": "mouseMoved", "x": x, "y": y });
    let (core2, core3) = (core.clone(), core.clone());
    cdp(
        &core,
        "Input.dispatchMouseEvent",
        moved,
        Box::new(move |r| match r {
            Err(e) => then(Err(e)),
            Ok(_) => cdp(
                &core2,
                "Input.dispatchMouseEvent",
                event("mousePressed"),
                Box::new(move |r| match r {
                    Err(e) => then(Err(e)),
                    Ok(_) => cdp(
                        &core3,
                        "Input.dispatchMouseEvent",
                        event("mouseReleased"),
                        Box::new(move |r| then(r.map(|_| json!({ "x": x, "y": y })))),
                    ),
                }),
            ),
        }),
    );
}

/// The DevTools key fields for a named key.
fn key_fields(key: &str) -> Option<Value> {
    let (code, vk, text) = match key {
        "Enter" => ("Enter", 13, Some("\r")),
        "Tab" => ("Tab", 9, None),
        "Escape" => ("Escape", 27, None),
        "Backspace" => ("Backspace", 8, None),
        "Delete" => ("Delete", 46, None),
        "Space" | " " => ("Space", 32, Some(" ")),
        "ArrowUp" => ("ArrowUp", 38, None),
        "ArrowDown" => ("ArrowDown", 40, None),
        "ArrowLeft" => ("ArrowLeft", 37, None),
        "ArrowRight" => ("ArrowRight", 39, None),
        "Home" => ("Home", 36, None),
        "End" => ("End", 35, None),
        "PageUp" => ("PageUp", 33, None),
        "PageDown" => ("PageDown", 34, None),
        _ => return None,
    };
    let key = if key == "Space" { " " } else { key };
    let mut fields = json!({ "key": key, "code": code, "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk });
    if let Some(text) = text {
        fields["text"] = json!(text);
    }
    Some(fields)
}

/// Runs the action in `request` and writes the outcome to the token's reply.
pub(crate) fn run(webview: &wry::WebView, token: &str, request: Value) -> Result<()> {
    // SAFETY: reads the WebView behind the live controller on the UI thread.
    let core = unsafe { webview.controller().CoreWebView2()? };
    let action = request
        .get("action")
        .and_then(Value::as_str)
        .context("no action")?
        .to_string();
    let reply_token = token.to_string();
    let finish: Done = Box::new(move |outcome: Result<Value>| {
        let json = match outcome {
            Ok(value) => json!({ "done": true, "result": value }).to_string(),
            Err(e) => page_read::error_json(&format!("{e:#}")),
        };
        page_read::write_reply(&reply_token, &json);
    });
    let s = |key: &str| request.get(key).and_then(Value::as_str).map(str::to_string);
    let n = |key: &str| request.get(key).and_then(Value::as_f64);
    // Every action first shows the banner, then does its work.
    let banner_core = core.clone();
    let then_act: Box<dyn FnOnce()> = match action.as_str() {
        "click" => {
            let (selector, text, x, y) = (s("selector"), s("text"), n("x"), n("y"));
            Box::new(move || match (x, y) {
                (Some(x), Some(y)) => {
                    // Screenshot pixels are device pixels; input wants CSS pixels.
                    let c = core.clone();
                    evaluate(
                        &core,
                        "devicePixelRatio",
                        Box::new(move |dpr| {
                            let dpr = dpr
                                .ok()
                                .and_then(|v| v.as_f64())
                                .filter(|d| *d > 0.0)
                                .unwrap_or(1.0);
                            click_at(c, x / dpr, y / dpr, finish);
                        }),
                    );
                }
                _ => {
                    let c = core.clone();
                    evaluate(
                        &core,
                        &locate_script(selector.as_deref(), text.as_deref()),
                        Box::new(move |found| match found {
                            Err(e) => finish(Err(e)),
                            Ok(found) => match found.get("error").and_then(Value::as_str) {
                                Some(message) => finish(Err(anyhow::anyhow!("{message}"))),
                                None => {
                                    let (x, y) = (
                                        found.get("x").and_then(Value::as_f64).unwrap_or(0.0),
                                        found.get("y").and_then(Value::as_f64).unwrap_or(0.0),
                                    );
                                    click_at(c, x, y, Box::new(move |r| finish(r.map(|_| found))));
                                }
                            },
                        }),
                    );
                }
            })
        }
        "type_text" => {
            let (selector, text) = (s("selector"), s("text").unwrap_or_default());
            Box::new(move || {
                let insert = move |c: ICoreWebView2, finish: Done| {
                    let typed = text.chars().count();
                    cdp(
                        &c,
                        "Input.insertText",
                        json!({ "text": text }),
                        Box::new(move |r| finish(r.map(|_| json!({ "typed": typed })))),
                    );
                };
                match selector {
                    None => insert(core, finish),
                    Some(selector) => {
                        // Click the field first, so it gets focus the way a person's click gives it.
                        let c = core.clone();
                        evaluate(
                            &core,
                            &locate_script(Some(&selector), None),
                            Box::new(move |found| match found {
                                Err(e) => finish(Err(e)),
                                Ok(found) => match found.get("error").and_then(Value::as_str) {
                                    Some(message) => finish(Err(anyhow::anyhow!("{message}"))),
                                    None => {
                                        let x =
                                            found.get("x").and_then(Value::as_f64).unwrap_or(0.0);
                                        let y =
                                            found.get("y").and_then(Value::as_f64).unwrap_or(0.0);
                                        let c2 = c.clone();
                                        click_at(
                                            c,
                                            x,
                                            y,
                                            Box::new(move |r| match r {
                                                Err(e) => finish(Err(e)),
                                                Ok(_) => insert(c2, finish),
                                            }),
                                        );
                                    }
                                },
                            }),
                        );
                    }
                }
            })
        }
        "press_key" => {
            let key = s("key").unwrap_or_default();
            let Some(fields) = key_fields(&key) else {
                bail!(
                    "unknown key {key:?}; use Enter, Tab, Escape, Backspace, Delete, Space, ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Home, End, PageUp or PageDown"
                );
            };
            Box::new(move || {
                let mut down = fields.clone();
                down["type"] = json!(if fields.get("text").is_some() {
                    "keyDown"
                } else {
                    "rawKeyDown"
                });
                let mut up = fields;
                up["type"] = json!("keyUp");
                if let Some(o) = up.as_object_mut() {
                    o.remove("text");
                }
                let c = core.clone();
                cdp(
                    &core,
                    "Input.dispatchKeyEvent",
                    down,
                    Box::new(move |r| match r {
                        Err(e) => finish(Err(e)),
                        Ok(_) => cdp(
                            &c,
                            "Input.dispatchKeyEvent",
                            up,
                            Box::new(move |r| finish(r.map(|_| json!({ "pressed": key })))),
                        ),
                    }),
                );
            })
        }
        "scroll" => {
            let (dx, dy) = (n("dx").unwrap_or(0.0), n("dy").unwrap_or(0.0));
            Box::new(move || {
                let c = core.clone();
                evaluate(
                    &core,
                    "[innerWidth / 2, innerHeight / 2]",
                    Box::new(move |center| {
                        let center = center.unwrap_or(json!([100, 100]));
                        let x = center.get(0).and_then(Value::as_f64).unwrap_or(100.0);
                        let y = center.get(1).and_then(Value::as_f64).unwrap_or(100.0);
                        cdp(
                            &c,
                            "Input.dispatchMouseEvent",
                            json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy }),
                            Box::new(move |r| finish(r.map(|_| json!({ "dx": dx, "dy": dy })))),
                        );
                    }),
                );
            })
        }
        "navigate" => {
            let to = s("to").context("navigate needs `to`")?;
            // Say what was asked rather than the protocol's internals (frame IDs and the like).
            let went = json!({ "to": to });
            let finish: Done = Box::new(move |r: Result<Value>| finish(r.map(|_| went)));
            Box::new(move || match to.as_str() {
                "back" => evaluate(&core, "history.back(), true", finish),
                "forward" => evaluate(&core, "history.forward(), true", finish),
                "reload" => cdp(&core, "Page.reload", json!({}), finish),
                url => cdp(
                    &core,
                    "Page.navigate",
                    json!({ "url": url }),
                    Box::new(move |r: Result<Value>| {
                        // A navigation the page refuses (bad address, blocked) comes back as errorText.
                        let failed = r
                            .as_ref()
                            .ok()
                            .and_then(|v| v.get("errorText"))
                            .and_then(Value::as_str)
                            .filter(|e| !e.is_empty())
                            .map(str::to_string);
                        finish(match failed {
                            Some(e) => Err(anyhow::anyhow!("could not open the address: {e}")),
                            None => r,
                        })
                    }),
                ),
            })
        }
        "run_script" => {
            let code = s("code").context("run_script needs `code`")?;
            Box::new(move || {
                evaluate(
                    &core,
                    &code,
                    Box::new(move |r| {
                        finish(r.map(|value| {
                            let text = value.to_string();
                            if text.len() > 60_000 {
                                json!({ "value": format!("{}…", &text[..text.floor_char_boundary(60_000)]), "truncated": true })
                            } else {
                                json!({ "value": value })
                            }
                        }))
                    }),
                );
            })
        }
        other => bail!("unknown action {other}"),
    };
    evaluate(&banner_core, BANNER, Box::new(move |_| then_act()));
    Ok(())
}

/// Waits until `text` shows in the page (or an element matches `selector`), or with `gone`, until it
/// no longer does; gives up after `timeout_ms` (default 10 s, at most 30 s). Read-only: no banner,
/// no input, so it needs only read access.
pub(crate) fn wait(webview: &wry::WebView, token: &str, request: Value) -> Result<()> {
    // SAFETY: reads the WebView behind the live controller on the UI thread.
    let core = unsafe { webview.controller().CoreWebView2()? };
    let text = request
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string);
    let selector = request
        .get("selector")
        .and_then(Value::as_str)
        .map(str::to_string);
    if text.is_none() && selector.is_none() {
        bail!("wait_for needs `text` or `selector`");
    }
    let gone = request
        .get("gone")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let timeout = request
        .get("timeout_ms")
        .and_then(Value::as_u64)
        .unwrap_or(10_000)
        .clamp(100, 30_000);
    let script = format!(
        r#"new Promise((resolve) => {{
  const text = {text}, selector = {selector}, gone = {gone}, timeout = {timeout};
  const started = performance.now();
  const present = () => selector
    ? !!document.querySelector(selector)
    : (document.body ? document.body.innerText : "").includes(text);
  const tick = () => {{
    const ms = Math.round(performance.now() - started);
    if (present() !== gone) return resolve({{ met: true, ms }});
    if (ms >= timeout) return resolve({{ met: false, ms }});
    setTimeout(tick, 150);
  }};
  tick();
}})"#,
        text = serde_json::to_string(&text).unwrap_or_else(|_| "null".into()),
        selector = serde_json::to_string(&selector).unwrap_or_else(|_| "null".into()),
    );
    let reply_token = token.to_string();
    evaluate(
        &core,
        &script,
        Box::new(move |outcome| {
            let json = match outcome {
                Ok(value) => json!({ "done": true, "result": value }).to_string(),
                Err(e) => page_read::error_json(&format!("{e:#}")),
            };
            page_read::write_reply(&reply_token, &json);
        }),
    );
    Ok(())
}
