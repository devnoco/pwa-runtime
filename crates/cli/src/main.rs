//! pwa-runtime CLI: doctor / inspect / run / install / list / launch / info / update / uninstall / setup

mod mcp;
mod text;

use std::io::{BufRead, Write};
use std::time::Duration;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use pwa_runtime_core::{AppConfig, AppOrigin, default_data_dir, validate_start_url};
use pwa_runtime_installer::{
    self as installer, InstallOptions, ManifestInfo, native_host, registry, status::dir_size,
};

#[derive(Parser)]
#[command(
    name = "pwa-runtime",
    version,
    about = "Install and run PWAs as standalone Windows apps on WebView2"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check the environment (OS, WebView2 runtime, data paths)
    Doctor,
    /// Read and summarize the Web App Manifest of a URL
    Inspect {
        #[arg(long)]
        url: String,
    },
    /// Run a URL in a standalone window without installing (development)
    Run {
        #[arg(long)]
        url: String,
        /// Seconds after minimizing before the app sleeps (0 disables)
        #[arg(long, default_value_t = 30)]
        hibernate_after: u64,
        /// Extra WebView2 browser arguments (experimental, replaces the defaults)
        #[arg(long)]
        browser_args: Option<String>,
        /// App ID (default: host name)
        #[arg(long)]
        app_id: Option<String>,
        #[arg(long, default_value = "1200x800")]
        window_size: String,
    },
    /// Install the PWA at a URL (Start menu shortcut, icon, registration)
    Install {
        #[arg(long)]
        url: String,
        /// App ID (default: host name)
        #[arg(long)]
        app_id: Option<String>,
        /// Also create a desktop shortcut
        #[arg(long)]
        desktop: bool,
        /// Seconds after minimizing before the app sleeps (0 disables)
        #[arg(long, default_value_t = 30)]
        hibernate_after: u64,
        /// Reinstall if already installed (user data is kept)
        #[arg(long)]
        replace: bool,
        /// Skip the confirmation
        #[arg(long, short)]
        yes: bool,
    },
    /// List installed apps
    List,
    /// Launch an installed app (logs to the console)
    Launch { id: String },
    /// Show details of an installed app
    Info { id: String },
    /// Change an app's icon to an image file, or back to the site's icon with --reset
    Icon {
        id: String,
        /// Image file: PNG, JPEG, ICO, BMP or WebP
        #[arg(long, conflicts_with = "reset", required_unless_present = "reset")]
        file: Option<std::path::PathBuf>,
        /// Use the site's icon again (a letter icon if the site has none)
        #[arg(long)]
        reset: bool,
    },
    /// Show where app data is kept
    DataLocation,
    /// Move app data (sign-ins, caches, site storage) to another folder, or back to the default place
    MoveData {
        /// Folder to keep app data in; a "PWA Runtime" folder is made inside it
        #[arg(conflicts_with = "default", required_unless_present = "default")]
        folder: Option<std::path::PathBuf>,
        /// Move app data back to the default place in %LOCALAPPDATA%
        #[arg(long)]
        default: bool,
        /// Skip the confirmation
        #[arg(long, short)]
        yes: bool,
    },
    /// Set how long an app waits after minimizing before it sleeps
    SleepAfter {
        id: String,
        /// Seconds (5 to 86400); 0 keeps the app awake
        seconds: u64,
    },
    /// Rename an installed app and its shortcuts
    Rename {
        id: String,
        /// New name (1 to 80 characters)
        #[arg(conflicts_with = "reset", required_unless_present = "reset")]
        name: Option<String>,
        /// Use the site's name again
        #[arg(long)]
        reset: bool,
    },
    /// Uninstall an app (user data is kept unless --purge-data)
    Uninstall {
        id: String,
        /// Also delete user data (storage, cookies, sign-ins). Cannot be undone.
        #[arg(long)]
        purge_data: bool,
        /// Skip the confirmation (with --purge-data, also confirms data deletion)
        #[arg(long, short)]
        yes: bool,
    },
    /// Check installed apps for a new name or icon and apply it
    Update {
        /// App ID (default: all installed apps)
        id: Option<String>,
        /// Only check, don't apply
        #[arg(long)]
        check: bool,
        /// Skip the confirmation
        #[arg(long, short)]
        yes: bool,
    },
    /// Update PWA Runtime itself from the latest signed release
    SelfUpdate {
        /// Only check, don't install
        #[arg(long)]
        check: bool,
        /// Skip the confirmation
        #[arg(long, short)]
        yes: bool,
    },
    /// Register the Native Messaging host for Edge and Chrome (HKCU)
    RegisterHost {
        /// Extension ID to allow (32 chars, a-p)
        #[arg(long)]
        extension_id: String,
    },
    /// Unregister the Native Messaging host
    UnregisterHost,
    /// Open the manager (installed apps, status, storage)
    Manager,
    /// Free memory used by minimized apps now (they reload when opened)
    Sleep,
    /// Serve the Model Context Protocol on stdin/stdout, so an AI assistant can see and manage apps
    Mcp,
    /// Install the runtime for this user (no admin rights needed)
    Setup {
        /// Remove the runtime (including shortcuts of installed apps)
        #[arg(long)]
        uninstall: bool,
        /// With --uninstall: also delete app data. Cannot be undone.
        #[arg(long, requires = "uninstall")]
        purge_apps: bool,
        /// Don't add to PATH
        #[arg(long)]
        no_path: bool,
        /// Extension IDs to allow (repeatable, default: the development and store IDs)
        #[arg(long = "extension-id")]
        extension_ids: Vec<String>,
        /// Skip the confirmation
        #[arg(long, short)]
        yes: bool,
    },
}

fn main() -> Result<()> {
    let double_clicked = std::env::args_os().len() == 1 && started_by_double_click();
    // Progress logs are for terminals; a double-click shows only the messages meant for people.
    // The MCP server answers on stdout; its logs (stderr) stay quiet unless asked for.
    let mcp = std::env::args().nth(1).as_deref() == Some("mcp");
    let level = if double_clicked || mcp {
        "warn"
    } else {
        "info"
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(level)).init();
    if double_clicked {
        return double_click_setup();
    }
    run(Cli::parse().command)
}

/// Whether this console belongs to this process alone, which is the case when Explorer started it
/// (a double-click) rather than a terminal the user typed in.
fn started_by_double_click() -> bool {
    let mut ids = [0u32; 2];
    // SAFETY: the buffer outlives the call, which writes at most its length.
    unsafe { windows::Win32::System::Console::GetConsoleProcessList(&mut ids) == 1 }
}

/// A double-click on pwa-runtime.exe: instead of printing usage into a window that closes at once,
/// offer to install, show the result and wait for Enter.
fn double_click_setup() -> Result<()> {
    println!("{}", text::double_click_intro());
    let result = (|| -> Result<()> {
        print!("{} [Y/n] ", text::double_click_question());
        std::io::stdout().flush()?;
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        if matches!(line.trim().to_ascii_lowercase().as_str(), "n" | "no") {
            println!("{}", text::cancelled());
            return Ok(());
        }
        run(Command::Setup {
            uninstall: false,
            purge_apps: false,
            no_path: false,
            extension_ids: Vec::new(),
            yes: true,
        })?;
        println!();
        println!("{}", text::double_click_next());
        Ok(())
    })();
    if let Err(e) = &result {
        eprintln!("{e:#}");
    }
    println!();
    print!("{}", text::press_enter_to_close());
    std::io::stdout().flush()?;
    let _ = std::io::stdin().lock().read_line(&mut String::new());
    if result.is_err() {
        std::process::exit(1);
    }
    Ok(())
}

fn run(command: Command) -> Result<()> {
    match command {
        Command::Doctor => doctor(),
        Command::Mcp => mcp::serve(),
        Command::RegisterHost { extension_id } => {
            let bin = installer::deploy_binaries()?;
            let host = bin.with_file_name(native_host::HOST_EXE);
            let manifest = native_host::register(&host, &extension_id)?;
            println!("{}", text::host_registered(native_host::HOST_NAME));
            println!("  manifest: {}", manifest.display());
            println!("  {}: {}", text::label_executable(), host.display());
            println!("  {}: {extension_id}", text::label_allowed_extensions());
            for (name, base) in native_host::BROWSERS {
                println!("  {name}: HKCU\\{base}\\{}", native_host::HOST_NAME);
            }
            Ok(())
        }
        Command::Manager => pwa_runtime::open_manager(),
        Command::Update { id, check, yes } => update_apps(id, check, yes),
        Command::SelfUpdate { check, yes } => self_update(check, yes),
        Command::Sleep => {
            let sent = pwa_runtime_core::hub::send_sleep_idle()?;
            println!("{}", text::memory_released(sent));
            Ok(())
        }
        Command::UnregisterHost => {
            native_host::unregister()?;
            println!("{}", text::host_unregistered());
            Ok(())
        }
        Command::Setup {
            uninstall,
            purge_apps,
            no_path,
            extension_ids,
            yes,
        } => {
            use pwa_runtime_installer::setup;
            if uninstall {
                let apps = registry::list()?;
                println!("{}", text::runtime_uninstall_intro(apps.len()));
                if purge_apps {
                    println!("{}", text::runtime_uninstall_purge_warning());
                } else {
                    let root = registry::root_dir()?.display().to_string();
                    println!("{}", text::runtime_uninstall_keeps_data(&root));
                }
                if !yes && !confirm(text::continue_question())? {
                    println!("{}", text::cancelled());
                    return Ok(());
                }
                let report = setup::uninstall(purge_apps)?;
                println!("{}", text::runtime_uninstalled(report.apps.len()));
                if !report.left_behind.is_empty() {
                    let paths: Vec<String> = report
                        .left_behind
                        .iter()
                        .map(|p| format!("  {}", p.display()))
                        .collect();
                    println!("{}", text::uninstall_left_behind(&paths.join("\n")));
                }
                return Ok(());
            }
            let ids = if extension_ids.is_empty() {
                setup::default_extension_ids()
            } else {
                extension_ids
            };
            let report = setup::install(&ids, !no_path)?;
            println!("{}", text::setup_done());
            println!(
                "  {}: {}",
                text::label_executable(),
                report.bin_dir.display()
            );
            if !no_path {
                println!("  PATH: {}", text::setup_path(report.path_added));
            }
            println!("  {}", text::setup_host(&ids.join(", ")));
            println!("  {}", text::setup_apps_entry());
            match report.webview2 {
                Some(v) => println!("  WebView2: {v}"),
                None => {
                    println!("  {}", text::webview2_missing());
                    println!(
                        "    https://developer.microsoft.com/microsoft-edge/webview2/ (Evergreen Bootstrapper)"
                    );
                }
            }
            Ok(())
        }
        Command::Inspect { url } => {
            print_manifest(&installer::fetch_manifest(&url)?);
            Ok(())
        }
        Command::Run {
            url,
            hibernate_after,
            browser_args,
            app_id,
            window_size,
        } => {
            let start_url = validate_start_url(&url)?;
            let app_id = match app_id {
                Some(id) => {
                    let id = id.to_ascii_lowercase();
                    registry::validate_id(&id)?;
                    id
                }
                None => AppOrigin::new(&start_url).app_id(),
            };
            pwa_runtime_core::run(AppConfig {
                data_dir: default_data_dir(&app_id)?,
                app_id,
                start_url,
                hibernate_after: (hibernate_after > 0)
                    .then(|| Duration::from_secs(hibernate_after)),
                browser_args,
                window_size: parse_size(&window_size)?,
                window_state: None,
                icon_path: None,
                profile: None,
                ai_read: false,
                ai_control: false,
            })
        }
        Command::Install {
            url,
            app_id,
            desktop,
            hibernate_after,
            replace,
            yes,
        } => {
            let info = installer::fetch_manifest(&url)?;
            print_manifest(&info);
            let id = installer::resolve_app_id(&info, app_id.as_deref())?;
            println!();
            let location = registry::app_dir(&id)?.display().to_string();
            println!("{}", text::install_location(&location));
            println!("{}", text::install_shortcuts(desktop));
            let origin = AppOrigin::new(&info.start_url).display();
            println!("{}", text::install_origin_notice(&origin));
            if info.manifest_url.is_none() {
                println!("{}", text::install_website_notice());
            }
            if !yes && !confirm(&text::install_question(&info.name, &id))? {
                println!("{}", text::cancelled());
                return Ok(());
            }
            let rec = installer::install(
                &info,
                &InstallOptions {
                    app_id: Some(id),
                    desktop_shortcut: desktop,
                    hibernate_after_secs: hibernate_after,
                    replace,
                },
            )?;
            println!("{}", text::installed(&rec.name, &rec.id));
            for s in &rec.shortcuts {
                println!("{}", text::shortcut_line(&s.display().to_string()));
            }
            Ok(())
        }
        Command::List => {
            let apps = registry::list()?;
            let damaged = registry::damaged()?;
            if apps.is_empty() && damaged.is_empty() {
                println!("{}", text::no_apps());
            }
            for a in apps {
                println!("{:<28} {:<20} {}", a.id, a.name, a.start_url);
            }
            for (id, reason) in &damaged {
                println!("{}", text::damaged_app(id, reason));
            }
            if !damaged.is_empty() {
                bail!("{}", text::damaged_apps_found(damaged.len()));
            }
            Ok(())
        }
        Command::Launch { id } => pwa_runtime::open_app(&id.to_ascii_lowercase()),
        Command::Info { id } => {
            let id = id.to_ascii_lowercase();
            let a = registry::load(&id)?;
            println!("id:              {}", a.id);
            println!("name:            {}", a.name);
            println!("start_url:       {}", a.start_url);
            println!("scope:           {}", a.scope);
            println!(
                "manifest:        {}",
                manifest_label(a.manifest_url.as_ref())
            );
            println!("hibernate_after: {}s", a.hibernate_after_secs);
            let profile = registry::engine_profile_dir(&id)?;
            println!("engine profile:  {}", profile.display());
            println!("profile size:    {}", human_size(dir_size(&profile)));
            for s in &a.shortcuts {
                println!("shortcut:        {}", s.display());
            }
            Ok(())
        }
        Command::Icon { id, file, reset: _ } => {
            use pwa_runtime_installer::custom_icon::{self, IconChoice};
            let id = id.to_ascii_lowercase();
            let choice = match &file {
                Some(path) => IconChoice::File(path),
                None => IconChoice::Site,
            };
            custom_icon::set(&id, choice)?;
            println!("{}", text::icon_changed(&id, file.is_none()));
            Ok(())
        }
        Command::DataLocation => {
            let current = registry::configured_engine_dir()?;
            let default = registry::default_engine_dir()?;
            println!("{}", text::data_location(&current.display().to_string()));
            if current != default {
                println!(
                    "{}",
                    text::data_location_default(&default.display().to_string())
                );
            }
            Ok(())
        }
        Command::MoveData {
            folder,
            default: _,
            yes,
        } => {
            use pwa_runtime_installer::data_move;
            let plan = data_move::plan(folder.as_deref())?;
            println!(
                "{}",
                text::move_data_plan(
                    &plan.from.display().to_string(),
                    &plan.to.display().to_string(),
                    plan.bytes.div_ceil(1024 * 1024)
                )
            );
            if !yes && !confirm(text::continue_question())? {
                println!("{}", text::cancelled());
                return Ok(());
            }
            let total = plan.bytes.max(1);
            let mut shown = 0;
            data_move::run(&plan, |copied| {
                let percent = copied * 100 / total;
                if percent >= shown + 10 || copied == plan.bytes {
                    shown = percent;
                    eprint!("\r{percent:>3}%");
                }
            })?;
            eprintln!();
            println!("{}", text::move_data_done(&plan.to.display().to_string()));
            Ok(())
        }
        Command::SleepAfter { id, seconds } => {
            let id = id.to_ascii_lowercase();
            installer::set_hibernate_after(&id, seconds)?;
            println!("{}", text::sleep_after_set(&id, seconds));
            Ok(())
        }
        Command::Rename { id, name, reset: _ } => {
            use pwa_runtime_installer::custom_name::{self, NameChoice};
            let id = id.to_ascii_lowercase();
            let choice = match &name {
                Some(text) => NameChoice::Text(text),
                None => NameChoice::Site,
            };
            let name = custom_name::set(&id, choice)?;
            println!("{}", text::renamed(&id, &name));
            Ok(())
        }
        Command::Uninstall {
            id,
            purge_data,
            yes,
        } => {
            let id = id.to_ascii_lowercase();
            let rec = registry::load(&id)?;
            if purge_data {
                let size = dir_size(&registry::engine_profile_dir(&id)?)
                    + dir_size(&registry::app_dir(&id)?);
                println!(
                    "{}",
                    text::uninstall_purge_warning(&rec.name, &human_size(size))
                );
            }
            if !yes && !confirm(&text::uninstall_question(&rec.name, purge_data))? {
                println!("{}", text::cancelled());
                return Ok(());
            }
            let report = installer::uninstall(&id, purge_data)?;
            println!("{}", text::uninstalled(report.removed_shortcuts));
            if report.data_pending {
                println!("{}", text::uninstall_data_pending());
            }
            if !report.purged_data {
                let kept = report.data_dir.display().to_string();
                println!("{}", text::uninstall_kept_data(&kept, &id));
            }
            Ok(())
        }
    }
}

fn self_update(check_only: bool, yes: bool) -> Result<()> {
    use installer::self_update;
    let current = self_update::current_version();
    let Some(release) = self_update::check()? else {
        println!("{}", text::runtime_latest(current));
        return Ok(());
    };
    println!("{}", text::runtime_available(current, &release.version));
    if check_only || (!yes && !confirm(text::update_question())?) {
        return Ok(());
    }
    let version = self_update::install(&release)?;
    println!("{}", text::runtime_updated(&version));
    Ok(())
}

fn update_apps(id: Option<String>, check_only: bool, yes: bool) -> Result<()> {
    let records = match id {
        Some(id) => vec![registry::load(&id.to_ascii_lowercase())?],
        None => registry::list()?,
    };
    if records.is_empty() {
        println!("{}", text::no_apps());
    }
    // Keep going after a failure so every app gets checked, but report it in the exit code.
    let mut failed = 0;
    for rec in records {
        let pending = match installer::update::check(&rec.id) {
            Ok(Some(pending)) => pending,
            Ok(None) => {
                println!("{}", text::update_none(&rec.name));
                continue;
            }
            Err(e) => {
                println!("{}", text::update_failed(&rec.name, &format!("{e:#}")));
                failed += 1;
                continue;
            }
        };
        println!("{}", text::update_found(&rec.name));
        if let Some(name) = &pending.name {
            println!("{}", text::update_name_line(name));
        }
        if pending.icon {
            println!("{}", text::update_icon_line());
        }
        if check_only || (!yes && !confirm(text::update_question())?) {
            continue;
        }
        match installer::update::apply(&rec.id) {
            Ok(_) => println!("{}", text::update_applied()),
            Err(e) => {
                println!("{}", text::update_failed(&rec.name, &format!("{e:#}")));
                failed += 1;
            }
        }
    }
    if failed > 0 {
        bail!("{}", text::update_some_failed(failed));
    }
    Ok(())
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [y/N] ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line)? == 0 {
        bail!("no input (use --yes to run non-interactively)");
    }
    Ok(matches!(
        line.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

/// The manifest URL, or a note that the app is a website without one.
fn manifest_label(url: Option<&impl std::fmt::Display>) -> String {
    url.map_or_else(|| "(none: website)".to_string(), ToString::to_string)
}

fn print_manifest(m: &ManifestInfo) {
    println!("page:        {}", m.page_url);
    println!("manifest:    {}", manifest_label(m.manifest_url.as_ref()));
    println!("name:        {}", m.name);
    println!("short_name:  {}", m.short_name.as_deref().unwrap_or("-"));
    println!("id:          {}", m.id.as_deref().unwrap_or("-"));
    println!("start_url:   {}", m.start_url);
    println!("scope:       {}", m.scope);
    println!("display:     {}", m.display.as_deref().unwrap_or("-"));
    println!("app_id:      {}", AppOrigin::new(&m.start_url).app_id());
    for i in &m.icons {
        println!(
            "icon:        {} sizes={} purpose={}",
            i.src, i.sizes, i.purpose
        );
    }
    match installer::icon::choose(&m.icons) {
        Some(i) => println!("shortcut icon: {}", i.src),
        None => println!("shortcut icon: (none usable)"),
    }
}

fn parse_size(s: &str) -> Result<(u32, u32)> {
    let (w, h) = s
        .split_once('x')
        .ok_or_else(|| anyhow::anyhow!("window size must look like 1200x800"))?;
    Ok((w.parse()?, h.parse()?))
}

fn doctor() -> Result<()> {
    println!("pwa-runtime {}", env!("CARGO_PKG_VERSION"));
    println!("os: {} {}", std::env::consts::OS, std::env::consts::ARCH);
    match pwa_runtime_core::webview_version() {
        Ok(v) => println!("webview2 runtime: {v}  [OK]"),
        Err(e) => println!("webview2 runtime: NOT FOUND ({e})  [FAIL]"),
    }
    println!("data root: {}", registry::root_dir()?.display());
    println!(
        "start menu: {}",
        installer::shortcut::start_menu_dir()?.display()
    );
    println!("installed apps: {}", registry::list()?.len());
    for (name, base) in native_host::BROWSERS {
        match native_host::registered_manifest(base) {
            Some(p) => println!("native host ({name}): {p}"),
            None => println!("native host ({name}): not registered"),
        }
    }
    Ok(())
}

fn human_size(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB)
    } else {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_window_size() {
        assert_eq!(parse_size("1200x800").unwrap(), (1200, 800));
        assert!(parse_size("1200").is_err());
    }
}
