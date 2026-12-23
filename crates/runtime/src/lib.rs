//! pwa-runtime core: shows PWAs in WebView2 windows and manages each window's lifecycle.
//!
//! Run modes
//! - **Hub mode** (`run_hub`): one hub process per user session owns every installed app window.
//!   Apps share one WebView2 user data folder, with cookies and storage kept apart by **per-app profiles**.
//!   Browser, GPU and network processes are shared; each app gets its own renderer.
//! - **Standalone mode** (`run`): for development. Runs one app with its own data folder and no IPC.
//!
//! Window states
//! - Active: the window is visible. WebView2 memory level Normal.
//! - Idle: the window is minimized. The WebView is hidden (`visibilitychange` → hidden) and the memory level drops to Low.
//!   It hibernates once it has been minimized and quiet for the hibernate delay: never while it plays sound,
//!   uses the camera, microphone or screen capture, or downloads a file (see `activity.rs`).
//! - Unloading: about to hibernate or close. Navigates to `about:blank` to deliver `pagehide`/`unload`, then releases the WebView.
//! - Hibernated: this window's WebView is released. When every window is hibernated, all WebView2 processes exit.

mod activity;
mod history_keys;
pub mod hub;
pub mod locale;
pub mod memory;
pub mod page_act;
pub mod page_read;
pub mod panel;
mod placement;
pub mod policy;
mod theme_color;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use log::{info, warn};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Window, WindowBuilder, WindowId};
use wry::{
    MemoryUsageLevel, NewWindowResponse, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};

pub use panel::{HubControl, Panel, PanelSpec};
pub use policy::{AppOrigin, validate_start_url};
pub use wry::webview_version;

/// Lower bound for the hibernate delay, leaving time for saves started right after hiding to finish.
pub const MIN_HIBERNATE_AFTER: Duration = Duration::from_secs(5);
/// Maximum time to wait for `pagehide`/`unload` handling.
pub const UNLOAD_TIMEOUT: Duration = Duration::from_secs(3);
/// Minimum time a page stays hidden (visibilitychange hidden) before it is navigated away.
/// IndexedDB writes started in pagehide were observed not to finish once the document goes away.
/// Apps that save when hidden (such as Memo) finish their writes within this time.
pub const SETTLE_BEFORE_UNLOAD: Duration = Duration::from_secs(1);
const BLANK: &str = "about:blank";

/// How to run one app.
/// WebView2 browser process arguments for every WebView, apps and the manager alike: WebViews that share a
/// data directory must be created with the same arguments.
/// - wry's defaults: no out-of-process Office and PDF UI, no SmartScreen.
/// - No DirectComposition: each window draws into its own swap chain instead of a composition surface. With
///   five apps open this took the GPU process from about 140 to 28 MiB and the whole engine below Chrome
///   with the same sites (docs/benchmarks), with the same pixels on screen.
pub const BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-direct-composition";

#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Start URL (already validated).
    pub start_url: url::Url,
    pub app_id: String,
    /// WebView2 user data directory. In hub mode every app uses the same path.
    pub data_dir: PathBuf,
    /// WebView2 profile name. Keeps storage apart between apps that share a data directory.
    pub profile: Option<String>,
    /// Hibernate this long after minimizing (at least `MIN_HIBERNATE_AFTER`). `None` disables hibernation.
    pub hibernate_after: Option<Duration>,
    /// WebView2 browser process arguments; `None` uses [`BROWSER_ARGS`]. (Apps sharing a data directory must use the same value.)
    pub browser_args: Option<String>,
    /// Initial window size (logical pixels), used until the window has a remembered placement.
    pub window_size: (u32, u32),
    /// File that remembers the window's position, size and maximized state between runs.
    /// `None` opens every time at `window_size`.
    pub window_state: Option<PathBuf>,
    /// Window and taskbar icon (.ico). Default icon if none.
    pub icon_path: Option<PathBuf>,
    /// AI assistants may read the page (`pwa-runtime mcp` read_page); the user turns it on per app.
    pub ai_read: bool,
    /// AI assistants may also act in the page (`pwa-runtime mcp` click, type, navigate, run_script).
    pub ai_control: bool,
}

/// Looks up an app's config by ID (used when the hub is asked to open another app).
pub type AppResolver = Box<dyn Fn(&str) -> Result<AppConfig>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnloadReason {
    Hibernate,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleState {
    Active,
    Idle,
    Unloading(UnloadReason),
    Hibernated,
    Closed,
}

#[derive(Debug)]
pub(crate) enum UserEvent {
    TitleChanged(WindowId, String),
    PageLoadFinished(WindowId, String),
    /// Another launcher process or a panel asked to open an app.
    OpenApp(String),
    /// Hibernate minimized apps now.
    SleepIdle,
    /// An app's hibernate delay changed (`None`: never). Applies to its open window right away.
    SetHibernateAfter(String, Option<Duration>),
    /// What AI assistants may do with an app changed (read its page, act in it). Applies to its open
    /// window right away.
    SetAiAccess {
        app_id: String,
        read: bool,
        control: bool,
    },
    /// An AI assistant asked for an app's page, console or screenshot; the reply goes to the token's
    /// file (see `page_read`).
    ReadPage {
        app_id: String,
        token: String,
        kind: page_read::ReadKind,
    },
    /// Find out which engine processes serve which app (for the manager's memory figures).
    SurveyProcesses,
    /// Close every app window, as if the user closed each one. With `panel`, the panel closes too, so
    /// the hub exits and lets go of the engine folder.
    CloseAll {
        panel: bool,
    },
    /// Open a panel (the manager).
    OpenPanel,
    /// IPC message from a panel page.
    PanelMessage(String),
    /// An app page's theme-color changed.
    ThemeColor(WindowId, theme_color::ThemeColor),
    /// An app page started or stopped something that hibernating would interrupt.
    Activity(WindowId, activity::Activity),
}

/// The first window the hub opens.
pub enum HubStart {
    App(String),
    Panel,
}

pub struct HubOptions {
    pub resolver: AppResolver,
    pub panel: Option<PanelSpec>,
    /// File for recording each app's state (read by the manager).
    pub state_file: Option<PathBuf>,
}

/// AppUserModelID for taskbar grouping and pinning. Shortcuts and windows must use the same value.
/// Format: `PwaRuntime.<app_id>` (app_id is `[a-z0-9._-]`, max 64 chars, well within the 128-char limit)
pub fn app_user_model_id(app_id: &str) -> String {
    format!("PwaRuntime.{app_id}")
}

/// Default data directory in standalone mode: `%LOCALAPPDATA%\pwa-runtime\dev\<app_id>\webview2`.
/// Kept apart from `apps\`, where the manager may delete leftover folders, so a profile used by
/// `pwa-runtime run` is never mistaken for one of them.
pub fn default_data_dir(app_id: &str) -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(base)
        .join("pwa-runtime")
        .join("dev")
        .join(app_id)
        .join("webview2"))
}

struct AppWindow {
    config: AppConfig,
    origin: AppOrigin,
    window: Window,
    webview: Option<WebView>,
    state: LifecycleState,
    idle_since: Option<Instant>,
    unload_deadline: Option<Instant>,
    /// After this time the page goes to about:blank. Until then it stays hidden so saves can finish.
    navigate_at: Option<Instant>,
    /// The user reopened the window while it was unloading; resume right after the release.
    resume_after_unload: bool,
    /// URL before hibernating. Resuming returns here (same origin only).
    resume_url: Option<String>,
    page_title: String,
    /// What the current page is doing that hibernating would interrupt.
    busy: activity::Busy,
}

impl AppWindow {
    fn id(&self) -> &str {
        &self.config.app_id
    }

    fn hibernate_after(&self) -> Option<Duration> {
        self.config
            .hibernate_after
            .map(|d| d.max(MIN_HIBERNATE_AFTER))
    }

    fn next_deadline(&self) -> Option<Instant> {
        match self.state {
            LifecycleState::Idle => self
                .busy
                .hibernate_at(self.idle_since?, self.hibernate_after()?),
            LifecycleState::Unloading(_) => self.navigate_at.or(self.unload_deadline),
            _ => None,
        }
    }

    fn build_webview(
        &self,
        ctx: &mut WebContext,
        proxy: &EventLoopProxy<UserEvent>,
        url: &str,
    ) -> Result<WebView> {
        let started = Instant::now();
        let wid = self.window.id();
        let app_id = self.config.app_id.clone();
        let popup_app_id = app_id.clone();
        let origin = self.origin.clone();
        let nav_origin = self.origin.clone();
        let title_proxy = proxy.clone();
        let load_proxy = proxy.clone();
        let color_proxy = proxy.clone();
        let color_origin = self.origin.clone();
        let activity_proxy = proxy.clone();

        let mut builder = WebViewBuilder::new_with_web_context(ctx)
            .with_url(url)
            .with_devtools(cfg!(debug_assertions))
            .with_document_title_changed_handler(move |title| {
                let _ = title_proxy.send_event(UserEvent::TitleChanged(wid, title));
            })
            .with_on_page_load_handler(move |event, url| {
                // Measured from WebView creation; used as the resume (Hibernated → Active) time metric.
                let kind = match event {
                    wry::PageLoadEvent::Started => "load-started",
                    wry::PageLoadEvent::Finished => "load-finished",
                };
                info!(
                    "[{app_id}] page {kind} at {} ms: {}",
                    started.elapsed().as_millis(),
                    policy::redact_url(&url)
                );
                if matches!(event, wry::PageLoadEvent::Finished) {
                    let _ = load_proxy.send_event(UserEvent::PageLoadFinished(wid, url));
                }
            })
            .with_initialization_script(theme_color::SCRIPT)
            .with_initialization_script(activity::SCRIPT)
            .with_initialization_script(page_read::CONSOLE_CAPTURE)
            .with_initialization_script(page_read::NETWORK_CAPTURE)
            .with_initialization_script(history_keys::script(self.config.start_url.as_str()))
            .with_ipc_handler(move |request| {
                // Only short messages from the app's own origin are handled: theme-color and capture state.
                let body = request.body();
                if body.len() > 64 || !color_origin.is_same_origin(&request.uri().to_string()) {
                    return;
                }
                if let Some(color) = theme_color::parse(body) {
                    let _ = color_proxy.send_event(UserEvent::ThemeColor(wid, color));
                } else if let Some(activity) = activity::parse(body) {
                    let _ = color_proxy.send_event(UserEvent::Activity(wid, activity));
                }
            })
            .with_navigation_handler(move |target| nav_origin.allow_navigation(&target))
            .with_new_window_req_handler(move |target, features| {
                // Sign-in popups ("Continue with Google") are opened with a size and report back through
                // window.opener, which a browser tab can't do. They open as a popup of this app, in its
                // profile. Some open about:blank first and set the address afterwards.
                let popup = features.size.is_some()
                    && (target == BLANK || origin.is_external_openable(&target));
                if popup {
                    info!("[{popup_app_id}] popup: {}", policy::redact_url(&target));
                    return NewWindowResponse::Allow;
                }
                // Other new windows (links to new tabs) open in the default browser, http(s) only.
                if origin.is_external_openable(&target) {
                    if let Err(e) = open::that_detached(&target) {
                        warn!(
                            "failed to open external url {}: {e}",
                            policy::redact_url(&target)
                        );
                    }
                } else {
                    warn!(
                        "blocked new window request: {}",
                        policy::redact_url(&target)
                    );
                }
                NewWindowResponse::Deny
            });
        if let Some(profile) = &self.config.profile {
            builder = builder.with_profile_name(profile.clone());
        }
        builder = builder.with_additional_browser_args(
            self.config
                .browser_args
                .clone()
                .unwrap_or_else(|| BROWSER_ARGS.into()),
        );
        let webview = builder
            .build(&self.window)
            .context("failed to create WebView2")?;
        let watched = activity::watch(&webview, move |activity| {
            let _ = activity_proxy.send_event(UserEvent::Activity(wid, activity));
        });
        if let Err(e) = watched {
            warn!(
                "[{}] cannot watch sound and downloads; the app may hibernate while busy: {e}",
                self.id()
            );
        }
        info!(
            "[{}] webview created in {} ms",
            self.id(),
            started.elapsed().as_millis()
        );
        Ok(webview)
    }

    fn on_window_event(
        &mut self,
        ctx: &mut WebContext,
        proxy: &EventLoopProxy<UserEvent>,
        event: &WindowEvent,
    ) {
        match event {
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 || self.window.is_minimized() {
                    self.enter_idle();
                } else {
                    self.enter_active(ctx, proxy, "resized");
                    if let Some(wv) = &self.webview {
                        let _ = wv.set_bounds(wry::Rect {
                            position: tao::dpi::PhysicalPosition::new(0, 0).into(),
                            size: (*size).into(),
                        });
                    }
                }
            }
            WindowEvent::Focused(true) if !self.window.is_minimized() => {
                self.enter_active(ctx, proxy, "focused")
            }
            WindowEvent::CloseRequested => {
                self.save_placement();
                // Hide the window first so it looks closed at once, then deliver pagehide/unload to the page and clean up.
                self.window.set_visible(false);
                self.begin_unload(ctx, proxy, UnloadReason::Close);
            }
            _ => {}
        }
    }

    fn update_title(&self) {
        // Always show the origin in the title so a fake sign-in page can be spotted.
        let suffix = match self.state {
            LifecycleState::Hibernated | LifecycleState::Unloading(UnloadReason::Hibernate) => {
                locale::pick(" (쉬는 중)", " (sleeping)")
            }
            _ => "",
        };
        let title = if self.page_title.is_empty() {
            format!("{}{}", self.origin.display(), suffix)
        } else {
            format!("{} - {}{}", self.page_title, self.origin.display(), suffix)
        };
        self.window.set_title(&title);
    }

    /// Remembers where the window is, for the next time the app opens.
    fn save_placement(&self) {
        use tao::platform::windows::WindowExtWindows;
        let Some(path) = &self.config.window_state else {
            return;
        };
        if let Err(e) = placement::save(self.window.hwnd(), path) {
            warn!("[{}] {e:#}", self.id());
        }
    }

    fn enter_idle(&mut self) {
        if self.state != LifecycleState::Active {
            return;
        }
        // Minimizing is the last chance if Windows shuts down with the app open.
        self.save_placement();
        if let Some(wv) = &self.webview {
            // Hiding delivers visibilitychange (hidden), giving the app a chance to finish saving.
            if let Err(e) = wv.set_visible(false) {
                warn!("set_visible(false) failed: {e}");
            }
            if let Err(e) = wv.set_memory_usage_level(MemoryUsageLevel::Low) {
                warn!("set_memory_usage_level(Low) failed: {e}");
            }
        }
        self.state = LifecycleState::Idle;
        self.idle_since = Some(Instant::now());
        info!("[{}] state: Idle", self.id());
    }

    /// Starts hibernating or closing: navigates to about:blank to deliver pagehide/unload and waits for it to finish.
    fn begin_unload(
        &mut self,
        ctx: &mut WebContext,
        proxy: &EventLoopProxy<UserEvent>,
        reason: UnloadReason,
    ) {
        match self.state {
            LifecycleState::Closed => return,
            LifecycleState::Unloading(_) => {
                if reason == UnloadReason::Close {
                    self.state = LifecycleState::Unloading(UnloadReason::Close);
                }
                return;
            }
            LifecycleState::Hibernated if reason == UnloadReason::Close => {
                self.state = LifecycleState::Closed;
                info!("[{}] state: Closed", self.id());
                return;
            }
            LifecycleState::Hibernated => return,
            _ => {}
        }
        let Some(wv) = &self.webview else {
            self.state = LifecycleState::Unloading(reason);
            self.finish_unload(ctx, proxy);
            return;
        };
        if reason == UnloadReason::Hibernate {
            self.resume_url = wv.url().ok().filter(|u| self.origin.is_same_origin(u));
        }
        let now = Instant::now();
        let hidden_since = match self.state {
            LifecycleState::Idle => self.idle_since.unwrap_or(now),
            _ => {
                if let Err(e) = wv.set_visible(false) {
                    warn!("set_visible(false) failed: {e}");
                }
                now
            }
        };
        let navigate_at = (hidden_since + SETTLE_BEFORE_UNLOAD).max(now);
        self.state = LifecycleState::Unloading(reason);
        self.idle_since = None;
        self.navigate_at = Some(navigate_at);
        self.unload_deadline = Some(navigate_at + UNLOAD_TIMEOUT);
        info!(
            "[{}] state: Unloading ({reason:?}, leaving page in {:?})",
            self.id(),
            navigate_at - now
        );
        self.update_title();
        if navigate_at <= now {
            self.leave_page(ctx, proxy);
        }
    }

    /// Navigates to about:blank to deliver pagehide/unload. Releases at once if that fails.
    fn leave_page(&mut self, ctx: &mut WebContext, proxy: &EventLoopProxy<UserEvent>) {
        self.navigate_at = None;
        let Some(wv) = &self.webview else {
            self.finish_unload(ctx, proxy);
            return;
        };
        if let Err(e) = wv.load_url(BLANK) {
            warn!(
                "[{}] navigate to {BLANK} failed: {e}; unloading immediately",
                self.id()
            );
            self.finish_unload(ctx, proxy);
        }
    }

    /// Releases the WebView. When no WebView uses the same data folder anymore, the WebView2 processes exit.
    fn finish_unload(&mut self, ctx: &mut WebContext, proxy: &EventLoopProxy<UserEvent>) {
        let LifecycleState::Unloading(reason) = self.state else {
            return;
        };
        self.webview.take();
        // Whatever the old page was doing ended with it; a resumed page starts quiet.
        self.busy = activity::Busy::default();
        self.unload_deadline = None;
        self.navigate_at = None;
        match reason {
            UnloadReason::Close => {
                self.state = LifecycleState::Closed;
                info!("[{}] state: Closed", self.id());
            }
            UnloadReason::Hibernate => {
                self.state = LifecycleState::Hibernated;
                info!(
                    "[{}] state: Hibernated (resume url: {:?})",
                    self.id(),
                    self.resume_url.as_deref().map(policy::redact_url)
                );
                self.update_title();
                if std::mem::take(&mut self.resume_after_unload) {
                    self.enter_active(ctx, proxy, "resume after unload");
                }
            }
        }
    }

    fn enter_active(
        &mut self,
        ctx: &mut WebContext,
        proxy: &EventLoopProxy<UserEvent>,
        cause: &str,
    ) {
        match self.state {
            LifecycleState::Active | LifecycleState::Closed => {}
            LifecycleState::Idle => {
                if let Some(wv) = &self.webview {
                    let _ = wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                    let _ = wv.set_visible(true);
                    let _ = wv.focus();
                }
                self.state = LifecycleState::Active;
                self.idle_since = None;
                info!("[{}] state: Active (from Idle, {cause})", self.id());
            }
            LifecycleState::Unloading(UnloadReason::Hibernate) => {
                // Already leaving the page, which cannot be undone. Resume as soon as the release finishes.
                self.resume_after_unload = true;
            }
            LifecycleState::Unloading(UnloadReason::Close) => {}
            LifecycleState::Hibernated => {
                let url = self
                    .resume_url
                    .take()
                    .unwrap_or_else(|| self.config.start_url.to_string());
                match self.build_webview(ctx, proxy, &url) {
                    Ok(wv) => {
                        let _ = wv.focus();
                        self.webview = Some(wv);
                        self.state = LifecycleState::Active;
                        info!(
                            "[{}] state: Active (resumed from Hibernated, {cause})",
                            self.id()
                        );
                    }
                    Err(e) => warn!("[{}] resume failed: {e:#}", self.id()),
                }
                self.update_title();
            }
        }
    }

    /// The app was launched again while open: restore the window and bring it to the front (resuming if hibernated).
    fn activate(&mut self, ctx: &mut WebContext, proxy: &EventLoopProxy<UserEvent>) {
        info!("[{}] activation request", self.id());
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.window.set_focus();
        self.enter_active(ctx, proxy, "activation");
        self.return_home_if_away();
    }

    /// An app has no address bar, so once it has followed a link to another site (YouTube Music to
    /// youtube.com) there is no way back but closing it. Launching it again takes it to its start page.
    fn return_home_if_away(&self) {
        let Some(wv) = &self.webview else {
            return;
        };
        let away = wv
            .url()
            .is_ok_and(|url| url != BLANK && !self.origin.is_same_origin(&url));
        if away {
            info!(
                "[{}] launched while on another site; back to the start page",
                self.id()
            );
            if let Err(e) = wv.load_url(self.config.start_url.as_str()) {
                warn!("[{}] failed to go to the start page: {e}", self.id());
            }
        }
    }

    fn on_tick(&mut self, ctx: &mut WebContext, proxy: &EventLoopProxy<UserEvent>, now: Instant) {
        match self.state {
            LifecycleState::Idle if self.window.is_minimized() => {
                if self.next_deadline().is_some_and(|d| d <= now) {
                    self.begin_unload(ctx, proxy, UnloadReason::Hibernate);
                }
            }
            LifecycleState::Unloading(_) if self.navigate_at.is_some_and(|d| d <= now) => {
                self.leave_page(ctx, proxy);
            }
            LifecycleState::Unloading(_) if self.unload_deadline.is_some_and(|d| d <= now) => {
                warn!(
                    "[{}] unload timed out after {:?}",
                    self.id(),
                    UNLOAD_TIMEOUT
                );
                self.finish_unload(ctx, proxy);
            }
            _ => {}
        }
    }
}

struct Host {
    proxy: EventLoopProxy<UserEvent>,
    contexts: HashMap<PathBuf, WebContext>,
    apps: HashMap<WindowId, AppWindow>,
    by_id: HashMap<String, WindowId>,
    resolver: Option<AppResolver>,
    panel_spec: Option<PanelSpec>,
    panel: Option<panel::PanelWindow>,
    control: HubControl,
    /// The latest answer to "which engine process serves which app", shared with `control`.
    survey: memory::Survey,
    /// Hub state file (read by the manager). Not rewritten when the content is unchanged.
    state_file: Option<PathBuf>,
    last_state: String,
}

/// State names used in the state file and by the manager.
fn state_name(s: LifecycleState) -> &'static str {
    match s {
        LifecycleState::Active => "active",
        LifecycleState::Idle => "idle",
        LifecycleState::Unloading(UnloadReason::Hibernate) => "hibernating",
        LifecycleState::Unloading(UnloadReason::Close) => "closing",
        LifecycleState::Hibernated => "hibernated",
        LifecycleState::Closed => "closed",
    }
}

/// One WebContext per data directory. Apps in the same directory (the shared engine) share a WebContext.
fn context_for<'a>(
    contexts: &'a mut HashMap<PathBuf, WebContext>,
    dir: &Path,
) -> &'a mut WebContext {
    contexts
        .entry(dir.to_path_buf())
        .or_insert_with(|| WebContext::new(Some(dir.to_path_buf())))
}

impl Host {
    fn open_window(
        &mut self,
        target: &EventLoopWindowTarget<UserEvent>,
        config: AppConfig,
    ) -> Result<()> {
        std::fs::create_dir_all(&config.data_dir)
            .with_context(|| format!("failed to create data dir {}", config.data_dir.display()))?;
        let origin = AppOrigin::new(&config.start_url);
        let icon = config
            .icon_path
            .as_ref()
            .filter(|p| p.exists())
            .and_then(|p| {
                use tao::platform::windows::IconExtWindows;
                tao::window::Icon::from_path(p, None)
                    .inspect_err(|e| warn!("failed to load window icon {}: {e}", p.display()))
                    .ok()
            });
        let saved = config.window_state.as_deref().and_then(placement::load);
        let window = WindowBuilder::new()
            .with_title(origin.display())
            .with_window_icon(icon)
            .with_inner_size(tao::dpi::LogicalSize::new(
                config.window_size.0,
                config.window_size.1,
            ))
            // A remembered placement is applied before the window first shows, so it doesn't jump.
            .with_visible(saved.is_none())
            .build(target)
            .context("failed to create window")?;
        {
            use tao::platform::windows::WindowExtWindows;
            if let Err(e) =
                hub::set_window_app_id(window.hwnd(), &app_user_model_id(&config.app_id))
            {
                warn!("failed to set window AppUserModelID: {e}");
            }
            if let Some(saved) = saved {
                if let Err(e) = placement::apply(window.hwnd(), saved) {
                    warn!(
                        "[{}] failed to restore the window placement: {e}",
                        config.app_id
                    );
                }
                window.set_visible(true);
            }
        }
        info!(
            "[{}] open (data_dir={}, profile={:?})",
            config.app_id,
            config.data_dir.display(),
            config.profile
        );
        let mut app = AppWindow {
            origin,
            window,
            webview: None,
            state: LifecycleState::Active,
            idle_since: None,
            unload_deadline: None,
            navigate_at: None,
            resume_after_unload: false,
            resume_url: None,
            page_title: String::new(),
            busy: activity::Busy::default(),
            config,
        };
        let ctx = context_for(&mut self.contexts, &app.config.data_dir);
        let start = app.config.start_url.to_string();
        app.webview = Some(app.build_webview(ctx, &self.proxy, &start)?);
        // Bring the new window to the front if another process handed over its foreground right.
        app.window.set_focus();
        let wid = app.window.id();
        self.by_id.insert(app.config.app_id.clone(), wid);
        self.apps.insert(wid, app);
        Ok(())
    }

    fn open_app(&mut self, target: &EventLoopWindowTarget<UserEvent>, app_id: &str) {
        if let Some(wid) = self.by_id.get(app_id).copied()
            && let Some(app) = self.apps.get_mut(&wid)
        {
            let ctx = context_for(&mut self.contexts, &app.config.data_dir);
            app.activate(ctx, &self.proxy);
            return;
        }
        let Some(resolve) = &self.resolver else {
            warn!("open request for {app_id} ignored (standalone mode)");
            return;
        };
        match resolve(app_id).and_then(|cfg| self.open_window(target, cfg)) {
            Ok(()) => {}
            Err(e) => warn!("[{app_id}] open failed: {e:#}"),
        }
    }

    /// Starts finding out which engine processes serve which open app; the answer lands in `survey`.
    /// Sleeping apps have no WebView and so no processes of their own.
    fn survey_processes(&self) {
        let main_frames: HashMap<u32, String> = self
            .apps
            .values()
            .filter_map(|app| {
                let id = memory::main_frame_id(app.webview.as_ref()?)?;
                Some((id, app.config.app_id.clone()))
            })
            .collect();
        // Any live WebView reaches the shared engine; with every app asleep, the manager's does.
        let Some(any) = self
            .apps
            .values()
            .find_map(|app| app.webview.as_ref())
            .or_else(|| self.panel.as_ref().map(|p| p.webview()))
        else {
            return;
        };
        let survey = self.survey.clone();
        let started = memory::survey(any, main_frames, move |owners| {
            if let Ok(mut latest) = survey.lock() {
                *latest = Some(owners);
            }
        });
        if let Err(e) = started {
            warn!("cannot tell which engine process serves which app: {e}");
        }
    }

    fn open_panel(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        if let Some(panel) = &self.panel {
            panel.focus();
            return;
        }
        let Some(spec) = &self.panel_spec else {
            warn!("panel requested but this hub has none");
            return;
        };
        let context = context_for(&mut self.contexts, &spec.data_dir);
        match panel::PanelWindow::open(target, context, &self.proxy, (spec.factory)()) {
            Ok(window) => {
                window.focus();
                self.panel = Some(window);
            }
            Err(e) => warn!("failed to open panel: {e:#}"),
        }
    }

    fn is_empty(&self) -> bool {
        self.apps.is_empty() && self.panel.is_none()
    }

    fn next_deadline(&self) -> Option<Instant> {
        self.apps
            .values()
            .filter_map(AppWindow::next_deadline)
            .min()
    }

    /// Writes each app's state to the state file: `{"pid": <hub pid>, "apps": {"<id>": "<state>"}}`
    fn write_state(&mut self) {
        let Some(path) = &self.state_file else { return };
        let apps: std::collections::BTreeMap<&str, &str> = self
            .apps
            .values()
            .map(|a| (a.config.app_id.as_str(), state_name(a.state)))
            .collect();
        let body = serde_json::json!({ "pid": std::process::id(), "apps": apps }).to_string();
        if body == self.last_state {
            return;
        }
        let tmp = path.with_extension("json.tmp");
        let result = std::fs::write(&tmp, &body).and_then(|()| std::fs::rename(&tmp, path));
        match result {
            Ok(()) => self.last_state = body,
            Err(e) => warn!("failed to write hub state {}: {e}", path.display()),
        }
    }
}

enum First {
    App(Box<AppConfig>),
    Panel,
}

fn serve(
    first: First,
    resolver: Option<AppResolver>,
    panel_spec: Option<PanelSpec>,
    guard: Option<hub::HubGuard>,
    state_file: Option<PathBuf>,
) -> Result<()> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    if guard.is_some() {
        let ipc_proxy = std::sync::Mutex::new(event_loop.create_proxy());
        hub::listen(move |request| {
            let event = match request {
                hub::HubRequest::Open(id) => UserEvent::OpenApp(id),
                hub::HubRequest::SleepIdle => UserEvent::SleepIdle,
                hub::HubRequest::OpenManager => UserEvent::OpenPanel,
                hub::HubRequest::CloseApps => UserEvent::CloseAll { panel: false },
                hub::HubRequest::ReadPage {
                    app_id,
                    token,
                    kind,
                } => UserEvent::ReadPage {
                    app_id,
                    token,
                    kind,
                },
            };
            if let Ok(p) = ipc_proxy.lock() {
                let _ = p.send_event(event);
            }
        })?;
    }
    let survey = memory::Survey::default();
    let mut host = Host {
        control: HubControl::new(proxy.clone(), survey.clone()),
        survey,
        proxy,
        contexts: HashMap::new(),
        apps: HashMap::new(),
        by_id: HashMap::new(),
        resolver,
        panel_spec,
        panel: None,
        state_file,
        last_state: String::new(),
    };
    match first {
        First::App(config) => host.open_window(&event_loop, *config)?,
        First::Panel => host.open_panel(&event_loop),
    }
    host.write_state();

    event_loop.run(move |event, target, control_flow| {
        // Keep hub ownership until the process exits.
        let _owns_hub = &guard;
        let panel_window = host.panel.as_ref().map(|p| p.id());
        let Host {
            proxy,
            contexts,
            apps,
            ..
        } = &mut host;

        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                let now = Instant::now();
                for app in apps.values_mut() {
                    let ctx = context_for(contexts, &app.config.data_dir);
                    app.on_tick(ctx, proxy, now);
                }
            }
            Event::UserEvent(UserEvent::TitleChanged(wid, title)) => {
                // Do not take the title of the about:blank page being left.
                if let Some(app) = apps.get_mut(&wid)
                    && matches!(app.state, LifecycleState::Active | LifecycleState::Idle)
                {
                    app.page_title = title;
                    app.update_title();
                }
            }
            Event::UserEvent(UserEvent::PageLoadFinished(wid, url)) => {
                if let Some(app) = apps.get_mut(&wid)
                    && matches!(app.state, LifecycleState::Unloading(_))
                    && url.starts_with(BLANK)
                {
                    info!("[{}] page unloaded (pagehide/unload delivered)", app.id());
                    let ctx = context_for(contexts, &app.config.data_dir);
                    app.finish_unload(ctx, proxy);
                }
            }
            Event::UserEvent(UserEvent::OpenApp(id)) => host.open_app(target, &id),
            Event::UserEvent(UserEvent::OpenPanel) => host.open_panel(target),
            Event::UserEvent(UserEvent::PanelMessage(body)) => {
                if let Some(panel) = host.panel.as_mut() {
                    panel.on_message(&body, &host.control);
                }
            }
            Event::UserEvent(UserEvent::ThemeColor(wid, color)) => {
                if let Some(app) = apps.get(&wid) {
                    use tao::platform::windows::WindowExtWindows;
                    theme_color::apply(app.window.hwnd(), color);
                }
            }
            Event::UserEvent(UserEvent::Activity(wid, activity)) => {
                if let Some(app) = apps.get_mut(&wid)
                    && app.busy.apply(activity, Instant::now())
                {
                    match app.busy.reason() {
                        Some(reason) => info!("[{}] busy ({reason}); will not hibernate", app.id()),
                        None => info!("[{}] quiet again", app.id()),
                    }
                }
            }
            Event::UserEvent(UserEvent::SurveyProcesses) => host.survey_processes(),
            Event::UserEvent(UserEvent::CloseAll { panel }) => {
                info!(
                    "closing every app{}",
                    if panel { " and the panel" } else { "" }
                );
                for app in apps.values_mut() {
                    // The same as the user closing it: pages get pagehide/unload, then the WebView goes.
                    app.save_placement();
                    app.window.set_visible(false);
                    let ctx = context_for(contexts, &app.config.data_dir);
                    app.begin_unload(ctx, proxy, UnloadReason::Close);
                }
                if panel {
                    host.panel = None;
                }
            }
            Event::UserEvent(UserEvent::SetHibernateAfter(id, after)) => {
                if let Some(app) = apps.values_mut().find(|a| a.config.app_id == id) {
                    info!("[{id}] hibernate after: {after:?}");
                    app.config.hibernate_after = after;
                }
            }
            Event::UserEvent(UserEvent::SetAiAccess {
                app_id,
                read,
                control,
            }) => {
                if let Some(app) = apps.values_mut().find(|a| a.config.app_id == app_id) {
                    info!("[{app_id}] AI may read the page: {}, act in it: {control}", read || control);
                    app.config.ai_read = read || control;
                    app.config.ai_control = control;
                }
            }
            Event::UserEvent(UserEvent::ReadPage {
                app_id,
                token,
                kind,
            }) => {
                let app = apps.values().find(|a| a.config.app_id == app_id);
                match app {
                    None => page_read::write_reply(
                        &token,
                        &page_read::error_json("The app isn't open. Open it first (open_app)."),
                    ),
                    Some(app) if !app.config.ai_read => page_read::write_reply(
                        &token,
                        &page_read::error_json(
                            "The user hasn't allowed AI to read this app. They can allow it in the PWA Runtime manager: the app's menu > \"AI access\".",
                        ),
                    ),
                    Some(app) if kind == page_read::ReadKind::Act && !app.config.ai_control => {
                        page_read::write_reply(
                            &token,
                            &page_read::error_json(
                                "The user allowed AI to read this app but not to act in it. They can choose \"Read and act\" in the PWA Runtime manager: the app's menu > \"AI access\".",
                            ),
                        )
                    }
                    Some(app) => match &app.webview {
                        None => page_read::write_reply(
                            &token,
                            &page_read::error_json(
                                "The app is asleep and has no page loaded. Open it (open_app) and try again.",
                            ),
                        ),
                        Some(webview) => {
                            if kind == page_read::ReadKind::Act {
                                info!("[{app_id}] AI acted in the page");
                            } else {
                                info!("[{app_id}] AI read the {}", kind.as_str());
                            }
                            let reply_token = token.clone();
                            let script = match kind {
                                page_read::ReadKind::Page => Some(page_read::SCRIPT),
                                page_read::ReadKind::Console => Some(page_read::CONSOLE_READ),
                                page_read::ReadKind::Network => Some(page_read::NETWORK_READ),
                                page_read::ReadKind::Elements => Some(page_read::ELEMENTS),
                                page_read::ReadKind::Screenshot
                                | page_read::ReadKind::Act
                                | page_read::ReadKind::Wait => None,
                            };
                            // Actions and waits carry a request file beside the token.
                            let request = || {
                                page_act::request_path(&token).and_then(|path| {
                                    let request = std::fs::read_to_string(&path);
                                    let _ = std::fs::remove_file(&path);
                                    Ok(serde_json::from_str(&request?)?)
                                })
                            };
                            let started = match script {
                                Some(script) => webview
                                    .evaluate_script_with_callback(script, move |json| {
                                        page_read::write_reply(&reply_token, &json)
                                    })
                                    .map_err(anyhow::Error::from),
                                None if kind == page_read::ReadKind::Act => {
                                    request().and_then(|r| page_act::run(webview, &token, r))
                                }
                                None if kind == page_read::ReadKind::Wait => {
                                    request().and_then(|r| page_act::wait(webview, &token, r))
                                }
                                None => page_read::capture(webview, &token),
                            };
                            if let Err(e) = started {
                                page_read::write_reply(
                                    &token,
                                    &page_read::error_json(&format!("{e:#}")),
                                );
                            }
                        }
                    },
                }
            }
            Event::UserEvent(UserEvent::SleepIdle) => {
                for app in apps
                    .values_mut()
                    .filter(|a| a.state == LifecycleState::Idle)
                {
                    // Sleeping on request still never cuts off sound, a call or a download.
                    if let Some(reason) = app.busy.reason() {
                        info!("[{}] sleep requested; staying awake ({reason})", app.id());
                        continue;
                    }
                    info!("[{}] sleep requested", app.id());
                    let ctx = context_for(contexts, &app.config.data_dir);
                    app.begin_unload(ctx, proxy, UnloadReason::Hibernate);
                }
            }
            Event::WindowEvent {
                window_id, event, ..
            } if panel_window == Some(window_id) => match event {
                WindowEvent::CloseRequested => host.panel = None,
                WindowEvent::Resized(size) => {
                    if let Some(panel) = &host.panel {
                        panel.on_resized(size);
                    }
                }
                _ => {}
            },
            Event::WindowEvent {
                window_id, event, ..
            } => {
                if let Some(app) = apps.get_mut(&window_id) {
                    if matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_)) {
                        log::debug!(
                            "[{}] window event {event:?} minimized={} state={:?}",
                            app.id(),
                            app.window.is_minimized(),
                            app.state
                        );
                    }
                    let ctx = context_for(contexts, &app.config.data_dir);
                    app.on_window_event(ctx, proxy, &event);
                }
            }
            _ => {}
        }

        let closed: Vec<WindowId> = host
            .apps
            .iter()
            .filter(|(_, a)| a.state == LifecycleState::Closed)
            .map(|(w, _)| *w)
            .collect();
        for wid in closed {
            if let Some(app) = host.apps.remove(&wid) {
                host.by_id.remove(&app.config.app_id);
            }
        }

        host.write_state();

        *control_flow = if host.is_empty() {
            if *control_flow != ControlFlow::Exit {
                info!("no open windows; exiting");
                hub::exit_watchdog(Duration::from_secs(5));
            }
            ControlFlow::Exit
        } else {
            match host.next_deadline() {
                Some(d) => ControlFlow::WaitUntil(d),
                None => ControlFlow::Wait,
            }
        };
    })
}

/// Standalone mode: runs one app (for development, no IPC). The process exits when the window closes.
pub fn run(config: AppConfig) -> Result<()> {
    serve(First::App(Box::new(config)), None, None, None, None)
}

/// Hub mode: this process opens the first window as the hub and then serves requests from other launchers.
/// The process exits once no window (app or panel) is left.
pub fn run_hub(guard: hub::HubGuard, start: HubStart, options: HubOptions) -> Result<()> {
    let first = match start {
        HubStart::App(id) => First::App(Box::new((options.resolver)(&id)?)),
        HubStart::Panel => First::Panel,
    };
    serve(
        first,
        Some(options.resolver),
        options.panel,
        Some(guard),
        options.state_file,
    )
}
