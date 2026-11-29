use crate::{backend::*, model::*, workshop};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::Sender,
    time::Duration,
};

pub fn hosts() -> Vec<Host> {
    load(&root().join("hosts.json")).unwrap_or_default()
}
pub fn store(hosts: &[Host]) -> Result<()> {
    save(&root().join("hosts.json"), &hosts)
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
    for m in &rotation {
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
            "CUSTOM".into()
        },
        rotation,
        listing_url: None,
    })
}
pub fn configuration(h: &Host) -> String {
    let mut s = format!(
        "[/Script/Pavlov.DedicatedServer]\nbEnabled=true\nServerName=\"{}\"\nMaxPlayers={}\nbSecured=true\n",
        h.name, h.capacity
    );
    if h.rotation.is_empty() {
        s.push_str("MapRotation=(MapId=\"datacenter\", GameMode=\"DM\")\n");
    }
    for m in &h.rotation {
        s.push_str(&format!(
            "MapRotation=(MapId=\"UGC{}\", GameMode=\"{}\")\n",
            m.id, h.mode
        ));
    }
    s
}
pub fn prepare(s: &Settings, h: &Host, notice: &Sender<String>) -> Result<()> {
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
    for (index, m) in h.rotation.iter().enumerate() {
        let pak = m.folder.join("LinuxServer.pak");
        let v = MapVersion {
            content_id: m.content_id.clone(),
            timestamp: 0,
            folder: Some(m.folder.clone()),
        };
        workshop::validate_map(&v)?;
        ensure!(pak.is_file(), "{} has no Linux server package", m.title);
        fs::copy(
            pak,
            server.join(format!(
                "Pavlov/Content/Paks/pakchunk{}-LinuxServer.pak",
                900 + index
            )),
        )?;
    }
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
    fs::create_dir_all(dest)?;
    save(&dest.join("server.json"), h)?;
    fs::write(dest.join("Game.ini"), configuration(h))?;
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
    hidden(&mut command)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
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
    }
    result
}
fn run_service(h: &Host) -> Result<()> {
    fs::create_dir_all(&h.folder)?;
    let _ = fs::remove_file(h.folder.join("stop.request"));
    let dir = wsl_path(&h.folder.join("Game"))?;
    ensure!(
        sha256(&h.folder.join("Game/Pavlov/Binaries/Linux/PavlovServer"))? == h.build.server_hash(),
        "Server build changed"
    );
    // Positional arguments keep paths and map names out of shell code.
    let shell = "set -eu; cd \"$1\"; chmod +x Pavlov/Binaries/Linux/PavlovServer; echo $$ > ../game.pid; awk '{print $22}' /proc/$$/stat > ../game.start; export LD_LIBRARY_PATH=\"$1/linux64:$1\"; export SteamAppId=555160 SteamGameId=555160; exec ./Pavlov/Binaries/Linux/PavlovServer \"$3\" -port=\"$2\" -log -unattended";
    let travel = if let Some(m) = h.rotation.first() {
        format!(
            "{}?game={}",
            map_asset(&m.folder.join("LinuxServer.pak"))?,
            h.mode
        )
    } else {
        String::new()
    };
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(h.folder.join("server.log"))?;
    let mut child = hidden(Command::new("wsl.exe").args([
        "--exec",
        "sh",
        "-c",
        shell,
        "commons-host",
        &dir,
        &h.port.to_string(),
        &travel,
    ]))
    .stdout(log.try_clone()?)
    .stderr(log)
    .spawn()?;
    loop {
        let running = child.try_wait()?.is_none();
        save(
            &h.folder.join("status.json"),
            &json!({"running":running,"time":chrono::Utc::now().timestamp_millis(),"gameStatus":"unknown","players":null}),
        )?;
        if !running {
            break;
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
            save(
                &h.folder.join("status.json"),
                &json!({"running":false,"time":chrono::Utc::now().timestamp_millis()}),
            )?;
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
        rotation: vec![HostMap {
            id: "1773275497".into(),
            title: "ttt_town historical lifecycle fixture".into(),
            content_id: "5120556982375226963".into(),
            folder: map_source.into(),
        }],
        listing_url: None,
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
    use std::path::PathBuf;
    #[test]
    fn server_configuration_preserves_order_and_never_enables_remote_admin() {
        let s = Settings::default();
        let rotation = vec![
            HostMap {
                id: "456".into(),
                title: "First".into(),
                content_id: "1".into(),
                folder: PathBuf::new(),
            },
            HostMap {
                id: "123".into(),
                title: "Second".into(),
                content_id: "2".into(),
                folder: PathBuf::new(),
            },
        ];
        let h = Host {
            id: "x".into(),
            name: "Community".into(),
            build: Build::Update22,
            folder: s.library,
            port: 17822,
            capacity: 8,
            mode: "CUSTOM".into(),
            rotation,
            listing_url: None,
        };
        let text = configuration(&h);
        assert!(text.find("UGC456").unwrap() < text.find("UGC123").unwrap());
        assert!(!text.contains("Password"));
        assert!(text.contains("bSecured=true"));
    }
}
