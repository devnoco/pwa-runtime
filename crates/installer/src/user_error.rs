//! Errors meant to be shown to the user as is. The manager translates them by `code()`; the CLI uses `Display` (current language).

use pwa_runtime_core::locale::pick;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserError {
    EngineRunning,
    AppOpen,
    NotInstalled(String),
    NothingSelected,
    NoUpdate,
    OldDataInUse,
}

impl UserError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::EngineRunning => "engine_running",
            Self::AppOpen => "app_open",
            Self::NotInstalled(_) => "not_installed",
            Self::NothingSelected => "nothing_selected",
            Self::NoUpdate => "no_update",
            Self::OldDataInUse => "old_data_in_use",
        }
    }
}

impl std::fmt::Display for UserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EngineRunning => f.write_str(pick(
                "앱을 모두 닫은 뒤에 다시 해 주세요",
                "Close all apps and try again",
            )),
            Self::AppOpen => f.write_str(pick("앱을 먼저 닫아 주세요", "Close the app first")),
            Self::NotInstalled(id) => {
                write!(
                    f,
                    "{}: {id}",
                    pick("설치되지 않은 앱이에요", "This app isn't installed")
                )
            }
            Self::NothingSelected => {
                f.write_str(pick("비울 항목을 골라 주세요", "Choose something to clear"))
            }
            Self::NoUpdate => f.write_str(pick("새 업데이트가 없어요", "No updates")),
            Self::OldDataInUse => f.write_str(pick(
                "전에 지운 이 앱의 데이터가 아직 사용 중이에요. 앱을 모두 닫은 뒤 다시 설치해 주세요",
                "Data from this app's earlier install is still in use. Close all apps and install again",
            )),
        }
    }
}

impl std::error::Error for UserError {}
