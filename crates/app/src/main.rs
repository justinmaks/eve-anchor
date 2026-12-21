//! Anchor: a multibox client manager for EVE Online.
//!
//! Switches and arranges EVE client windows. It never sends input to a game
//! client (docs/COMPLIANCE.md).
#![forbid(unsafe_code)]
// No console window when started from Explorer; see attach_parent_console.
#![windows_subsystem = "windows"]

mod app;
mod log;
mod paths;
mod settings_ui;
mod thumbs;

use std::path::PathBuf;

const HELP: &str = "\
Anchor: switches and arranges EVE Online clients. Never sends input to them.

USAGE:
    anchor [OPTIONS]

OPTIONS:
    --list               Print detected EVE clients and exit
    --settings           Open the settings window on start
    --config-dir <DIR>   Use DIR for settings, layout and logs
    -V, --version        Print version and exit
    -h, --help           Show this help

Anchor runs in the notification area (tray). Right-click the icon for
Settings, profiles, saved window positions, the log folder and Exit.
Settings live in anchor.toml in %APPDATA%\\Anchor (or next to anchor.exe for
portable use); Anchor reloads it when you save. Logs stay on this PC and are
never uploaded.";

#[derive(Debug, Default)]
struct Args {
    list: bool,
    settings: bool,
    config_dir: Option<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let mut it = std::env::args_os().skip(1);
    while let Some(a) = it.next() {
        match a.to_string_lossy().as_ref() {
            "--list" => args.list = true,
            "--settings" => args.settings = true,
            "--config-dir" => {
                let d = it.next().ok_or("--config-dir needs a folder")?;
                args.config_dir = Some(PathBuf::from(d));
            }
            "-V" | "--version" => {
                println!(
                    "anchor {}{}",
                    env!("CARGO_PKG_VERSION"),
                    if cfg!(feature = "fake-eve") {
                        " (TEST BUILD: fake-eve)"
                    } else {
                        ""
                    }
                );
                std::process::exit(0);
            }
            "-h" | "--help" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other:?} (try --help)")),
        }
    }
    Ok(args)
}

fn fail(msg: &str) -> ! {
    log!("{msg}");
    anchor_win::error_box("Anchor", msg);
    std::process::exit(1);
}

fn main() {
    anchor_win::attach_parent_console();
    anchor_win::enable_per_monitor_dpi_v2();
    log::install_panic_hook();

    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    if args.list {
        app::print_clients();
        return;
    }

    let paths = match paths::Paths::resolve(args.config_dir.as_deref()) {
        Ok(p) => p,
        Err(e) => fail(&e),
    };
    let log_path = log::init(&paths.logs);
    log!(
        "Anchor {} starting; settings {}{}; log {}",
        env!("CARGO_PKG_VERSION"),
        paths.settings.display(),
        if paths.portable { " (portable)" } else { "" },
        log_path
            .as_ref()
            .map_or("stderr only".into(), |p| p.display().to_string())
    );
    if cfg!(feature = "fake-eve") {
        log!("TEST BUILD: fake-eve.exe windows are treated as EVE clients");
    }

    let name = format!("Anchor.Multibox.{}", paths.instance_id());
    let _instance = match anchor_win::SingleInstance::acquire(&name) {
        Ok(Some(i)) => i,
        Ok(None) => {
            log!("Anchor is already running; exiting.");
            std::process::exit(1);
        }
        Err(e) => fail(&format!("could not create single-instance mutex: {e}")),
    };

    let code = match app::App::start(paths, args.settings) {
        Ok(app) => {
            anchor_win::install_handler(Box::new(app));
            anchor_win::run_message_loop()
        }
        Err(e) => fail(&format!("Anchor could not start: {e}")),
    };
    log!("Anchor exiting ({code})");
    std::process::exit(code);
}
