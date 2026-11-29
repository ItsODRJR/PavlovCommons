#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod automatic_relay;
mod backend;
mod bridge;
mod downloads;
mod hosting;
mod model;
mod publishing;
mod telemetry;
mod udp_relay;
mod workshop;

fn main() -> eframe::Result {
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
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([920.0, 650.0])
            .with_min_inner_size([760.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Pavlov Commons",
        options,
        Box::new(|cc| Ok(Box::new(app::Launcher::new(cc)))),
    )
}
