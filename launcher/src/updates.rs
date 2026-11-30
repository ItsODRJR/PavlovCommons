//! Managed, versioned app installation. Games, credentials and libraries never move.
use crate::{backend as api, tasks};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::Sender,
    time::Duration,
};
const RELEASES: &str = "https://api.github.com/repos/ItsODRJR/PavlovCommons/releases/latest";
const PREFIX: &str = "https://github.com/ItsODRJR/PavlovCommons/releases/download/";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub digest: String,
    pub size: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub version: String,
    pub directory: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Install {
    pub app: String,
    pub schema: u8,
    pub current: Entry,
    pub previous: Option<Entry>,
}
pub fn default_root() -> PathBuf {
    crate::model::data_root().join("App")
}
fn safe_component(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 128
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
}
fn redirected(path: &Path) -> bool {
    if path.is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(m) = fs::symlink_metadata(path) {
            return m.file_attributes() & 0x400 != 0;
        }
    }
    false
}
fn plain_path(path: &Path) -> Result<()> {
    for part in path.ancestors() {
        ensure!(
            !redirected(part),
            "Choose an install location without redirected folders."
        );
    }
    Ok(())
}
fn valid_root(root: &Path) -> Result<()> {
    ensure!(
        root.is_absolute() && root.parent().is_some(),
        "Choose a full launcher install location."
    );
    plain_path(root)?;
    plain_path(&root.join("versions"))?;
    plain_path(&root.join("launcher.json"))?;
    if root.exists() && fs::read_dir(root)?.next().is_some() {
        ensure!(
            root.join("launcher.json").is_file(),
            "Choose an empty folder or an existing Commons launcher installation."
        );
        read_install(root)?;
    }
    Ok(())
}
pub fn read_install(root: &Path) -> Result<Install> {
    let p = root.join("launcher.json");
    plain_path(&p)?;
    ensure!(
        fs::metadata(&p)?.len() < 16384,
        "Invalid launcher installation."
    );
    let i: Install = api::load(&p)?;
    ensure!(
        i.app == "PavlovCommons" && i.schema == 1,
        "This folder belongs to another application."
    );
    for entry in std::iter::once(&i.current).chain(i.previous.iter()) {
        semver::Version::parse(&entry.version)?;
        ensure!(
            safe_component(&entry.directory),
            "Invalid app version folder."
        );
    }
    Ok(i)
}
pub fn current_exe(root: &Path) -> Result<PathBuf> {
    let i = read_install(root)?;
    let dir = root.join("versions").join(&i.current.directory);
    plain_path(&dir)?;
    let exe = dir.join("PavlovCommons.exe");
    plain_path(&exe)?;
    ensure!(
        exe.is_file(),
        "This launcher version is missing. Use Restore previous version or reinstall the launcher."
    );
    Ok(exe)
}
pub fn start(root: &Path) -> Result<()> {
    let exe = current_exe(root)?;
    api::hidden(std::process::Command::new(&exe).current_dir(exe.parent().unwrap())).spawn()?;
    Ok(())
}
fn commit(root: &Path, next: Entry) -> Result<()> {
    let old = read_install(root).ok();
    let previous = old
        .as_ref()
        .map(|i| i.current.clone())
        .filter(|e| e.directory != next.directory)
        .or_else(|| old.and_then(|i| i.previous));
    api::save(
        &root.join("launcher.json"),
        &Install {
            app: "PavlovCommons".into(),
            schema: 1,
            current: next,
            previous,
        },
    )
}
fn copy_tree(source: &Path, target: &Path, depth: u32) -> Result<()> {
    ensure!(
        depth < 24 && !redirected(source),
        "Unexpected redirected app files."
    );
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        tasks::check()?;
        let entry = entry?;
        let kind = entry.file_type()?;
        ensure!(
            !kind.is_symlink() && !redirected(&entry.path()),
            "Unexpected redirected app files."
        );
        if kind.is_dir() {
            copy_tree(&entry.path(), &target.join(entry.file_name()), depth + 1)?;
        } else {
            fs::copy(entry.path(), target.join(entry.file_name()))?;
        }
    }
    Ok(())
}
pub fn install_from(root: &Path, exe: &Path, shortcuts: bool) -> Result<()> {
    valid_root(root)?;
    tasks::check()?;
    let source = exe.parent().context("Launcher folder missing.")?;
    ensure!(
        source.join("Tools/DepotDownloader.exe").is_file()
            && source
                .join("WorkshopHistory/PavlovWorkshopHistory.exe")
                .is_file(),
        "Extract the entire launcher ZIP before installing it."
    );
    fs::create_dir_all(root.join("versions"))?;
    let name = format!("{}-{}", env!("CARGO_PKG_VERSION"), &api::sha256(exe)?[..12]);
    let destination = root.join("versions").join(&name);
    if !destination.exists() {
        let stage = root
            .join("versions")
            .join(format!(".stage-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&stage)?;
        let result = (|| -> Result<()> {
            fs::copy(exe, stage.join("PavlovCommons.exe"))?;
            for name in ["Tools", "WorkshopHistory", "Licenses"] {
                copy_tree(&source.join(name), &stage.join(name), 0)?;
            }
            tasks::check()?;
            fs::rename(&stage, &destination)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&stage);
            let _ = fs::remove_dir(root.join("versions"));
            let _ = fs::remove_dir(root);
        }
        result?;
    }
    plain_path(&destination)?;
    ensure!(
        api::sha256(&destination.join("PavlovCommons.exe"))? == api::sha256(exe)?,
        "Installed launcher files need repair."
    );
    let bootstrap = root.join("PavlovCommons.exe");
    plain_path(&bootstrap)?;
    if !bootstrap.exists() || api::sha256(&bootstrap)? != api::sha256(exe)? {
        let staged = root.join(format!(".bootstrap-{}", uuid::Uuid::new_v4()));
        fs::copy(exe, &staged)?;
        if let Err(error) = fs::rename(&staged, &bootstrap) {
            let _ = fs::remove_file(&staged);
            return Err(error).context("Close the launcher and try installing again.");
        }
    }
    commit(
        root,
        Entry {
            version: env!("CARGO_PKG_VERSION").into(),
            directory: name,
        },
    )?;
    if shortcuts {
        create_shortcuts(root)?;
    }
    Ok(())
}
pub fn install_current(root: &Path, notice: &Sender<String>) -> Result<()> {
    let _ = notice.send("Installing the launcher and shortcut…".into());
    install_from(root, &std::env::current_exe()?, true)
}
pub fn rollback(root: &Path) -> Result<()> {
    let mut i = read_install(root)?;
    let previous = i
        .previous
        .take()
        .context("There is no previous launcher version to restore.")?;
    ensure!(
        root.join("versions")
            .join(&previous.directory)
            .join("PavlovCommons.exe")
            .is_file(),
        "The previous launcher version is unavailable."
    );
    i.previous = Some(std::mem::replace(&mut i.current, previous));
    api::save(&root.join("launcher.json"), &i)
}
fn create_shortcuts(root: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        let mut paths = vec![
            dirs::data_dir()
                .context("Start menu location unavailable.")?
                .join("Microsoft/Windows/Start Menu/Programs/Pavlov Commons.lnk"),
        ];
        if let Some(desktop) = dirs::desktop_dir() {
            paths.push(desktop.join("Pavlov Commons.lnk"));
        }
        for path in paths {
            fs::create_dir_all(path.parent().unwrap())?;
            let status=api::hidden(std::process::Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command", "$w=New-Object -ComObject WScript.Shell;$s=$w.CreateShortcut($env:COMMONS_SHORTCUT);$s.TargetPath=$env:COMMONS_BOOTSTRAP;$s.Arguments='--launcher-start';$s.WorkingDirectory=$env:COMMONS_ROOT;$s.IconLocation=$env:COMMONS_ICON;$s.Save()"])
    .env("COMMONS_SHORTCUT",path).env("COMMONS_BOOTSTRAP",root.join("PavlovCommons.exe")).env("COMMONS_ROOT",root).env("COMMONS_ICON",current_exe(root)?)).status()?;
            ensure!(
                status.success(),
                "The app installed, but Windows could not create its shortcut. Open it from the install folder."
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = root;
    }
    Ok(())
}
pub fn parse_release(v: &Value, current: &str) -> Result<Option<Release>> {
    if v["draft"] == true || v["prerelease"] == true {
        return Ok(None);
    }
    let version = v["tag_name"]
        .as_str()
        .context("Release version missing.")?
        .trim_start_matches('v');
    let next = semver::Version::parse(version)?;
    if !next.pre.is_empty() || next <= semver::Version::parse(current)? {
        return Ok(None);
    }
    let assets = v["assets"]
        .as_array()
        .context("Release downloads missing.")?;
    let names = [
        format!("PavlovCommons-{version}-windows.zip"),
        format!("PavlovCommons-{version}-rust-windows.zip"),
    ];
    let asset = assets
        .iter()
        .find(|a| {
            a["name"]
                .as_str()
                .is_some_and(|s| names.iter().any(|n| n == s))
        })
        .context("This release has no supported Windows package.")?;
    let url = asset["browser_download_url"]
        .as_str()
        .context("Release download missing.")?;
    ensure!(
        url.starts_with(&format!("{PREFIX}v{version}/"))
            || url.starts_with(&format!("{PREFIX}{version}/")),
        "Release is not hosted in the official project."
    );
    let digest=asset["digest"].as_str().and_then(|v|v.strip_prefix("sha256:")).context("This release cannot be verified automatically. Download it from the project release page.")?;
    ensure!(
        digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid release verification data."
    );
    let size = asset["size"]
        .as_u64()
        .filter(|v| *v > 0 && *v <= 512 * 1024 * 1024)
        .context("Unexpected release size.")?;
    Ok(Some(Release {
        version: version.into(),
        url: url.into(),
        digest: digest.to_lowercase(),
        size,
    }))
}
pub fn check() -> Result<Option<Release>> {
    let reply = api::http()?
        .get(RELEASES)
        .header("Accept", "application/vnd.github+json")
        .send()?;
    if reply.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let mut body = Vec::new();
    reply
        .error_for_status()?
        .take(2_000_001)
        .read_to_end(&mut body)?;
    ensure!(body.len() <= 2_000_000, "Release data is too large.");
    parse_release(&serde_json::from_slice(&body)?, env!("CARGO_PKG_VERSION"))
}
fn download(release: &Release, file: &Path, notice: &Sender<String>) -> Result<()> {
    ensure!(
        release
            .url
            .starts_with(&format!("{PREFIX}v{}/", release.version))
            || release
                .url
                .starts_with(&format!("{PREFIX}{}/", release.version)),
        "Update must come from the official project."
    );
    plain_path(file)?;
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(60))
        .user_agent("PavlovCommons-updater")
        .build()?;
    let mut url = reqwest::Url::parse(&release.url)?;
    let mut offset = fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    if offset > release.size {
        fs::remove_file(file)?;
        offset = 0;
    }
    if offset == release.size {
        if api::sha256(file)? == release.digest {
            return Ok(());
        }
        fs::remove_file(file)?;
        offset = 0;
    }
    let mut reply = None;
    for _ in 0..6 {
        tasks::check()?;
        let mut request = client.get(url.clone());
        if offset > 0 {
            request = request.header("Range", format!("bytes={offset}-"));
        }
        let r = request.send()?;
        if r.status().is_redirection() {
            let location = r
                .headers()
                .get("location")
                .context("Update redirect missing.")?
                .to_str()?;
            url = url.join(location)?;
            ensure!(
                url.scheme() == "https"
                    && url.username().is_empty()
                    && url.password().is_none()
                    && matches!(
                        url.host_str(),
                        Some(
                            "github.com"
                                | "release-assets.githubusercontent.com"
                                | "objects.githubusercontent.com"
                        )
                    ),
                "Update redirected away from GitHub."
            );
            continue;
        }
        reply = Some(r.error_for_status()?);
        break;
    }
    let mut reply = reply.context("Too many update redirects.")?;
    if offset > 0 && reply.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        offset = 0;
    }
    if offset > 0 {
        ensure!(
            reply
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.starts_with(&format!("bytes {offset}-"))),
            "The resumed update returned an unexpected range."
        );
    }
    let mut output = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(offset > 0)
        .truncate(offset == 0)
        .open(file)?;
    let mut buf = [0u8; 65536];
    let mut total = offset;
    let mut last = 101;
    loop {
        tasks::check()?;
        let n = reply.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        ensure!(total <= release.size, "Update exceeded its expected size.");
        output.write_all(&buf[..n])?;
        let percent = (total * 100 / release.size).min(100);
        if percent != last {
            let _ = notice.send(format!("Downloading launcher update… {percent}%"));
            last = percent;
        }
    }
    output.sync_all()?;
    drop(output);
    if total != release.size || api::sha256(file)? != release.digest {
        let _ = fs::remove_file(file);
        anyhow::bail!("The update could not be verified. Your installed app is unchanged.");
    }
    Ok(())
}
pub fn extract(file: &Path, destination: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(file)?)?;
    ensure!(zip.len() < 10000, "Update contains too many files.");
    let mut total = 0u64;
    let mut paths = std::collections::BTreeSet::new();
    plain_path(destination)?;
    for i in 0..zip.len() {
        tasks::check()?;
        let mut item = zip.by_index(i)?;
        let name = item.enclosed_name().context("Unsafe update path.")?;
        ensure!(
            !item.name()?.contains('\\')
                && !name
                    .components()
                    .any(|c| matches!(c, std::path::Component::Prefix(_))),
            "Unsafe update path."
        );
        ensure!(
            item.unix_mode().is_none_or(|m| m & 0o170000 != 0o120000),
            "Redirected update files are not allowed."
        );
        total = total
            .checked_add(item.size())
            .context("Update size overflow.")?;
        ensure!(total <= 1024 * 1024 * 1024, "Expanded update is too large.");
        let top = name
            .components()
            .next()
            .context("Empty update path")?
            .as_os_str()
            .to_string_lossy();
        ensure!(
            ["PavlovCommons.exe", "Tools", "WorkshopHistory", "Licenses"].contains(&top.as_ref()),
            "Unexpected file in the update."
        );
        ensure!(
            !matches!(
                name.extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .as_deref(),
                Some("pak" | "acf" | "vdf" | "sqlite" | "so")
            ),
            "An app update must not contain game or private data."
        );
        ensure!(
            name.components().all(|c| {
                let n = c.as_os_str().to_string_lossy();
                !n.contains(':') && !n.ends_with('.') && !n.ends_with(' ')
            }),
            "Unsafe Windows update filename."
        );
        ensure!(
            paths.insert(name.to_string_lossy().to_lowercase()),
            "Duplicate update path."
        );
        let target = destination.join(name);
        plain_path(&target)?;
        if item.is_dir() {
            fs::create_dir_all(target)?;
        } else {
            fs::create_dir_all(target.parent().unwrap())?;
            std::io::copy(&mut item, &mut fs::File::create(target)?)?;
        }
    }
    ensure!(
        destination.join("PavlovCommons.exe").is_file()
            && destination.join("Tools/DepotDownloader.exe").is_file()
            && destination
                .join("WorkshopHistory/PavlovWorkshopHistory.exe")
                .is_file(),
        "Update is incomplete."
    );
    Ok(())
}
pub fn apply(root: &Path, release: &Release, notice: &Sender<String>) -> Result<()> {
    ensure!(
        safe_component(&release.version)
            && semver::Version::parse(&release.version).is_ok()
            && release.digest.len() == 64
            && release.digest.bytes().all(|b| b.is_ascii_hexdigit())
            && release.size > 0
            && release.size <= 512 * 1024 * 1024,
        "Invalid app update."
    );
    valid_root(root)?;
    read_install(root)?;
    let cache = api::root().join("Updates");
    plain_path(&cache)?;
    fs::create_dir_all(&cache)?;
    let part = cache.join(format!("{}.zip.part", release.version));
    download(release, &part, notice)?;
    tasks::check()?;
    let name = format!("{}-{}", release.version, &release.digest[..12]);
    ensure!(safe_component(&name), "Invalid update version.");
    let destination = root.join("versions").join(&name);
    plain_path(&destination)?;
    if !destination.exists() {
        let stage = root
            .join("versions")
            .join(format!(".stage-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&stage)?;
        let result = extract(&part, &stage);
        if let Err(error) = result {
            let _ = fs::remove_dir_all(&stage);
            return Err(error);
        }
        if let Err(error) = tasks::check() {
            let _ = fs::remove_dir_all(&stage);
            return Err(error);
        }
        fs::rename(stage, &destination)?;
    }
    commit(
        root,
        Entry {
            version: release.version.clone(),
            directory: name,
        },
    )?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_updates_cannot_downgrade_or_switch_repositories() {
        let release = serde_json::json!({"tag_name":"v1.0.0","assets":[{"name":"PavlovCommons-1.0.0-windows.zip","size":100,"digest":format!("sha256:{}","a".repeat(64)),"browser_download_url":format!("{PREFIX}v1.0.0/PavlovCommons-1.0.0-windows.zip")}]});
        assert!(parse_release(&release, "0.9.0").unwrap().is_some());
        assert!(parse_release(&release, "1.0.0").unwrap().is_none());
        let mut bad = release.clone();
        bad["assets"][0]["browser_download_url"] =
            serde_json::json!("https://example.test/app.zip");
        assert!(parse_release(&bad, "0.9.0").is_err());
        bad = release;
        bad["assets"][0]["digest"] = Value::Null;
        assert!(parse_release(&bad, "0.9.0").is_err());
    }
    #[test]
    fn version_folders_never_escape_managed_root() {
        for v in ["../other", "C:\\Windows", "/tmp/other", "a/b", ""] {
            assert!(!safe_component(v));
        }
        assert!(safe_component("0.9.0-abcdef123456"));
    }
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("commons-updater-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn package(path: &Path, entries: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, bytes) in entries {
            z.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(bytes).unwrap();
        }
        z.finish().unwrap();
    }
    #[test]
    fn extraction_rejects_escape_duplicate_and_game_content() {
        let f = Fixture::new();
        let zip = f.0.join("app.zip");
        let out = f.0.join("out");
        package(&zip, &[("../escape", b"bad")]);
        assert!(extract(&zip, &out).is_err());
        assert!(!f.0.join("escape").exists());
        package(
            &zip,
            &[
                ("PavlovCommons.exe", b"first"),
                ("pavlovcommons.exe", b"duplicate"),
            ],
        );
        assert!(extract(&zip, &out).is_err());
        package(&zip, &[("Tools/game.pak", b"game")]);
        assert!(extract(&zip, &out).is_err());
        package(&zip, &[("Tools/a:stream", b"bad")]);
        assert!(extract(&zip, &out).is_err());
    }
    #[test]
    fn complete_package_extracts_and_incomplete_package_fails() {
        let f = Fixture::new();
        let zip = f.0.join("app.zip");
        let out = f.0.join("out");
        package(
            &zip,
            &[
                ("PavlovCommons.exe", b"app"),
                ("Tools/DepotDownloader.exe", b"tool"),
                ("WorkshopHistory/PavlovWorkshopHistory.exe", b"history"),
                ("Licenses/LICENSE.txt", b"license"),
            ],
        );
        extract(&zip, &out).unwrap();
        assert_eq!(fs::read(out.join("PavlovCommons.exe")).unwrap(), b"app");
        package(&zip, &[("PavlovCommons.exe", b"app")]);
        assert!(extract(&zip, &f.0.join("incomplete")).is_err());
    }
    #[test]
    fn install_and_rollback_preserve_other_versions_and_user_data() {
        let f = Fixture::new();
        let source = f.0.join("source");
        for p in ["Tools", "WorkshopHistory", "Licenses"] {
            fs::create_dir_all(source.join(p)).unwrap();
        }
        fs::write(source.join("Tools/DepotDownloader.exe"), b"tool").unwrap();
        fs::write(
            source.join("WorkshopHistory/PavlovWorkshopHistory.exe"),
            b"history",
        )
        .unwrap();
        let exe = source.join("app.exe");
        fs::write(&exe, b"first").unwrap();
        let root = f.0.join("installed");
        install_from(&root, &exe, false).unwrap();
        let first = current_exe(&root).unwrap();
        fs::write(root.join("user-sentinel"), b"keep").unwrap();
        fs::write(&exe, b"second").unwrap();
        install_from(&root, &exe, false).unwrap();
        let second = current_exe(&root).unwrap();
        assert_ne!(first, second);
        assert!(first.is_file());
        rollback(&root).unwrap();
        assert_eq!(current_exe(&root).unwrap(), first);
        assert_eq!(fs::read(root.join("user-sentinel")).unwrap(), b"keep");
        fs::remove_dir(source.join("Licenses")).unwrap();
        fs::write(&exe, b"broken").unwrap();
        assert!(install_from(&root, &exe, false).is_err());
        assert_eq!(current_exe(&root).unwrap(), first);
        assert!(second.is_file());
    }
}
