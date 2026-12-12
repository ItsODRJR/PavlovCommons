use serde::{Deserialize, Serialize};

pub const DEFAULT_COMMUNITY: &str = "https://pavlov.itsodrjr.dev";
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Build {
    Update28,
    Update23,
    Update22,
}
impl Build {
    pub const ALL: [Self; 3] = [Self::Update28, Self::Update23, Self::Update22];
    pub fn client_inventory(self) -> &'static str {
        match self {
            Self::Update22 => include_str!("../../config/update22-client-manifest.json"),
            Self::Update23 => include_str!("../../config/update23-client-manifest.json"),
            Self::Update28 => include_str!("../../config/update28-client-manifest.json"),
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Update28 => "update28",
            Self::Update22 => "update22",
            Self::Update23 => "update23",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Update28 => "Update 28",
            Self::Update22 => "Update 22",
            Self::Update23 => "Update 23",
        }
    }
    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Update28 => "January 2022 · Recommended",
            Self::Update22 => "November 2019 · Classic",
            Self::Update23 => "June 2020 - Experimental",
        }
    }
    pub fn date(self) -> i64 {
        match self {
            Self::Update28 => 1642982400,
            Self::Update22 => 1572915600,
            Self::Update23 => 1592500941,
        }
    }
    pub fn manifest(self) -> &'static str {
        match self {
            Self::Update28 => "2934106283677526882",
            Self::Update22 => "5248439082244650066",
            Self::Update23 => "5118327684760906906",
        }
    }
    pub fn server_manifest(self) -> &'static str {
        match self {
            Self::Update28 => "6227886927471103421",
            Self::Update22 => "7227586504867893056",
            Self::Update23 => "3173613880794155288",
        }
    }
    pub fn exe_hash(self) -> &'static str {
        match self {
            Self::Update28 => "46c115f1b065f34e11a3edbc9b966fe4a3092d60ed6bd04afc48389dd51e8b9c",
            Self::Update22 => "2613a4317c149ed5cfa141a5a61ba33282a3513ce397a7cebe5abeff3d2265ad",
            Self::Update23 => "4fadbb5d1fc72030533563ed9fada6b1abf430887b25a2a3f3999c3aaa79ceab",
        }
    }
    pub fn steam_hash(self) -> &'static str {
        match self {
            Self::Update28 => "a178f19a516023efc3cc30b1e90fbeda838d08d4f1fa006b895608d67fa60eac",
            Self::Update22 => "f1eb582e607a1e43cdb1654bfb7cb29ad46f6728b3fb89a14f7727e0e8daab69",
            Self::Update23 => "f1eb582e607a1e43cdb1654bfb7cb29ad46f6728b3fb89a14f7727e0e8daab69",
        }
    }
    pub fn server_hash(self) -> &'static str {
        match self {
            Self::Update28 => "67f625779f0459625935b9c4a85d26c964c4ea34e61537f911f349b1690f0c2e",
            Self::Update22 => "6f4a36d6d9571d61905710d0ec577c84268e6f3031fdb5e5cbc423c90fdc995d",
            Self::Update23 => "f03c0014ed3c28863abfa7d4929001527b95a5efcfa68f9300e89fd1961582f0",
        }
    }
}


#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub selected: Build,
    pub folders: BTreeMap<String, PathBuf>,
    pub library: PathBuf,
    pub directory: String,
    pub master28: String,
    pub master22: String,
    pub master23: String,
    pub steam_username: String,
    pub downloader: Option<PathBuf>,
    pub download_connections: u8,
    pub use_steam_client_downloads: bool,
    pub history_helper: Option<PathBuf>,
    pub managed_root: Option<PathBuf>,
    pub install_prompt_seen: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            selected: Build::Update28,
            folders: BTreeMap::new(),
            library: data_root().join("Library"),
            directory: DEFAULT_COMMUNITY.into(),
            master28: DEFAULT_COMMUNITY.into(),
            master22: DEFAULT_COMMUNITY.into(),
            master23: DEFAULT_COMMUNITY.into(),
            steam_username: String::new(),
            downloader: None,
            download_connections: 8,
            use_steam_client_downloads: false,
            history_helper: None,
            managed_root: None,
            install_prompt_seen: false,
        }
    }
}
impl Settings {
    pub fn use_community(&mut self, address: &str) {
        let address = address.trim().trim_end_matches('/').to_owned();
        self.directory = address.clone();
        self.master28 = address.clone();
        self.master23 = address.clone();
        self.master22 = address;
    }
    pub fn migrate_default_community(&mut self) -> bool {
        let matches = |value: &str, port: u16| {
            let value = value.trim_end_matches('/');
            value == format!("http://127.0.0.1:{port}")
                || value == format!("http://localhost:{port}")
        };
        if matches(&self.directory, 3000)
            && (matches(&self.master28, 3107) || self.master28 == DEFAULT_COMMUNITY)
            && (matches(&self.master22, 3111) || self.master22 == DEFAULT_COMMUNITY)
        {
            self.use_community(DEFAULT_COMMUNITY);
            return true;
        }
        false
    }
    pub fn master(&self, b: Build) -> &str {
        match b {Build::Update28 => &self.master28, Build::Update23 => &self.master23, Build::Update22 => &self.master22}
    }
    pub fn folder(&self, b: Build) -> PathBuf {
        self.folders
            .get(b.key())
            .cloned()
            .unwrap_or_else(|| self.library.join("Builds").join(b.key()).join(b.manifest()))
    }
}
pub fn data_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("PavlovCommons")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapVersion {
    pub content_id: String,
    pub timestamp: i64,
    #[serde(default)]
    pub folder: Option<PathBuf>,
}
impl MapVersion {
    pub fn date_hint(&self) -> Option<Build> {
        if self.timestamp <= 0 {
            return None;
        }
        Build::ALL
            .into_iter()
            .min_by_key(|build| (self.timestamp as i128 - build.date() as i128).abs())
    }
    pub fn picker_label(&self) -> String {
        match self.date_hint() {
            Some(Build::Update22) => format!("{} (U22)", self.date()),
            Some(Build::Update28) => format!("{} (U28)", self.date()),
            Some(Build::Update23) => format!("{} (U23)", self.date()),
            None => self.date(),
        }
    }
    pub fn date(&self) -> String {
        chrono::DateTime::from_timestamp(self.timestamp, 0)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%b %d, %Y")
                    .to_string()
            })
            .unwrap_or_else(|| "Date unknown".into())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct MapItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub availability: String,
    #[serde(default)]
    pub versions: Vec<MapVersion>,
    #[serde(default)]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author_id: Option<String>,
    #[serde(default)]
    pub created_at: Option<i64>,
    #[serde(default)]
    pub updated_at: Option<i64>,
    #[serde(default)]
    pub file_size: Option<u64>,
    #[serde(default)]
    pub tags: Vec<String>,
}
impl MapItem {
    pub fn suggested(&self, build: Build) -> Option<usize> {
        self.versions
            .iter()
            .enumerate()
            .filter(|(_, v)| v.timestamp <= build.date())
            .max_by_key(|(_, v)| v.timestamp)
            .map(|(i, _)| i)
    }
    pub fn tested(&self, build: Build, v: &MapVersion) -> bool {
        // Maintainer evidence only. Dates and host reports cannot promote this.
        self.id == "1773275497" && v.content_id == "5120556982375226963" && build == Build::Update22
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub build: String,
    pub address: String,
    pub players: Option<u64>,
    pub capacity: Option<u64>,
    pub online: bool,
    pub reporting: bool,
    pub last_report: Option<i64>,
    pub current_map: Option<String>,
    pub join_instructions: Option<String>,
    #[serde(default)]
    pub server_version: Option<String>,
    #[serde(default)]
    pub configured_server_version: Option<String>,
    #[serde(default)]
    pub owner_steam_name: Option<String>,
    #[serde(default)]
    pub owner_steam_id: Option<String>,
    #[serde(default)]
    pub heartbeat_ttl_ms: u64,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub rotation: Vec<ServerMap>,
    #[serde(default)]
    pub connection_mode: String,
    #[serde(default)]
    pub reachability: String,
    #[serde(default)]
    pub join_status: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServerMap {
    pub id: String,
    pub title: String,
    pub mode: String,
    #[serde(default)]
    pub content_id: Option<String>,
}
impl Server {
    pub fn status_label(&self) -> &'static str {
        if !self.fresh() {
            "Unavailable"
        } else if self.online {
            "Online"
        } else {
            "Unknown"
        }
    }

    pub fn matches(&self, b: Build) -> bool {
        let value = self.build.trim().to_lowercase();
        value == b.key()
            || value == b.title().to_lowercase()
            || value == format!("original pcvr {}", b.title().to_lowercase())
            || (b == Build::Update28 && value == "original pcvr update 28 hotfix 2")
    }
    pub fn fresh(&self) -> bool {
        self.reporting
            && self.last_report.is_some_and(|t| {
                let age = chrono::Utc::now().timestamp_millis() - t;
                (0..if self.heartbeat_ttl_ms == 0 {
                    90000
                } else {
                    self.heartbeat_ttl_ms as i64
                })
                    .contains(&age)
            })
    }
}
pub fn population(servers: &[Server], b: Build) -> String {
    let online: Vec<_> = servers
        .iter()
        .filter(|s| s.matches(b) && s.online && s.fresh())
        .collect();
    if online.is_empty() {
        return "Players unavailable".into();
    }
    let known: Vec<_> = online.iter().filter_map(|s| s.players).collect();
    if known.is_empty() {
        return "Players unavailable".into();
    }
    let n: u64 = known.iter().sum();
    if known.len() < online.len() {
        format!("{n}+ players")
    } else {
        format!("{n} players")
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Host {
    pub id: String,
    pub name: String,
    pub build: Build,
    pub folder: PathBuf,
    pub port: u16,
    pub capacity: u8,
    pub mode: String,
    // Missing fields in existing profiles retain their working direct connection.
    #[serde(default)]
    pub connection: ConnectionMode,
    pub rotation: Vec<HostMap>,
    #[serde(default)]
    pub listing_url: Option<String>,
    #[serde(default)]
    pub listing_published: Option<bool>,
    #[serde(default)]
    pub build_folders: BTreeMap<String, PathBuf>,
}
impl Host {
    pub fn is_published(&self) -> bool {
        self.listing_url.is_some() && self.listing_published.unwrap_or(false)
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionMode {
    Relay,
    #[default]
    Direct,
}
impl ConnectionMode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Relay => "relay",
            Self::Direct => "direct",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Relay => "Automatic relay",
            Self::Direct => "Direct connection",
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct HostMap {
    pub id: String,
    pub title: String,
    pub content_id: String,
    pub folder: PathBuf,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_host_profiles_keep_direct_connections() {
        let h:Host=serde_json::from_value(serde_json::json!({"id":"saved","name":"Saved server","build":"Update22","folder":"saved","port":17828,"capacity":8,"mode":"CUSTOM","rotation":[]})).unwrap();
        assert_eq!(h.connection, ConnectionMode::Direct);
    }
    #[test]
    fn publication_state_survives_restart_without_losing_listing_identity() {
        let mut h:Host=serde_json::from_value(serde_json::json!({"id":"saved","name":"Saved server","build":"Update22","folder":"saved","port":17828,"capacity":8,"mode":"CUSTOM","rotation":[],"listing_url":"https://community.example/servers/stable"})).unwrap();
        // A remembered URL alone is not proof of a published listing.
        assert!(!h.is_published());
        h.listing_published = Some(false);
        let restored: Host = serde_json::from_value(serde_json::to_value(&h).unwrap()).unwrap();
        assert!(!restored.is_published());
        assert_eq!(restored.listing_url, h.listing_url);
        h.listing_published = Some(true);
        assert!(h.is_published());
        h.listing_url = None;
        assert!(!h.is_published());
    }
    #[test]
    fn new_relay_servers_stay_unpublished_across_restart() {
        for build in Build::ALL {
            let host = crate::hosting::create(
                &Settings::default(),
                "Private server",
                build,
                17828,
                10,
                vec![],
            )
            .unwrap();
            let restored: Host =
                serde_json::from_value(serde_json::to_value(host).unwrap()).unwrap();
            assert_eq!(restored.connection, ConnectionMode::Relay);
            assert_eq!(restored.listing_published, Some(false));
            assert!(!restored.is_published());
            assert!(restored.listing_url.is_none());
        }
    }
    #[test]
    fn simple_status_never_promotes_unknown_or_stale_reports() {
        let mut server = Server {
            reporting: true,
            last_report: Some(chrono::Utc::now().timestamp_millis()),
            ..Default::default()
        };
        assert_eq!(server.status_label(), "Unknown");
        server.online = true;
        assert_eq!(server.status_label(), "Online");
        server.last_report = Some(0);
        assert_eq!(server.status_label(), "Unavailable");
    }
    #[test]
    fn default_community_is_shared_and_legacy_migration_preserves_installs() {
        let fresh = Settings::default();
        assert_eq!(fresh.directory, DEFAULT_COMMUNITY);
        for b in Build::ALL {
            assert_eq!(fresh.master(b), DEFAULT_COMMUNITY);
        }
        let mut old = Settings {
            directory: "http://127.0.0.1:3000".into(),
            master28: "http://127.0.0.1:3107".into(),
            master22: "http://127.0.0.1:3111".into(),
            ..Default::default()
        };
        old.folders
            .insert("update22".into(), PathBuf::from("existing-game"));
        assert!(old.migrate_default_community());
        assert_eq!(old.folder(Build::Update22), PathBuf::from("existing-game"));
        assert_eq!(old.master(Build::Update22), DEFAULT_COMMUNITY);
        assert!(!old.migrate_default_community());
        old.use_community("https://another.example/");
        assert!(!old.migrate_default_community());
        assert_eq!(old.master(Build::Update28), "https://another.example");
        old.directory = "http://localhost:3000".into();
        assert!(!old.migrate_default_community()); // An intentional custom game endpoint is retained.
    }
    #[test]
    fn dates_are_suggestions_not_compatibility() {
        let m = MapItem {
            id: "999".into(),
            title: "Other map".into(),
            availability: String::new(),
            versions: vec![
                MapVersion {
                    content_id: "11".into(),
                    timestamp: 1,
                    folder: None,
                },
                MapVersion {
                    content_id: "12".into(),
                    timestamp: i64::MAX,
                    folder: None,
                },
            ],
            ..Default::default()
        };
        assert_eq!(m.suggested(Build::Update22), Some(0));
        assert!(!m.tested(Build::Update22, &m.versions[0]));
    }
    #[test]
    fn counts_do_not_invent_zero_or_mix_builds() {
        let s = Server {
            build: "Update 22".into(),
            online: true,
            reporting: true,
            last_report: Some(chrono::Utc::now().timestamp_millis()),
            ..Default::default()
        };
        assert_eq!(
            population(&[s.clone()], Build::Update22),
            "Players unavailable"
        );
        assert_eq!(population(&[s], Build::Update28), "Players unavailable");
    }
}

#[cfg(test)]
mod version_hint_tests {
    use super::*;
    #[test]
    fn date_hints_cover_old_maps_and_post_u28_legacy_uploads_without_claiming_compatibility() {
        let version = |timestamp| MapVersion {
            content_id: "123".into(),
            timestamp,
            folder: None,
        };
        assert_eq!(version(1567641600).date_hint(), Some(Build::Update22));
        assert_eq!(version(1642636800).date_hint(), Some(Build::Update28));
        assert_eq!(
            version(Build::Update28.date()).date_hint(),
            Some(Build::Update28)
        );
        assert_eq!(version(1796000000).date_hint(), Some(Build::Update28));
        assert_eq!(version(i64::MAX).date_hint(), Some(Build::Update28));
        assert_eq!(version(0).date_hint(), None);
        assert!(version(1642636800).picker_label().ends_with("(U28)"));
        assert!(!MapItem::default().tested(Build::Update28, &version(1796000000)));
    }
}

#[cfg(test)]
mod update23_tests {
    use super::*;
    #[test]
    fn update23_has_separate_verified_inventory_and_saved_selections() {
        let inventory:serde_json::Value=serde_json::from_str(Build::Update23.client_inventory()).unwrap();
        assert_eq!(inventory["manifestId"],Build::Update23.manifest());
        assert_eq!(inventory["files"].as_array().unwrap().len(),124);
        assert_ne!(Build::Update23.exe_hash(),Build::Update22.exe_hash());
        assert_ne!(Build::Update23.server_hash(),Build::Update22.server_hash());
        assert_eq!(Build::Update23.steam_hash(),Build::Update22.steam_hash());
        let old:Settings=serde_json::from_value(serde_json::json!({"selected":"Update22"})).unwrap();
        assert_eq!(old.selected,Build::Update22);
        assert_ne!(old.folder(Build::Update23),old.folder(Build::Update22));
        let mut settings=old;settings.use_community("https://other.example");
        for b in Build::ALL {assert_eq!(settings.master(b),"https://other.example");}
        assert!(MapVersion{content_id:"1".into(),timestamp:Build::Update23.date(),folder:None}.picker_label().ends_with("(U23)"));
        assert!(!Server{build:"update22".into(),..Default::default()}.matches(Build::Update23));
    }
    #[test]
    #[ignore = "reads the owned Update 23 installation after Steam acquisition"]
    fn verify_owned_update23_installation() {
        let folder=std::path::PathBuf::from(std::env::var_os("COMMONS_U23_FOLDER").expect("Set owned installation"));
        crate::backend::validate_build(&folder,Build::Update23).unwrap();
    }
}
