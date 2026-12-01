//! Reviewed server requirements and resumable preparation, never guessed map versions.
use crate::{backend as api, model::*, tasks, workshop};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::mpsc::Sender,
};
#[derive(Clone, Serialize, Deserialize)]
pub enum Action {
    Map(MapItem, MapVersion),
    Lobby(Build),
    Play(Build),
    Install(Build),
    Repair(Build),
    Prepare(Server),
}
#[derive(Clone)]
pub struct Plan {
    pub build: Build,
    pub maps: Vec<ServerMap>,
}
pub struct Prepared {
    pub build: Build,
    pub maps: Vec<MapItem>,
    pub server: Server,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub favorites: BTreeSet<String>,
    pub recent: Vec<Recent>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Recent {
    pub community: String,
    pub id: String,
    pub name: String,
    pub build: Build,
    pub time: i64,
}
impl Preferences {
    pub fn key(community: &str, id: &str) -> String {
        format!("{}#{id}", community.trim_end_matches('/'))
    }
    pub fn favorite(&self, community: &str, id: &str) -> bool {
        self.favorites.contains(&Self::key(community, id))
    }
    pub fn toggle(&mut self, community: &str, id: &str) {
        let key = Self::key(community, id);
        if !self.favorites.remove(&key) {
            self.favorites.insert(key);
        }
    }
    pub fn remember(&mut self, community: &str, server: &Server, build: Build) {
        self.recent
            .retain(|r| r.community != community || r.id != server.id);
        self.recent.insert(
            0,
            Recent {
                community: community.into(),
                id: server.id.clone(),
                name: server.name.clone(),
                build,
                time: chrono::Utc::now().timestamp_millis(),
            },
        );
        self.recent.truncate(10);
    }
}
pub fn plan(server: &Server) -> Result<Plan> {
    let build = Build::ALL
        .into_iter()
        .find(|b| server.matches(*b))
        .context("The host hasn't specified a supported game build.")?;
    ensure!(
        server.rotation.len() <= 50,
        "This server lists too many required maps. Ask the host to shorten its rotation."
    );
    let mut versions = BTreeMap::new();
    let mut maps = Vec::new();
    for map in &server.rotation {
        workshop::item_id(&map.id)?;
        let content=map.content_id.as_deref().context("The host hasn't specified exact map versions. Ask the host to update its listing before preparing this server.")?;
        workshop::item_id(content)?;
        if let Some(old) = versions.insert(map.id.clone(), content.to_owned()) {
            ensure!(
                old == content,
                "This rotation requests two different versions of the same map."
            );
            continue;
        }
        maps.push(map.clone());
    }
    if let Some(current) = server
        .current_map
        .as_deref()
        .and_then(|v| v.strip_prefix("UGC"))
    {
        ensure!(
            maps.iter().any(|m| m.id == current),
            "The current Workshop map isn't included in the host's versioned rotation. Ask the host to update the listing."
        );
    }
    Ok(Plan { build, maps })
}
pub fn prepare(settings: &Settings, server: &Server, notice: &Sender<String>) -> Result<Prepared> {
    tasks::check()?;
    ensure!(
        !api::running("Pavlov-Win64-Shipping.exe")
            && !api::running("Pavlov-Community-Probe-b1c818da.exe")
            && !api::running("Pavlov-Community-Selection-0b634c3f.exe")
            && !api::running("Pavlov-Community-Progress-f4334402.exe")
            && !api::running("Pavlov-Community-Ready-5583cf6d.exe"),
        "Close Pavlov before preparing a server's game and map files."
    );
    let expected = plan(server)?;
    let _ = notice.send("Checking the server's current requirements…".into());
    let current = api::servers(settings)?
        .into_iter()
        .find(|s| s.id == server.id)
        .context("This server is no longer listed. Refresh the server browser.")?;
    ensure!(
        current.online && current.fresh(),
        "This server isn't reporting online. Refresh it before trying again."
    );
    let actual = plan(&current)?;
    ensure!(
        actual.build == expected.build
            && actual
                .maps
                .iter()
                .map(|m| (&m.id, &m.content_id))
                .eq(expected.maps.iter().map(|m| (&m.id, &m.content_id))),
        "The host changed its requirements. Review the server again before downloading."
    );
    if api::validate_build(&settings.folder(actual.build), actual.build).is_err() {
        let _ = notice.send(format!("Installing or repairing {}…", actual.build.title()));
        api::install_build(settings, actual.build, notice)?;
    }
    let mut maps = workshop::library();
    let mut selection = BTreeMap::new();
    for entry in actual.maps {
        tasks::check()?;
        let content = entry.content_id.clone().unwrap();
        let mut map = maps
            .iter()
            .find(|m| m.id == entry.id)
            .cloned()
            .unwrap_or_else(|| MapItem {
                id: entry.id.clone(),
                title: entry.title.clone(),
                ..Default::default()
            });
        if !map.versions.iter().any(|v| v.content_id == content) {
            map.versions.push(MapVersion {
                content_id: content.clone(),
                timestamp: 0,
                folder: None,
            });
        }
        let version = map
            .versions
            .iter()
            .find(|v| v.content_id == content)
            .unwrap()
            .clone();
        let _ = notice.send(format!("Preparing {}…", map.title));
        let downloaded = workshop::download_map(settings, &map, &version, notice)?;
        if let Some(saved) = maps.iter_mut().find(|m| m.id == entry.id) {
            *saved = downloaded;
        } else {
            maps.push(downloaded);
        }
        api::save_recoverable(&api::root().join("maps.json"), &maps)?;
        selection.insert(entry.id, content);
    }
    tasks::check()?;
    let _ = notice.send("Files ready. Starting the game…".into());
    api::launch(settings, actual.build, &maps, &selection, notice)?;
    Ok(Prepared {
        build: actual.build,
        maps,
        server: current,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn server() -> Server {
        Server {
            id: "stable".into(),
            build: "Original PCVR Update 22".into(),
            rotation: vec![ServerMap {
                id: "123".into(),
                title: "Town".into(),
                mode: "CUSTOM".into(),
                content_id: Some("456".into()),
            }],
            ..Default::default()
        }
    }
    #[test]
    fn exact_versions_are_required_and_duplicates_cannot_change_them() {
        let mut s = server();
        assert_eq!(plan(&s).unwrap().build, Build::Update22);
        s.rotation.push(s.rotation[0].clone());
        assert_eq!(plan(&s).unwrap().maps.len(), 1);
        s.rotation[1].content_id = Some("789".into());
        assert!(plan(&s).is_err());
        s.rotation.truncate(1);
        s.rotation[0].content_id = None;
        assert!(plan(&s).is_err());
    }
    #[test]
    fn active_workshop_map_must_have_a_pinned_revision() {
        let mut s = server();
        s.current_map = Some("UGC999".into());
        assert!(plan(&s).is_err());
        s.build = "unknown".into();
        assert!(plan(&s).is_err());
    }
    #[test]
    fn favorites_follow_identity_and_are_community_scoped() {
        let mut p = Preferences::default();
        let mut s = server();
        p.toggle("https://a.test", &s.id);
        s.address = "8.8.8.8:7777".into();
        assert!(p.favorite("https://a.test", &s.id));
        assert!(!p.favorite("https://b.test", &s.id));
        p.remember("https://a.test", &s, Build::Update22);
        p.remember("https://a.test", &s, Build::Update22);
        assert_eq!(p.recent.len(), 1);
    }
    #[test]
    fn build_names_do_not_match_other_updates_or_ambiguous_labels() {
        let mut s = server();
        s.build = "Original PCVR Update 28 Hotfix 2".into();
        assert_eq!(plan(&s).unwrap().build, Build::Update28);
        for name in ["Update 220", "Update 28 / Update 22", "unknown"] {
            s.build = name.into();
            assert!(plan(&s).is_err());
        }
    }
}
