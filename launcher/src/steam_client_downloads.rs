//! Download pinned client builds through the user's running Steam client.
//! Steam owns the transfer. We never read its credentials or terminate Steam.
use crate::{backend as api, model::Build, tasks};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
struct Pending {
    build: Build,
    offset: u64,
    seen: bool,
    completed: bool,
}
#[derive(Deserialize)]
struct Inventory {
    #[serde(rename = "manifestId")]
    manifest: String,
    files: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    path: String,
    bytes: u64,
    sha1: String,
}

pub fn command_arguments(build: Build) -> Vec<String> {
    vec![
        "+download_depot".into(),
        "555160".into(),
        "555161".into(),
        build.manifest().into(),
    ]
}
fn inventory(build: Build) -> Result<Inventory> {
    let value: Inventory = serde_json::from_str(match build {
        Build::Update22 => include_str!("../../config/update22-client-manifest.json"),
        Build::Update28 => include_str!("../../config/update28-client-manifest.json"),
    })?;
    ensure!(
        value.manifest == build.manifest() && !value.files.is_empty(),
        "Invalid supported-build inventory"
    );
    Ok(value)
}
fn steam_root() -> Result<PathBuf> {
    #[cfg(windows)]
    if let Ok(output) = api::hidden(Command::new("reg.exe").args([
        "query",
        r"HKCU\Software\Valve\Steam",
        "/v",
        "SteamPath",
    ]))
    .output()
    {
        if output.status.success() {
            if let Some(path) = String::from_utf8_lossy(&output.stdout)
                .lines()
                .find_map(|line| {
                    line.split_once("REG_SZ")
                        .map(|(_, value)| PathBuf::from(value.trim()))
                })
            {
                if path.join("steam.exe").is_file() {
                    return Ok(path);
                }
            }
        }
    }
    crate::workshop::steam_libraries()
        .into_iter()
        .find(|p| p.join("steam.exe").is_file())
        .context("Steam was not found. Install and sign in to the Steam desktop app first.")
}
fn length(path: &Path) -> u64 {
    path.metadata().map(|m| m.len()).unwrap_or(0)
}

// Read only newly appended console data, bounded per poll. Never persist raw logs.
fn poll(log: &Path, pending: &mut Pending) -> Result<bool> {
    let Ok(mut file) = fs::File::open(log) else {
        return Ok(false);
    };
    let size = file.metadata()?.len();
    if size < pending.offset {
        pending.offset = 0;
    }
    file.seek(SeekFrom::Start(pending.offset))?;
    let mut raw = Vec::new();
    file.take(256 * 1024).read_to_end(&mut raw)?;
    let Some(end) = raw.iter().rposition(|b| *b == b'\n') else {
        if raw.len() >= 256 * 1024 {
            pending.offset += raw.len() as u64;
        }
        return Ok(false);
    };
    pending.offset += (end + 1) as u64;
    let text = String::from_utf8_lossy(&raw[..=end]);
    let mut failed = false;
    for line in text.lines() {
        let line = line.trim();
        if line.contains("ExecCommandLine:")
            && line.contains("+download_depot 555160 555161 ")
            && line
                .split(|c: char| !c.is_ascii_digit())
                .any(|v| v == pending.build.manifest())
        {
            pending.seen = true;
        }
        if pending.seen {
            let normalized = line.replace('\\', "/").to_ascii_lowercase();
            if normalized.contains("depot download complete")
                && normalized.contains("/app_555160/depot_555161\"")
                && normalized.contains(&format!("(manifest {})", pending.build.manifest()))
            {
                pending.completed = true;
            }
            if normalized.contains("depot download failed") && normalized.contains("555161") {
                failed = true;
            }
        }
    }
    Ok(failed)
}

pub fn install(build: Build, destination: &Path, notice: &Sender<String>) -> Result<()> {
    tasks::check()?;
    #[cfg(windows)]
    let _lock = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::create_dir_all(api::root())?;
        fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(api::root().join("steam-client-download.lock"))
            .context(
                "Another Commons window is monitoring a Steam download. Resume it there first.",
            )?
    };
    let steam = steam_root()?;
    let log = steam.join("logs/console_log.txt");
    let state_path = api::root().join("steam-client-download.json");
    let was_running = api::running("steam.exe");
    let previous: Option<Pending> = api::load(&state_path).ok();
    let mut pending = if let Some(mut previous) = previous {
        if poll(&log, &mut previous)? {
            let _ = fs::remove_file(&state_path);
            bail!("Steam reported a depot download failure. Check the Steam console, then retry.");
        }
        ensure!(
            previous.build == build,
            "Steam has an unfinished {} download. Resume that installation before starting {} because Steam uses a shared depot folder.",
            previous.build.title(),
            build.title()
        );
        previous
    } else {
        Pending {
            build,
            offset: length(&log),
            seen: false,
            completed: false,
        }
    };
    if !pending.completed && (!state_path.is_file() || !was_running) {
        pending.offset = length(&log);
        pending.seen = false;
        api::save(&state_path, &pending)?;
        // Fixed app/depot and an allowlisted manifest only. No shell, UI typing,
        // password, token extraction, game launch, or Steam process ownership.
        if let Err(error) =
            api::hidden(Command::new(steam.join("steam.exe")).args(command_arguments(build)))
                .spawn()
        {
            let _ = fs::remove_file(&state_path);
            return Err(error).context("Could not send the download request to Steam");
        }
    }
    let started = Instant::now();
    let mut last_steam_check = started;
    while !pending.completed {
        if tasks::cancelled() {
            api::save(&state_path, &pending)?;
            bail!(
                "Stopped waiting. Steam continues the download independently. Choose Install or Retry to resume monitoring it."
            );
        }
        if poll(&log, &mut pending)? {
            let _ = fs::remove_file(&state_path);
            bail!(
                "Steam could not download the selected build. Open Steam's console for the error, then retry. Your existing installations are safe."
            );
        }
        api::save(&state_path, &pending)?;
        if pending.completed {
            break;
        }
        if pending.seen && last_steam_check.elapsed() >= Duration::from_secs(3) {
            last_steam_check = Instant::now();
            ensure!(
                api::running("steam.exe"),
                "Steam closed before the download finished. Choose Retry to reopen Steam and request the same build again. Its cached files are kept."
            );
        }
        let elapsed = started.elapsed().as_secs();
        let phase = if pending.seen {
            "Downloading through your signed-in Steam app"
        } else {
            "Waiting for Steam to accept the download; finish Steam sign-in if requested"
        };
        let _ = notice.send(format!(
            "Steam: {} · {phase} · {}m {:02}s. Stop waiting leaves Steam downloading.",
            build.title(),
            elapsed / 60,
            elapsed % 60
        ));
        if !pending.seen && elapsed >= 90 {
            bail!(
                "Steam has not acknowledged the command. Open Steam and finish any startup/sign-in prompt, then choose Retry. Commons has kept the request and will not start a second download. If Steam discarded the request, exit Steam normally and retry to send it again."
            );
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    tasks::check()?;
    let source = crate::workshop::steam_libraries().into_iter().chain([steam.clone()])
        .map(|base|base.join("steamapps/content/app_555160/depot_555161"))
        .find(|path| api::sha256(&api::bin(path).join("Pavlov-Win64-Shipping.exe")).ok().as_deref() == Some(build.exe_hash()))
        .context("Steam reported completion, but the requested original executable was not found in its depot cache. Check the Steam console or use DepotDownloader.")?;
    let files = inventory(build)?;
    let _ = notice.send("Verifying and copying the exact Steam build into your library…".into());
    stage_and_commit(
        &source,
        destination,
        &files.files,
        &|| tasks::check(),
        &|done, total| {
            let _ = notice.send(format!(
                "Verifying and copying {} · {:.1}%",
                build.title(),
                done as f64 / total.max(1) as f64 * 100.
            ));
        },
        &|stage| {
            ensure!(
                ![
                    "Pavlov-Win64-Shipping.exe",
                    "Pavlov-Community-Probe-b1c818da.exe",
                    "Pavlov-Community-Selection-0b634c3f.exe",
                    "Pavlov-Community-Progress-f4334402.exe",
                    "Pavlov-Community-Ready-5583cf6d.exe"
                ]
                .iter()
                .any(|name| api::running(name)),
                "Close Pavlov before finishing the installation. Steam's downloaded files are kept; Retry afterward."
            );
            api::validate_build(stage, build)?;
            api::save(
                &stage.join("commons-install.json"),
                &serde_json::json!({"build":build.key(),"manifest":build.manifest(),"source":"Steam client; full pinned file verification"}),
            )
        },
    )?;
    let _ = fs::remove_file(state_path);
    Ok(())
}

fn relative(value: &str) -> Result<PathBuf> {
    let value = value.replace('\\', "/");
    ensure!(
        !value.is_empty()
            && !value.contains(':')
            && !value.starts_with('/')
            && value
                .split('/')
                .all(|p| !p.is_empty() && p != "." && p != ".."),
        "Unsafe build inventory path"
    );
    Ok(PathBuf::from(value))
}
fn stage_and_commit(
    source: &Path,
    destination: &Path,
    entries: &[Entry],
    check: &impl Fn() -> Result<()>,
    progress: &impl Fn(u64, u64),
    validate: &impl Fn(&Path) -> Result<()>,
) -> Result<()> {
    let source = fs::canonicalize(source)
        .context("Steam's completed depot folder was not found. Check the Steam console.")?;
    let parent = destination
        .parent()
        .context("Installation parent folder missing")?;
    fs::create_dir_all(parent)?;
    let target = if destination.exists() {
        fs::canonicalize(destination)?
    } else {
        fs::canonicalize(parent)?.join(
            destination
                .file_name()
                .context("Installation folder missing")?,
        )
    };
    let key = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
    let source_key = key(&source);
    let target_key = key(&target);
    ensure!(
        source_key != target_key
            && !target_key.starts_with(&(source_key.clone() + "/"))
            && !source_key.starts_with(&(target_key + "/")),
        "Choose a library folder outside Steam's shared depot cache"
    );
    let stage = parent.join(format!(".commons-steam-stage-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage)?;
    let result = (|| {
        let total = entries.iter().map(|e| e.bytes).sum();
        let mut copied = 0;
        let mut last_progress = Instant::now();
        let mut names = std::collections::BTreeSet::new();
        for item in entries {
            check()?;
            let rel = relative(&item.path)?;
            ensure!(
                names.insert(item.path.to_ascii_lowercase()),
                "Duplicate build inventory path"
            );
            let original = source.join(&rel);
            let resolved = fs::canonicalize(&original)
                .context("Steam has not supplied every required file")?;
            ensure!(
                resolved.starts_with(&source),
                "Steam file points outside the depot"
            );
            let target = stage.join(rel);
            fs::create_dir_all(target.parent().unwrap())?;
            let mut incoming = fs::File::open(resolved)?;
            let mut outgoing = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&target)?;
            let mut remaining = item.bytes;
            let mut hash = Sha1::new();
            let mut buffer = [0u8; 1024 * 1024];
            while remaining > 0 {
                check()?;
                let n = incoming.read(&mut buffer[..remaining.min(1024 * 1024) as usize])?;
                ensure!(
                    n > 0,
                    "Steam supplied an incomplete build file. Retry after its download finishes."
                );
                hash.update(&buffer[..n]);
                outgoing.write_all(&buffer[..n])?;
                remaining -= n as u64;
                copied += n as u64;
                if last_progress.elapsed() >= Duration::from_millis(250) {
                    progress(copied, total);
                    last_progress = Instant::now();
                }
            }
            ensure!(
                format!("{:x}", hash.finalize()) == item.sha1,
                "Steam's cached files do not match the selected version. Existing installations were kept. Retry the exact build through Steam or use DepotDownloader."
            );
            progress(copied, total);
        }
        validate(&stage)?;
        check()?;
        let backup = parent.join(format!(".commons-steam-backup-{}", uuid::Uuid::new_v4()));
        let had_previous = destination.exists();
        if had_previous {
            fs::rename(destination, &backup)
                .context("Close Pavlov before replacing its installation")?;
        }
        if let Err(error) = fs::rename(&stage, destination) {
            if had_previous {
                fs::rename(&backup, destination).context(
                    "Could not restore the previous installation; it remains in its backup folder",
                )?;
            }
            return Err(error.into());
        }
        Ok(())
    })();
    // This UUID directory was created by this call, beside the chosen target.
    // Never delete Steam's shared source folder or a previous installation.
    if stage.is_dir() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("commons-steam-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        root
    }
    fn state() -> Pending {
        Pending {
            build: Build::Update22,
            offset: 0,
            seen: false,
            completed: false,
        }
    }
    fn append(path: &Path, line: &str) {
        writeln!(
            fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(path)
                .unwrap(),
            "{line}"
        )
        .unwrap();
    }
    fn request() -> &'static str {
        r#"[2026-12-11 12:00:00] ExecCommandLine: "steam.exe +download_depot 555160 555161 5248439082244650066""#
    }
    fn complete(manifest: &str) -> String {
        format!(
            r#"Depot download complete : "C:\Steam\steamapps\content\app_555160\depot_555161" (manifest {manifest})"#
        )
    }
    #[test]
    fn command_contains_only_fixed_ids_and_the_supported_client_manifest() {
        for build in Build::ALL {
            assert_eq!(
                command_arguments(build),
                vec!["+download_depot", "555160", "555161", build.manifest()]
            );
            assert!(inventory(build).unwrap().files.len() > 100);
        }
    }
    #[test]
    fn only_new_completion_for_the_requested_manifest_is_accepted() {
        let root = fixture();
        let log = root.join("console.log");
        append(&log, &complete(Build::Update22.manifest()));
        let mut pending = state();
        pending.offset = length(&log);
        append(&log, request());
        append(&log, &complete(Build::Update28.manifest()));
        assert!(!poll(&log, &mut pending).unwrap());
        assert!(pending.seen);
        assert!(!pending.completed);
        let serialized = serde_json::to_string(&pending).unwrap();
        assert!(!serialized.contains("ExecCommandLine"));
        let mut pending: Pending = serde_json::from_str(&serialized).unwrap();
        let completion = complete(Build::Update22.manifest());
        let split = completion.len() / 2;
        fs::OpenOptions::new()
            .append(true)
            .open(&log)
            .unwrap()
            .write_all(completion[..split].as_bytes())
            .unwrap();
        poll(&log, &mut pending).unwrap();
        assert!(!pending.completed);
        append(&log, &completion[split..]);
        poll(&log, &mut pending).unwrap();
        assert!(pending.completed);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn log_rotation_and_unrelated_failures_do_not_install_another_build() {
        let root = fixture();
        let log = root.join("console.log");
        let mut pending = state();
        pending.offset = 10000;
        append(&log, request());
        append(&log, "Depot download failed : 999, Missing license");
        append(&log, &complete(Build::Update28.manifest()));
        assert!(!poll(&log, &mut pending).unwrap());
        assert!(!pending.completed);
        append(&log, "Depot download failed : 555161, Missing license");
        assert!(poll(&log, &mut pending).unwrap());
        fs::remove_dir_all(root).unwrap();
    }
    fn entry() -> Entry {
        Entry {
            path: "Pavlov/data.bin".into(),
            bytes: 5,
            sha1: format!("{:x}", Sha1::digest(b"hello")),
        }
    }
    #[test]
    fn staging_uses_exact_lengths_hashes_and_keeps_shared_cache_and_previous_install() {
        let root = fixture();
        let source = root.join("shared");
        let target = root.join("library/build");
        fs::create_dir_all(source.join("Pavlov")).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(source.join("Pavlov/data.bin"), b"helloSTALE-TRAILER").unwrap();
        fs::write(source.join("extra-old-build.pak"), b"old").unwrap();
        fs::write(target.join("user-file"), b"preserved").unwrap();
        stage_and_commit(
            &source,
            &target,
            &[entry()],
            &|| Ok(()),
            &|_, _| {},
            &|_| Ok(()),
        )
        .unwrap();
        assert_eq!(fs::read(target.join("Pavlov/data.bin")).unwrap(), b"hello");
        assert!(!target.join("extra-old-build.pak").exists());
        assert_eq!(
            fs::read(source.join("Pavlov/data.bin")).unwrap(),
            b"helloSTALE-TRAILER"
        );
        let backup = fs::read_dir(root.join("library"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".commons-steam-backup-")
            })
            .unwrap();
        assert_eq!(fs::read(backup.join("user-file")).unwrap(), b"preserved");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn cancellation_or_changed_content_cannot_replace_a_working_install() {
        let root = fixture();
        let source = root.join("shared");
        let target = root.join("library/build");
        fs::create_dir_all(source.join("Pavlov")).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(source.join("Pavlov/data.bin"), b"wrong").unwrap();
        fs::write(target.join("keep"), b"working").unwrap();
        assert!(
            stage_and_commit(
                &source,
                &target,
                &[entry()],
                &|| Ok(()),
                &|_, _| {},
                &|_| Ok(())
            )
            .is_err()
        );
        fs::write(source.join("Pavlov/data.bin"), b"hello").unwrap();
        assert!(
            stage_and_commit(
                &source,
                &target,
                &[entry()],
                &|| bail!("cancelled"),
                &|_, _| {},
                &|_| Ok(())
            )
            .is_err()
        );
        assert_eq!(fs::read(target.join("keep")).unwrap(), b"working");
        assert_eq!(fs::read_dir(root.join("library")).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn inventory_paths_cannot_escape_the_owned_staging_folder() {
        for path in [
            "../outside",
            "C:/outside",
            "/outside",
            "foo/../outside",
            "foo:bar",
            "foo//bar",
        ] {
            assert!(relative(path).is_err(), "{path}");
        }
    }
}
