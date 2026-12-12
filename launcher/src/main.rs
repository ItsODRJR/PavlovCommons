#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod library_ui;
mod design;
mod automatic_relay;
mod backend;
mod bridge;
mod build_catalog;
mod downloads;
mod download_process;
mod steam_client_downloads;
mod diagnostics;
mod file_cache;
mod flow;
mod hosting;
mod lobby_content;
mod lobby_feedback;
mod join_feedback;
mod lobby_ui;
mod listener_owner;
mod model;
mod mount_patch;
mod native_lobbies;
#[cfg(any(test, feature = "developer-tools"))]
mod native_session_pilot;
mod publishing;
mod progress_patch;
mod progress22_patch;
mod selection_patch;
#[cfg(any(test, feature = "developer-tools"))]
mod session_probe;
mod steam_workshop;
mod steam_account;
mod tasks;
mod telemetry;
mod udp_relay;
mod updates;
mod workshop;
mod workshop_revision;

fn main() -> eframe::Result {
    let command: Vec<String> = std::env::args().collect();
    if command.get(1).is_some_and(|v|v=="--ensure-discovery") {
        let result=(||->anyhow::Result<()> {
            anyhow::ensure!(command.len()==4,"Invalid listener command.");
            let build=match command[3].as_str(){"update22"=>model::Build::Update22,"update23"=>model::Build::Update23,"update28"=>model::Build::Update28,_=>anyhow::bail!("Invalid game build.")};
            bridge::ensure_running(&command[2],build)?;Ok(())
        })();
        if let Err(error)=result {eprintln!("{error}");std::process::exit(1);}return Ok(());
    }
    if command.get(1).is_some_and(|v|v=="--steam-account-connect") {
        let result=(||->anyhow::Result<()> {
            anyhow::ensure!(command.len()==7,"Invalid Steam account command.");
            let build=|s:&str| match s {"update22"=>Ok(model::Build::Update22),"update23"=>Ok(model::Build::Update23),"update28"=>Ok(model::Build::Update28),_=>anyhow::bail!("Invalid game build.")};
            steam_account::worker(&command[2],build(&command[3])?,build(&command[4])?,std::path::Path::new(&command[5]),std::path::Path::new(&command[6]))
        })();
        if result.is_err(){std::process::exit(1);}return Ok(());
    }
    if command.get(1).is_some_and(|v| v == "--install-launcher") {
        let attempt = (|| -> anyhow::Result<()> {
            anyhow::ensure!(command.len() == 3, "Choose a launcher install folder.");
            let root = std::path::PathBuf::from(&command[2]);
            updates::install_from(&root, &std::env::current_exe()?, true)?;
            let mut settings = backend::settings();
            settings.managed_root = Some(root);
            settings.install_prompt_seen = true;
            backend::save_recoverable(&backend::root().join("settings.json"), &settings)?;
            Ok(())
        })();
        if let Err(e) = attempt {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if command.get(1).is_some_and(|v| v == "--launcher-start") {
        let root = std::env::current_exe()
            .expect("Launcher location missing")
            .parent()
            .unwrap()
            .to_owned();
        if let Err(error) = updates::start(&root) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }

    if command.len() == 1 {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(root) = exe.parent() {
                if updates::read_install(root).is_ok() {
                    if let Err(e) = updates::start(root) {
                        eprintln!("{e}");
                        std::process::exit(1);
                    }
                    return Ok(());
                }
            }
        }
    }
    if command
        .get(1)
        .is_some_and(|v| v == "--steam-workshop-install")
    {
        let attempt = (|| -> anyhow::Result<()> {
            anyhow::ensure!(command.len() == 6, "Invalid Steam Workshop setup command");
            let build = match command[2].as_str() {
                "update22" => model::Build::Update22,
                "update23" => model::Build::Update23,
                "update28" => model::Build::Update28,
                _ => anyhow::bail!("Unsupported game build"),
            };
            steam_workshop::run(
                build,
                std::path::Path::new(&command[3]),
                &command[4],
                std::path::Path::new(&command[5]),
            )
        })();
        if let Err(error) = attempt {
            if command.len() == 6 {
                let out = std::path::Path::new(&command[5]);
                if out.parent() == Some(backend::root().join("WorkshopJobs").as_path()) {
                    let _ = backend::save(
                        out,
                        &serde_json::json!({"state":"failed","message":error.to_string()}),
                    );
                }
            }
            std::process::exit(1);
        }
        return Ok(());
    }

    if std::env::args().any(|v| v == "--native-lobby-check") {
        let origin = std::env::args().last().unwrap_or_default();
        match native_lobbies::check_community(&origin) {
            Ok(v) => println!(
                "Native lobby HTTPS protocol: {}; region: {}",
                v["protocol"], v["region"]
            ),
            Err(_) => {
                eprintln!("Native lobby HTTPS verification failed");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    #[cfg(feature = "developer-tools")]
    if std::env::args().len() == 1
        && std::env::current_exe()
            .ok()
            .and_then(|p| p.file_stem().map(|n| n.to_string_lossy().to_string()))
            .as_deref()
            .is_some_and(|name| {
                [
                    "PavlovCommons-LobbyDiagnostic",
                    "PavlovCommons-LobbyPilot",
                    "PavlovCommons-LobbyUpdate22",
                ]
                .contains(&name)
            })
    {
        let community = backend::settings().directory;
        let port = if std::env::current_exe()
            .ok()
            .and_then(|p| p.file_stem().map(|n| n.to_string_lossy().to_string()))
            .as_deref()
            == Some("PavlovCommons-LobbyUpdate22")
        {
            3116
        } else {
            3107
        };
        eprintln!("Pavlov lobby pilot: listening on 127.0.0.1:{port}");
        eprintln!("Keep this window open. Lobby requests and their response codes appear below.");
        let result = bridge::serve(&community, port);
        if let Err(error) = result {
            let folder = backend::root().join("Diagnostics");
            let _ = std::fs::create_dir_all(&folder);
            let _ = std::fs::write(
                folder.join("probe-startup.txt"),
                format!("Diagnostic adapter could not start: {error}"),
            );
        }
        return Ok(());
    }
    if std::env::args().any(|x| x == "--steam-download") {
        if let Err(error) = downloads::worker() {
            eprintln!("{error:#}");
        }
        return Ok(());
    }

    if std::env::args().any(|x| x == "--discovery-bridge") {
        let upstream = std::env::args().nth(2).expect("Community URL required");
        let port = std::env::args()
            .nth(3)
            .map(|v| v.parse::<u16>().expect("Invalid discovery port"))
            .unwrap_or(3107);
        bridge::serve(&upstream, port).expect("Discovery helper failed");
        return Ok(());
    }
    #[cfg(feature = "developer-tools")]
    if std::env::args().any(|x| x == "--host-pilot") {
        let args: Vec<_> = std::env::args().collect();
        hosting::pilot(
            std::path::Path::new(&args[2]),
            std::path::Path::new(&args[3]),
            std::path::Path::new(&args[4]),
        )
        .expect("Host pilot failed");
        return Ok(());
    }
    #[cfg(feature = "developer-tools")]
    if std::env::args().any(|x| x == "--check-live") {
        let output = std::env::args().last().unwrap();
        backend::check_live(std::path::Path::new(&output)).expect("Live checks failed");
        return Ok(());
    }
    #[cfg(feature = "developer-tools")]
    if std::env::args().any(|x| x == "--smoke-test") {
        backend::smoke_test().expect("Launcher verification failed");
        return Ok(());
    }
    if std::env::args().any(|x| x == "--host-service") {
        hosting::service().expect("Host service failed");
        return Ok(());
    }
    let icon = image::load_from_memory(include_bytes!("../../public/brand/icon-256.png"))
        .expect("Bundled app icon is invalid")
        .into_rgba8();
    let icon = eframe::egui::IconData {
        width: icon.width(),
        height: icon.height(),
        rgba: icon.into_raw(),
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_decorations(false)
            .with_inner_size([920.0, 680.0])
            .with_min_inner_size([760.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        concat!("Pavlov Commons ", env!("CARGO_PKG_VERSION")),
        options,
        Box::new(|cc| Ok(Box::new(app::Launcher::new(cc)))),
    )
}
