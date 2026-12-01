use crate::{backend::*, file_cache::VerifiedFiles, model::*};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    process::Command,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

pub fn item_id(input: &str) -> Result<String> {
    let id = if input.trim().starts_with("https://") {
        let u = reqwest::Url::parse(input.trim())?;
        ensure!(
            u.host_str() == Some("steamcommunity.com")
                && u.username().is_empty()
                && u.password().is_none()
                && u.port().is_none()
                && matches!(
                    u.path(),
                    "/sharedfiles/filedetails/" | "/workshop/filedetails/"
                ),
            "Paste a Steam Workshop map link or its item number."
        );
        let ids: Vec<_> = u
            .query_pairs()
            .filter(|(k, _)| k == "id")
            .map(|(_, v)| v.to_string())
            .collect();
        ensure!(ids.len() == 1, "This map link needs one item number.");
        ids[0].clone()
    } else {
        input.trim().into()
    };
    let number = id
        .parse::<u64>()
        .context("Paste a Steam Workshop link or item number.")?;
    ensure!(
        number > 0 && number < u64::MAX && number.to_string() == id,
        "Invalid Workshop item number."
    );
    Ok(id)
}
pub fn page(id: &str) -> Result<String> {
    Ok(format!(
        "https://steamcommunity.com/sharedfiles/filedetails/?id={}",
        item_id(id)?
    ))
}
pub fn library() -> Vec<MapItem> {
    if let Ok(maps) = load_recoverable(&root().join("maps.json")) {
        return maps;
    }
    let old: Vec<Value> =
        load(&data_root().join("WorkshopLibrary/library.json")).unwrap_or_default();
    old.iter()
        .filter_map(|m| {
            let id = item_id(m["Id"].as_str()?).ok()?;
            let mut map = MapItem {
                id,
                title: m["Title"].as_str().unwrap_or("Workshop map").into(),
                availability: "Saved map".into(),
                versions: Vec::new(),
                ..Default::default()
            };
            if let Ok(h) = load::<Value>(
                &data_root()
                    .join("WorkshopLibrary/history")
                    .join(format!("{}.json", map.id)),
            ) {
                let _ = merge_history(&mut map, &h);
            }
            Some(map)
        })
        .collect()
}
#[derive(Clone, Debug)]
pub struct SearchPage {
    pub items: Vec<MapItem>,
    pub page: u32,
    pub total_pages: Option<u32>,
    pub total_count: Option<u64>,
}
pub fn search(query: &str, page: u32) -> Result<SearchPage> {
    ensure!(
        query.len() <= 120 && page > 0 && page < 10001,
        "Use a shorter map search."
    );
    let mut u = reqwest::Url::parse("https://steamcommunity.com/workshop/browse/")?;
    u.query_pairs_mut().extend_pairs([
        ("appid", "555160"),
        ("searchtext", query),
        (
            "browsesort",
            if query.is_empty() {
                "trend"
            } else {
                "textsearch"
            },
        ),
        ("section", "readytouseitems"),
        ("p", &page.to_string()),
        ("numperpage", "30"),
        ("l", "english"),
    ]);
    let html = http()?.get(u).send()?.error_for_status()?.text()?;
    ensure!(
        html.len() < 4_000_000,
        "Steam returned too much map data. Try again."
    );
    let mut items = parse_search(&html)?;
    enrich_page(&mut items);
    Ok(SearchPage {
        items,
        page,
        total_pages: summary_number(&html, "total_pages").and_then(|v| v.try_into().ok()),
        total_count: summary_number(&html, "total_count"),
    })
}
fn summary_number(html: &str, key: &str) -> Option<u64> {
    let index = html.find(key)? + key.len();
    let tail = &html[index..html.len().min(index + 40)];
    let start = tail.find(|c: char| c.is_ascii_digit())?;
    let end = tail[start..]
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(tail.len() - start)
        + start;
    tail[start..end].parse().ok()
}
pub fn parse_search(html: &str) -> Result<Vec<MapItem>> {
    let doc = scraper::Html::parse_document(html);
    let selector = scraper::Selector::parse("a[href]").unwrap();
    let title_selector = scraper::Selector::parse("img[alt], .workshopItemTitle").unwrap();
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for a in doc.select(&selector) {
        let href = a.value().attr("href").unwrap_or("");
        if !href.starts_with("https://steamcommunity.com/sharedfiles/filedetails/?id=") {
            continue;
        }
        let Ok(id) = item_id(href) else { continue };
        if !seen.insert(id.clone()) {
            continue;
        }
        let nested = a.select(&title_selector).next();
        let title = nested
            .map(|n| {
                n.value()
                    .attr("alt")
                    .map(String::from)
                    .unwrap_or_else(|| n.text().collect::<String>())
            })
            .unwrap_or_else(|| a.text().collect::<String>())
            .trim()
            .to_string();
        if title.is_empty() {
            seen.remove(&id);
            continue;
        }
        result.push(MapItem {
            id,
            title: title.chars().take(150).collect(),
            availability: "On Steam Workshop".into(),
            versions: vec![],
            ..Default::default()
        });
        if result.len() == 30 {
            break;
        }
    }
    if result.is_empty()
        && !html.contains("No items")
        && !html.contains("No results")
        && !html.contains("\"total_count\":0")
    {
        bail!("Steam's map search is temporarily unavailable. Try a map link instead.")
    }
    Ok(result)
}
pub fn metadata(id: &str) -> Result<MapItem> {
    let id = item_id(id)?;
    let v: Value = http()?
        .post("https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/")
        .form(&[("itemcount", "1"), ("publishedfileids[0]", id.as_str())])
        .send()?
        .error_for_status()?
        .json()?;
    from_record(&v["response"]["publishedfiledetails"][0], &id)
}
fn from_record(m: &Value, id: &str) -> Result<MapItem> {
    ensure!(
        m["result"] == 1,
        "This map is private, removed, or unavailable on Steam."
    );
    ensure!(
        m["consumer_app_id"].as_u64() == Some(555160) && m["publishedfileid"].as_str() == Some(id),
        "This item is not a Pavlov Workshop map."
    );
    ensure!(
        m["banned"] != true && m["visibility"] != 2,
        "This map is unavailable."
    );
    let versions = m["hcontent_file"]
        .as_str()
        .and_then(|v| item_id(v).ok())
        .map(|id| {
            vec![MapVersion {
                content_id: id,
                timestamp: m["time_updated"].as_i64().unwrap_or(0),
                folder: None,
            }]
        })
        .unwrap_or_default();
    Ok(MapItem {
        id: id.into(),
        title: m["title"].as_str().unwrap_or("Workshop map").into(),
        availability: "Available on Steam".into(),
        preview_url: m["preview_url"].as_str().map(String::from),
        description: plain_description(m["description"].as_str().unwrap_or("")),
        author_id: m["creator"].as_str().map(String::from),
        created_at: m["time_created"].as_i64(),
        updated_at: m["time_updated"].as_i64(),
        file_size: m["file_size"]
            .as_u64()
            .or_else(|| m["file_size"].as_str().and_then(|s| s.parse().ok())),
        tags: m["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["tag"].as_str().map(String::from))
            .take(12)
            .collect(),
        versions,
        ..Default::default()
    })
}
fn enrich_page(items: &mut [MapItem]) {
    if items.is_empty() {
        return;
    }
    let mut form = vec![("itemcount".to_string(), items.len().to_string())];
    for (i, m) in items.iter().enumerate() {
        form.push((format!("publishedfileids[{i}]"), m.id.clone()));
    }
    let result = (|| -> Result<Value> {
        Ok(http()?
            .post("https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/")
            .form(&form)
            .send()?
            .error_for_status()?
            .json()?)
    })();
    if let Ok(v) = result {
        if let Some(records) = v["response"]["publishedfiledetails"].as_array() {
            for map in items {
                if let Some(r) = records
                    .iter()
                    .find(|r| r["publishedfileid"].as_str() == Some(map.id.as_str()))
                {
                    if let Ok(full) = from_record(r, &map.id) {
                        *map = full;
                    }
                }
            }
        }
    }
}
pub fn merge_history(map: &mut MapItem, h: &Value) -> Result<()> {
    ensure!(
        h["itemId"].as_str() == Some(&map.id)
            && h["historyResult"] == "OK"
            && h["complete"] == true,
        "Steam could not return complete versions for this map."
    );
    let changes = h["changes"]
        .as_array()
        .context("Map versions unavailable")?;
    ensure!(
        changes.len() <= 2000 && h["total"].as_u64() == Some(changes.len() as u64),
        "Steam returned incomplete map history. Try again."
    );
    let mut versions = map.versions.clone();
    for c in changes {
        let Some(raw) = c["manifestId"].as_str() else {
            continue;
        };
        let Ok(id) = item_id(raw) else { continue };
        let time = c["timestamp"].as_i64().unwrap_or(0);
        if let Some(v) = versions.iter_mut().find(|v| v.content_id == id) {
            if time > 0 && (v.timestamp == 0 || time < v.timestamp) {
                v.timestamp = time;
            }
        } else {
            versions.push(MapVersion {
                content_id: id,
                timestamp: time,
                folder: None,
            })
        }
    }
    versions.sort_by_key(|v| std::cmp::Reverse(v.timestamp));
    map.versions = versions;
    Ok(())
}
pub fn versions(s: &Settings, map: &MapItem, force: bool) -> Result<MapItem> {
    versions_prepared(s, map, force, metadata(&map.id)?)
}
pub fn versions_prepared(
    s: &Settings,
    map: &MapItem,
    force: bool,
    mut candidate: MapItem,
) -> Result<MapItem> {
    // Saved downloads survive refreshed metadata and history.
    for v in &map.versions {
        if let Some(found) = candidate
            .versions
            .iter_mut()
            .find(|x| x.content_id == v.content_id)
        {
            found.folder = v.folder.clone()
        } else {
            candidate.versions.push(v.clone())
        }
    }
    let cache = root()
        .join("History")
        .join(format!("{}.json", item_id(&map.id)?));
    if !force {
        if let Ok(h) = load::<Value>(&cache) {
            if merge_history(&mut candidate, &h).is_ok() {
                return Ok(candidate);
            }
        }
    }
    let default = std::env::current_exe()?
        .parent()
        .unwrap()
        .join("WorkshopHistory/PavlovWorkshopHistory.exe");
    let helper = s.history_helper.as_ref().unwrap_or(&default);
    if !helper.is_file() {
        let old = data_root()
            .join("WorkshopLibrary/history")
            .join(format!("{}.json", map.id));
        if let Ok(h) = load::<Value>(&old) {
            merge_history(&mut candidate, &h)?;
            return Ok(candidate);
        }
        ensure!(
            !candidate.versions.is_empty(),
            "Older versions need the WorkshopHistory folder included with the launcher."
        );
        return Ok(candidate);
    }
    fs::create_dir_all(cache.parent().unwrap())?;
    let pending = cache.with_extension(format!("{}.pending", uuid::Uuid::new_v4()));
    let mut child = hidden(Command::new(helper).arg(item_id(&map.id)?).arg(&pending))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(exit) = child.try_wait()? {
            ensure!(
                exit.success(),
                "Steam could not load older versions. Your saved maps are safe."
            );
            break;
        }
        if start.elapsed() > Duration::from_secs(75) {
            let _ = child.kill();
            bail!("Steam's version lookup timed out. Try again.")
        }
        std::thread::sleep(Duration::from_millis(100))
    }
    let h: Value = load(&pending)?;
    merge_history(&mut candidate, &h)?;
    save(&cache, &h)?;
    let _ = fs::remove_file(pending);
    Ok(candidate)
}
fn plain_description(value: &str) -> String {
    let mut tag = false;
    let mut out = String::new();
    for c in value.chars() {
        if c == '[' {
            tag = true;
            continue;
        }
        if c == ']' && tag {
            tag = false;
            continue;
        }
        if !tag {
            out.push(c);
        }
        if out.len() > 3500 {
            break;
        }
    }
    out.trim().into()
}
pub fn preview(url: &str) -> Result<eframe::egui::ColorImage> {
    use std::io::Read;
    let u = reqwest::Url::parse(url)?;
    let host = u.host_str().unwrap_or("");
    ensure!(
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && (host == "images.steamusercontent.com"
                || host == "steamuserimages-a.akamaihd.net"
                || host == "steamusercontent-a.akamaihd.net"
                || host.ends_with(".steamstatic.com")),
        "This preview is not hosted on Steam's image service"
    );
    let response = http()?.get(u).send()?.error_for_status()?;
    ensure!(
        response.content_length().is_none_or(|n| n <= 8_000_000),
        "Preview is too large"
    );
    let mut bytes = Vec::new();
    response.take(8_000_001).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 8_000_000, "Preview is too large");
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64_000_000);
    reader.limits(limits);
    let decoded = reader.decode()?.thumbnail(960, 540).to_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    Ok(eframe::egui::ColorImage::from_rgba_unmultiplied(
        size,
        decoded.as_raw(),
    ))
}
pub fn download_map(
    s: &Settings,
    map: &MapItem,
    v: &MapVersion,
    notice: &Sender<String>,
) -> Result<MapItem> {
    let id = item_id(&map.id)?;
    let content = item_id(&v.content_id)?;
    let folder = s.library.join("Maps").join(&id).join(&content);
    let cache_path = root().join("map-file-cache.json");
    let mut cache = VerifiedFiles::load(&cache_path);
    let cached = MapVersion {
        folder: Some(folder.clone()),
        ..v.clone()
    };
    if validate_map_using(&cached, |p| cache.digest(p)).is_ok()
        && load::<Value>(&folder.join("commons-map.json"))
            .ok()
            .is_some_and(|r| r["item"] == id)
    {
        let mut result = map.clone();
        if let Some(version) = result.versions.iter_mut().find(|x| x.content_id == content) {
            version.folder = Some(folder);
        }
        let _ = cache.save(&cache_path);
        return Ok(result);
    }
    crate::tasks::check()?;
    download(
        s,
        vec![
            "-app".into(),
            "555160".into(),
            "-ugc".into(),
            content.clone(),
            // Historical IDs are depot manifests. Anonymous -ugc skips the
            // separate SteamCloud handle lookup used by signed-in sessions.
            "-loginid".into(),
            "554424".into(),
        ],
        &folder,
        notice,
    )?;
    ensure!(
        folder.join("WindowsNoEditor.pak").is_file() || folder.join("LinuxServer.pak").is_file(),
        "Steam did not return a usable Pavlov map package."
    );
    let mut hashes = BTreeMap::new();
    for file in ["WindowsNoEditor.pak", "LinuxServer.pak", "metadata.json"] {
        let p = folder.join(file);
        if p.is_file() {
            hashes.insert(file, cache.digest(&p)?);
        }
    }
    save(
        &folder.join("commons-map.json"),
        &json!({"item":id,"content":content,"files":hashes}),
    )?;
    let mut result = map.clone();
    let current = result
        .versions
        .iter_mut()
        .find(|x| x.content_id == content)
        .context("Map version changed; refresh and try again")?;
    current.folder = Some(folder);
    let _ = cache.save(&cache_path);
    Ok(result)
}
pub fn validate_map(v: &MapVersion) -> Result<PathBuf> {
    validate_map_using(v, sha256)
}
fn validate_map_using(
    v: &MapVersion,
    mut digest: impl FnMut(&std::path::Path) -> Result<String>,
) -> Result<PathBuf> {
    let folder = v.folder.as_ref().context("Download this version first.")?;
    let receipt: Value =
        load(&folder.join("commons-map.json")).context("This map needs to be downloaded again.")?;
    ensure!(
        receipt["content"].as_str() == Some(&v.content_id),
        "The map download does not match the selected version."
    );
    ensure!(
        receipt["files"]["WindowsNoEditor.pak"].as_str().is_some()
            || receipt["files"]["LinuxServer.pak"].as_str().is_some(),
        "This map needs to be downloaded again."
    );
    for (name, hash) in receipt["files"]
        .as_object()
        .context("Map verification missing")?
    {
        ensure!(
            ["WindowsNoEditor.pak", "LinuxServer.pak", "metadata.json"].contains(&name.as_str()),
            "Unexpected map file"
        );
        ensure!(
            digest(&folder.join(name))? == hash.as_str().unwrap_or(""),
            "This map download needs repair. Download it again."
        );
    }
    Ok(folder.clone())
}
// Compare physical paths without changing the paths passed to Steam/old game APIs.
pub(crate) fn physical_path_key(path: &std::path::Path) -> String {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    path_key(&canonical.to_string_lossy(), cfg!(windows))
}
fn path_key(path: &str, windows: bool) -> String {
    if windows {
        path.replace('\\', "/").trim_end_matches('/').to_lowercase()
    } else {
        path.to_owned()
    }
}
#[cfg(test)]
#[test]
fn windows_library_keys_ignore_case_and_separators() {
    assert_eq!(
        path_key(r"C:\Program Files (x86)\Steam\", true),
        path_key("c:/program files (x86)/steam", true)
    );
    assert_ne!(path_key("/Steam", false), path_key("/steam", false));
}
pub fn steam_libraries() -> Vec<PathBuf> {
    let steam = std::env::var_os("PROGRAMFILES(X86)")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Program Files (x86)"))
        .join("Steam");
    let mut roots = vec![steam];
    #[cfg(windows)]
    {
        static REGISTERED: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
        if let Some(path) = REGISTERED.get_or_init(|| {
            let output = hidden(Command::new("reg.exe").args([
                "query",
                r"HKCU\Software\Valve\Steam",
                "/v",
                "SteamPath",
            ]))
            .output()
            .ok()?;
            if !output.status.success() {
                return None;
            }
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .find_map(|line| {
                    line.split_once("REG_SZ")
                        .map(|(_, value)| PathBuf::from(value.trim()))
                })
                .filter(|p| p.join("steam.exe").is_file())
        }) {
            roots.push(path.clone());
        }
    }
    let mut libs = roots.clone();
    for steam in roots {
        if let Ok(text) = fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")) {
            for line in text.lines() {
                let parts: Vec<_> = line.split('"').collect();
                if parts.get(1) == Some(&"path") {
                    if let Some(path) = parts.get(3) {
                        libs.push(PathBuf::from(path.replace("\\\\", "\\")));
                    }
                }
            }
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    libs.retain(|path| seen.insert(physical_path_key(path)));
    libs
}

#[cfg(test)]
fn selected_source(settings: &Settings, map: &MapItem, content: &str) -> Result<PathBuf> {
    selected_source_cached(settings, map, content, &mut VerifiedFiles::default())
}
fn selected_source_cached(
    settings: &Settings,
    map: &MapItem,
    content: &str,
    cache: &mut VerifiedFiles,
) -> Result<PathBuf> {
    let id = item_id(&map.id)?;
    let content = item_id(content)?;
    let version = map
        .versions
        .iter()
        .find(|v| v.content_id == content)
        .context("The selected map version is unavailable")?;
    // Recover a moved library without substituting a different revision.
    let candidates = [
        Some(settings.library.join("Maps").join(&id).join(&content)),
        version.folder.clone(),
    ];
    for folder in candidates.into_iter().flatten() {
        let candidate = MapVersion {
            folder: Some(folder.clone()),
            ..version.clone()
        };
        if let Ok(source) = validate_map_using(&candidate, |p| cache.digest(p)) {
            let receipt: Value = load(&source.join("commons-map.json"))?;
            if receipt["item"].as_str() == Some(&id)
                && receipt["files"]["WindowsNoEditor.pak"].as_str().is_some()
                && source.join("WindowsNoEditor.pak").is_file()
            {
                return Ok(source);
            }
        }
    }
    bail!(
        "{} needs its selected version downloaded again. Your other maps are safe.",
        map.title
    )
}
fn installed_target(libraries: &[PathBuf], id: &str) -> Option<PathBuf> {
    libraries
        .iter()
        .map(|s| s.join("steamapps/workshop/content/555160").join(id))
        .find(|p| {
            p.join("WindowsNoEditor.pak").is_file()
                && !p.ancestors().nth(5).is_some_and(|steam| {
                    steam
                        .join("steamapps/workshop/downloads/555160")
                        .join(id)
                        .exists()
                })
        })
}
#[cfg(test)]
fn install_selected(
    source: &std::path::Path,
    target: &std::path::Path,
    backup: &std::path::Path,
) -> Result<()> {
    install_selected_cached(source, target, backup, &mut VerifiedFiles::default(), || {})
        .map(|_| ())
}
fn install_selected_cached(
    source: &std::path::Path,
    target: &std::path::Path,
    backup: &std::path::Path,
    cache: &mut VerifiedFiles,
    on_copy: impl FnOnce(),
) -> Result<bool> {
    let mut changed = Vec::new();
    for file in ["WindowsNoEditor.pak", "metadata.json"] {
        let from = source.join(file);
        let dest = target.join(file);
        if !from.is_file() {
            continue;
        }
        let expected = cache.digest(&from)?;
        if dest.is_file() && cache.digest(&dest)? == expected {
            continue;
        }
        changed.push((file, expected));
    }
    // The normal warm launch does not create staging folders, copies or backups.
    if changed.is_empty() {
        return Ok(false);
    }
    on_copy();
    let stage = target.join(format!(".commons-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage)?;
    let result = (|| -> Result<()> {
        for (file, expected) in &changed {
            fs::copy(source.join(file), stage.join(file))?;
            ensure!(
                sha256(&stage.join(file))? == *expected,
                "The map changed or could not be prepared. Try again."
            );
        }
        fs::create_dir_all(backup)?;
        let mut committed = Vec::new();
        for &(file, _) in &changed {
            let dest = target.join(file);
            let previous = backup.join(file);
            let existed = dest.is_file();
            let commit = (|| -> Result<()> {
                if existed {
                    // Steam and the launcher library may live on different drives.
                    fs::copy(&dest, &previous)?;
                    ensure!(
                        sha256(&dest)? == sha256(&previous)?,
                        "Could not back up the installed map."
                    );
                    fs::rename(&dest, stage.join(format!("previous-{file}")))?;
                }
                if let Err(error) = fs::rename(stage.join(file), &dest) {
                    if existed {
                        fs::rename(stage.join(format!("previous-{file}")), &dest)
                            .context("Could not restore the previous map file")?;
                    }
                    return Err(error.into());
                }
                Ok(())
            })();
            if let Err(error) = commit {
                for (name, had_previous) in committed.into_iter().rev() {
                    let current = target.join(name);
                    fs::remove_file(&current).context("Could not roll back map setup")?;
                    if had_previous {
                        fs::rename(stage.join(format!("previous-{name}")), current)
                            .context("Could not restore the previous map")?;
                    }
                }
                return Err(error);
            }
            committed.push((file, existed));
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&stage);
    result?;
    for (file, _) in changed {
        cache.digest(&target.join(file))?;
    }
    Ok(true)
}
fn install_through_steam(
    settings: &Settings,
    build: Build,
    map: &MapItem,
    notice: &Sender<String>,
) -> Result<PathBuf> {
    let jobs = root().join("WorkshopJobs");
    fs::create_dir_all(&jobs)?;
    let output = jobs.join(format!("{}.json", uuid::Uuid::new_v4()));
    let folder = settings.folder(build);
    let _ = notice.send(format!("Installing {} through Steam…", map.title));
    let mut child = hidden(
        Command::new(std::env::current_exe()?)
            .arg("--steam-workshop-install")
            .arg(build.key())
            .arg(&folder)
            .arg(item_id(&map.id)?)
            .arg(&output)
            .current_dir(folder.join("Pavlov/Binaries/Win64"))
            .env("SteamAppId", "555160")
            .env("SteamGameId", "555160")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null()),
    )
    .spawn()
    .context("Could not start Steam map setup.")?;
    let start = Instant::now();
    let mut previous = String::new();
    let result = (|| -> Result<PathBuf> {
        loop {
            if crate::tasks::cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                crate::tasks::check()?;
            }
            let status: Value = load(&output).unwrap_or(Value::Null);
            let message = match status["state"].as_str() {
                Some("subscribing") => format!("Subscribing to {} in Steam…", map.title),
                Some("downloading") => {
                    let total = status["total"].as_u64().unwrap_or(0);
                    if total > 0 {
                        format!(
                            "Installing {} through Steam… {}%",
                            map.title,
                            status["downloaded"]
                                .as_u64()
                                .unwrap_or(0)
                                .saturating_mul(100)
                                .checked_div(total)
                                .unwrap_or(0)
                                .min(100)
                        )
                    } else {
                        format!("Steam is preparing {}…", map.title)
                    }
                }
                _ => String::new(),
            };
            if !message.is_empty() && message != previous {
                let _ = notice.send(message.clone());
                previous = message;
            }
            if let Some(exit) = child.try_wait()? {
                // Read after exit too, so the final atomic result cannot be missed.
                let final_status: Value = load(&output).unwrap_or(Value::Null);
                ensure!(
                    exit.success(),
                    "{}",
                    final_status["message"].as_str().unwrap_or(
                        "Steam map setup stopped unexpectedly. Check Steam and try again."
                    )
                );
                ensure!(
                    final_status["state"] == "installed",
                    "Steam did not finish installing this map."
                );
                let folder = PathBuf::from(
                    final_status["folder"]
                        .as_str()
                        .context("Steam did not return an install folder.")?,
                );
                ensure!(
                    folder.is_absolute() && folder.is_dir(),
                    "Steam's map folder is unavailable."
                );
                return Ok(folder);
            }
            if start.elapsed() > Duration::from_secs(650) {
                let _ = child.kill();
                let _ = child.wait();
                bail!("Steam's map setup timed out. Check its download queue and try Play again.");
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    })();
    let _ = fs::remove_file(output);
    result
}

/// Prepare exactly the lobby's client upload. Current Steam uploads use the SDK
/// directly; historical uploads use the existing verified receipt/activation path.
pub fn prepare_lobby_map(
    settings: &Settings,
    build: Build,
    id: &str,
    manifest: &str,
    notice: &Sender<String>,
) -> Result<()> {
    let selection = BTreeMap::from([(item_id(id)?, item_id(manifest)?)]);
    let ready = || {
        crate::workshop_revision::resolve(id, &selection)
            .is_ok_and(|r| r.local_ready && r.manifest == manifest)
    };
    if ready() {
        return Ok(());
    }
    let mut map = metadata(id)?;
    if installed_target(&steam_libraries(), id).is_none() {
        install_through_steam(settings, build, &map, notice)?;
        if ready() {
            return Ok(());
        }
    }
    if !map.versions.iter().any(|v| v.content_id == manifest) {
        let version = library()
            .into_iter()
            .find(|m| m.id == id)
            .and_then(|m| m.versions.into_iter().find(|v| v.content_id == manifest))
            .unwrap_or(MapVersion {
                content_id: manifest.into(),
                timestamp: 0,
                folder: None,
            });
        map.versions.push(version);
    }
    let version = map
        .versions
        .iter()
        .find(|v| v.content_id == manifest)
        .context("Lobby upload unavailable")?
        .clone();
    let map = download_map(settings, &map, &version, notice)?;
    let mut maps = library();
    if let Some(existing) = maps.iter_mut().find(|m| m.id == id) {
        for version in &map.versions {
            if let Some(v) = existing.versions.iter_mut().find(|v| v.content_id == version.content_id) {
                if version.folder.is_some() { *v = version.clone(); }
            } else { existing.versions.push(version.clone()); }
        }
    } else { maps.push(map.clone()); }
    save_recoverable(&root().join("maps.json"), &maps)?;
    let selection_path = root().join(format!("native-workshop-{}.json", build.key()));
    let mut previous: BTreeMap<String, String> = load(&selection_path).unwrap_or_default();
    activate(settings, build, &[map], &selection, notice)?;
    previous.extend(selection.clone());
    save(&selection_path, &previous)?;
    ensure!(
        ready(),
        "Steam's installed map does not match the lobby upload. Try again after Steam finishes its download."
    );
    Ok(())
}

pub fn activate(
    settings: &Settings,
    build: Build,
    maps: &[MapItem],
    selection: &BTreeMap<String, String>,
    notice: &Sender<String>,
) -> Result<()> {
    let cache_path = root().join("map-file-cache.json");
    let mut cache = VerifiedFiles::load(&cache_path);
    let result = (|| -> Result<()> {
        // Validate every requested revision before modifying any installed map.
        let libraries = steam_libraries();
        if !selection.is_empty() {
            let _ = notice.send("Checking selected maps…".into());
        }
        let mut plans = Vec::new();
        for (id, content) in selection {
            crate::tasks::check()?;
            item_id(id)?;
            let map = maps
                .iter()
                .find(|m| &m.id == id)
                .context("A selected map is missing from your library")?;
            plans.push((
                map,
                selected_source_cached(settings, map, content, &mut cache)?,
            ));
        }
        let mut ready = Vec::new();
        for (map, source) in plans {
            let target = if let Some(target) = installed_target(&libraries, &map.id) {
                target
            } else {
                install_through_steam(settings, build, map, notice)?
            };
            ready.push((map, source, target));
        }
        for (map, source, target) in ready {
            crate::tasks::check()?;
            let backup = root()
                .join("MapBackups")
                .join(&map.id)
                .join(uuid::Uuid::new_v4().to_string());
            if install_selected_cached(&source, &target, &backup, &mut cache, || {
                let _ = notice.send(format!("Preparing {} for {}…", map.title, build.title()));
            })? {
                let _ = notice.send(format!("Prepared {} for {}.", map.title, build.title()));
            }
        }
        Ok(())
    })();
    // Cache persistence is optional; it never masks a map error or prevents launch.
    let _ = cache.save(&cache_path);
    if result.is_ok() {
        save(
            &root().join(format!("native-workshop-{}.json", build.key())),
            selection,
        )?;
        let _ = notice.send("Maps ready. Starting the game…".into());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    struct MapFixture(PathBuf);
    impl MapFixture {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("commons-map-test-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
        fn revision(&self, id: &str, content: &str, bytes: &[u8]) -> MapVersion {
            let folder = self.0.join("Maps").join(id).join(content);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("WindowsNoEditor.pak"), bytes).unwrap();
            fs::write(folder.join("metadata.json"), content.as_bytes()).unwrap();
            save(
                &folder.join("commons-map.json"),
                &json!({"item":id,"content":content,"files":{
                    "WindowsNoEditor.pak":sha256(&folder.join("WindowsNoEditor.pak")).unwrap(),
                    "metadata.json":sha256(&folder.join("metadata.json")).unwrap()
                }}),
            )
            .unwrap();
            MapVersion {
                content_id: content.into(),
                timestamp: 0,
                folder: Some(folder),
            }
        }
    }
    impl Drop for MapFixture {
        fn drop(&mut self) {
            if self.0.parent() == Some(std::env::temp_dir().as_path())
                && self
                    .0
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("commons-map-test-")
                && !self.0.is_symlink()
            {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }
    #[test]
    fn repeated_preparation_after_restart_reads_no_package_bytes_or_creates_backups() {
        let f = MapFixture::new();
        let version = f.revision("123", "456", &vec![7u8; 8 * 1024 * 1024]);
        let source = version.folder.as_ref().unwrap();
        let target = f.0.join("installed");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("WindowsNoEditor.pak"), b"Steam version").unwrap();
        let cache_path = f.0.join("cache.json");
        let mut cold = VerifiedFiles::default();
        validate_map_using(&version, |p| cold.digest(p)).unwrap();
        assert!(
            install_selected_cached(source, &target, &f.0.join("first-backup"), &mut cold, || {})
                .unwrap()
        );
        cold.save(&cache_path).unwrap();
        let old_time = fs::metadata(target.join("WindowsNoEditor.pak"))
            .unwrap()
            .modified()
            .unwrap();
        let mut warm = VerifiedFiles::load(&cache_path);
        validate_map_using(&version, |p| warm.digest(p)).unwrap();
        assert!(
            !install_selected_cached(
                source,
                &target,
                &f.0.join("unneeded-backup"),
                &mut warm,
                || panic!("unchanged maps must not start preparation")
            )
            .unwrap()
        );
        assert_eq!(
            warm.reads, 0,
            "warm startup must not rehash the package or metadata"
        );
        assert_eq!(
            fs::metadata(target.join("WindowsNoEditor.pak"))
                .unwrap()
                .modified()
                .unwrap(),
            old_time
        );
        assert!(!f.0.join("unneeded-backup").exists());
        assert!(!fs::read_dir(&target).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".commons-")
        }));
    }
    #[test]
    fn changed_steam_content_is_restored_and_damaged_sources_do_not_overwrite_it() {
        let f = MapFixture::new();
        let version = f.revision("123", "456", b"desired map");
        let source = version.folder.clone().unwrap();
        let target = f.0.join("installed");
        fs::create_dir(&target).unwrap();
        let mut cache = VerifiedFiles::default();
        install_selected_cached(&source, &target, &f.0.join("first"), &mut cache, || {}).unwrap();
        let pak = target.join("WindowsNoEditor.pak");
        let old_time = fs::metadata(&pak).unwrap().modified().unwrap();
        std::thread::sleep(Duration::from_millis(30));
        fs::write(&pak, b"steam newer").unwrap();
        fs::File::options()
            .write(true)
            .open(&pak)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(old_time))
            .unwrap();
        assert!(
            install_selected_cached(
                &source,
                &target,
                &f.0.join("steam-backup"),
                &mut cache,
                || {}
            )
            .unwrap()
        );
        assert_eq!(fs::read(&pak).unwrap(), b"desired map");
        assert_eq!(
            fs::read(f.0.join("steam-backup/WindowsNoEditor.pak")).unwrap(),
            b"steam newer"
        );
        let map = MapItem {
            id: "123".into(),
            title: "Town".into(),
            versions: vec![version],
            ..Default::default()
        };
        let settings = Settings {
            library: f.0.clone(),
            ..Default::default()
        };
        selected_source_cached(&settings, &map, "456", &mut cache).unwrap();
        fs::write(source.join("WindowsNoEditor.pak"), b"damaged source").unwrap();
        assert!(selected_source_cached(&settings, &map, "456", &mut cache).is_err());
        assert_eq!(fs::read(&pak).unwrap(), b"desired map");
    }
    #[test]
    fn moved_library_recovers_only_the_exact_selected_item_and_revision() {
        let f = MapFixture::new();
        let v = f.revision("123", "456", b"correct revision");
        let source = v.folder.clone().unwrap();
        let map = MapItem {
            id: "123".into(),
            title: "Town".into(),
            versions: vec![MapVersion {
                folder: Some(f.0.join("old-location")),
                ..v
            }],
            ..Default::default()
        };
        let settings = Settings {
            library: f.0.clone(),
            ..Default::default()
        };
        assert_eq!(selected_source(&settings, &map, "456").unwrap(), source);
        assert!(selected_source(&settings, &map, "789").is_err());
        let mut wrong = map.clone();
        wrong.id = "999".into();
        wrong.versions[0].folder = Some(source.clone());
        assert!(selected_source(&settings, &wrong, "456").is_err());
        fs::write(source.join("WindowsNoEditor.pak"), b"damaged").unwrap();
        assert!(selected_source(&settings, &map, "456").is_err());
    }
    #[test]
    fn changing_build_revision_preserves_sources_and_backs_up_the_previous_version() {
        let f = MapFixture::new();
        let a = f.revision("123", "456", b"classic map").folder.unwrap();
        let b = f.revision("123", "789", b"newer map").folder.unwrap();
        let target = f.0.join("installed");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("WindowsNoEditor.pak"), b"steam version").unwrap();
        let first = f.0.join("backup-a");
        let second = f.0.join("backup-b");
        install_selected(&a, &target, &first).unwrap();
        install_selected(&b, &target, &second).unwrap();
        assert_eq!(
            fs::read(first.join("WindowsNoEditor.pak")).unwrap(),
            b"steam version"
        );
        assert_eq!(
            fs::read(second.join("WindowsNoEditor.pak")).unwrap(),
            b"classic map"
        );
        assert_eq!(
            fs::read(target.join("WindowsNoEditor.pak")).unwrap(),
            b"newer map"
        );
        assert_eq!(
            fs::read(a.join("WindowsNoEditor.pak")).unwrap(),
            b"classic map"
        );
        let unchanged = f.0.join("unchanged");
        install_selected(&b, &target, &unchanged).unwrap();
        assert!(!unchanged.exists());
    }
    #[test]
    fn failed_map_commit_restores_the_existing_player_package() {
        let f = MapFixture::new();
        let source = f.revision("123", "456", b"new package").folder.unwrap();
        let target = f.0.join("installed");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("WindowsNoEditor.pak"), b"existing package").unwrap();
        fs::create_dir(target.join("metadata.json")).unwrap();
        assert!(install_selected(&source, &target, &f.0.join("backup")).is_err());
        assert_eq!(
            fs::read(target.join("WindowsNoEditor.pak")).unwrap(),
            b"existing package"
        );
    }
    #[test]
    fn empty_or_in_progress_steam_folders_are_not_treated_as_installed() {
        let f = MapFixture::new();
        let target = f.0.join("steamapps/workshop/content/555160/123");
        fs::create_dir_all(&target).unwrap();
        assert!(installed_target(&[f.0.clone()], "123").is_none());
        fs::write(target.join("WindowsNoEditor.pak"), b"map").unwrap();
        assert_eq!(installed_target(&[f.0.clone()], "123"), Some(target));
        fs::create_dir_all(f.0.join("steamapps/workshop/downloads/555160/123")).unwrap();
        assert!(installed_target(&[f.0.clone()], "123").is_none());
    }
    #[test]
    fn unavailable_or_unrelated_items_do_not_become_maps() {
        assert!(from_record(&json!({"result":9}), "123").is_err());
        assert!(
            from_record(
                &json!({"result":1,"publishedfileid":"123","consumer_app_id":440}),
                "123"
            )
            .is_err()
        );
        let map = from_record(&json!({"result":1,"publishedfileid":"123","consumer_app_id":555160,"title":"Town","preview_url":"https://images.steamusercontent.com/image/a","time_created":10,"time_updated":20,"description":"[b]A town[/b]","tags":[{"tag":"TTT"}]}), "123").unwrap();
        assert_eq!(map.updated_at, Some(20));
        assert_eq!(map.description, "A town");
        assert_eq!(map.tags, vec!["TTT"]);
        assert!(preview("http://127.0.0.1/test").is_err());
        assert!(preview("https://example.com/image.jpg").is_err());
    }
    #[test]
    fn rejects_wrong_sites_and_argument_injection() {
        assert!(item_id("123 -dir C:/").is_err());
        assert!(item_id("https://example.com/sharedfiles/filedetails/?id=123").is_err());
        assert_eq!(
            item_id("https://steamcommunity.com/sharedfiles/filedetails/?id=1773275497").unwrap(),
            "1773275497"
        );
    }
    #[test]
    fn no_date_can_be_silently_substituted() {
        let mut m = MapItem {
            id: "123".into(),
            title: "Map".into(),
            availability: String::new(),
            versions: vec![],
            ..Default::default()
        };
        let h = json!({"itemId":"999","historyResult":"OK","complete":true,"total":0,"changes":[]});
        assert!(merge_history(&mut m, &h).is_err());
        assert!(m.versions.is_empty());
    }
    #[test]
    fn search_decodes_titles_and_deduplicates() {
        let m=parse_search("<a href='https://steamcommunity.com/sharedfiles/filedetails/?id=123'><img alt='Town &amp; Friends'></a><a href='https://steamcommunity.com/sharedfiles/filedetails/?id=123'>Duplicate</a>").unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].title, "Town & Friends");
        assert!(parse_search("<h1>Sign in</h1>").is_err());
    }
}
