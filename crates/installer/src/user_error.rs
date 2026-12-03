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
    BadIconImage,
    BadName,
    BadSleepAfter,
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
            Self::BadIconImage => "bad_icon_image",
            Self::BadName => "bad_name",
            Self::BadSleepAfter => "bad_sleep_after",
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
            Self::BadIconImage => f.write_str(pick(
                "아이콘으로 쓸 수 없는 파일이에요. 20MB 이하의 PNG, JPG, ICO, BMP, WebP 이미지를 골라 주세요",
                "This file can't be used as an icon. Choose a PNG, JPG, ICO, BMP or WebP image up to 20 MB",
            )),
            Self::BadName => f.write_str(pick(
                "이름은 1자에서 80자 사이로 적어 주세요",
                "Enter a name of 1 to 80 characters",
            )),
            Self::BadSleepAfter => f.write_str(pick(
                "메모리를 비우기까지 시간은 5초에서 24시간 사이로 정하거나, 비우지 않게 해 주세요",
                "Choose a delay from 5 seconds to 24 hours, or never",
            )),
        }
    }
}

impl std::error::Error for UserError {}
