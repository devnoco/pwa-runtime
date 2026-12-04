//! Manager window for viewing, opening and removing installed apps. Opens as a panel inside the hub and shares the apps' engine.
//! The UI is served from the files bundled in `ui/` at `https://pwa.localhost/`.

mod assets;
mod commands;
pub mod data_move_helper;
mod disk_cache;
mod file_dialog;
mod runtime_updater;

use anyhow::Result;
use log::warn;
use pwa_runtime_core::locale::{self, Lang};
use pwa_runtime_core::{HubControl, Panel, PanelSpec};
use pwa_runtime_installer::{registry, setup};
use tao::window::Icon;
use wry::{WebView, WebViewBuilder, WebViewBuilderExtWindows};

/// Profile name that cannot clash with an app: app IDs cannot start with `_`.
const PROFILE: &str = "_manager";

#[derive(Default)]
pub struct ManagerPanel {
    commands: commands::Commands,
}

/// Settings the hub uses to open the manager.
pub fn panel_spec() -> Result<PanelSpec> {
    Ok(PanelSpec {
        data_dir: registry::engine_data_dir()?,
        factory: Box::new(|| Box::new(ManagerPanel::default())),
    })
}

fn language_script() -> String {
    let tag = match locale::current() {
        Lang::Ko => "ko",
        Lang::En => "en",
    };
    format!("window.__pwaLang = {tag:?};")
}

impl Panel for ManagerPanel {
    fn title(&self) -> String {
        locale::pick("PWA Runtime 관리자", "PWA Runtime Manager").to_string()
    }

    fn size(&self) -> (u32, u32) {
        (720, 760)
    }

    fn icon(&self) -> Option<Icon> {
        use tao::platform::windows::IconExtWindows;
        Icon::from_resource(1, None).ok()
    }

    fn app_user_model_id(&self) -> String {
        setup::MANAGER_APP_USER_MODEL_ID.to_string()
    }

    fn profile(&self) -> String {
        PROFILE.to_string()
    }

    fn configure<'a>(&mut self, builder: WebViewBuilder<'a>) -> WebViewBuilder<'a> {
        builder
            .with_https_scheme(true)
            .with_custom_protocol(assets::SCHEME.into(), |_, request| assets::serve(request))
            .with_initialization_script(language_script())
            .with_url(assets::ORIGIN)
            .with_navigation_handler(|url| url.starts_with(assets::ORIGIN))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
    }

    fn on_message(&mut self, webview: &WebView, body: &str, hub: &HubControl) {
        let reply = self.commands.handle(body, hub);
        if let Err(e) = webview.evaluate_script(&format!("window.__pwaReply({reply})")) {
            warn!("reply failed: {e}");
        }
    }
}
