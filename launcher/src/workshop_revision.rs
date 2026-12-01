//! Resolve an in-game Workshop selection from actual Steam content, not a launcher whitelist.
use crate::{backend, file_cache::VerifiedFiles, model::MapItem, workshop};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

pub struct Revision {
    pub manifest: String,
    pub source: &'static str,
    pub local_ready: bool,
}
#[derive(Debug)]
enum Token {
    Text(String),
    Open,
    Close,
}
fn vdf(text: &str) -> Result<Value> {
    ensure!(
        text.len() <= 4 * 1024 * 1024,
        "Steam map metadata is too large."
    );
    let mut chars = text.chars().peekable();
    let mut tokens = Vec::new();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {}
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '{' => tokens.push(Token::Open),
            '}' => tokens.push(Token::Close),
            '"' => {
                let mut s = String::new();
                let mut closed = false;
                while let Some(c) = chars.next() {
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '\\' {
                        s.push(chars.next().context("Incomplete Steam metadata escape")?)
                    } else {
                        s.push(c)
                    }
                    ensure!(s.len() <= 4096, "Invalid Steam metadata field");
                }
                ensure!(closed, "Incomplete Steam metadata string");
                tokens.push(Token::Text(s));
            }
            _ => bail!("Invalid Steam map metadata"),
        }
        ensure!(tokens.len() <= 200000, "Steam map metadata limit exceeded");
    }
    fn object(tokens: &[Token], i: &mut usize, depth: usize) -> Result<Value> {
        ensure!(depth <= 12, "Steam metadata nesting limit");
        let mut result = Map::new();
        while *i < tokens.len() {
            if matches!(tokens[*i], Token::Close) {
                ensure!(depth > 0, "Unexpected Steam metadata terminator");
                *i += 1;
                return Ok(Value::Object(result));
            }
            let Token::Text(key) = &tokens[*i] else {
                bail!("Invalid Steam metadata key")
            };
            let key = key.clone();
            *i += 1;
            let value = match tokens.get(*i) {
                Some(Token::Text(s)) => {
                    *i += 1;
                    Value::String(s.clone())
                }
                Some(Token::Open) => {
                    *i += 1;
                    object(tokens, i, depth + 1)?
                }
                _ => bail!("Invalid Steam metadata value"),
            };
            ensure!(
                result.insert(key, value).is_none(),
                "Ambiguous Steam metadata key"
            );
        }
        ensure!(depth == 0, "Incomplete Steam metadata object");
        Ok(Value::Object(result))
    }
    object(&tokens, &mut 0, 0)
}
fn local(
    libraries: &[PathBuf],
    id: &str,
    maps: &[MapItem],
    selected: &BTreeMap<String, String>,
    cache: &mut VerifiedFiles,
) -> Result<Option<Revision>> {
    let mut installed: Vec<_> = libraries
        .iter()
        .filter_map(|lib| {
            let target = lib.join("steamapps/workshop/content/555160").join(id);
            target
                .join("WindowsNoEditor.pak")
                .is_file()
                .then_some((lib, target))
        })
        .collect();
    let mut seen = BTreeSet::new();
    installed.retain(|(_, target)| seen.insert(workshop::physical_path_key(target)));
    if installed.len() > 1 {
        let preferred: Vec<_> = installed
            .iter()
            .filter(|(lib, _)| lib.join("steamapps/appmanifest_555160.acf").is_file())
            .cloned()
            .collect();
        if preferred.len() == 1 {
            installed = preferred
        } else {
            bail!(
                "Steam has multiple installed copies of this map. Verify the active Steam library before trying again."
            )
        }
    }
    let Some((lib, target)) = installed.first() else {
        return Ok(None);
    };
    ensure!(
        !lib.join("steamapps/workshop/downloads/555160")
            .join(id)
            .exists(),
        "Steam is still downloading this map. Wait for it to finish, then press Start again."
    );
    let actual = target.join("WindowsNoEditor.pak");
    let actual_size = fs::metadata(&actual)?.len();
    let mut digest = None;
    let mut matches = BTreeSet::new();
    let settings = backend::settings();
    if let Some(map) = maps.iter().find(|m| m.id == id) {
        for version in &map.versions {
            if workshop::item_id(&version.content_id).is_err() {
                continue;
            }
            let mut folders = vec![
                settings
                    .library
                    .join("Maps")
                    .join(id)
                    .join(&version.content_id),
            ];
            if let Some(folder) = &version.folder {
                folders.push(folder.clone())
            }
            for folder in folders {
                if fs::metadata(folder.join("WindowsNoEditor.pak"))
                    .map(|m| m.len())
                    .ok()
                    != Some(actual_size)
                {
                    continue;
                }
                let current = if let Some(value) = &digest {
                    value
                } else {
                    digest = Some(cache.digest(&actual)?);
                    digest.as_ref().unwrap()
                };
                if let Ok(receipt) = backend::load::<Value>(&folder.join("commons-map.json")) {
                    if receipt["item"].as_str() == Some(id)
                        && receipt["content"].as_str() == Some(&version.content_id)
                        && receipt["files"]["WindowsNoEditor.pak"].as_str() == Some(current)
                    {
                        matches.insert(version.content_id.clone());
                    }
                }
            }
        }
    }
    if let Some(explicit) = selected.get(id).filter(|r| matches.contains(*r)) {
        return Ok(Some(Revision {
            manifest: workshop::item_id(explicit)?,
            source: "verified installed upload",
            local_ready: true,
        }));
    }
    if matches.len() == 1 {
        return Ok(Some(Revision {
            manifest: workshop::item_id(matches.first().unwrap())?,
            source: "verified installed upload",
            local_ready: true,
        }));
    }
    let acf = lib.join("steamapps/workshop/appworkshop_555160.acf");
    let text=fs::read_to_string(acf).context("Steam's installed map revision is unavailable. Verify its download in Steam, or prepare an upload under Maps.")?;
    let data = vdf(&text)?;
    let manifest=data["AppWorkshop"]["WorkshopItemsInstalled"][id]["manifest"].as_str().context("Steam has not recorded this installed map's revision. Finish or verify its Steam download.")?;
    let manifest = workshop::item_id(manifest)?;
    ensure!(
        matches.is_empty() || matches.contains(&manifest),
        "Several historical uploads match the installed map. Choose the exact upload under Maps."
    );
    Ok(Some(Revision {
        manifest,
        source: "Steam installed upload",
        local_ready: true,
    }))
}
pub fn resolve(id: &str, selected: &BTreeMap<String, String>) -> Result<Revision> {
    let id = workshop::item_id(id)?;
    let file = backend::root().join("map-file-cache.json");
    let mut cache = VerifiedFiles::load(&file);
    let result = local(
        &workshop::steam_libraries(),
        &id,
        &workshop::library(),
        selected,
        &mut cache,
    );
    let _ = cache.save(&file);
    if let Some(revision) = result? {
        return Ok(revision);
    }
    if let Some(explicit) = selected.get(&id) {
        return Ok(Revision {
            manifest: workshop::item_id(explicit)?,
            source: "last prepared upload (local Steam content missing)",
            local_ready: false,
        });
    }
    // A new in-game selection with no installed bytes means Steam's current
    // upload. Report this choice; never replace an identified installed revision.
    let current = workshop::metadata(&id)?;
    let manifest = current
        .versions
        .first()
        .context("Steam did not provide a downloadable revision for this map.")?
        .content_id
        .clone();
    Ok(Revision {
        manifest,
        source: "Steam current upload (not installed locally yet)",
        local_ready: false,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_revision_ignores_latest_and_date_hints() {
        let dir =
            std::env::temp_dir().join(format!("commons-steam-revision-{}", uuid::Uuid::new_v4()));
        let target = dir.join("steamapps/workshop/content/555160/123");
        fs::create_dir_all(&target).unwrap();
        fs::write(
            target.join("WindowsNoEditor.pak"),
            b"actual installed bytes",
        )
        .unwrap();
        fs::write(dir.join("steamapps/workshop/appworkshop_555160.acf"),r#""AppWorkshop" { "WorkshopItemsInstalled" { "123" { "manifest" "456" } } "WorkshopItemDetails" { "123" { "manifest" "999" } } }"#).unwrap();
        let r = local(
            &[dir.clone(), dir.join(".")],
            "123",
            &[],
            &BTreeMap::new(),
            &mut VerifiedFiles::default(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(r.manifest, "456");
        #[cfg(unix)]
        {
            let alias = dir.with_extension("alias");
            std::os::unix::fs::symlink(&dir, &alias).unwrap();
            let r = local(
                &[dir.clone(), alias.clone()],
                "123",
                &[],
                &BTreeMap::new(),
                &mut VerifiedFiles::default(),
            )
            .unwrap()
            .unwrap();
            assert_eq!(r.manifest, "456");
            fs::remove_file(alias).unwrap();
        }
        // Truly distinct installations must still fail rather than guess a revision.
        let other = dir.with_extension("other");
        let other_target = other.join("steamapps/workshop/content/555160/123");
        fs::create_dir_all(&other_target).unwrap();
        fs::write(other_target.join("WindowsNoEditor.pak"), b"other revision").unwrap();
        assert!(
            local(
                &[dir.clone(), other.clone()],
                "123",
                &[],
                &BTreeMap::new(),
                &mut VerifiedFiles::default()
            )
            .is_err()
        );
        fs::remove_dir_all(other).unwrap();
        let pending = dir.join("steamapps/workshop/downloads/555160/123");
        fs::create_dir_all(pending).unwrap();
        assert!(
            local(
                &[dir.clone(), dir.join(".")],
                "123",
                &[],
                &BTreeMap::new(),
                &mut VerifiedFiles::default()
            )
            .is_err()
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn vdf_rejects_incomplete_or_ambiguous_metadata() {
        for s in [r#""AppWorkshop" { "a" "b""#, r#""a" "b" "a" "c""#] {
            assert!(vdf(s).is_err())
        }
    }
}

fn exact_title_ids(label: &str, maps: &[MapItem]) -> BTreeSet<String> {
    maps.iter()
        .filter(|m| m.title.trim().eq_ignore_ascii_case(label.trim()))
        .filter_map(|m| workshop::item_id(&m.id).ok())
        .collect()
}
/// Resolve the actual in-game display label, never a fuzzy internal-name guess.
pub fn resolve_label(label: &str, preferred: &BTreeMap<String, String>) -> Result<String> {
    let label = label.trim();
    ensure!(
        !label.is_empty() && label.len() <= 120 && !label.chars().any(char::is_control),
        "The selected map label is invalid."
    );
    let explicit: Vec<_> = exact_title_ids(label, &workshop::library())
        .into_iter()
        .filter(|id| preferred.contains_key(id))
        .collect();
    if explicit.len() == 1 {
        let verified = workshop::metadata(&explicit[0])?;
        ensure!(
            verified.title.trim().eq_ignore_ascii_case(label),
            "Steam's map title changed. Refresh the map selection and try again."
        );
        return Ok(explicit[0].clone());
    }
    let mut matches = BTreeSet::new();
    let mut complete = false;
    for page in 1..=5 {
        let result = workshop::search(label, page)?;
        matches.extend(exact_title_ids(label, &result.items));
        if result.items.is_empty() || result.total_pages.is_some_and(|pages| page >= pages) {
            complete = true;
            break;
        }
    }
    ensure!(
        complete,
        "Steam returned too many matching maps. Select the exact Workshop item under Maps first."
    );
    ensure!(
        matches.len() == 1,
        "Steam could not uniquely identify the selected map by its title. Select its exact Workshop item under Maps first."
    );
    let id = matches.into_iter().next().unwrap();
    let verified = workshop::metadata(&id)?;
    ensure!(
        verified.title.trim().eq_ignore_ascii_case(label),
        "Steam's map title changed. Refresh the map selection and try again."
    );
    Ok(id)
}
#[cfg(test)]
mod label_tests {
    use super::*;
    #[test]
    fn display_label_matching_is_exact_and_duplicate_titles_remain_ambiguous() {
        let a = MapItem {
            id: "2663184683".into(),
            title: "Sandbox gm_construct".into(),
            ..Default::default()
        };
        let b = MapItem {
            id: "2832291172".into(),
            title: "Sandbox gm_flatgrass".into(),
            ..Default::default()
        };
        assert_eq!(
            exact_title_ids("Sandbox gm_construct", &[a.clone(), b.clone()])
                .into_iter()
                .collect::<Vec<_>>(),
            vec!["2663184683"]
        );
        assert!(exact_title_ids("Toolgun", &[a.clone(), b.clone()]).is_empty());
        let duplicate = MapItem {
            id: "123".into(),
            title: a.title.clone(),
            ..Default::default()
        };
        assert_eq!(exact_title_ids(&a.title, &[a.clone(), duplicate]).len(), 2);
    }
}

#[cfg(test)]
mod live_label_test {
    #[test]
    #[ignore = "queries official Steam metadata for a user-requested label"]
    fn resolve_live_selection_label() {
        let label = std::env::var("COMMONS_SELECTION_TITLE").expect("Selection label required");
        let id = super::resolve_label(&label, &Default::default()).unwrap();
        println!("Resolved selected Workshop ID: {id}");
    }
}
