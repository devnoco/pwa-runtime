//! The runtime's own windows inside the hub (such as the manager), shown next to app windows. They share the apps' engine with a separate profile.

use std::path::PathBuf;

use anyhow::{Context, Result};
use log::warn;
use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Icon, Window, WindowBuilder, WindowId};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

use crate::UserEvent;

/// Requests a panel sends to the hub.
#[derive(Clone)]
pub struct HubControl {
    proxy: EventLoopProxy<UserEvent>,
    survey: crate::memory::Survey,
}

impl HubControl {
    pub(crate) fn new(proxy: EventLoopProxy<UserEvent>, survey: crate::memory::Survey) -> Self {
        Self { proxy, survey }
    }

    /// Which engine processes serve which app, as of the last survey (`None` before the first one), and
    /// asks the hub for a new survey. Asking every few seconds keeps it current.
    pub fn process_owners(&self) -> Option<crate::memory::ProcessOwners> {
        let _ = self.proxy.send_event(UserEvent::SurveyProcesses);
        self.survey.lock().ok()?.clone()
    }

    pub fn open_app(&self, app_id: &str) {
        let _ = self
            .proxy
            .send_event(UserEvent::OpenApp(app_id.to_string()));
    }

    pub fn sleep_idle(&self) {
        let _ = self.proxy.send_event(UserEvent::SleepIdle);
    }

    /// Closes every app window and the panel; the hub then exits.
    pub fn close_all(&self) {
        let _ = self.proxy.send_event(UserEvent::CloseAll { panel: true });
    }

    /// Closes every app window, as if the user closed each one; the panel stays open.
    pub fn close_apps(&self) {
        let _ = self.proxy.send_event(UserEvent::CloseAll { panel: false });
    }

    /// Changes what AI assistants may do with an open app (read its page, act in it), right away.
    pub fn set_ai_access(&self, app_id: &str, read: bool, control: bool) {
        let _ = self.proxy.send_event(UserEvent::SetAiAccess {
            app_id: app_id.to_string(),
            read,
            control,
        });
    }

    /// Changes how long an open app waits after minimizing before it hibernates (`None`: never).
    pub fn set_hibernate_after(&self, app_id: &str, after: Option<std::time::Duration>) {
        let _ = self
            .proxy
            .send_event(UserEvent::SetHibernateAfter(app_id.to_string(), after));
    }
}

pub trait Panel {
    fn title(&self) -> String;
    fn size(&self) -> (u32, u32);
    fn icon(&self) -> Option<Icon>;
    fn app_user_model_id(&self) -> String;
    /// Profile name within the engine that cannot clash with an app profile.
    fn profile(&self) -> String;
    /// Sets the start URL, custom protocol, navigation limits and so on. The hub attaches the IPC handler.
    fn configure<'a>(&mut self, builder: WebViewBuilder<'a>) -> WebViewBuilder<'a>;
    /// A message the page sent with `window.ipc.postMessage`.
    fn on_message(&mut self, webview: &WebView, body: &str, hub: &HubControl);
}

pub struct PanelSpec {
    pub data_dir: PathBuf,
    pub factory: Box<dyn Fn() -> Box<dyn Panel>>,
}

pub(crate) struct PanelWindow {
    window: Window,
    webview: WebView,
    panel: Box<dyn Panel>,
}

impl PanelWindow {
    pub(crate) fn open(
        target: &EventLoopWindowTarget<UserEvent>,
        context: &mut WebContext,
        proxy: &EventLoopProxy<UserEvent>,
        mut panel: Box<dyn Panel>,
    ) -> Result<Self> {
        let (width, height) = panel.size();
        let window = WindowBuilder::new()
            .with_title(panel.title())
            .with_window_icon(panel.icon())
            .with_inner_size(tao::dpi::LogicalSize::new(width, height))
            .build(target)
            .context("failed to create panel window")?;
        {
            use tao::platform::windows::WindowExtWindows;
            if let Err(e) = crate::hub::set_window_app_id(window.hwnd(), &panel.app_user_model_id())
            {
                warn!("failed to set panel AppUserModelID: {e}");
            }
        }
        let ipc = proxy.clone();
        let builder = WebViewBuilder::new_with_web_context(context)
            .with_profile_name(panel.profile())
            .with_additional_browser_args(crate::BROWSER_ARGS)
            .with_devtools(cfg!(debug_assertions))
            .with_initialization_script(crate::theme_color::SCRIPT)
            .with_ipc_handler(move |request| {
                let _ = ipc.send_event(UserEvent::PanelMessage(request.into_body()));
            });
        let webview = panel
            .configure(builder)
            .build(&window)
            .context("failed to create panel WebView2")?;
        Ok(Self {
            window,
            webview,
            panel,
        })
    }

    pub(crate) fn webview(&self) -> &WebView {
        &self.webview
    }

    pub(crate) fn id(&self) -> WindowId {
        self.window.id()
    }

    pub(crate) fn focus(&self) {
        self.window.set_minimized(false);
        self.window.set_focus();
    }

    pub(crate) fn on_message(&mut self, body: &str, hub: &HubControl) {
        if let Some(color) = crate::theme_color::parse(body) {
            use tao::platform::windows::WindowExtWindows;
            crate::theme_color::apply(self.window.hwnd(), color);
            return;
        }
        self.panel.on_message(&self.webview, body, hub);
    }

    /// Hides the page when minimized (visibilitychange), so it can pause periodic work.
    pub(crate) fn on_resized(&self, size: tao::dpi::PhysicalSize<u32>) {
        let visible = size.width > 0 && size.height > 0;
        let _ = self.webview.set_visible(visible);
        if visible {
            let _ = self.webview.set_bounds(wry::Rect {
                position: tao::dpi::PhysicalPosition::new(0, 0).into(),
                size: size.into(),
            });
        }
    }
}
