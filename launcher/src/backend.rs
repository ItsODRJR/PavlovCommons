use crate::model::*;
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::Sender,
    time::Duration,
};

pub fn hidden(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
pub fn root() -> PathBuf {
    data_root().join("Launcher")
}
pub fn load<T: DeserializeOwned>(p: &Path) -> Result<T> {
    let raw = fs::read_to_string(p)?;
    Ok(serde_json::from_str(raw.trim_start_matches('\u{feff}'))?)
}
pub fn save<T: Serialize>(p: &Path, v: &T) -> Result<()> {
    fs::create_dir_all(p.parent().context("Folder missing")?)?;
    let next = p.with_extension(format!("{}.pending", uuid::Uuid::new_v4()));
    fs::write(&next, serde_json::to_vec_pretty(v)?)?;
    let mut attempts = 0;
    loop {
        match fs::rename(&next, p) {
            Ok(()) => break,
            Err(e)
                if attempts < 20
                    && matches!(
                        e.kind(),
                        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::AlreadyExists
                    ) =>
            {
                attempts += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                let _ = fs::remove_file(&next);
                return Err(e.into());
            }
        }
    }
    Ok(())
}
/// Keep one last valid configuration, without copying authentication stores.
pub fn save_recoverable<T: Serialize>(p: &Path, v: &T) -> Result<()> {
    let next = serde_json::to_value(v)?;
    if let Ok(previous) = load::<Value>(p) {
        if previous == next {
            return Ok(());
        }
        save(&p.with_extension("backup.json"), &previous)?;
    }
    save(p, v)
}
pub fn load_recoverable<T: DeserializeOwned>(p: &Path) -> Result<T> {
    match load(p) {
        Ok(value) => Ok(value),
        Err(primary) => {
            let backup = p.with_extension("backup.json");
            let raw: Value = load(&backup).map_err(|_| primary)?;
            let value = serde_json::from_value(raw.clone())?;
            // Recover the working file too; an unrelated future save cannot replace the good backup with corrupt data.
            save(p, &raw)?;
            Ok(value)
        }
    }
}
pub fn settings() -> Settings {
    if let Ok(mut s) = load_recoverable::<Settings>(&root().join("settings.json")) {
        if s.migrate_default_community() {
            let _ = save(&root().join("settings.json"), &s);
        }
        return s;
    }
    let mut s = Settings::default();
    for b in Build::ALL {
        if let Ok(v) = load::<Value>(
            &data_root()
                .join("GameBuilds")
                .join(format!("{}.json", b.key())),
        ) {
            if let Some(p) = v["Folder"].as_str() {
                if Path::new(p)
                    .join("Pavlov/Binaries/Win64/Pavlov-Win64-Shipping.exe")
                    .is_file()
                {
                    s.folders.insert(b.key().into(), p.into());
                }
            }
        }
    }
    s
}
pub fn http() -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("PavlovCommons/", env!("CARGO_PKG_VERSION")))
        .build()?)
}
pub fn url(value: &str) -> Result<reqwest::Url> {
    let u = reqwest::Url::parse(value)?;
    ensure!(
        u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none(),
        "Use a plain community address without sign-in details."
    );
    ensure!(
        u.scheme() == "https"
            || u.scheme() == "http"
                && matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")),
        "Use HTTPS for a community outside this computer."
    );
    Ok(u)
}
pub fn sha256(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buffer = [0; 128 * 1024];
    loop {
        let n = f.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        h.update(&buffer[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
pub fn bin(p: &Path) -> PathBuf {
    p.join("Pavlov/Binaries/Win64")
}
pub fn validate_build(p: &Path, b: Build) -> Result<()> {
    ensure!(
        sha256(&bin(p).join("Pavlov-Win64-Shipping.exe"))? == b.exe_hash(),
        "This folder contains a different game build. Choose {} or install it again.",
        b.title()
    );
    ensure!(
        sha256(&bin(p).join("steam_api64.dll"))? == b.steam_hash(),
        "This game installation needs repair. Install it again through Steam."
    );
    {
        let inventory: Value = serde_json::from_str(if b == Build::Update22 {
            include_str!("../../config/update22-client-manifest.json")
        } else {
            include_str!("../../config/update28-client-manifest.json")
        })?;
        for item in inventory["files"]
            .as_array()
            .context("Build inventory unavailable")?
        {
            let rel = item["path"].as_str().context("Invalid build inventory")?;
            ensure!(
                !rel.contains("..") && !Path::new(rel).is_absolute(),
                "Invalid build inventory"
            );
            let path = p.join(rel.replace('\\', "/"));
            ensure!(
                path.metadata().map(|m| m.len()).ok() == item["bytes"].as_u64(),
                "Some game files are missing. Install or repair {}.",
                b.title()
            );
        }
        let mut expected: std::collections::BTreeSet<String> = inventory["files"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v["path"].as_str())
            .filter(|p| p.to_ascii_lowercase().ends_with(".pak"))
            .map(|p| p.replace('\\', "/").to_ascii_lowercase())
            .collect();
        if b == Build::Update28 && p.join("Pavlov/Content/Paks/pakchunk0-CommonsLobbyUI_P.pak").exists() {
            ensure!(crate::lobby_ui::verified(p)?, "The Commons UI patch needs repair. Other extra game packages are not allowed.");
            expected.insert("pavlov/content/paks/pakchunk0-commonslobbyui_p.pak".into());
        }
        reject_extra_paks(p, &p.join("Pavlov/Content/Paks"), &expected, 0)?;
    }
    Ok(())
}
fn reject_extra_paks(
    root: &Path,
    folder: &Path,
    expected: &std::collections::BTreeSet<String>,
    depth: u32,
) -> Result<()> {
    ensure!(
        depth < 16,
        "This game folder has an unexpected package layout. Choose a clean installation."
    );
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        ensure!(
            !kind.is_symlink(),
            "Game package folders must not contain redirected files. Choose a clean installation."
        );
        if kind.is_dir() {
            reject_extra_paks(root, &entry.path(), expected, depth + 1)?;
        } else if entry
            .path()
            .extension()
            .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("pak"))
        {
            let rel = entry
                .path()
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/")
                .to_ascii_lowercase();
            ensure!(
                expected.contains(&rel),
                "This folder mixes game builds or contains extra game packages. Choose a clean installation."
            );
        }
    }
    Ok(())
}
pub fn import_build(p: PathBuf, b: Build) -> Result<PathBuf> {
    validate_build(&p, b)?;
    let inventory: Value = serde_json::from_str(if b == Build::Update22 {
        include_str!("../../config/update22-client-manifest.json")
    } else {
        include_str!("../../config/update28-client-manifest.json")
    })?;
    for item in inventory["files"]
        .as_array()
        .context("Build inventory unavailable")?
    {
        let path = p.join(item["path"].as_str().unwrap().replace('\\', "/"));
        let mut file = fs::File::open(path)?;
        let mut hash = sha1::Sha1::new();
        let mut buffer = [0; 128 * 1024];
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        ensure!(
            format!("{:x}", hash.finalize()) == item["sha1"].as_str().unwrap_or(""),
            "This installation needs repair. Install {} through Steam again.",
            b.title()
        );
    }
    save(
        &p.join("commons-install.json"),
        &json!({"build":b.key(),"manifest":b.manifest(),"source":"Full original Steam manifest verification"}),
    )?;
    Ok(p)
}
pub fn installed(s: &Settings, b: Build) -> bool {
    let folder = s.folder(b);
    if !bin(&folder).join("Pavlov-Win64-Shipping.exe").is_file() {
        return false;
    }
    let receipt: Option<Value> = load(&folder.join("commons-install.json")).ok();
    let legacy: Option<Value> =
        load(&folder.join(format!("commons-verified-{}.json", b.key()))).ok();
    receipt.is_some_and(|r| r["manifest"] == b.manifest())
        || legacy.is_some_and(|r| r["manifestId"] == b.manifest())
}

pub fn tool(s: &Settings) -> Result<PathBuf> {
    if let Some(p) = &s.downloader {
        if p.is_file() {
            return Ok(p.clone());
        }
    }
    let own = std::env::current_exe()?
        .parent()
        .context("Application folder missing")?
        .join("Tools/DepotDownloader.exe");
    if own.is_file() {
        return Ok(own);
    }
    let cached = root().join("Tools/DepotDownloader.exe");
    if cached.is_file() {
        return Ok(cached);
    }
    // Pin both the repository and release. Verify GitHub's asset digest before executing.
    let v:Value=http()?.get("https://api.github.com/repos/SteamRE/DepotDownloader/releases/tags/DepotDownloader_3.4.0").send()?.error_for_status()?.json()?;
    let asset = v["assets"]
        .as_array()
        .context("Steam download helper is unavailable")?
        .iter()
        .find(|a| a["name"] == "DepotDownloader-windows-x64.zip")
        .context("Windows download helper is unavailable")?;
    let download = asset["browser_download_url"]
        .as_str()
        .context("Helper download unavailable")?;
    ensure!(
        download.starts_with("https://github.com/SteamRE/DepotDownloader/releases/download/"),
        "Unexpected helper source"
    );
    // Release downloads redirect through GitHub's signed asset storage.
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(180))
        .user_agent("PavlovCommons/0.4")
        .build()?;
    let data = client.get(download).send()?.error_for_status()?.bytes()?;
    ensure!(data.len() < 120_000_000, "Download helper is too large");
    if let Some(expected) = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
    {
        ensure!(
            format!("{:x}", Sha256::digest(&data)) == expected,
            "Download helper verification failed. Try again."
        );
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data))?;
    archive
        .validate_header_consistency()
        .context("The download tool archive is invalid. Try downloading again.")?;
    fs::create_dir_all(cached.parent().unwrap())?;
    // This older release predates GitHub asset digests. Pin the reviewed executable too.
    let mut binary = Vec::new();
    let executable = archive.by_name("DepotDownloader.exe")?;
    ensure!(
        executable.size() <= 100_000_000,
        "The download tool archive is too large."
    );
    executable.take(100_000_001).read_to_end(&mut binary)?;
    ensure!(
        binary.len() <= 100_000_000,
        "The download tool archive is too large."
    );
    ensure!(
        format!("{:x}", Sha256::digest(&binary))
            == "6281279efce8f1e20db9532a58e42382f81afb9e3827a8b965ffcb43fbe4531f",
        "The download tool needs repair. Extract the full app ZIP again."
    );
    fs::write(&cached, binary)?;
    if let Ok(license) = archive.by_name("LICENSE") {
        let mut text = Vec::new();
        license.take(1_000_001).read_to_end(&mut text)?;
        ensure!(
            text.len() <= 1_000_000,
            "The download tool archive is invalid."
        );
        fs::write(cached.parent().unwrap().join("LICENSE"), text)?;
    }
    Ok(cached)
}
pub fn download(
    s: &Settings,
    args: Vec<String>,
    destination: &Path,
    notice: &Sender<String>,
) -> Result<()> {
    crate::downloads::run(s, args, destination, notice)
}
/// Resolve existing ancestors so junction aliases cannot combine two game builds.
fn resolved_destination(path: &Path) -> Result<PathBuf> {
    ensure!(
        path.is_absolute(),
        "Choose an absolute installation folder."
    );
    ensure!(
        !path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Choose a folder without parent-directory shortcuts."
    );
    let mut ancestor = path;
    let mut tail = Vec::new();
    while !ancestor.exists() {
        tail.push(
            ancestor
                .file_name()
                .context("Choose a valid installation folder.")?
                .to_owned(),
        );
        ancestor = ancestor
            .parent()
            .context("Installation drive is unavailable.")?;
    }
    let mut resolved = fs::canonicalize(ancestor).context("Installation drive is unavailable.")?;
    for part in tail.into_iter().rev() {
        resolved.push(part);
    }
    #[cfg(windows)]
    {
        resolved = PathBuf::from(resolved.to_string_lossy().to_lowercase());
    }
    Ok(resolved)
}
pub fn check_install_location(s: &Settings, build: Build, destination: &Path) -> Result<()> {
    let target = resolved_destination(destination)?;
    for other in Build::ALL.into_iter().filter(|b| *b != build) {
        let other_path = resolved_destination(&s.folder(other))?;
        ensure!(
            !target.starts_with(&other_path) && !other_path.starts_with(&target),
            "This folder overlaps {}. Choose a separate folder for {}.",
            other.title(),
            build.title()
        );
    }
    let receipt_path = destination.join("commons-install.json");
    let receipt: Option<serde_json::Value> = if receipt_path.exists() {
        Some(load(&receipt_path)?)
    } else {
        None
    };
    if let Some(receipt) = receipt {
        ensure!(
            receipt["build"].as_str() == Some(build.key()),
            "Another game build is already installed here. Choose a separate folder."
        );
    }
    ensure!(
        !destination.is_file(),
        "The installation location must be a folder."
    );
    Ok(())
}
pub fn install_build(s: &Settings, b: Build, notice: &Sender<String>) -> Result<PathBuf> {
    ensure!(
        !running("Pavlov-Win64-Shipping.exe")
            && !running("Pavlov-Community-Probe-b1c818da.exe")
            && !running("Pavlov-Community-Selection-0b634c3f.exe")
            && !running("Pavlov-Community-Progress-f4334402.exe")
            && !running("Pavlov-Community-Ready-5583cf6d.exe"),
        "Close Pavlov before installing or repairing a build."
    );
    let destination = s.folder(b);
    check_install_location(s, b, &destination)?;
    if s.use_steam_client_downloads {
        crate::steam_client_downloads::install(b, &destination, notice)?;
        return Ok(destination);
    }
    download(
        s,
        vec![
            "-app".into(),
            "555160".into(),
            "-depot".into(),
            "555161".into(),
            "-manifest".into(),
            b.manifest().into(),
            "-qr".into(),
            "-loginid".into(),
            "554423".into(),
        ],
        &destination,
        notice,
    )?;
    let _ = notice.send("Finishing your installation…".into());
    validate_build(&destination, b)?;
    save(
        &destination.join("commons-install.json"),
        &json!({"build":b.key(),"manifest":b.manifest(),"installed":chrono::Utc::now().to_rfc3339()}),
    )?;
    Ok(destination)
}
pub fn running(name: &str) -> bool {
    #[cfg(windows)]
    {
        return hidden(Command::new("tasklist").args([
            "/FI",
            &format!("IMAGENAME eq {name}"),
            "/FO",
            "CSV",
            "/NH",
        ]))
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains(&name.to_lowercase())
        })
        .unwrap_or(false);
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        false
    }
}
pub fn configure_master(path: &Path, value: Option<&str>, backup: &Path) -> Result<()> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = text
        .lines()
        .map(|s| s.trim_start_matches('\u{feff}').to_string())
        .collect();
    let mut section = false;
    let mut entry = None;
    let mut end = None;
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t.starts_with('[') {
            if section {
                end = Some(i)
            }
            section = t.eq_ignore_ascii_case("[/Script/Pavlov.PavlovGameInstance]");
            if section {
                end = Some(lines.len())
            }
        }
        if section && t.to_lowercase().starts_with("masterserverurl=") {
            ensure!(
                entry.is_none(),
                "There are duplicate game connection settings. Choose a clean game profile."
            );
            entry = Some(i);
        }
    }
    if let Some(value) = value {
        url(value)?;
        if !backup.is_file() {
            save(backup, &json!({"previous":entry.map(|i|lines[i].clone())}))?;
        }
        let setting = format!("MasterServerUrl=\"{value}\"");
        if let Some(i) = entry {
            lines[i] = setting
        } else if let Some(i) = end {
            lines.insert(i, setting)
        } else {
            lines.push("[/Script/Pavlov.PavlovGameInstance]".into());
            lines.push(setting)
        }
    } else if let Some(i) = entry {
        let v: Value = load(backup).unwrap_or(json!({"previous":null}));
        if let Some(old) = v["previous"].as_str() {
            lines[i] = old.into()
        } else {
            lines.remove(i);
        }
    } else {
        return Ok(());
    }
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, lines.join("\r\n") + "\r\n")?;
    Ok(())
}
pub fn launch(
    s: &Settings,
    b: Build,
    maps: &[MapItem],
    selected: &std::collections::BTreeMap<String, String>,
    notice: &Sender<String>,
) -> Result<()> {
    ensure!(
        !running("Pavlov-Win64-Shipping.exe")
            && !running("Pavlov-Community-Probe-b1c818da.exe")
            && !running("Pavlov-Community-Selection-0b634c3f.exe")
            && !running("Pavlov-Community-Progress-f4334402.exe")
            && !running("Pavlov-Community-Ready-5583cf6d.exe"),
        "Pavlov is already running. Return to the game to play."
    );
    ensure!(
        running("steam.exe"),
        "Open Steam and sign into the account that owns Pavlov, then choose Play again."
    );
    let folder = s.folder(b);
    validate_build(&folder, b)?;
    crate::native_lobbies::prepare_account(&s.directory, b)?;
    let requested_master = s.master(b);
    let master = if requested_master.starts_with("https://") {
        crate::bridge::ensure_running(requested_master, b)?
    } else {
        requested_master
    };
    url(master)?;
    let client = http()?;
    let health=if b==Build::Update28{client.post(format!("{}/servers/v1/list",master.trim_end_matches('/'))).json(&json!({})).send()}else{client.get(format!("{}/v1/servers",master.trim_end_matches('/'))).send()}.context("Your community is unavailable. Start its directory or choose another community in Settings.")?;
    ensure!(
        health.status().is_success(),
        "Your community is unavailable. Try again shortly."
    );
    crate::workshop::activate(s, b, maps, selected, notice)?;
    ensure!(
        !running("Pavlov-Win64-Shipping.exe")
            && !running("Pavlov-Community-Probe-b1c818da.exe")
            && !running("Pavlov-Community-Selection-0b634c3f.exe")
            && !running("Pavlov-Community-Progress-f4334402.exe")
            && !running("Pavlov-Community-Ready-5583cf6d.exe"),
        "Pavlov was opened while maps were being prepared. Close it, then choose Play again."
    );
    let config = data_root()
        .parent()
        .unwrap()
        .join("Pavlov/Saved/Config/WindowsNoEditor/Game.ini");
    configure_master(
        &config,
        Some(master),
        &root().join("game-connection-backup.json"),
    )?;
    let mut exe = bin(&folder).join("Pavlov-Win64-Shipping.exe");
    if b == Build::Update28 {
        crate::lobby_ui::prepare(&folder)?;
        // Match the already tested, separate community routing copy. Original stays intact.
        ensure!(
            master == "http://127.0.0.1:3107",
            "The community connection could not be prepared. Check your community address and try again."
        );
        let target = bin(&folder).join("Pavlov-Community-Ready-5583cf6d.exe");
        if !target.is_file() {
            let mut bytes = fs::read(&exe)?;
            let before: Vec<u8> = "https://pavlov-ms.vankrupt.com"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            let after: Vec<u8> = format!("{:/<width$}", master, width = before.len() / 2)
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            ensure!(
                before.len() == after.len(),
                "Community configuration does not fit this build"
            );
            let positions: Vec<usize> = bytes
                .windows(before.len())
                .enumerate()
                .filter(|(_, w)| *w == before)
                .map(|(i, _)| i)
                .collect();
            ensure!(
                positions.len() == 2,
                "This Update 28 installation needs repair."
            );
            for i in positions {
                bytes[i..i + after.len()].copy_from_slice(&after)
            }
            ensure!(
                format!("{:x}", Sha256::digest(&bytes))
                    == "b1c818da207332bfb9e7b6f2d75a33687d95af485f563e198ca086d1b1fa7392",
                "Community routing verification failed"
            );
            bytes = crate::selection_patch::add_label(bytes)?;
            ensure!(
                format!("{:x}", Sha256::digest(&bytes))
                    == "0b634c3f82d23af11c86b02340bdb6d6baeb2e2bd40a3bf064122ac486b1f47e",
                "Game selection metadata verification failed"
            );
            bytes = crate::progress_patch::add_progress(bytes)?;
            ensure!(format!("{:x}", Sha256::digest(&bytes)) == "f43344020fef985154c0ac2d44bb42aaf80d9a0667c7a3fccb75fe5470f1f0ba", "In-game progress verification failed");
            bytes = crate::mount_patch::add_mount(bytes)?;
            ensure!(format!("{:x}", Sha256::digest(&bytes)) == "5583cf6d080ba333594495cfb68794012a59fcfcbe645cba6c22a76a63d5b306", "Native map preparation verification failed");
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)?
                .write_all(&bytes)?;
        }
        ensure!(
            sha256(&target)? == "5583cf6d080ba333594495cfb68794012a59fcfcbe645cba6c22a76a63d5b306",
            "Community game files need repair"
        );
        exe = target;
    }
    if b == Build::Update22 {
        const EXPECTED: &str = "2f113efe5b7a8e2f362f6009e566ee1409384ec97d73890ded4999d721647227";
        let target = bin(&folder).join("Pavlov-Community-U22Progress-2f113efe.exe");
        if !target.is_file() {
            let bytes = crate::progress22_patch::prepare(fs::read(&exe)?)?;
            ensure!(format!("{:x}",Sha256::digest(&bytes)) == EXPECTED,"Update 22 progress verification failed");
            fs::OpenOptions::new().write(true).create_new(true).open(&target)?.write_all(&bytes)?;
        }
        ensure!(sha256(&target)? == EXPECTED,"Update 22 community files need repair");
        exe = target;
    }
    crate::tasks::check()?;
    open::that("steam://rungameid/250820")?;
    // Private, bounded client logs make a failed map travel diagnosable without
    // exposing debugging controls in the launcher UI.
    let log_dir = root().join("ClientLogs");
    fs::create_dir_all(&log_dir)?;
    let client_log = log_dir.join(format!("{}.log", b.key()));
    if client_log.is_file() {
        let previous = log_dir.join(format!("{}.previous.log", b.key()));
        if previous.exists() { fs::remove_file(&previous)?; }
        fs::rename(&client_log, &previous)?;
    }
    Command::new(exe)
        .arg(format!("-abslog={}", client_log.display()))
        .arg("-LogCmds=LogNet Log,LogLoad Log")
        .current_dir(bin(&folder))
        .env("SteamAppId", "555160")
        .env("SteamGameId", "555160")
        .env("SteamOverlayGameId", "555160")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}
pub fn servers(s: &Settings) -> Result<Vec<Server>> {
    url(&s.directory)?;
    let v: Value = http()?
        .get(format!("{}/api/servers", s.directory.trim_end_matches('/')))
        .send()?
        .error_for_status()?
        .json()?;
    let rows = v
        .as_array()
        .or_else(|| v["servers"].as_array())
        .context("Community returned an unreadable server list")?;
    let now = chrono::Utc::now().timestamp_millis();
    Ok(rows
        .iter()
        .map(|r| {
            let report = r["lastReport"].as_i64();
            let fresh = report.is_some_and(|t| {
                now >= t && now - t < r["heartbeatTtlMs"].as_i64().unwrap_or(90000)
            });
            Server {
                id: r["id"].as_str().unwrap_or("").into(),
                region: r["region"].as_str().unwrap_or("Unknown").into(),
                rotation: r["rotation"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|m| {
                        Some(ServerMap {
                            id: m["id"].as_str()?.into(),
                            title: m["title"].as_str()?.into(),
                            mode: m["mode"].as_str().unwrap_or("Unknown").into(),
                            content_id: m["contentId"].as_str().map(String::from),
                        })
                    })
                    .collect(),
                owner_steam_name: r["ownerSteam"]["displayName"].as_str().map(String::from),
                owner_steam_id: r["ownerSteam"]["steamId"]
                    .as_str()
                    .filter(|id| id.len() == 17 && id.bytes().all(|c| c.is_ascii_digit()))
                    .map(String::from),
                connection_mode: r["connectionMode"].as_str().unwrap_or("direct").into(),
                reachability: r["reachability"]["status"]
                    .as_str()
                    .unwrap_or("unverified")
                    .into(),
                join_status: r["join"]["status"].as_str().unwrap_or("unverified").into(),
                name: r["name"].as_str().unwrap_or("Community server").into(),
                build: r["requiredBuild"]
                    .as_str()
                    .unwrap_or("Unknown build")
                    .into(),
                address: r["address"].as_str().unwrap_or("").into(),
                players: if fresh {
                    r["telemetry"]["players"].as_u64()
                } else {
                    None
                },
                capacity: r["capacity"].as_u64(),
                online: fresh && r["gameStatus"] == "online",
                reporting: fresh,
                last_report: report,
                current_map: r["telemetry"]["currentMap"].as_str().map(String::from),
                heartbeat_ttl_ms: r["heartbeatTtlMs"].as_u64().unwrap_or(90000),
                configured_server_version: r["configuredVersion"]["label"]
                    .as_str()
                    .map(String::from),
                server_version: r["serverBuild"]
                    .as_str()
                    .or_else(|| r["telemetry"]["build"].as_str())
                    .map(String::from),
                join_instructions: r["join"]["instructions"]
                    .as_str()
                    .filter(|_| r["join"]["status"] == "live-tested")
                    .map(String::from),
            }
        })
        .collect())
}
#[cfg(feature = "developer-tools")]
pub fn smoke_test() -> Result<()> {
    ensure!(
        Build::ALL.len() == 2 && Build::ALL[0] == Build::Update28,
        "Recommended catalog invalid"
    );
    for b in Build::ALL {
        ensure!(
            b.manifest().parse::<u64>().is_ok() && b.server_manifest().parse::<u64>().is_ok(),
            "Build manifest invalid"
        );
    }
    Ok(())
}
#[cfg(feature = "developer-tools")]
pub fn check_live(output: &Path) -> Result<()> {
    let s = settings();
    let mut report =
        json!({"buildCatalog":"passed","gameLaunchAttempted":false,"gameDownloadsAttempted":false});
    smoke_test()?;
    for b in Build::ALL {
        report[b.key()] = match validate_build(&s.folder(b), b) {
            Ok(()) => json!({"installation":"verified"}),
            Err(e) => json!({"installation":"unavailable","reason":e.to_string()}),
        };
    }
    for page in [1, 2] {
        report[format!("workshopPage{page}")] = match crate::workshop::search("", page) {
            Ok(p) => {
                let preview = p.items.iter().find_map(|m| m.preview_url.as_ref()).map(|url| match crate::workshop::preview(url) {
                    Ok(image) => json!({"status":"loaded", "width":image.size[0], "height":image.size[1]}),
                    Err(e) => json!({"error":e.to_string()}),
                });
                json!({"items":p.items.len(),"first":p.items.first().map(|m|&m.id),"totalPages":p.total_pages,"totalMaps":p.total_count,"withMetadata":p.items.iter().filter(|m|m.updated_at.is_some()).count(),"preview":preview})
            }
            Err(e) => json!({"error":e.to_string()}),
        };
    }
    report["serverDirectory"] = match servers(&s) {
        Ok(v) => {
            json!({"listings":v.len(),"reportedPopulation22":population(&v,Build::Update22),"reportedPopulation28":population(&v,Build::Update28)})
        }
        Err(e) => json!({"error":e.to_string()}),
    };
    let maps = crate::workshop::library();
    if let Some(m) = maps.first() {
        report["mapHistory"] = match crate::workshop::versions(&s, m, false) {
            Ok(v) => {
                json!({"item":v.id,"versions":v.versions.len(),"suggested22":v.suggested(Build::Update22).map(|i|v.versions[i].date())})
            }
            Err(e) => json!({"error":e.to_string()}),
        };
    }
    if let Some(p) = std::env::var_os("PAVLOV_TEST_PAK") {
        report["pakStartupLevel"] = match crate::hosting::map_asset(Path::new(&p)) {
            Ok(v) => json!({"asset":v}),
            Err(e) => json!({"error":e.to_string()}),
        };
    }
    save(output, &report)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_locations_survive_restart_and_reject_overlap() {
        let temp =
            std::env::temp_dir().join(format!("commons-install-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&temp).unwrap();
        let mut settings = Settings {
            library: temp.join("library"),
            ..Default::default()
        };
        let first = settings.folder(Build::Update22);
        let second = temp
            .join("another-drive-library/Builds/update28")
            .join(Build::Update28.manifest());
        settings
            .folders
            .insert(Build::Update22.key().into(), first.clone());
        settings
            .folders
            .insert(Build::Update28.key().into(), second.clone());
        assert!(check_install_location(&settings, Build::Update28, &second).is_ok());
        assert!(check_install_location(&settings, Build::Update28, &first).is_err());
        assert!(check_install_location(&settings, Build::Update28, &first.join("nested")).is_err());
        assert!(
            check_install_location(&settings, Build::Update28, first.parent().unwrap()).is_err()
        );
        let config = temp.join("settings.json");
        save(&config, &settings).unwrap();
        let restored: Settings = load(&config).unwrap();
        assert_eq!(restored.folder(Build::Update22), first);
        assert_eq!(restored.folder(Build::Update28), second);
        assert!(!installed(&restored, Build::Update28)); // A saved destination is not a completed install.
        fs::create_dir_all(&second).unwrap();
        save(
            &second.join("commons-install.json"),
            &json!({"build":"update22"}),
        )
        .unwrap();
        assert!(check_install_location(&restored, Build::Update28, &second).is_err());
        fs::remove_dir_all(temp).unwrap();
    }
    #[test]
    fn master_configuration_keeps_other_settings_and_quotes_urls() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&root).unwrap();
        let p = root.join("Game.ini");
        let backup = root.join("backup.json");
        fs::write(&p,"[/Script/Pavlov.PavlovGameInstance]\nMasterServerUrl=\"https://example.com\"\n[Other]\nKept=true\n").unwrap();
        configure_master(&p, Some("http://127.0.0.1:3111"), &backup).unwrap();
        let s = fs::read_to_string(&p).unwrap();
        assert!(s.contains("MasterServerUrl=\"http://127.0.0.1:3111\""));
        assert!(s.contains("Kept=true"));
        configure_master(&p, None, &backup).unwrap();
        assert!(
            fs::read_to_string(&p)
                .unwrap()
                .contains("https://example.com")
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn network_configuration_rejects_credentials_and_cleartext_remote() {
        assert!(url("http://example.com").is_err());
        assert!(url("https://user:secret@example.com").is_err());
        assert!(url("http://127.0.0.1:3111").is_ok());
    }
    #[test]
    fn recoverable_settings_keep_the_last_valid_save() {
        let dir = std::env::temp_dir().join(format!("commons-settings-{}", uuid::Uuid::new_v4()));
        let p = dir.join("settings.json");
        save_recoverable(&p, &json!({"build":"22"})).unwrap();
        save_recoverable(&p, &json!({"build":"28"})).unwrap();
        fs::write(&p, b"interrupted json {").unwrap();
        let recovered: Value = load_recoverable(&p).unwrap();
        assert_eq!(recovered["build"], "22");
        assert_eq!(load::<Value>(&p).unwrap(), recovered);
        fs::remove_dir_all(dir).unwrap();
    }
}
