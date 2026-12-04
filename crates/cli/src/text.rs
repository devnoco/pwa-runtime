//! Text printed by the CLI: Korean when the Windows display language is Korean, English otherwise.

use pwa_runtime_core::locale::pick;
use pwa_runtime_core::say;

pub fn cancelled() -> &'static str {
    pick("취소했어요.", "Cancelled.")
}

pub fn continue_question() -> &'static str {
    pick("계속할까요?", "Continue?")
}

pub fn host_registered(name: &str) -> String {
    say!(ko: "호스트를 등록했어요: {name}", en: "Registered host: {name}")
}

pub fn host_unregistered() -> &'static str {
    pick("호스트 등록을 해제했어요.", "Unregistered the host.")
}

pub fn label_executable() -> &'static str {
    pick("실행 파일", "Executable")
}

pub fn label_allowed_extensions() -> &'static str {
    pick("허용 확장", "Allowed extensions")
}

pub fn memory_released(sent: bool) -> &'static str {
    if sent {
        pick(
            "최소화한 앱의 메모리를 비웠어요.",
            "Freed memory used by minimized apps.",
        )
    } else {
        pick("실행 중인 앱이 없어요.", "No apps are running.")
    }
}

pub fn runtime_uninstall_intro(app_count: usize) -> String {
    say!(
        ko: "PWA Runtime을 제거해요. 설치한 앱 {app_count}개의 바로가기도 함께 지워요.",
        en: "Removing PWA Runtime. Shortcuts for {app_count} installed app(s) will be removed too.",
    )
}

pub fn runtime_uninstall_purge_warning() -> &'static str {
    pick(
        "설치한 앱의 데이터(로컬 저장소, 로그인)까지 영구히 지워요.",
        "App data (local storage, sign-ins) will be permanently deleted.",
    )
}

pub fn runtime_uninstall_keeps_data(path: &str) -> String {
    say!(ko: "앱 데이터는 남겨 둬요: {path}", en: "App data is kept: {path}")
}

pub fn runtime_uninstalled(app_count: usize) -> String {
    say!(
        ko: "제거했어요 (앱 {app_count}개 정리). 이 창을 닫으면 실행 파일 폴더도 지워져요.",
        en: "Removed ({app_count} app(s) cleaned up). The program folder is deleted after this window closes.",
    )
}

pub fn update_some_failed(count: usize) -> String {
    say!(
        ko: "앱 {count}개는 업데이트를 확인하거나 반영하지 못했어요",
        en: "{count} app(s) could not be checked or updated",
    )
}

pub fn uninstall_data_pending() -> &'static str {
    pick(
        "일부 데이터는 아직 사용 중이라 다음에 런타임이 시작될 때 지워요. 그 전에 같은 앱을 다시 설치하면 설치가 잠시 거절돼요.",
        "Some data is still in use and will be deleted the next time the runtime starts. Reinstalling the same app before then is refused until it is gone.",
    )
}

pub fn damaged_app(id: &str, reason: &str) -> String {
    say!(
        ko: "{id}: 등록 정보가 손상됐어요 ({reason}). 앱 데이터는 그대로예요.\n  복구: pwa-runtime install --url <앱 주소> --app-id {id} --replace",
        en: "{id}: its registration is damaged ({reason}). The app's data is untouched.\n  To repair: pwa-runtime install --url <app address> --app-id {id} --replace",
    )
}

pub fn damaged_apps_found(count: usize) -> String {
    say!(
        ko: "손상된 등록이 {count}개 있어요",
        en: "{count} damaged registration(s) found",
    )
}

pub fn uninstall_left_behind(paths: &str) -> String {
    say!(
        ko: "다음 폴더는 지우지 못했어요. 직접 지워 주세요:\n{paths}",
        en: "These folders could not be deleted. Please delete them yourself:\n{paths}",
    )
}

pub fn double_click_intro() -> &'static str {
    pick(
        "PWA Runtime을 이 PC의 내 계정에 설치해요. 관리자 권한은 필요 없어요.",
        "This installs PWA Runtime for your account on this PC. No admin rights needed.",
    )
}

pub fn double_click_question() -> &'static str {
    pick("설치할까요?", "Install it?")
}

pub fn double_click_next() -> &'static str {
    pick(
        "이제 브라우저에서 PWA Runtime 확장의 버튼을 눌러 사이트를 앱으로 설치하세요. 설치한 앱은 시작 메뉴에서 열어요.",
        "Now click the PWA Runtime extension's button in your browser to install a site as an app. Installed apps open from the Start menu.",
    )
}

pub fn press_enter_to_close() -> &'static str {
    pick(
        "Enter를 누르면 이 창이 닫혀요.",
        "Press Enter to close this window.",
    )
}

pub fn setup_done() -> &'static str {
    pick("PWA Runtime을 설치했어요", "PWA Runtime installed")
}

pub fn setup_path(added: bool) -> &'static str {
    if added {
        pick(
            "추가함 (새 터미널부터 `pwa-runtime` 사용 가능)",
            "added (use `pwa-runtime` in a new terminal)",
        )
    } else {
        pick("이미 등록됨", "already set")
    }
}

pub fn setup_host(ids: &str) -> String {
    say!(ko: "확장 호스트: 등록함 (허용 확장 {ids})", en: "Extension host: registered (allowed {ids})")
}

pub fn setup_apps_entry() -> &'static str {
    pick(
        "설정 > 앱 > 설치된 앱에 \"PWA Runtime\"으로 표시돼요",
        "Listed as \"PWA Runtime\" in Settings > Apps > Installed apps",
    )
}

pub fn webview2_missing() -> &'static str {
    pick(
        "WebView2 런타임: 없음. 앱을 실행하려면 설치해야 해요.",
        "WebView2 Runtime: not found. Install it to run apps.",
    )
}

pub fn install_location(path: &str) -> String {
    say!(ko: "설치 위치: {path}", en: "Location: {path}")
}

pub fn install_shortcuts(desktop: bool) -> &'static str {
    match desktop {
        true => pick(
            "바로가기: 시작 메뉴, 바탕화면",
            "Shortcuts: Start menu, desktop",
        ),
        false => pick("바로가기: 시작 메뉴", "Shortcuts: Start menu"),
    }
}

pub fn install_origin_notice(origin: &str) -> String {
    say!(
        ko: "이 앱은 {origin}의 코드를 실행하고 그 사이트와 통신해요.",
        en: "This app runs code from {origin} and talks to that site.",
    )
}

pub fn install_website_notice() -> String {
    say!(
        ko: "이 사이트에는 웹 앱 정보(manifest)가 없어서 페이지 제목과 아이콘으로 설치해요.",
        en: "This site has no web app manifest, so it is installed with the page's title and icon.",
    )
}

pub fn install_question(name: &str, id: &str) -> String {
    say!(ko: "{name} 앱(id: {id})을 설치할까요?", en: "Install {name} (id: {id})?")
}

pub fn icon_changed(id: &str, reset: bool) -> String {
    if reset {
        say!(ko: "사이트 아이콘으로 되돌렸어요: {id}", en: "Back to the site's icon: {id}")
    } else {
        say!(ko: "아이콘을 바꿨어요: {id}", en: "Icon changed: {id}")
    }
}

pub fn data_location(path: &str) -> String {
    say!(ko: "앱 데이터 위치: {path}", en: "App data: {path}")
}

pub fn data_location_default(path: &str) -> String {
    say!(ko: "기본 위치: {path}", en: "Default place: {path}")
}

pub fn move_data_plan(from: &str, to: &str, mb: u64) -> String {
    say!(
        ko: "앱 데이터({mb} MB)를 옮겨요\n  지금: {from}\n  새 위치: {to}\n옮기는 동안 앱을 열 수 없어요. 끝나면 지금 위치의 데이터는 지워요.",
        en: "Moving app data ({mb} MB)\n  From: {from}\n  To: {to}\nApps can't open while it moves. The data at the old place is deleted afterwards."
    )
}

pub fn move_data_done(to: &str) -> String {
    say!(ko: "앱 데이터를 옮겼어요: {to}", en: "App data moved: {to}")
}

pub fn sleep_after_set(id: &str, secs: u64) -> String {
    if secs == 0 {
        say!(
            ko: "최소화해도 메모리를 비우지 않게 바꿨어요: {id} (열려 있는 창은 다시 열 때부터)",
            en: "Set to never sleep: {id} (an open window picks this up when opened again)"
        )
    } else {
        say!(
            ko: "최소화하고 {secs}초 뒤에 메모리를 비우게 바꿨어요: {id} (열려 있는 창은 다시 열 때부터)",
            en: "Set to sleep {secs} s after minimizing: {id} (an open window picks this up when opened again)"
        )
    }
}

pub fn renamed(id: &str, name: &str) -> String {
    say!(ko: "이름을 바꿨어요: {name} ({id})", en: "Renamed: {name} ({id})")
}

pub fn installed(name: &str, id: &str) -> String {
    say!(ko: "설치했어요: {name} ({id})", en: "Installed: {name} ({id})")
}

pub fn shortcut_line(path: &str) -> String {
    say!(ko: "  바로가기: {path}", en: "  Shortcut: {path}")
}

pub fn no_apps() -> &'static str {
    pick("설치한 앱이 없어요.", "No apps installed.")
}

pub fn uninstall_purge_warning(name: &str, size: &str) -> String {
    say!(
        ko: "{name} 앱의 데이터({size})를 영구히 지워요. 서버와 동기화하지 않은 내용은 되살릴 수 없어요.",
        en: "{name}'s data ({size}) will be permanently deleted. Anything not synced to a server can't be recovered.",
    )
}

pub fn uninstall_question(name: &str, purge: bool) -> String {
    match purge {
        true => say!(ko: "{name} 앱과 데이터를 삭제할까요?", en: "Delete {name} and its data?"),
        false => say!(ko: "{name} 앱을 삭제할까요?", en: "Delete {name}?"),
    }
}

pub fn uninstalled(shortcuts: usize) -> String {
    say!(ko: "삭제했어요: 바로가기 {shortcuts}개 제거", en: "Deleted: removed {shortcuts} shortcut(s)")
}

pub fn uninstall_kept_data(path: &str, id: &str) -> String {
    say!(
        ko: "데이터는 남겨 뒀어요: {path}\n(완전히 지우려면 다시 설치한 뒤 `uninstall {id} --purge-data`)",
        en: "Data was kept: {path}\n(To delete it, reinstall and run `uninstall {id} --purge-data`)",
    )
}

pub fn update_none(name: &str) -> String {
    say!(ko: "{name}: 바뀐 것이 없어요", en: "{name}: up to date")
}

pub fn update_failed(name: &str, error: &str) -> String {
    say!(ko: "{name}: 확인하지 못했어요 ({error})", en: "{name}: couldn't check ({error})")
}

pub fn update_found(name: &str) -> String {
    say!(ko: "{name}: 바뀐 내용이 있어요", en: "{name}: changes found")
}

pub fn update_name_line(name: &str) -> String {
    say!(ko: "  새 이름: {name}", en: "  New name: {name}")
}

pub fn update_icon_line() -> &'static str {
    pick("  새 아이콘", "  New icon")
}

pub fn update_question() -> &'static str {
    pick("반영할까요?", "Apply?")
}

pub fn update_applied() -> &'static str {
    pick("  반영했어요", "  Applied")
}

pub fn runtime_latest(version: &str) -> String {
    say!(ko: "최신 버전을 쓰고 있어요 ({version})", en: "You're on the latest version ({version})")
}

pub fn runtime_available(current: &str, next: &str) -> String {
    say!(ko: "새 버전이 있어요: {current} → {next}", en: "New version available: {current} → {next}")
}

pub fn runtime_updated(version: &str) -> String {
    say!(
        ko: "{version} 버전을 받았어요. 앱과 관리 화면을 모두 닫았다가 다시 열면 적용돼요.",
        en: "Installed {version}. It takes effect after you close all apps and the manager and open them again."
    )
}
