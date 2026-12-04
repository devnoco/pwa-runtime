use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use log::info;
use pwa_runtime_installer::custom_icon::{self, IconChoice};
use pwa_runtime_installer::custom_name::{self, NameChoice};
use pwa_runtime_installer::user_error::UserError;
use pwa_runtime_installer::{
    self as installer, cleanup, data_move, registry, self_update, status, update,
};
use serde_json::{Map, Value, json};

use crate::disk_cache::DiskCache;
use crate::runtime_updater::RuntimeUpdater;

/// What the manager asks of the hub and of Windows: separated so tests can replace them.
/// Memory in bytes: each open app's own processes, and the engine and hub they share.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Memory {
    pub apps: HashMap<String, u64>,
    pub shared: u64,
}

pub trait HubActions {
    fn open_app(&self, app_id: &str);
    fn sleep_idle(&self);
    /// Tells the hub an app's new hibernate delay (0: never), so an open window uses it at once.
    fn set_hibernate_after(&self, app_id: &str, secs: u64);
    /// Changes what AI assistants may do with an open app (read its page, act in it), right away.
    fn set_ai_access(&self, app_id: &str, read: bool, control: bool);
    /// Memory each open app's own processes use, and what the shared engine and the hub use, in bytes.
    /// `None` until the hub has answered once; each call also asks it for a fresh answer.
    fn memory(&self) -> Option<Memory>;
    /// Asks the user for an image file; `None` when they cancel.
    fn pick_image(&self) -> Result<Option<PathBuf>>;
    /// Closes every open app, as if the user closed each one; the manager stays open.
    fn close_apps(&self);
    /// Asks the user for a folder; `None` when they cancel.
    fn pick_folder(&self) -> Result<Option<PathBuf>>;
    /// Hands app data over to the move helper (`None`: back to the default place) and closes every
    /// window, so the hub exits and lets go of the data.
    fn start_data_move(&self, target: Option<&Path>) -> Result<()>;
}

impl HubActions for pwa_runtime_core::HubControl {
    fn open_app(&self, app_id: &str) {
        pwa_runtime_core::HubControl::open_app(self, app_id);
    }

    fn sleep_idle(&self) {
        pwa_runtime_core::HubControl::sleep_idle(self);
    }

    fn set_hibernate_after(&self, app_id: &str, secs: u64) {
        let after = (secs > 0).then(|| std::time::Duration::from_secs(secs));
        pwa_runtime_core::HubControl::set_hibernate_after(self, app_id, after);
    }

    fn set_ai_access(&self, app_id: &str, read: bool, control: bool) {
        pwa_runtime_core::HubControl::set_ai_access(self, app_id, read, control);
    }

    fn memory(&self) -> Option<Memory> {
        use pwa_runtime_core::memory::private_working_set;
        let owners = self.process_owners()?;
        let sum = |pids: &[u32]| {
            pids.iter()
                .filter_map(|&pid| private_working_set(pid))
                .sum::<u64>()
        };
        Some(Memory {
            apps: owners
                .apps
                .iter()
                .map(|(id, pids)| (id.clone(), sum(pids)))
                .collect(),
            // The hub itself counts with the engine: it is what keeps the apps running.
            shared: sum(&owners.shared) + private_working_set(std::process::id()).unwrap_or(0),
        })
    }

    fn pick_image(&self) -> Result<Option<PathBuf>> {
        crate::file_dialog::pick_image()
    }

    fn pick_folder(&self) -> Result<Option<PathBuf>> {
        crate::file_dialog::pick_folder()
    }

    fn close_apps(&self) {
        pwa_runtime_core::HubControl::close_apps(self);
    }

    fn start_data_move(&self, target: Option<&Path>) -> Result<()> {
        let launcher = registry::bin_dir()?.join(installer::LAUNCHER_EXE);
        std::process::Command::new(&launcher)
            .args(crate::data_move_helper::launch_arguments(target))
            .spawn()
            .with_context(|| format!("cannot start {}", launcher.display()))?;
        self.close_all();
        Ok(())
    }
}

#[derive(Default)]
pub struct Commands {
    icons: HashMap<String, Option<String>>,
    /// Main color of each app's icon, for its color in the storage chart.
    icon_colors: HashMap<String, Option<String>>,
    next_icons: HashMap<String, Option<String>>,
    disk: DiskCache,
    checked_updates: bool,
    runtime: RuntimeUpdater,
    /// Last seen open/closed state per app. Sizes are re-measured when it changes.
    last_open: HashMap<String, bool>,
}

impl Commands {
    pub fn handle(&mut self, body: &str, hub: &dyn HubActions) -> String {
        let request: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let mut reply = match self.dispatch(&request, hub) {
            Ok(Value::Object(fields)) => fields,
            Ok(_) => Map::new(),
            Err(e) => {
                let mut fields = Map::from_iter([("error".into(), json!(format!("{e:#}")))]);
                if let Some(user) = e.downcast_ref::<UserError>() {
                    fields.insert("code".into(), json!(user.code()));
                }
                fields
            }
        };
        reply.insert("ok".into(), json!(!reply.contains_key("error")));
        reply.insert("id".into(), id);
        Value::Object(reply).to_string()
    }

    fn dispatch(&mut self, request: &Value, hub: &dyn HubActions) -> Result<Value> {
        match request.get("cmd").and_then(Value::as_str).unwrap_or("") {
            "overview" => self.overview(hub),
            "open" => {
                let id = installed_app(request)?;
                hub.open_app(&id);
                info!("[manager] open {id}");
                Ok(json!({}))
            }
            "sleepIdle" => {
                hub.sleep_idle();
                Ok(json!({ "sent": true }))
            }
            "uninstall" => self.uninstall(&installed_app(request)?, flag(request, "purge")),
            "applyUpdate" => self.apply_update(&installed_app(request)?),
            "closeApps" => {
                info!("[manager] closing every app");
                hub.close_apps();
                Ok(json!({}))
            }
            "pickDataFolder" => {
                let Some(folder) = hub.pick_folder()? else {
                    return Ok(json!({ "cancelled": true }));
                };
                data_move_preview(Some(&folder))
            }
            "checkDataDefault" => data_move_preview(None),
            "moveData" => {
                let folder = request
                    .get("folder")
                    .and_then(Value::as_str)
                    .map(PathBuf::from);
                // Checked again here: the hub closes everything right after.
                data_move::check(folder.as_deref())?;
                info!("[manager] moving app data");
                hub.start_data_move(folder.as_deref())?;
                Ok(json!({}))
            }
            "pickIcon" => {
                let id = installed_app(request)?;
                let Some(path) = hub.pick_image()? else {
                    return Ok(json!({ "cancelled": true }));
                };
                self.set_icon(&id, IconChoice::File(&path))
            }
            "resetIcon" => self.set_icon(&installed_app(request)?, IconChoice::Site),
            "rename" => {
                let id = installed_app(request)?;
                let name = request.get("name").and_then(Value::as_str).unwrap_or("");
                rename(&id, NameChoice::Text(name))
            }
            "resetName" => rename(&installed_app(request)?, NameChoice::Site),
            "setAiAccess" => {
                let id = installed_app(request)?;
                let (read, control) = match request.get("level").and_then(Value::as_str) {
                    Some("off") => (false, false),
                    Some("read") => (true, false),
                    Some("control") => (true, true),
                    _ => bail!("level must be off, read or control"),
                };
                installer::set_ai_access(&id, read, control)?;
                hub.set_ai_access(&id, read, control);
                Ok(json!({}))
            }
            "setSleepAfter" => {
                let id = installed_app(request)?;
                let secs = request
                    .get("secs")
                    .and_then(Value::as_u64)
                    .context("missing secs")?;
                installer::set_hibernate_after(&id, secs)?;
                hub.set_hibernate_after(&id, secs);
                Ok(json!({}))
            }
            "updateRuntime" => {
                self.runtime.start()?;
                Ok(json!({}))
            }
            "cleanup" => self.changes_disk(clean(flag(request, "cache"))),
            "" => bail!("bad request"),
            other => bail!("unknown command: {other}"),
        }
    }

    fn changes_disk(&mut self, result: Result<Value>) -> Result<Value> {
        self.disk.invalidate();
        result
    }

    fn overview(&mut self, hub: &dyn HubActions) -> Result<Value> {
        // Sizes are measured off the UI thread; until the first result arrives the UI shows them as pending.
        let measured = self.disk.get();
        let sizes_ready = measured.is_some();
        // Until the scan is done, the apps it has measured so far are shown as they come.
        let usage = measured.or_else(|| self.disk.partial()).unwrap_or_default();
        let overview = status::overview(&usage)?;
        let mut changed = false;
        for app in &overview.apps {
            let open = app.state != "closed";
            changed |= !usage.covers(&app.id)
                || matches!(self.last_open.insert(app.id.clone(), open), Some(was) if was != open);
        }
        if changed && sizes_ready {
            self.disk.refresh_soon();
        }
        if !cfg!(test) && !std::mem::replace(&mut self.checked_updates, true) {
            for app in &overview.apps {
                update::spawn_check_if_due(&app.id);
            }
            self_update::spawn_check_if_due();
        }
        let mut icons = Map::new();
        let mut icon_colors = Map::new();
        let mut next_icons = Map::new();
        for app in &overview.apps {
            let color = self
                .icon_colors
                .entry(app.id.clone())
                .or_insert_with(|| status::icon_color(&app.id));
            if let Some(color) = color {
                icon_colors.insert(app.id.clone(), json!(color));
            }
            let icon = self
                .icons
                .entry(app.id.clone())
                .or_insert_with(|| status::icon_data_url(&app.id, 56));
            if let Some(url) = icon {
                icons.insert(app.id.clone(), json!(url));
            }
            if !app.update.as_ref().is_some_and(|u| u.icon) {
                self.next_icons.remove(&app.id);
                continue;
            }
            let next = self.next_icons.entry(app.id.clone()).or_insert_with(|| {
                let path = update::next_icon_path(&app.id).ok()?;
                status::image_data_url(&path, 56)
            });
            if let Some(url) = next {
                next_icons.insert(app.id.clone(), json!(url));
            }
        }
        let mut data = serde_json::to_value(&overview)?;
        data["icons"] = Value::Object(icons);
        data["iconColors"] = Value::Object(icon_colors);
        data["nextIcons"] = Value::Object(next_icons);
        data["runtime"] = self.runtime.status();
        data["cleanable"] = serde_json::to_value(usage.cleanable)?;
        data["dataLocation"] = json!({
            "path": registry::configured_engine_dir()?,
            "moved": registry::load_settings()?.engine_dir.is_some(),
        });
        data["sizesReady"] = json!(sizes_ready);
        // Memory of open apps; null until the hub has answered once.
        data["memory"] = serde_json::to_value(hub.memory())?;
        let measured_apps: Vec<&str> = overview
            .apps
            .iter()
            .filter(|app| usage.covers(&app.id))
            .map(|app| app.id.as_str())
            .collect();
        data["measuredApps"] = json!(measured_apps);
        // Registrations that cannot be read are left out of `apps`; list them so the user can repair them.
        let damaged: Vec<Value> = registry::damaged()?
            .into_iter()
            .map(|(id, _)| json!({ "id": id }))
            .collect();
        data["damaged"] = Value::Array(damaged);
        Ok(json!({ "data": data }))
    }

    fn apply_update(&mut self, id: &str) -> Result<Value> {
        let applied = update::apply(id)?;
        self.icons.remove(id);
        self.icon_colors.remove(id);
        self.next_icons.remove(id);
        Ok(json!({ "applied": applied }))
    }

    fn set_icon(&mut self, id: &str, choice: IconChoice) -> Result<Value> {
        let result = custom_icon::set(id, choice);
        // Drop cached pictures either way, so the list shows what is on disk.
        self.icons.remove(id);
        self.icon_colors.remove(id);
        self.next_icons.remove(id);
        result?;
        Ok(json!({}))
    }

    fn uninstall(&mut self, id: &str, purge: bool) -> Result<Value> {
        installer::uninstall(id, purge)?;
        self.icons.remove(id);
        self.icon_colors.remove(id);
        self.disk.forget_app(id);
        info!("[manager] uninstalled {id} (purge={purge})");
        Ok(json!({}))
    }
}

fn rename(id: &str, choice: NameChoice) -> Result<Value> {
    let name = custom_name::set(id, choice)?;
    info!("[manager] renamed {id}");
    Ok(json!({ "name": name }))
}

/// What moving app data to `folder` (`None`: the default place) would do, or why it can't.
fn data_move_preview(folder: Option<&Path>) -> Result<Value> {
    let plan = data_move::check(folder)?;
    Ok(json!({
        "folder": folder,
        "to": plan.to,
        "bytes": plan.bytes,
        "sameVolume": plan.same_volume,
    }))
}

fn installed_app(request: &Value) -> Result<String> {
    let id = request
        .get("appId")
        .and_then(Value::as_str)
        .context("missing appId")?;
    registry::validate_id(id)?;
    if !registry::exists(id)? {
        return Err(UserError::NotInstalled(id.to_string()).into());
    }
    Ok(id.to_string())
}

fn flag(request: &Value, key: &str) -> bool {
    request.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn clean(cache: bool) -> Result<Value> {
    if !cache {
        return Err(UserError::NothingSelected.into());
    }
    let freed = cleanup::run(cleanup::Plan { cache })?;
    info!("[manager] cleanup {freed:?}");
    Ok(json!({ "freed": freed }))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    struct FakeHub {
        calls: RefCell<Vec<String>>,
    }

    impl HubActions for FakeHub {
        fn open_app(&self, app_id: &str) {
            self.calls.borrow_mut().push(format!("open {app_id}"));
        }
        fn sleep_idle(&self) {
            self.calls.borrow_mut().push("sleep".into());
        }
        fn set_hibernate_after(&self, app_id: &str, secs: u64) {
            self.calls
                .borrow_mut()
                .push(format!("sleep-after {app_id} {secs}"));
        }
        fn set_ai_access(&self, app_id: &str, read: bool, control: bool) {
            self.calls
                .borrow_mut()
                .push(format!("ai-access {app_id} {read} {control}"));
        }
        fn memory(&self) -> Option<Memory> {
            None
        }
        fn pick_image(&self) -> Result<Option<PathBuf>> {
            self.calls.borrow_mut().push("pick".into());
            Ok(None)
        }
        fn close_apps(&self) {
            self.calls.borrow_mut().push("close-apps".into());
        }
        fn pick_folder(&self) -> Result<Option<PathBuf>> {
            self.calls.borrow_mut().push("pick-folder".into());
            Ok(None)
        }
        fn start_data_move(&self, target: Option<&Path>) -> Result<()> {
            self.calls
                .borrow_mut()
                .push(format!("move-data {target:?}"));
            Ok(())
        }
    }

    #[test]
    fn icon_commands_need_an_installed_app() {
        let (mut c, hub) = (Commands::default(), FakeHub::default());
        for cmd in [
            "pickIcon",
            "resetIcon",
            "rename",
            "resetName",
            "setSleepAfter",
        ] {
            let body = format!(r#"{{"id":1,"cmd":"{cmd}","appId":"not.installed.example"}}"#);
            assert_eq!(reply(&mut c, &hub, &body)["code"], "not_installed", "{cmd}");
        }
        assert!(
            hub.calls.borrow().is_empty(),
            "no file picker for an app that isn't there"
        );
    }

    fn reply(commands: &mut Commands, hub: &FakeHub, body: &str) -> Value {
        serde_json::from_str(&commands.handle(body, hub)).unwrap()
    }

    #[test]
    fn rejects_bad_requests() {
        let (mut c, hub) = (Commands::default(), FakeHub::default());
        assert_eq!(reply(&mut c, &hub, "not json")["ok"], false);
        let r = reply(&mut c, &hub, r#"{"id":1,"cmd":"rm"}"#);
        assert_eq!((r["id"].clone(), r["ok"].clone()), (json!(1), json!(false)));
        assert_eq!(
            reply(&mut c, &hub, r#"{"id":2,"cmd":"open","appId":"../x"}"#)["ok"],
            false
        );
        let r = reply(
            &mut c,
            &hub,
            r#"{"id":3,"cmd":"uninstall","appId":"not.installed.example"}"#,
        );
        assert_eq!(r["code"], "not_installed");
        let r = reply(&mut c, &hub, r#"{"id":4,"cmd":"cleanup"}"#);
        assert_eq!(r["code"], "nothing_selected");
        assert!(
            hub.calls.borrow().is_empty(),
            "rejected requests must not reach the hub"
        );
    }

    #[test]
    fn sleep_goes_to_the_hub() {
        let (mut c, hub) = (Commands::default(), FakeHub::default());
        assert_eq!(
            reply(&mut c, &hub, r#"{"id":5,"cmd":"sleepIdle"}"#)["ok"],
            true
        );
        assert_eq!(*hub.calls.borrow(), vec!["sleep".to_string()]);
    }

    #[test]
    fn close_apps_goes_to_the_hub() {
        let (mut c, hub) = (Commands::default(), FakeHub::default());
        assert_eq!(
            reply(&mut c, &hub, r#"{"id":6,"cmd":"closeApps"}"#)["ok"],
            true
        );
        assert_eq!(*hub.calls.borrow(), vec!["close-apps".to_string()]);
    }

    #[test]
    fn overview_reply_shape() {
        let r = reply(
            &mut Commands::default(),
            &FakeHub::default(),
            r#"{"id":7,"cmd":"overview"}"#,
        );
        assert_eq!(r["id"], 7);
        assert_eq!(r["ok"], true);
        assert!(r["data"]["apps"].is_array());
        assert!(r["data"]["icons"].is_object());
        assert!(r["data"]["iconColors"].is_object());
        assert!(r["data"]["nextIcons"].is_object());
        assert_eq!(r["data"]["runtime"]["progress"]["phase"], "idle");
        assert!(r["data"]["cleanable"]["cacheBytes"].is_u64());
        assert!(r["data"]["damaged"].is_array());
    }

    #[test]
    fn sizes_are_measured_off_the_calling_thread() {
        let (mut c, hub) = (Commands::default(), FakeHub::default());
        let first = reply(&mut c, &hub, r#"{"id":1,"cmd":"overview"}"#);
        assert_eq!(
            first["data"]["sizesReady"], false,
            "the first reply must not wait for a disk scan"
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            let r = reply(&mut c, &hub, r#"{"id":2,"cmd":"overview"}"#);
            if r["data"]["sizesReady"] == true {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "background measurement never finished"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}
