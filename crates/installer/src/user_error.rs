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
    /// The folder app data was moved to is gone (its drive isn't connected).
    DataFolderMissing(String),
    /// The chosen folder already has a `PWA Runtime` folder with something in it.
    DataFolderNotEmpty(String),
    /// Not a fixed local drive (a network share, a removable stick, an optical drive).
    DataFolderNotLocal,
    /// Inside the current data folder, or holding it.
    DataFolderOverlaps,
    /// The folder can't be written to.
    DataFolderNotWritable,
    /// Not enough free space there; sizes in bytes.
    NotEnoughSpace {
        needed: u64,
        free: u64,
    },
    /// App data is already in that folder.
    DataAlreadyThere,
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
            Self::DataFolderMissing(_) => "data_folder_missing",
            Self::DataFolderNotEmpty(_) => "data_folder_not_empty",
            Self::DataFolderNotLocal => "data_folder_not_local",
            Self::DataFolderOverlaps => "data_folder_overlaps",
            Self::DataFolderNotWritable => "data_folder_not_writable",
            Self::NotEnoughSpace { .. } => "not_enough_space",
            Self::DataAlreadyThere => "data_already_there",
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
            Self::DataFolderMissing(path) => write!(
                f,
                "{} ({path})",
                pick(
                    "앱 데이터 폴더를 찾을 수 없어요. 데이터를 옮긴 드라이브를 연결한 뒤 다시 열어 주세요",
                    "The app data folder is missing. Connect the drive you moved it to and open it again",
                )
            ),
            Self::DataFolderNotEmpty(path) => write!(
                f,
                "{} ({path})",
                pick(
                    "고른 곳에 이미 내용이 든 폴더가 있어요. 다른 폴더를 골라 주세요",
                    "There is already a folder with files in it there. Choose another folder",
                )
            ),
            Self::DataFolderNotLocal => f.write_str(pick(
                "이 PC에 연결된 드라이브(내장 드라이브나 외장 SSD)의 폴더를 골라 주세요. 네트워크 위치나 USB 메모리는 쓸 수 없어요",
                "Choose a folder on a drive of this PC (an internal drive or an external SSD). Network locations and USB sticks can't be used",
            )),
            Self::DataFolderOverlaps => f.write_str(pick(
                "지금 앱 데이터가 있는 폴더 안이나 그 폴더를 품은 곳으로는 옮길 수 없어요",
                "App data can't move inside its current folder, or into a folder that holds it",
            )),
            Self::DataFolderNotWritable => f.write_str(pick(
                "그 폴더에 쓸 수 없어요. 다른 폴더를 골라 주세요",
                "That folder can't be written to. Choose another folder",
            )),
            Self::NotEnoughSpace { needed, free } => write!(
                f,
                "{} ({} MB / {} MB)",
                pick(
                    "그 드라이브에 공간이 부족해요. 필요한 공간 / 남은 공간",
                    "Not enough space on that drive. Needed / free",
                ),
                needed.div_ceil(1024 * 1024),
                free / (1024 * 1024)
            ),
            Self::DataAlreadyThere => f.write_str(pick(
                "앱 데이터가 이미 그 위치에 있어요",
                "App data is already there",
            )),
        }
    }
}

impl std::error::Error for UserError {}
