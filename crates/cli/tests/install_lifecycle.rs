//! Install, uninstall and reinstall through the real `pwa-runtime` executable.
//!
//! Each test runs the CLI with `LOCALAPPDATA` and `APPDATA` pointed at its own temporary folder and
//! serves the web app from a tiny HTTP server on 127.0.0.1, so nothing on the machine is touched.
//! Only exit codes and files are checked, so the tests pass whatever the display language is.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

const APP_ID: &str = "127.0.0.1";

/// A one-app web site whose manifest name can be changed between steps.
struct Site {
    base: String,
    files: Arc<Mutex<HashMap<String, String>>>,
}

impl Site {
    fn start(name: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!(
            "http://127.0.0.1:{}/app/",
            listener.local_addr().unwrap().port()
        );
        let files = Arc::new(Mutex::new(HashMap::new()));
        let shared = Arc::clone(&files);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                serve(stream, &shared);
            }
        });
        let site = Self { base, files };
        site.put("/app/", r#"<link rel="manifest" href="m.json">"#);
        site.set_name(name);
        site
    }

    fn put(&self, path: &str, body: &str) {
        self.files.lock().unwrap().insert(path.into(), body.into());
    }

    fn set_name(&self, name: &str) {
        self.put("/app/m.json", &format!(r#"{{"name": "{name}"}}"#));
    }
}

fn serve(stream: TcpStream, files: &Mutex<HashMap<String, String>>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request = String::new();
    if reader.read_line(&mut request).is_err() {
        return;
    }
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) <= 2 {
            break;
        }
    }
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    let path = path.split('?').next().unwrap_or(path);
    let (status, body) = match files.lock().unwrap().get(path) {
        Some(body) => ("200 OK", body.clone()),
        None => ("404 Not Found", String::new()),
    };
    let mut stream = stream;
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// A throwaway user profile for the CLI.
struct Profile {
    dir: PathBuf,
}

impl Profile {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pwa-rt-cli-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Local")).unwrap();
        std::fs::create_dir_all(dir.join("Roaming")).unwrap();
        std::fs::create_dir_all(dir.join("Desktop")).unwrap();
        Self { dir }
    }

    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_pwa-runtime"))
            .args(args)
            .env("LOCALAPPDATA", self.dir.join("Local"))
            .env("APPDATA", self.dir.join("Roaming"))
            // The desktop is %USERPROFILE%\Desktop.
            .env("USERPROFILE", &self.dir)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> Output {
        let out = self.cli(args);
        assert!(
            out.status.success(),
            "{args:?} failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }

    fn app_dir(&self) -> PathBuf {
        self.dir.join(r"Local\pwa-runtime\apps").join(APP_ID)
    }

    fn profile_dir(&self) -> PathBuf {
        self.dir
            .join(r"Local\pwa-runtime\engine\webview2\EBWebView")
            .join(format!("WV2Profile_{APP_ID}"))
    }

    fn shortcuts(&self) -> Vec<PathBuf> {
        let dir = self
            .dir
            .join(r"Roaming\Microsoft\Windows\Start Menu\Programs");
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "lnk"))
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Opens a file with no sharing, the way another program holding it would.
fn hold(path: &Path) -> std::fs::File {
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}

#[test]
fn reinstall_waits_until_deleted_data_is_gone() {
    let (site, p) = (Site::start("Alpha"), Profile::new("old-data"));
    p.ok(&["install", "--url", &site.base, "--yes"]);
    std::fs::create_dir_all(p.profile_dir()).unwrap();
    let old = p.profile_dir().join("old-data.txt");
    std::fs::write(&old, "old").unwrap();

    let held = hold(&old);
    p.ok(&["uninstall", APP_ID, "--purge-data", "--yes"]);
    let refused = p.cli(&["install", "--url", &site.base, "--yes"]);
    assert!(
        !refused.status.success(),
        "must not reuse data that is still being deleted"
    );
    assert!(!p.app_dir().join("app.json").exists());

    drop(held);
    p.ok(&["install", "--url", &site.base, "--yes"]);
    assert!(
        !old.exists(),
        "the old data is gone before the new install uses the profile"
    );
}

#[test]
fn a_shortcut_that_cannot_be_deleted_keeps_the_app_installed() {
    let (site, p) = (Site::start("Alpha"), Profile::new("held-link"));
    p.ok(&["install", "--url", &site.base, "--yes"]);
    let links = p.shortcuts();
    assert_eq!(links.len(), 1);

    let held = hold(&links[0]);
    assert!(!p.cli(&["uninstall", APP_ID, "--yes"]).status.success());
    assert!(
        p.app_dir().join("app.json").exists(),
        "kept so the uninstall can be retried"
    );

    drop(held);
    p.ok(&["uninstall", APP_ID, "--yes"]);
    assert!(p.shortcuts().is_empty());
    assert!(!p.app_dir().join("app.json").exists());
}

#[test]
fn reinstalling_drops_updates_found_for_the_old_registration() {
    let (site, p) = (Site::start("Alpha"), Profile::new("stale-update"));
    p.ok(&["install", "--url", &site.base, "--yes"]);
    site.set_name("Beta");
    p.ok(&["update", APP_ID, "--check"]);
    assert!(
        p.app_dir().join("update.json").exists(),
        "the rename is waiting"
    );

    site.set_name("Gamma");
    p.ok(&["install", "--url", &site.base, "--replace", "--yes"]);
    assert!(!p.app_dir().join("update.json").exists());
    assert!(!p.app_dir().join("icon.next.ico").exists());
}

#[test]
fn a_site_without_a_manifest_installs_as_a_website() {
    let (site, p) = (Site::start("Alpha"), Profile::new("website"));
    // No manifest and no favicon.ico (404): the install still succeeds with the launcher icon.
    site.put(
        "/app/",
        "<title>Plain &amp; Simple</title><p>no manifest here</p>",
    );
    p.ok(&["install", "--url", &site.base, "--yes"]);
    let record = std::fs::read_to_string(p.app_dir().join("app.json")).unwrap();
    assert!(record.contains(r#""name": "Plain & Simple""#), "{record}");
    assert!(record.contains(r#""manifest_url": null"#), "{record}");
    assert_eq!(p.shortcuts().len(), 1);

    // The title changing is not an update for a website.
    site.put("/app/", "<title>Inbox (3)</title>");
    p.ok(&["update", APP_ID, "--check"]);
    let state = std::fs::read_to_string(p.app_dir().join("update.json")).unwrap();
    assert!(state.contains(r#""pending": null"#), "{state}");
    p.ok(&["uninstall", APP_ID, "--yes"]);
}

#[test]
fn an_app_can_be_renamed_and_keeps_its_name_over_updates() {
    let (site, p) = (Site::start("Alpha"), Profile::new("rename"));
    let programs = p.dir.join(r"Roaming\Microsoft\Windows\Start Menu\Programs");
    p.ok(&["install", "--url", &site.base, "--desktop", "--yes"]);

    p.ok(&["rename", APP_ID, "  My Alpha  "]);
    let record = std::fs::read_to_string(p.app_dir().join("app.json")).unwrap();
    assert!(record.contains(r#""name": "My Alpha""#), "{record}");
    assert!(programs.join("My Alpha.lnk").exists());
    assert!(!programs.join("Alpha.lnk").exists());
    assert!(
        p.dir.join(r"Desktop\My Alpha.lnk").exists(),
        "the desktop shortcut follows"
    );
    assert!(!p.cli(&["rename", APP_ID, "   "]).status.success());

    // The site's own rename is not offered over the user's.
    site.set_name("Beta");
    p.ok(&["update", APP_ID, "--check"]);
    let state = std::fs::read_to_string(p.app_dir().join("update.json")).unwrap();
    assert!(state.contains(r#""pending": null"#), "{state}");

    p.ok(&["rename", APP_ID, "--reset"]);
    let record = std::fs::read_to_string(p.app_dir().join("app.json")).unwrap();
    assert!(record.contains(r#""name": "Beta""#), "{record}");
    assert!(programs.join("Beta.lnk").exists());
    p.ok(&["uninstall", APP_ID, "--yes"]);
    assert!(p.shortcuts().is_empty());
}

/// The engine folder in the default place, and the settings file, of a test profile.
fn default_engine(p: &Profile) -> PathBuf {
    p.dir.join(r"Local\pwa-runtime\engine\webview2")
}

fn settings(p: &Profile) -> String {
    std::fs::read_to_string(p.dir.join(r"Local\pwa-runtime\settings.json")).unwrap_or_default()
}

#[test]
fn app_data_moves_to_another_folder_and_back() {
    let p = Profile::new("move-data");
    let marker = default_engine(&p).join(r"EBWebView\WV2Profile_x\Cookies");
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(&marker, "signed in").unwrap();
    let parent = p.dir.join("Other drive");
    std::fs::create_dir_all(&parent).unwrap();

    p.ok(&["move-data", parent.to_str().unwrap(), "--yes"]);
    let moved = parent.join(r"PWA Runtime\EBWebView\WV2Profile_x\Cookies");
    assert_eq!(std::fs::read_to_string(&moved).unwrap(), "signed in");
    assert!(!default_engine(&p).exists(), "the old folder is gone");
    assert!(
        !default_engine(&p).parent().unwrap().exists(),
        "and its empty parent"
    );
    assert!(settings(&p).contains("PWA Runtime"), "{}", settings(&p));
    let shown = String::from_utf8_lossy(&p.ok(&["data-location"]).stdout).to_string();
    assert!(shown.contains("PWA Runtime"), "{shown}");

    p.ok(&["move-data", "--default", "--yes"]);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "signed in");
    assert!(!parent.join("PWA Runtime").exists());
    assert!(!settings(&p).contains("engine_dir"), "{}", settings(&p));
}

#[test]
fn app_data_never_moves_into_a_folder_with_files() {
    let p = Profile::new("move-full");
    std::fs::create_dir_all(default_engine(&p)).unwrap();
    let taken = p.dir.join(r"Other drive\PWA Runtime");
    std::fs::create_dir_all(&taken).unwrap();
    std::fs::write(taken.join("mine.txt"), "keep").unwrap();

    let other = p.dir.join("Other drive");
    assert!(
        !p.cli(&["move-data", other.to_str().unwrap(), "--yes"])
            .status
            .success()
    );
    assert_eq!(
        std::fs::read_to_string(taken.join("mine.txt")).unwrap(),
        "keep"
    );
    assert!(default_engine(&p).exists());
    assert!(settings(&p).is_empty(), "nothing switched");
}

#[test]
fn a_missing_data_folder_is_not_replaced_by_an_empty_one() {
    let (site, p) = (Site::start("Alpha"), Profile::new("move-missing"));
    let gone = p.dir.join(r"Unplugged\PWA Runtime");
    std::fs::create_dir_all(p.dir.join(r"Local\pwa-runtime")).unwrap();
    std::fs::write(
        p.dir.join(r"Local\pwa-runtime\settings.json"),
        serde_like_json_path(&gone),
    )
    .unwrap();
    // Installing doesn't touch app data; opening an app is where a missing folder stops (with a message).
    let _ = p.cli(&["install", "--url", &site.base, "--yes"]);
    assert!(!p.cli(&["move-data", "--default", "--yes"]).status.success());
    assert!(!gone.exists(), "no empty folder in its place");
    assert!(!default_engine(&p).exists(), "nor in the default place");
}

/// `{"engine_dir": "<path>"}` with the backslashes JSON needs.
fn serde_like_json_path(path: &Path) -> String {
    format!(
        r#"{{"engine_dir": "{}"}}"#,
        path.display().to_string().replace('\\', "\\\\")
    )
}

#[test]
fn purging_moved_data_deletes_only_its_own_folder() {
    let (site, p) = (Site::start("Alpha"), Profile::new("move-purge"));
    p.ok(&["install", "--url", &site.base, "--yes"]);
    let parent = p.dir.join("Other drive");
    std::fs::create_dir_all(&parent).unwrap();
    std::fs::write(parent.join("unrelated.txt"), "keep").unwrap();
    p.ok(&["move-data", parent.to_str().unwrap(), "--yes"]);
    assert!(parent.join("PWA Runtime").is_dir());

    p.ok(&["uninstall", APP_ID, "--purge-data", "--yes"]);
    p.ok(&["setup", "--uninstall", "--purge-apps", "--yes"]);
    assert!(!parent.join("PWA Runtime").exists());
    assert_eq!(
        std::fs::read_to_string(parent.join("unrelated.txt")).unwrap(),
        "keep",
        "the folder the user picked is theirs"
    );
}

#[test]
fn a_move_cut_short_after_the_copy_is_finished_next_time() {
    let p = Profile::new("move-journal");
    let root = p.dir.join(r"Local\pwa-runtime");
    // The data made it to its new place, but the settings never switched.
    let to = p.dir.join(r"Other drive\PWA Runtime");
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(to.join("Cookies"), "signed in").unwrap();
    std::fs::create_dir_all(&root).unwrap();
    let journal = format!(
        r#"{{"from": "{}", "to": "{}", "stage": "switching"}}"#,
        default_engine(&p)
            .display()
            .to_string()
            .replace('\\', "\\\\"),
        to.display().to_string().replace('\\', "\\\\")
    );
    std::fs::write(root.join("data-move.json"), journal).unwrap();

    // Any move starts by finishing the earlier one; this one then has nothing to do.
    let parent = p.dir.join("Other drive");
    assert!(
        !p.cli(&["move-data", parent.to_str().unwrap(), "--yes"])
            .status
            .success()
    );
    assert!(settings(&p).contains("PWA Runtime"), "{}", settings(&p));
    assert!(!root.join("data-move.json").exists());
    assert_eq!(
        std::fs::read_to_string(to.join("Cookies")).unwrap(),
        "signed in"
    );
}

#[test]
fn the_sleep_delay_can_be_changed() {
    let (site, p) = (Site::start("Alpha"), Profile::new("sleep-after"));
    p.ok(&["install", "--url", &site.base, "--yes"]);
    let has_delay = |secs: u64| {
        let record = std::fs::read_to_string(p.app_dir().join("app.json")).unwrap();
        record.contains(&format!(r#""hibernate_after_secs": {secs},"#))
    };
    assert!(has_delay(30), "the default");
    p.ok(&["sleep-after", APP_ID, "300"]);
    assert!(has_delay(300));
    p.ok(&["sleep-after", APP_ID, "0"]);
    assert!(has_delay(0), "never");
    for out_of_range in ["3", "86401"] {
        assert!(
            !p.cli(&["sleep-after", APP_ID, out_of_range])
                .status
                .success()
        );
    }
    assert!(has_delay(0), "a refused value changes nothing");
}

#[test]
fn reinstalling_keeps_the_desktop_shortcut() {
    let (site, p) = (Site::start("Alpha"), Profile::new("keep-desktop"));
    let desktop_link = p.dir.join(r"Desktop\Alpha.lnk");
    p.ok(&["install", "--url", &site.base, "--desktop", "--yes"]);
    assert!(desktop_link.exists());

    p.ok(&["install", "--url", &site.base, "--replace", "--yes"]);
    assert!(desktop_link.exists(), "kept without --desktop");
    p.ok(&["uninstall", APP_ID, "--yes"]);
    assert!(!desktop_link.exists());
}

#[test]
fn another_programs_shortcut_with_the_same_name_is_left_alone() {
    let (site, p) = (Site::start("Alpha"), Profile::new("name-clash"));
    let programs = p.dir.join(r"Roaming\Microsoft\Windows\Start Menu\Programs");
    std::fs::create_dir_all(&programs).unwrap();
    // Not a real shortcut, just a file another program owns.
    let theirs = programs.join("Alpha.lnk");
    std::fs::write(&theirs, "theirs").unwrap();

    p.ok(&["install", "--url", &site.base, "--yes"]);
    let ours = programs.join(format!("Alpha ({APP_ID}).lnk"));
    assert!(ours.exists(), "{:?}", p.shortcuts());
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "theirs");

    // Reinstalling keeps using the same shortcut instead of adding another.
    p.ok(&["install", "--url", &site.base, "--replace", "--yes"]);
    assert_eq!(p.shortcuts().len(), 2, "{:?}", p.shortcuts());
    assert!(ours.exists());

    p.ok(&["uninstall", APP_ID, "--yes"]);
    assert_eq!(p.shortcuts(), vec![theirs.clone()]);
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "theirs");
}

/// A 2x2 red 24-bit BMP, small enough to write by hand.
fn red_bmp() -> Vec<u8> {
    let row = [0u8, 0, 255, 0, 0, 255, 0, 0]; // two BGR pixels + 2 bytes of row padding
    let pixels: Vec<u8> = [row, row].concat();
    let mut bmp = Vec::new();
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&2i32.to_le_bytes());
    bmp.extend_from_slice(&2i32.to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&24u16.to_le_bytes());
    bmp.extend_from_slice(&[0; 24]);
    bmp.extend_from_slice(&pixels);
    bmp
}

#[test]
fn the_icon_can_be_changed_and_reset() {
    let (site, p) = (Site::start("Alpha"), Profile::new("icon"));
    site.put("/app/", "<title>Plain</title>");
    p.ok(&["install", "--url", &site.base, "--yes"]);
    let icon = p.app_dir().join("icon.ico");
    let letter = std::fs::read(&icon).expect("a site without icons gets a letter icon");

    let file = p.dir.join("red.bmp");
    std::fs::write(&file, red_bmp()).unwrap();
    p.ok(&["icon", APP_ID, "--file", file.to_str().unwrap()]);
    assert_ne!(std::fs::read(&icon).unwrap(), letter);
    let record = std::fs::read_to_string(p.app_dir().join("app.json")).unwrap();
    assert!(record.contains(r#""custom_icon": true"#), "{record}");
    assert_eq!(
        p.shortcuts().len(),
        1,
        "shortcuts were recreated, not added"
    );

    let not_an_image = p.dir.join("notes.txt");
    std::fs::write(&not_an_image, "hello").unwrap();
    assert!(
        !p.cli(&["icon", APP_ID, "--file", not_an_image.to_str().unwrap()])
            .status
            .success()
    );
    assert!(
        std::fs::read_to_string(p.app_dir().join("app.json"))
            .unwrap()
            .contains(r#""custom_icon": true"#),
        "a failed change keeps the icon that was set"
    );

    p.ok(&["icon", APP_ID, "--reset"]);
    assert_eq!(
        std::fs::read(&icon).unwrap(),
        letter,
        "back to the same letter icon"
    );
    let record = std::fs::read_to_string(p.app_dir().join("app.json")).unwrap();
    assert!(record.contains(r#""custom_icon": false"#), "{record}");
    assert!(!p.app_dir().join("icon.ico.set").exists());
    assert!(!p.app_dir().join("icon.ico.prev").exists());
}

#[test]
fn a_damaged_registration_is_shown_and_can_be_repaired() {
    let (site, p) = (Site::start("Alpha"), Profile::new("damaged"));
    p.ok(&["install", "--url", &site.base, "--yes"]);
    std::fs::write(p.app_dir().join("app.json"), "{ not json").unwrap();

    let listed = p.cli(&["list"]);
    assert!(
        !listed.status.success(),
        "a damaged registration is an error, not an empty list"
    );
    assert!(String::from_utf8_lossy(&listed.stdout).contains(APP_ID));

    p.ok(&[
        "install",
        "--url",
        &site.base,
        "--app-id",
        APP_ID,
        "--replace",
        "--yes",
    ]);
    p.ok(&["list"]);
    assert_eq!(
        p.shortcuts().len(),
        1,
        "the existing shortcut was taken over, not duplicated"
    );
}
