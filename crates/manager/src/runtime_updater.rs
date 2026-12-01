//! Downloads runtime updates in the background. The manager runs on the hub's UI thread, so app windows must not freeze during the download.

use std::sync::{Arc, Mutex};

use anyhow::Result;
use log::warn;
use pwa_runtime_installer::self_update;
use pwa_runtime_installer::user_error::UserError;
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase", tag = "phase")]
enum Phase {
    #[default]
    Idle,
    Installing,
    Installed {
        version: String,
    },
    Failed,
}

#[derive(Default)]
pub struct RuntimeUpdater {
    phase: Arc<Mutex<Phase>>,
}

impl RuntimeUpdater {
    pub fn status(&self) -> Value {
        let phase = self.phase.lock().expect("updater lock").clone();
        json!({
            "version": self_update::current_version(),
            "available": self_update::known_update().map(|r| r.version),
            "progress": phase,
        })
    }

    pub fn start(&self) -> Result<()> {
        let release = self_update::known_update().ok_or(UserError::NoUpdate)?;
        {
            let mut phase = self.phase.lock().expect("updater lock");
            if matches!(*phase, Phase::Installing) {
                return Ok(());
            }
            *phase = Phase::Installing;
        }
        let phase = Arc::clone(&self.phase);
        std::thread::spawn(move || {
            let next = match self_update::install(&release) {
                Ok(version) => Phase::Installed { version },
                Err(e) => {
                    warn!("runtime update failed: {e:#}");
                    Phase::Failed
                }
            };
            *phase.lock().expect("updater lock") = next;
        });
        Ok(())
    }
}
