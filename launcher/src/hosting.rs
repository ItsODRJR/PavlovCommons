use crate::{backend::*, model::*, workshop};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::Sender,
    time::Duration,
};

pub fn hosts() -> Vec<Host> {
    load_recoverable(&root().join("hosts.json")).unwrap_or_default()
}
pub fn store(hosts: &[Host]) -> Result<()> {
    save_recoverable(&root().join("hosts.json"), &hosts)
}
pub fn create(
    s: &Settings,
    name: &str,
    b: Build,
    port: u16,
    capacity: u8,
    rotation: Vec<HostMap>,
) -> Result<Host> {
    ensure!(
        !name.trim().is_empty()
            && name.len() <= 80
            && !name
                .chars()
                .any(|c| c.is_control() || ['"', '\\'].contains(&c)),
        "Use a short server name without quotes or special characters."
    );
    ensure!(
        (1024..=65135).contains(&port) && (1..=24).contains(&capacity),
        "Choose a game port from 1024–65135 and up to 24 players."
    );
    ensure!(rotation.len() <= 50, "Use up to 50 maps in a rotation.");
    let mut versions = BTreeMap::new();
    for m in &rotation {
        if let Some(old) = versions.insert(m.id.clone(), m.content_id.clone()) {
            ensure!(
                old == m.content_id,
                "A rotation cannot use two versions of the same map."
            );
        }
        workshop::item_id(&m.id)?;
        workshop::item_id(&m.content_id)?;
        ensure!(
            m.folder.join("LinuxServer.pak").is_file(),
            "Download the server package for {} first.",
            m.title
        );
    }
    let id = uuid::Uuid::new_v4().to_string();
    Ok(Host {
        id: id.clone(),
        name: name.trim().into(),
        build: b,
        folder: s.library.join("Servers").join(&id),
        port,
        capacity,
        mode: if rotation.is_empty() {
            "DM".into()
        } else {
            "TDM".into()
        },
        rotation,
        connection: ConnectionMode::Relay,
        listing_url: None,
        listing_published: Some(false),
        build_folders: BTreeMap::new(),
    })
}
pub fn edit(
    s: &Settings,
    old: &Host,
    name: &str,
    build: Build,
    port: u16,
    capacity: u8,
    mode: &str,
    rotation: Vec<HostMap>,
) -> Result<Host> {
    ensure!(!host_running(old), "Stop this server before editing it.");
    ensure!(
        ["CUSTOM", "DM", "TDM", "SND", "GUN"].contains(&mode),
        "Choose a supported game mode."
    );
    let mut h = create(s, name, build, port, capacity, rotation)?;
    seed_managed_maps(old)?;
    h.id = old.id.clone();
    h.connection = old.connection;
    h.listing_url = old.listing_url.clone();
    h.listing_published = old.listing_published;
    h.build_folders = old.build_folders.clone();
    h.build_folders
        .insert(old.build.key().into(), old.folder.clone());
    h.folder = if build == old.build {
        old.folder.clone()
    } else {
        h.build_folders
            .get(build.key())
            .cloned()
            .unwrap_or_else(|| old.folder.join("Versions").join(build.key()))
    };
    h.build_folders.insert(build.key().into(), h.folder.clone());
    h.mode = if h.rotation.is_empty() {
        "DM".into()
    } else {
        mode.into()
    };
    Ok(h)
}
pub fn without_host(list: &[Host], id: &str) -> Result<Vec<Host>> {
    let h = list
        .iter()
        .find(|h| h.id == id)
        .context("Server not found.")?;
    ensure!(!host_running(h), "Stop this server before removing it.");
    Ok(list.iter().filter(|h| h.id != id).cloned().collect())
}
fn managed_name(name: &str) -> bool {
    name.strip_prefix("pakchunk")
        .and_then(|s| s.strip_suffix("-LinuxServer.pak"))
        .and_then(|s| s.parse::<u16>().ok())
        .is_some_and(|n| (900..950).contains(&n))
}
fn seed_managed_maps(h: &Host) -> Result<()> {
    let receipt = h.folder.join("managed-maps.json");
    if receipt.exists() {
        return Ok(());
    }
    let mut owned = BTreeMap::<String, String>::new();
    for (index, m) in h.rotation.iter().enumerate() {
        let name = format!("pakchunk{}-LinuxServer.pak", 900 + index);
        let target = h.folder.join("Game/Pavlov/Content/Paks").join(&name);
        let source = m.folder.join("LinuxServer.pak");
        if target.is_file() && source.is_file() && sha256(&target)? == sha256(&source)? {
            owned.insert(name, sha256(&target)?);
        }
    }
    if !owned.is_empty() {
        save(&receipt, &owned)?;
    }
    Ok(())
}
pub fn sync_rotation(h: &Host) -> Result<()> {
    let directory = h.folder.join("Game/Pavlov/Content/Paks");
    fs::create_dir_all(&directory)?;
    let canonical = directory.canonicalize()?;
    let receipt = h.folder.join("managed-maps.json");
    let owned: BTreeMap<String, String> = if receipt.exists() {
        load(&receipt)?
    } else {
        BTreeMap::new()
    };
    ensure!(
        owned.keys().all(|s| managed_name(s)),
        "Map installation record is invalid. No files were changed."
    );
    let mut unique = BTreeMap::<String, String>::new();
    let mut desired = Vec::new();
    for m in &h.rotation {
        if let Some(old) = unique.get(&m.id) {
            ensure!(
                old == &m.content_id,
                "A rotation cannot use two versions of the same map."
            );
            continue;
        }
        workshop::validate_map(&MapVersion {
            content_id: m.content_id.clone(),
            timestamp: 0,
            folder: Some(m.folder.clone()),
        })?;
        let source = m.folder.join("LinuxServer.pak");
        ensure!(
            source.is_file(),
            "Download the Linux package for {} first.",
            m.title
        );
        unique.insert(m.id.clone(), m.content_id.clone());
        desired.push((
            format!("pakchunk{}-LinuxServer.pak", 900 + desired.len()),
            source.clone(),
            sha256(&source)?,
        ));
    }
    // Validate every existing target before copying or removing anything.
    for name in owned.keys().chain(desired.iter().map(|(n, _, _)| n)) {
        let path = directory.join(name);
        if path.exists() {
            ensure!(
                path.canonicalize()?.parent() == Some(canonical.as_path()),
                "A map path points outside this server. No files were changed."
            );
            let digest = sha256(&path)?;
            ensure!(
                owned.get(name) == Some(&digest)
                    || desired.iter().any(|(n, _, d)| n == name && d == &digest),
                "A map file was changed outside the app. Keep a backup and repair this server before applying the rotation."
            );
        }
    }
    for (name, source, _) in &desired {
        let pending = directory.join(format!("{}.pending", uuid::Uuid::new_v4()));
        fs::copy(source, &pending)?;
        fs::rename(pending, directory.join(name))?;
    }
    for name in owned
        .keys()
        .filter(|n| !desired.iter().any(|(v, _, _)| v == *n))
    {
        let path = directory.join(name);
        if path.exists() {
            fs::remove_file(path)?;
        }
    }
    let final_files: BTreeMap<_, _> = desired
        .into_iter()
        .map(|(name, _, digest)| (name, digest))
        .collect();
    save(&receipt, &final_files)
}
pub fn configuration(h: &Host) -> String {
    let native_rotation = h.build == Build::Update28 || h.rotation.is_empty();
    let mut s = format!(
        "[/Script/Pavlov.DedicatedServer]\nbEnabled={}\nServerName=\"{}\"\nMaxPlayers={}\nbSecured=true\nbEnableBots=false\n",
        native_rotation, h.name, h.capacity
    );
    if h.rotation.is_empty() {
        s.push_str("MapRotation=(MapId=\"datacenter\", GameMode=\"DM\")\n");
    } else if native_rotation && let Some(map) = h.rotation.first() {
        s.push_str(&format!(
            "MapRotation=(MapId=\"UGC{}\", GameMode=\"{}\")\n",
            map.id, h.mode
        ));
    }
    // U28 obtains the exact package through WORKSHOP_CACHE. U22 lacks that
    // interface: preinstall the package and disable automatic rotation.
    // Multi-map drafts stay saved but are blocked before install/start/export.
    s
}
fn supported_rotation(h: &Host) -> Result<()> {
    ensure!(
        h.rotation.len() <= 1,
        "Pinned multi-map rotation is not verified yet. Keep this draft, but use one map to start the server without replacing its version."
    );
    Ok(())
}
pub fn prepare(s: &Settings, h: &Host, notice: &Sender<String>) -> Result<()> {
    supported_rotation(h)?;
    let server = h.folder.join("Game");
    let exe = server.join("Pavlov/Binaries/Linux/PavlovServer");
    if !exe.is_file() {
        download(
            s,
            vec![
                "-app".into(),
                "622970".into(),
                "-depot".into(),
                "622971".into(),
                "-manifest".into(),
                h.build.server_manifest().into(),
                "-os".into(),
                "linux".into(),
                "-qr".into(),
                "-loginid".into(),
                "554425".into(),
            ],
            &server,
            notice,
        )?;
    }
    ensure!(
        sha256(&exe)? == h.build.server_hash(),
        "This server folder has a different game version. Install the matching server build."
    );
    let config = server.join("Pavlov/Saved/Config");
    fs::create_dir_all(config.join("LinuxServer"))?;
    let existing = config.join("LinuxServer/Game.ini");
    if existing.is_file() {
        fs::copy(&existing, h.folder.join("Game.ini.previous"))?;
    }
    fs::write(existing, configuration(h))?;
    fs::write(
        config.join("LinuxServer/Engine.ini"),
        format!("[URL]\nPort={}\n", h.port),
    )?;
    // No RCON listener, admin password, or platform-side administration.
    fs::write(config.join("RconSettings.txt"), "")?;
    fs::write(server.join("steam_appid.txt"), "555160\n")?;
    seed_managed_maps(h)?;
    sync_rotation(h)?;
    // SDK redistributable comes directly from Steam; never bundled with the launcher.
    let runtime = h.folder.join("SteamRuntime");
    if !runtime.join("linux64/steamclient.so").is_file() {
        download(
            s,
            vec!["-app".into(), "1007".into(), "-os".into(), "linux".into()],
            &runtime,
            notice,
        )?;
    }
    ensure!(
        runtime.join("linux64/steamclient.so").is_file(),
        "Steam's Linux server runtime is missing. Retry server installation."
    );
    fs::create_dir_all(server.join("linux64"))?;
    fs::copy(
        runtime.join("linux64/steamclient.so"),
        server.join("linux64/steamclient.so"),
    )?;
    fs::copy(
        server.join("linux64/steamclient.so"),
        server.join("Pavlov/Binaries/Linux/steamclient.so"),
    )?;
    export(h, &h.folder.join("Linux setup"))?;
    Ok(())
}
pub fn export(h: &Host, dest: &Path) -> Result<()> {
    supported_rotation(h)?;
    fs::create_dir_all(dest)?;
    save(&dest.join("server.json"), h)?;
    fs::write(dest.join("Game.ini"), configuration(h))?;
    fs::write(
        dest.join("host-runtime.py"),
        include_str!("../../agent/host_runtime.py"),
    )?;
    let map = h.rotation.first().map(|m| -> Result<Value> {
        Ok(json!({"id":m.id,"file":"/path/to/selected/LinuxServer.pak","sha256":sha256(&m.folder.join("LinuxServer.pak"))?,"asset":map_asset(&m.folder.join("LinuxServer.pak"))?}))
    }).transpose()?;
    save(
        &dest.join("runtime.example.json"),
        &json!({"server":"/path/to/original/server","serverHash":h.build.server_hash(),"port":h.port,"map":map,"mode":h.mode,"nativeCache":h.build==Build::Update28}),
    )?;
    fs::write(
        dest.join("LAUNCH.txt"),
        "Install Python 3. Copy runtime.example.json to runtime.json and set server and map.file to your Linux paths. Keep the recorded fingerprints.\n\npython3 host-runtime.py --config runtime.json\n\nUpdate 28 uses its native -WORKSHOP_CACHE=1 interface at Linux loopback 127.0.0.1:6700. Do not expose that cache port. One U28 pinned-map host per Linux network namespace is supported. Update 22 lacks that interface: install the original selected LinuxServer.pak under Pavlov/Content/Paks/ and keep the exported Game.ini, which disables automatic rotation. The runner starts its exact level directly. No multi-map travel is claimed.\n",
    )?;
    fs::write(
        dest.join("START-HERE.txt"),
        format!(
            "{}\n\n1. Use a Linux host and an account with access to Pavlov's server depot.\n2. Obtain app 622970, depot 622971, manifest {} through Steam.\n3. Put Game.ini in Pavlov/Saved/Config/LinuxServer/.\n4. Keep server administration local. Do not forward RCON.\n5. Allow game UDP {} and status UDP {} only when ready for outside players. Router/VPN routing must be tested separately.\n6. Add the original map packages listed in server.json. Players need the same map revision.\n7. Register your listing through the community's operator desk and enroll the host agent there.\n\nA listed server does not prove that players can connect. Dates do not guarantee map compatibility.\n",
            h.name,
            h.build.server_manifest(),
            h.port,
            h.port + 400
        ),
    )?;
    Ok(())
}
pub fn wsl_path(path: &Path) -> Result<String> {
    let absolute = path.canonicalize()?;
    let raw = absolute.to_string_lossy();
    let normalized = raw
        .strip_prefix("\\\\?\\")
        .unwrap_or(&raw)
        .replace('\\', "/");
    let out=hidden(Command::new("wsl.exe").args(["--exec","wslpath","-a"]).arg(normalized)).output().context("Install Ubuntu in Windows Subsystem for Linux to host on this computer, or export setup for a Linux host.")?;
    ensure!(
        out.status.success(),
        "Start your Linux distribution once, then try again."
    );
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}
pub fn start(h: &Host) -> Result<()> {
    supported_rotation(h)?;
    ensure!(
        h.folder
            .join("Game/Pavlov/Binaries/Linux/PavlovServer")
            .is_file(),
        "Install this server first."
    );
    ensure!(!host_running(h), "This server is already running.");
    wsl_path(&h.folder)?;
    let user = hidden(Command::new("wsl.exe").args(["--exec", "id", "-u"])).output()?;
    ensure!(
        user.status.success() && String::from_utf8_lossy(&user.stdout).trim() != "0",
        "Choose a normal Linux user for WSL before hosting. Pavlov cannot run as root."
    );
    if let Some(m) = h.rotation.first() {
        map_asset(&m.folder.join("LinuxServer.pak"))?;
    }
    let mut command = Command::new(std::env::current_exe()?);
    command.arg("--host-service").arg(&h.id);
    let _ = fs::remove_file(h.folder.join("stop.request"));
    save(
        &h.folder.join("status.json"),
        &json!({"running":true,"starting":true,"time":chrono::Utc::now().timestamp_millis()}),
    )?;
    if let Err(error) = hidden(&mut command)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        let _ = save(
            &h.folder.join("status.json"),
            &json!({"running":false,"time":chrono::Utc::now().timestamp_millis()}),
        );
        return Err(error.into());
    }
    Ok(())
}
pub fn host_running(h: &Host) -> bool {
    load::<Value>(&h.folder.join("status.json"))
        .ok()
        .is_some_and(|v| {
            let age = chrono::Utc::now().timestamp_millis() - v["time"].as_i64().unwrap_or(0);
            (0..if v["stopping"] == true { 30000 } else { 5000 }).contains(&age)
                && v["running"] == true
        })
}
pub fn stop(h: &Host) -> Result<()> {
    fs::write(h.folder.join("stop.request"), "stop")?;
    Ok(())
}
pub fn console_text(h: &Host) -> Result<String> {
    let mut text = String::new();
    if let Ok(status) = load::<Value>(&h.folder.join("status.json")) {
        if host_running(h) && status["udpForwarding"].is_object() {
            text.push_str(&format!("── Game connection ──\nWindows UDP {} → Linux game server\nPackets to server: {} · Replies: {}\nNo packets means the connection has not reached this PC's game listener. Outside joining still requires a real player test.\n\n",h.port,status["udpForwarding"]["clientPackets"],status["udpForwarding"]["serverPackets"]));
        }
    }
    for (label, path) in [
        ("Server output", h.folder.join("server.log")),
        (
            "Game log",
            h.folder.join("Game/Pavlov/Saved/Logs/Pavlov.log"),
        ),
        ("Startup error", h.folder.join("supervisor-error.txt")),
        (
            "Directory reporting",
            h.folder.join("publication-error.txt"),
        ),
    ] {
        if path.is_file() {
            let mut file = fs::File::open(path)?;
            let length = file.metadata()?.len();
            file.seek(SeekFrom::Start(length.saturating_sub(65536)))?;
            let mut bytes = Vec::new();
            file.take(65536).read_to_end(&mut bytes)?;
            let output=String::from_utf8_lossy(&bytes);
            if label=="Server output" && output.contains("ActorChannelFailure") {
                text.push_str(&format!("── Join diagnostic from recent server output ──\n{}\n\n",crate::join_feedback::message("ActorChannelFailure")));
            }
            text.push_str(&format!(
                "── {label} ──\n{}\n",
                output
            ));
        }
    }
    if text.is_empty() {
        text = "No output yet. Start this server to see its console here.".into();
    }
    Ok(text)
}
pub fn service() -> Result<()> {
    let id = std::env::args().last().context("Server missing")?;
    let h = hosts()
        .into_iter()
        .find(|h| h.id == id)
        .context("Server not registered")?;
    let result = run_service(&h);
    if let Err(error) = &result {
        let stopped = stop_owned(&h).is_ok();
        let _ = save(
            &h.folder.join("status.json"),
            &json!({"running":!stopped,"time":chrono::Utc::now().timestamp_millis(),"error":"The server supervisor stopped. Check the selected map, game build, and Linux setup."}),
        );
        let _ = fs::write(h.folder.join("supervisor-error.txt"), format!("{error:#}"));
        crate::publishing::report(&h);
    }
    result
}
fn run_service(h: &Host) -> Result<()> {
    supported_rotation(h)?;
    fs::create_dir_all(&h.folder)?;
    let dir = wsl_path(&h.folder.join("Game"))?;
    ensure!(
        sha256(&h.folder.join("Game/Pavlov/Binaries/Linux/PavlovServer"))? == h.build.server_hash(),
        "Server build changed"
    );
    fs::write(
        h.folder.join("host-runtime.py"),
        include_str!("../../agent/host_runtime.py"),
    )?;
    let map = h.rotation.first().map(|m| -> Result<Value> {
        let file = m.folder.join("LinuxServer.pak");
        Ok(json!({"id":m.id,"file":wsl_path(&file)?,"sha256":sha256(&file)?,"asset":map_asset(&file)?}))
    }).transpose()?;
    save(
        &h.folder.join("runtime.json"),
        &json!({"server":dir,"serverHash":h.build.server_hash(),"port":h.port,"map":map,"mode":h.mode,"nativeCache":h.build==Build::Update28}),
    )?;
    let runner = wsl_path(&h.folder.join("host-runtime.py"))?;
    let config = wsl_path(&h.folder.join("runtime.json"))?;
    let address = hidden(
        Command::new("wsl.exe").args(["--exec", "ip", "-j", "-4", "addr", "show", "dev", "eth0"]),
    )
    .output()
    .context("Could not read the Linux game address")?;
    ensure!(
        address.status.success(),
        "Could not read the Linux game address"
    );
    let interfaces: Value = serde_json::from_slice(&address.stdout)?;
    let ip = interfaces
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|i| i["addr_info"].as_array().into_iter().flatten())
        .find(|a| a["scope"] == "global" && a["family"] == "inet")
        .and_then(|a| a["local"].as_str())
        .context("Linux has no IPv4 game address")?
        .parse::<std::net::Ipv4Addr>()?;
    let mut relay =
        crate::udp_relay::Relay::game_mode(ip, h.port, h.connection == ConnectionMode::Direct)?;
    let mut automatic = crate::automatic_relay::Worker::start(h);
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(h.folder.join("server.log"))?;
    let mut reader = crate::telemetry::LogReader::new(log.metadata()?.len());
    let mut child =
        hidden(Command::new("wsl.exe").args(["--exec", "python3", &runner, "--config", &config]))
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()?;
    let mut last_publication = std::time::Instant::now() - Duration::from_secs(30);
    let mut last_report_state: Option<(String, Option<String>)> = None;
    loop {
        let running = child.try_wait()?.is_none();
        if !running {
            automatic.shutdown();
            relay.shutdown();
        }
        let _ = reader.poll(&h.folder.join("server.log"));
        let observation = &reader.observation;
        save(
            &h.folder.join("status.json"),
            &json!({"running":running,"time":chrono::Utc::now().timestamp_millis(),
                "gameStatus":observation.game_status(running),"currentMap":if running {observation.current_map.clone()}else{None},
                "players":null,"build":h.build.title(),"observation":"current-process-and-log",
                "localGameAddress":format!("127.0.0.1:{}",h.port),"udpForwarding":relay.snapshot(),
                "connectionMode":h.connection.key(),"relay":automatic.snapshot(),
                "error":if observation.failed {Some("The game server crashed. Open Console for the error.")}else{None}}),
        )?;
        if !running {
            crate::publishing::report(h);
            break;
        }
        let report_state = (
            observation.game_status(running).to_owned(),
            observation.current_map.clone(),
        );
        if last_publication.elapsed() >= Duration::from_secs(30)
            || last_report_state.as_ref() != Some(&report_state)
        {
            last_report_state = Some(report_state);
            let host = h.clone();
            std::thread::spawn(move || crate::publishing::report(&host));
            last_publication = std::time::Instant::now();
        }
        if h.folder.join("stop.request").exists() {
            save(
                &h.folder.join("status.json"),
                &json!({"running":true,"stopping":true,"time":chrono::Utc::now().timestamp_millis()}),
            )?;
            stop_owned(h)?;
            let exit_deadline = std::time::Instant::now() + Duration::from_secs(5);
            while child.try_wait()?.is_none() {
                ensure!(
                    std::time::Instant::now() < exit_deadline,
                    "The owned WSL session did not finish shutting down"
                );
                std::thread::sleep(Duration::from_millis(100));
            }
            automatic.shutdown();
            relay.shutdown();
            save(
                &h.folder.join("status.json"),
                &json!({"running":false,"time":chrono::Utc::now().timestamp_millis(),"gameStatus":"offline","currentMap":null,"players":null,"build":h.build.title()}),
            )?;
            crate::publishing::report(h);
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}
fn stop_owned(h: &Host) -> Result<()> {
    let pid = fs::read_to_string(h.folder.join("game.pid"))?
        .trim()
        .parse::<u32>()?;
    let expected_start = fs::read_to_string(h.folder.join("game.start"))?
        .trim()
        .to_string();
    ensure!(
        pid > 1 && expected_start.chars().all(|c| c.is_ascii_digit()),
        "Invalid owned game process record"
    );
    let dir = wsl_path(&h.folder.join("Game"))?;
    let identity = || -> Result<bool> {
        let link = hidden(Command::new("wsl.exe").args([
            "--exec",
            "readlink",
            &format!("/proc/{pid}/exe"),
        ]))
        .output()?;
        if !link.status.success() {
            return Ok(false);
        }
        ensure!(
            String::from_utf8_lossy(&link.stdout).trim()
                == format!("{dir}/Pavlov/Binaries/Linux/PavlovServer"),
            "The recorded PID belongs to a different executable. No process was stopped."
        );
        let stat =
            hidden(Command::new("wsl.exe").args(["--exec", "cat", &format!("/proc/{pid}/stat")]))
                .output()?;
        if !stat.status.success() {
            return Ok(false);
        }
        ensure!(
            String::from_utf8_lossy(&stat.stdout)
                .split_whitespace()
                .nth(21)
                == Some(expected_start.as_str()),
            "The recorded PID has been reused. No process was stopped."
        );
        Ok(true)
    };
    if !identity()? {
        return Ok(());
    }
    ensure!(
        hidden(Command::new("wsl.exe").args(["--exec", "kill", "-TERM", &pid.to_string()]))
            .status()?
            .success(),
        "Could not stop the owned game process"
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    while identity()? && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(250));
    }
    if identity()? {
        ensure!(
            hidden(Command::new("wsl.exe").args(["--exec", "kill", "-KILL", &pid.to_string()]))
                .status()?
                .success(),
            "Could not finish stopping the owned game process"
        );
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while identity()? {
        ensure!(
            std::time::Instant::now() < deadline,
            "The game process has not exited"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}
pub fn map_asset(pak: &Path) -> Result<String> {
    let mut f = fs::File::open(pak)?;
    let length = f.metadata()?.len();
    ensure!(length > 44, "Map archive is incomplete");
    let tail_len = length.min(4096);
    f.seek(SeekFrom::End(-(tail_len as i64)))?;
    let mut tail = vec![0; tail_len as usize];
    f.read_exact(&mut tail)?;
    let pos = tail
        .windows(4)
        .rposition(|w| w == [0xe1, 0x12, 0x6f, 0x5a])
        .context("This map archive needs a supported server package")?;
    ensure!(pos + 24 <= tail.len(), "Map archive footer is incomplete");
    let offset = u64::from_le_bytes(tail[pos + 8..pos + 16].try_into()?);
    let size = u64::from_le_bytes(tail[pos + 16..pos + 24].try_into()?);
    ensure!(
        size < 16_000_000 && offset.checked_add(size).is_some_and(|end| end <= length),
        "Map archive index is unavailable"
    );
    f.seek(SeekFrom::Start(offset))?;
    let mut index = vec![0; size as usize];
    f.read_exact(&mut index)?;
    ensure!(index.len() > 8, "Map index is incomplete");
    let mount_size = i32::from_le_bytes(index[..4].try_into()?);
    ensure!(
        mount_size > 0 && (mount_size as usize) + 4 <= index.len(),
        "Encrypted or unsupported map index; use the original game's map installer"
    );
    let mount = std::str::from_utf8(&index[4..3 + mount_size as usize])?;
    let content = mount
        .split_once("/Content/")
        .context("Map has no game content mount")?
        .1;
    ensure!(
        !content.contains("..")
            && content
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/_-".contains(c)),
        "Map has an unsupported content path"
    );
    let mut maps = std::collections::BTreeSet::new();
    for bytes in index[4 + mount_size as usize..].split(|b| !b.is_ascii_graphic()) {
        if let Ok(name) = std::str::from_utf8(bytes) {
            if let Some(name) = name.strip_suffix(".umap") {
                if !name.contains("..")
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "/_-".contains(c))
                {
                    maps.insert(format!("/Game/{content}{name}"));
                }
            }
        }
    }
    ensure!(
        maps.len() == 1,
        "This map has multiple levels or an unsupported archive. Its startup level needs to be selected by a Linux operator."
    );
    Ok(maps.into_iter().next().unwrap())
}
#[cfg(feature = "developer-tools")]
pub fn pilot(source: &Path, map_source: &Path, output: &Path) -> Result<()> {
    ensure!(
        sha256(&source.join("Pavlov/Binaries/Linux/PavlovServer"))?
            == Build::Update22.server_hash(),
        "Pilot requires the verified original Update 22 server"
    );
    fn copy_tree(source: &Path, dest: &Path) -> Result<()> {
        fs::create_dir_all(dest)?;
        for item in fs::read_dir(source)? {
            let item = item?;
            let kind = item.file_type()?;
            ensure!(
                !kind.is_symlink(),
                "Pilot inputs must not be symbolic links"
            );
            if kind.is_dir() {
                copy_tree(&item.path(), &dest.join(item.file_name()))?
            } else {
                fs::copy(item.path(), dest.join(item.file_name()))?;
            }
        }
        Ok(())
    }
    let folder = output
        .parent()
        .context("Pilot evidence folder missing")?
        .join(format!("rust-host-pilot-{}", uuid::Uuid::new_v4()));
    let h = Host {
        id: uuid::Uuid::new_v4().to_string(),
        name: "Rust host lifecycle test".into(),
        build: Build::Update22,
        folder: folder.clone(),
        port: 17922,
        capacity: 8,
        mode: "CUSTOM".into(),
        connection: ConnectionMode::Direct,
        rotation: vec![HostMap {
            id: "1773275497".into(),
            title: "ttt_town historical lifecycle fixture".into(),
            content_id: "5120556982375226963".into(),
            folder: map_source.into(),
        }],
        listing_url: None,
        listing_published: Some(false),
        build_folders: BTreeMap::new(),
    };
    copy_tree(source, &folder.join("Game"))?;
    fs::write(
        folder.join("Game/Pavlov/Saved/Config/LinuxServer/Game.ini"),
        configuration(&h),
    )?;
    fs::write(
        folder.join("Game/Pavlov/Saved/Config/LinuxServer/Engine.ini"),
        format!("[URL]\nPort={}\n", h.port),
    )?;
    fs::copy(
        map_source.join("LinuxServer.pak"),
        folder.join("Game/Pavlov/Content/Paks/pakchunk999-LinuxServer.pak"),
    )?;
    let mut all = hosts();
    all.push(h.clone());
    store(&all)?;
    let mut report = json!({"kind":"real Rust supervisor and original game process lifecycle","gameBuild":"Update 22","gamePort":h.port,"playerJoinAttempted":false,"directoryEnrollmentAttempted":false});
    let result = (|| -> Result<()> {
        start(&h)?;
        let deadline = std::time::Instant::now() + Duration::from_secs(40);
        loop {
            if let Ok(pid) = fs::read_to_string(folder.join("game.pid")) {
                let text = fs::read_to_string(folder.join("Game/Pavlov/Saved/Logs/Pavlov.log"))
                    .unwrap_or_default();
                if text.contains(&format!("is {},", pid.trim()))
                    && text.contains("StartPlay was called")
                {
                    report["startup"] = json!(
                        "live-tested; original game reached StartPlay with this supervisor's PID"
                    );
                    report["processStatus"] = json!(host_running(&h));
                    break;
                }
            }
            ensure!(
                std::time::Instant::now() < deadline,
                "The original server did not reach StartPlay in this pilot; inspect the private local server log"
            );
            std::thread::sleep(Duration::from_millis(250));
        }
        Ok(())
    })();
    let _ = stop(&h);
    let stop_deadline = std::time::Instant::now() + Duration::from_secs(18);
    while host_running(&h) && std::time::Instant::now() < stop_deadline {
        std::thread::sleep(Duration::from_millis(250));
    }
    report["stop"] = json!(if load::<Value>(&h.folder.join("status.json"))
        .ok()
        .is_some_and(|s| s["running"] == false)
    {
        "live-tested; owned game process and supervisor stopped"
    } else {
        "not confirmed"
    });
    if let Err(e) = &result {
        report["error"] = json!(e.to_string());
    }
    report["privateArtifacts"] = json!(folder.to_string_lossy());
    save(output, &report)?;
    let remaining: Vec<_> = hosts().into_iter().filter(|v| v.id != h.id).collect();
    store(&remaining)?;
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn console_preserves_recent_output_and_startup_errors_with_bounded_reads() {
        let folder = std::env::temp_dir().join(format!("commons-console-{}", uuid::Uuid::new_v4()));
        let settings = Settings {
            library: folder.clone(),
            ..Default::default()
        };
        let host = create(&settings, "Console test", Build::Update22, 17822, 8, vec![]).unwrap();
        assert!(console_text(&host).unwrap().contains("No output yet"));
        fs::create_dir_all(&host.folder).unwrap();
        fs::write(
            host.folder.join("server.log"),
            format!("{}\nlatest round\n", "x".repeat(100000)),
        )
        .unwrap();
        fs::write(
            host.folder.join("supervisor-error.txt"),
            "selected map is missing",
        )
        .unwrap();
        let text = console_text(&host).unwrap();
        assert!(text.contains("latest round"));
        assert!(text.contains("selected map is missing"));
        assert!(text.len() < 66000);
        fs::remove_dir_all(folder).unwrap();
    }
    fn fixture_map(root: &Path, id: &str, content: &str) -> HostMap {
        let folder = root.join(format!("map-{id}-{content}"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("LinuxServer.pak"),
            format!("map {id} upload {content}"),
        )
        .unwrap();
        save(&folder.join("commons-map.json"),&json!({"content":content,"files":{"LinuxServer.pak":sha256(&folder.join("LinuxServer.pak")).unwrap()}})).unwrap();
        HostMap {
            id: id.into(),
            title: format!("Map {id}"),
            content_id: content.into(),
            folder,
        }
    }
    #[test]
    fn server_edits_preserve_identity_builds_and_order_and_remove_only_owned_maps() {
        let root = std::env::temp_dir().join(format!("commons-editor-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let settings = Settings {
            library: root.join("library"),
            ..Default::default()
        };
        let a = fixture_map(&root, "123", "1");
        let b = fixture_map(&root, "456", "2");
        let old = create(
            &settings,
            "First",
            Build::Update28,
            17828,
            8,
            vec![a.clone(), b.clone()],
        )
        .unwrap();
        assert_eq!(old.mode, "TDM");
        sync_rotation(&old).unwrap();
        let paks = old.folder.join("Game/Pavlov/Content/Paks");
        fs::write(paks.join("pakchunk0-LinuxServer.pak"), "base game").unwrap();
        let edited = edit(
            &settings,
            &old,
            "Renamed",
            Build::Update28,
            17828,
            10,
            "SND",
            vec![b.clone(), a.clone(), b.clone()],
        )
        .unwrap();
        assert_eq!(edited.id, old.id);
        assert_eq!(edited.folder, old.folder);
        assert_eq!(
            edited
                .rotation
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            vec!["456", "123", "456"]
        );
        assert!(supported_rotation(&edited).is_err());
        sync_rotation(&edited).unwrap();
        assert_eq!(
            fs::read(paks.join("pakchunk900-LinuxServer.pak")).unwrap(),
            fs::read(b.folder.join("LinuxServer.pak")).unwrap()
        );
        let reduced = edit(
            &settings,
            &edited,
            "Renamed",
            Build::Update28,
            17828,
            10,
            "CUSTOM",
            vec![a.clone()],
        )
        .unwrap();
        sync_rotation(&reduced).unwrap();
        assert!(!paks.join("pakchunk901-LinuxServer.pak").exists());
        assert_eq!(
            fs::read_to_string(paks.join("pakchunk0-LinuxServer.pak")).unwrap(),
            "base game"
        );
        let classic = edit(
            &settings,
            &reduced,
            "Renamed",
            Build::Update22,
            17828,
            10,
            "CUSTOM",
            vec![a.clone()],
        )
        .unwrap();
        assert_eq!(classic.id, old.id);
        assert_ne!(classic.folder, old.folder);
        assert!(old.folder.exists());
        let restored = edit(
            &settings,
            &classic,
            "Renamed",
            Build::Update28,
            17828,
            10,
            "CUSTOM",
            vec![a.clone()],
        )
        .unwrap();
        assert_eq!(restored.folder, old.folder);
        let record = root.join("profiles.json");
        save(&record, &vec![restored.clone()]).unwrap();
        let loaded: Vec<Host> = load(&record).unwrap();
        assert_eq!(loaded[0].rotation[0].content_id, "1");
        assert!(without_host(&loaded, &old.id).unwrap().is_empty());
        assert!(old.folder.exists());
        save(
            &old.folder.join("status.json"),
            &json!({"running":true,"time":chrono::Utc::now().timestamp_millis()}),
        )
        .unwrap();
        assert!(without_host(&loaded, &old.id).is_err());
        assert!(
            edit(
                &settings,
                &old,
                "Busy",
                Build::Update22,
                17828,
                8,
                "CUSTOM",
                vec![]
            )
            .is_err()
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rotation_rejects_conflicting_versions_and_preserves_unmanaged_files() {
        let root = std::env::temp_dir().join(format!("commons-rotation-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let settings = Settings {
            library: root.clone(),
            ..Default::default()
        };
        let first = fixture_map(&root, "123", "1");
        let second = fixture_map(&root, "123", "2");
        assert!(
            create(
                &settings,
                "Host",
                Build::Update22,
                17822,
                8,
                vec![first.clone(), second]
            )
            .is_err()
        );
        let host = create(&settings, "Host", Build::Update22, 17822, 8, vec![first]).unwrap();
        let paks = host.folder.join("Game/Pavlov/Content/Paks");
        fs::create_dir_all(&paks).unwrap();
        fs::write(paks.join("pakchunk900-LinuxServer.pak"), "operator file").unwrap();
        assert!(sync_rotation(&host).is_err());
        assert_eq!(
            fs::read_to_string(paks.join("pakchunk900-LinuxServer.pak")).unwrap(),
            "operator file"
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn pinned_startup_keeps_one_native_rotation_entry_and_gates_multiple_maps() {
        let folder = std::env::temp_dir().join(format!("commons-config-{}", uuid::Uuid::new_v4()));
        let settings = Settings {
            library: folder.clone(),
            ..Default::default()
        };
        let map = fixture_map(&folder, "123", "1");
        let h = create(
            &settings,
            "Pinned server",
            Build::Update22,
            17828,
            8,
            vec![map.clone()],
        )
        .unwrap();
        let text = configuration(&h);
        assert!(!text.contains("MapRotation="));
        assert!(text.contains("bEnabled=false"));
        let mut modern = h.clone();
        modern.build = Build::Update28;
        let modern_text = configuration(&modern);
        assert!(modern_text.contains("bEnabled=true"));
        assert!(modern_text.contains("MapRotation=(MapId=\"UGC123\", GameMode=\"TDM\")"));
        assert!(!text.contains("Password"));
        assert!(text.contains("bSecured=true"));
        assert!(supported_rotation(&h).is_ok());
        let mut multiple = h.clone();
        multiple.rotation.push(map);
        assert!(supported_rotation(&multiple).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
