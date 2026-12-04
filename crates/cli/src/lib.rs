//! Entry point shared by shortcuts, the command line and manager requests.
//! If a hub is running, only the request is forwarded; otherwise this process becomes the hub and runs until every window is closed.

use std::time::Duration;

use anyhow::Result;
use log::info;
use pwa_runtime_core::hub::{self, HubRequest, LaunchRole};
use pwa_runtime_core::{AppResolver, HubOptions, HubStart};
use pwa_runtime_installer::{self as installer, registry};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub fn open_app(id: &str) -> Result<()> {
    registry::load(id)?;
    serve(
        HubRequest::Open(id.to_string()),
        HubStart::App(id.to_string()),
    )
}

pub fn open_manager() -> Result<()> {
    serve(HubRequest::OpenManager, HubStart::Panel)
}

fn serve(request: HubRequest, start: HubStart) -> Result<()> {
    match hub::connect_or_become_hub(&request, CONNECT_TIMEOUT)? {
        LaunchRole::Forwarded => {
            info!("forwarded to running hub");
            Ok(())
        }
        LaunchRole::Hub(guard) => {
            info!("starting hub");
            // A data move cut short is finished or undone before the engine opens its folder.
            if let Err(e) = installer::data_move::recover() {
                log::warn!("could not finish an interrupted data move: {e:#}");
            }
            // App data moved to a drive that isn't connected stops here with a message, instead of the
            // engine starting over in an empty folder.
            registry::engine_data_dir()?;
            installer::self_update::remove_old_binaries();
            installer::profile_removal::finish_pending();
            // A self-updated runtime keeps the host registration from its first setup; allow new store IDs.
            if let Err(e) =
                installer::native_host::add_missing_ids(&installer::setup::default_extension_ids())
            {
                log::warn!("could not update the native host registration: {e:#}");
            }
            if let Err(e) = installer::setup::refresh_uninstall_entry() {
                log::warn!("could not update the Installed apps entry: {e:#}");
            }
            let resolver: AppResolver = Box::new(|id| {
                let config = installer::app_config(&registry::load(id)?)?;
                installer::update::spawn_check_if_due(id);
                Ok(config)
            });
            let options = HubOptions {
                resolver,
                panel: Some(pwa_runtime_manager::panel_spec()?),
                state_file: Some(registry::hub_state_path()?),
            };
            pwa_runtime_core::run_hub(guard, start, options)
        }
    }
}
