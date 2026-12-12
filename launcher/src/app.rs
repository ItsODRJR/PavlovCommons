use crate::{backend as api, hosting, model::*, workshop};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

const INK: Color32 = Color32::from_rgb(222, 232, 242);
const MUTED: Color32 = Color32::from_rgb(151, 169, 187);
const ACCENT: Color32 = Color32::from_rgb(42, 213, 225);
const PAPER: Color32 = Color32::from_rgb(12, 21, 37);
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Library,
    Builds,
    Maps,
    Servers,
    Host,
    Settings,
}
enum Event {
    SteamAccount(String,crate::native_lobbies::Account),
    Installed(Build, PathBuf),
    BuildCatalog(String, anyhow::Result<crate::build_catalog::Catalog>),
    Maps(workshop::SearchPage),
    Map(MapItem),
    Servers(String, Vec<Server>),
    ServersError(String, String),
    Done(String),
    Error(String),
    MapMetadata(MapItem),
    MapHistory(MapItem),
    MapFailure(String, String),
    Preview(String, egui::ColorImage),
    PreviewFailure(String),
    Prepared(Box<crate::flow::Prepared>),
    LauncherInstalled(PathBuf),
    Release(Option<crate::updates::Release>, String),
    UpdateReady,
}
#[derive(Clone)]
struct HostEditor {
    original: Option<Host>,
    name: String,
    build: Build,
    port: u16,
    capacity: u8,
    mode: String,
    connection: ConnectionMode,
    rotation: Vec<HostMap>,
    picker: bool,
    replace: Option<usize>,
}
impl HostEditor {
    fn new(build: Build) -> Self {
        Self {
            original: None,
            name: "My community server".into(),
            build,
            port: if build == Build::Update28 {
                17828
            } else {
                17822
            },
            capacity: 8,
            mode: "TDM".into(),
            connection: ConnectionMode::Relay,
            rotation: vec![],
            picker: false,
            replace: None,
        }
    }
    fn existing(host: Host) -> Self {
        Self {
            name: host.name.clone(),
            build: host.build,
            port: host.port,
            capacity: host.capacity,
            mode: host.mode.clone(),
            connection: host.connection,
            rotation: host.rotation.clone(),
            original: Some(host),
            picker: false,
            replace: None,
        }
    }
    fn add(&mut self, map: HostMap) {
        if let Some(index) = self.replace.take().filter(|i| *i < self.rotation.len()) {
            self.rotation[index] = map;
        } else {
            self.rotation.push(map);
        }
        self.picker = false;
    }
}
pub struct Launcher {
    join_failure: Option<(Build, crate::join_feedback::Failure)>,
    seen_join_failures: BTreeSet<String>,
    last_join_failure_poll: Instant,
    account: Option<crate::native_lobbies::Account>,
    account_base: String,
    add_build_open: bool,
    build_catalog: crate::build_catalog::Catalog,
    catalog_loading: bool,
    catalog_message: String,
    brand_logo: egui::TextureHandle,
    build_covers: [egui::TextureHandle;3],
    settings: Settings,
    page: Page,
    maps: Vec<MapItem>,
    results: Vec<MapItem>,
    selected_map: Option<String>,
    version: Option<String>,
    selections: BTreeMap<String, BTreeMap<String, String>>,
    servers: Vec<Server>,
    hosts: Vec<Host>,
    query: String,
    search_page: u32,
    saved_only: bool,
    status: String,
    error: bool,
    busy: bool,
    events: Receiver<Event>,
    send: Sender<Event>,
    notices: Receiver<String>,
    notice_send: Sender<String>,
    ctx: egui::Context,
    last_servers: Instant,
    host_editor: Option<HostEditor>,
    delete_host: Option<String>,
    console_host: Option<String>,
    publish_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    lobby_signin_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    console_text: String,
    last_console: Instant,
    total_pages: Option<u32>,
    total_maps: Option<u64>,
    loading_maps: BTreeSet<String>,
    previews: BTreeMap<String, egui::TextureHandle>,
    preview_requested: BTreeSet<String>,
    preview_errors: BTreeSet<String>,
    server_error: Option<String>,
    server_filter: String,
    server_all_builds: bool,
    server_online_only: bool,
    server_sort: u8,
    selected_server: Option<String>,
    install_build: Option<Build>,
    install_path: PathBuf,
    install_error: Option<String>,
    cancel_task: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    retry_action: Option<crate::flow::Action>,
    prepare_server: Option<Server>,
    preferences: crate::flow::Preferences,
    favorites_only: bool,
    launcher_install_dialog: bool,
    launcher_path: PathBuf,
    update_release: Option<crate::updates::Release>,
    update_message: String,
    checking_updates: bool,
    update_ready: bool,
    server_metadata_requested: BTreeSet<String>,
}
impl Launcher {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        crate::design::install_fonts(&ctx);
        let mut style = (*ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.override_text_color = None;
        style.visuals.panel_fill = PAPER;
        style.visuals.window_fill = Color32::from_rgb(25, 36, 50);
        style.visuals.selection.bg_fill = Color32::from_rgb(37, 74, 95);
        style.visuals.selection.stroke = egui::Stroke::new(1_f32, INK);
        style.spacing.item_spacing = Vec2::new(6., 5.);
        style.spacing.button_padding = Vec2::new(7., 3.);
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(13.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(13.));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(16.));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(11.));
        style.spacing.interact_size = Vec2::new(24., 23.);
        for widget in [
            &mut style.visuals.widgets.noninteractive,
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
            &mut style.visuals.widgets.open,
        ] {
            widget.corner_radius = egui::CornerRadius::ZERO;
        }
        style.visuals.window_corner_radius = egui::CornerRadius::ZERO;
        ctx.set_style(style);
        let (send, events) = mpsc::channel();
        let (notice_send, notices) = mpsc::channel();
        let logo = image::load_from_memory(include_bytes!("../../public/brand/icon-128.png"))
            .expect("Bundled logo is invalid")
            .to_rgba8();
        let brand_logo = ctx.load_texture(
            "commons-logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [logo.width() as usize, logo.height() as usize],
                logo.as_raw(),
            ),
            egui::TextureOptions::LINEAR,
        );
        let mut app = Self {
            join_failure: None,
            seen_join_failures: BTreeSet::new(),
            last_join_failure_poll: Instant::now(),
            account:None,
            account_base:String::new(),
            brand_logo,
            build_covers: crate::library_ui::covers(&ctx),
            settings: api::settings(),
            page: Page::Library,
            maps: workshop::library(),
            results: vec![],
            selected_map: None,
            version: None,
            selections: api::load_recoverable(&api::root().join("selections.json"))
                .unwrap_or_default(),
            servers: vec![],
            hosts: hosting::hosts(),
            query: String::new(),
            search_page: 1,
            add_build_open: false,
            build_catalog: crate::build_catalog::Catalog::bundled(),
            catalog_loading: false,
            catalog_message: String::new(),
            saved_only: false,
            status: "Ready".into(),
            error: false,
            busy: false,
            events,
            send,
            notices,
            notice_send,
            ctx,
            last_servers: Instant::now(),
            host_editor: None,
            delete_host: None,
            console_host: None,
            publish_cancel: None,
            lobby_signin_cancel: None,
            console_text: String::new(),
            last_console: Instant::now(),
            total_pages: None,
            total_maps: None,
            loading_maps: BTreeSet::new(),
            previews: BTreeMap::new(),
            preview_requested: BTreeSet::new(),
            preview_errors: BTreeSet::new(),
            server_error: None,
            server_filter: String::new(),
            server_all_builds: false,
            server_online_only: false,
            server_sort: 0,
            selected_server: None,
            install_build: None,
            install_path: PathBuf::new(),
            install_error: None,
            cancel_task: None,
            retry_action: api::load(&api::root().join("pending-action.json")).ok(),
            prepare_server: None,
            preferences: api::load_recoverable(&api::root().join("preferences.json"))
                .unwrap_or_default(),
            favorites_only: false,
            launcher_install_dialog: !api::settings().install_prompt_seen
                && api::settings().managed_root.is_none(),
            launcher_path: crate::updates::default_root(),
            update_release: None,
            update_message: String::new(),
            checking_updates: false,
            update_ready: false,
            server_metadata_requested: BTreeSet::new(),
        };
        app.refresh_servers();
        app.check_updates();
        let auto:bool=api::load(&api::root().join("auto-steam-signin.json")).unwrap_or(true);
        if auto && crate::steam_account::has_sdk() {app.connect_account();}
        else {std::thread::spawn(||{let _=crate::steam_account::start_steam();});}
        app
    }
    fn connect_account(&mut self) {
        if self.busy{return;}
        let _=api::save(&api::root().join("auto-steam-signin.json"),&true);
        let base=self.settings.directory.clone();let build=self.settings.selected;
        let cancel=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.lobby_signin_cancel=Some(cancel.clone());
        self.job("Connecting Steam…",move|notice|{
            crate::native_lobbies::sign_in(&base,build,&notice,&cancel)?;
            let account=crate::native_lobbies::account(&base).ok_or_else(||anyhow::anyhow!("Steam profile could not be loaded. Try Continue again."))?;
            Ok(Event::SteamAccount(base,account))
        });
    }
    fn disconnect_account(&mut self,change:bool) {
        self.account=None;self.page=Page::Library;
        let _=api::save(&api::root().join("auto-steam-signin.json"),&false);
        let base=self.settings.directory.clone();
        self.job("Signing out…",move|_|{
            crate::native_lobbies::sign_out_account(&base)?;
            if change {open::that("steam://open/main")?;}
            Ok(Event::Done(if change {"Switch accounts in Steam, then Continue."}else{"Signed out."}.into()))
        });
    }
    fn login_view(&mut self,ui:&mut egui::Ui) {
        ui.add_space((ui.available_height()*0.22).max(20.));
        ui.vertical_centered(|ui|{
            ui.add(egui::Image::new((self.brand_logo.id(),Vec2::splat(64.))));
            ui.add_space(12.);ui.heading("Connect Steam");
            ui.label("Use the account already signed in to the Steam app.");
            ui.add_space(12.);
            if self.busy {ui.spinner();ui.label("Connecting…");}
            else if crate::steam_account::has_sdk() {
                if ui.add_sized([190.,30.],egui::Button::new("Continue with Steam").fill(ACCENT)).clicked(){self.connect_account();}
            }else{
                ui.label("Install a game build to connect using its Steam files.");
                if ui.button("Install a game build").clicked(){self.page=Page::Builds;}
            }
        });
    }
    fn persist(&self) {
        let _ = api::save_recoverable(&api::root().join("preferences.json"), &self.preferences);
        let _ = api::save_recoverable(&api::root().join("settings.json"), &self.settings);
        let _ = api::save_recoverable(&api::root().join("maps.json"), &self.maps);
        let _ = api::save_recoverable(&api::root().join("selections.json"), &self.selections);
    }
    fn job<F>(&mut self, message: &str, f: F)
    where
        F: FnOnce(Sender<String>) -> anyhow::Result<Event> + Send + 'static,
    {
        self.start_job(None, message, f);
    }
    fn action_job<F>(&mut self, action: crate::flow::Action, message: &str, f: F)
    where
        F: FnOnce(Sender<String>) -> anyhow::Result<Event> + Send + 'static,
    {
        self.start_job(Some(action), message, f);
    }
    fn start_job<F>(&mut self, action: Option<crate::flow::Action>, message: &str, f: F)
    where
        F: FnOnce(Sender<String>) -> anyhow::Result<Event> + Send + 'static,
    {
        if self.busy {
            return;
        }
        self.retry_action = action.clone();
        if let Some(action) = action {
            let _ = api::save(&api::root().join("pending-action.json"), &action);
        }
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.cancel_task = Some(cancel.clone());
        self.busy = true;
        self.error = false;
        self.status = message.into();
        let tx = self.send.clone();
        let notices = self.notice_send.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            crate::tasks::attach(cancel);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(notices)));
            let e = match result {
                Ok(Ok(e)) => e,
                Ok(Err(e)) => Event::Error(e.to_string()),
                Err(_) => Event::Error(
                    "This task could not finish. Your saved library is safe. Try again.".into(),
                ),
            };
            let _ = tx.send(e);
            ctx.request_repaint();
        });
    }
    fn refresh_servers(&mut self) {
        let s = self.settings.clone();
        self.last_servers = Instant::now();
        let tx = self.send.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = match api::servers(&s) {
                Ok(servers) => Event::Servers(s.directory, servers),
                Err(e) => Event::ServersError(s.directory, e.to_string()),
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn receive(&mut self) {
        while let Ok(n) = self.notices.try_recv() {
            self.status = n;
        }
        while let Ok(e) = self.events.try_recv() {
            if !matches!(
                &e,
                Event::BuildCatalog(_, _)
                    | Event::Servers(_, _)
                    | Event::ServersError(_, _)
                    | Event::MapMetadata(_)
                    | Event::MapHistory(_)
                    | Event::MapFailure(_, _)
                    | Event::Preview(_, _)
                    | Event::PreviewFailure(_)
                    | Event::Release(_, _)
            ) {
                self.busy = false;
                self.cancel_task = None;
                if !matches!(&e, Event::Error(_)) {
                    self.retry_action = None;
                    let _ = std::fs::remove_file(api::root().join("pending-action.json"));
                }
            }
            match e {
                Event::SteamAccount(base,account)=>{
                    self.lobby_signin_cancel=None;
                    if self.settings.directory==base {
                        if let Some(url)=account.avatar_url.as_deref(){self.ensure_image(url.to_owned());}
                        self.account=Some(account);self.account_base=base;
                        self.status="Ready".into();self.error=false;self.page=Page::Library;
                        let build=self.settings.selected;let community=self.settings.master(build).to_owned();
                        if community.starts_with("https://") {
                            self.job("Preparing community connection…",move|_|{
                                crate::bridge::ensure_running(&community,build)?;
                                Ok(Event::Done("Ready".into()))
                            });
                        }
                    }
                }
                Event::BuildCatalog(community, result) => {
                    self.catalog_loading = false;
                    if community == self.settings.directory {
                        match result {
                            Ok(catalog) => {
                                self.build_catalog = catalog;
                                for (key,entry) in crate::build_catalog::Catalog::bundled().builds {
                                    self.build_catalog.builds.entry(key).or_insert(entry);
                                }
                                self.catalog_message =
                                    "Build catalog updated from your community.".into();
                            }
                            Err(_) => {
                                self.catalog_message = "Could not refresh. Bundled builds remain available; try Refresh again.".into();
                            }
                        }
                    }
                    continue;
                }
                Event::Prepared(result) => {
                    self.settings.selected = result.build;
                    self.maps = result.maps;
                    self.preferences.remember(
                        &self.settings.directory,
                        &result.server,
                        result.build,
                    );
                    self.status = format!(
                        "Game ready for {}. In Pavlov, open Community Servers and select it.",
                        result.server.name
                    );
                    self.page = Page::Library;
                }
                Event::LauncherInstalled(root) => {
                    self.settings.managed_root = Some(root);
                    self.settings.install_prompt_seen = true;
                    self.status =
                        "Launcher installed. Use the Pavlov Commons shortcut from now on.".into();
                }
                Event::Release(release, message) => {
                    self.checking_updates = false;
                    self.update_release = release;
                    self.update_message = message;
                    continue;
                }
                Event::UpdateReady => {
                    self.update_ready = true;
                    self.status = "Update ready. Restart the launcher when ready.".into();
                }
                Event::Installed(b, p) => {
                    self.settings.folders.insert(b.key().into(), p);
                    self.status = format!("{} is ready. Choose Play when you are.", b.title());
                }
                Event::Maps(result) => {
                    self.search_page = result.page;
                    self.total_pages = result.total_pages;
                    self.total_maps = result.total_count;
                    self.results = result.items;
                    self.saved_only = false;
                    self.status = "Workshop catalog updated.".into();
                    if self
                        .selected_map
                        .as_ref()
                        .is_none_or(|id| !self.results.iter().any(|m| &m.id == id))
                    {
                        if let Some(first) = self.results.first() {
                            self.select_map(first.id.clone());
                        }
                    }
                }
                Event::Map(map) => {
                    if let Some(m) = self.maps.iter_mut().find(|m| m.id == map.id) {
                        *m = map.clone()
                    } else {
                        self.maps.push(map.clone())
                    }
                    if let Some(i) = map.suggested(self.settings.selected) {
                        if self
                            .version
                            .as_ref()
                            .is_none_or(|v| !map.versions.iter().any(|x| &x.content_id == v))
                        {
                            self.version = Some(map.versions[i].content_id.clone())
                        }
                    }
                    self.status = "Map versions are ready.".into();
                }
                Event::MapMetadata(mut map) => {
                    if let Some(old) = self.maps.iter().find(|m| m.id == map.id) {
                        for version in &old.versions {
                            if !map
                                .versions
                                .iter()
                                .any(|v| v.content_id == version.content_id)
                            {
                                map.versions.push(version.clone());
                            } else if let Some(found) = map
                                .versions
                                .iter_mut()
                                .find(|v| v.content_id == version.content_id)
                            {
                                found.folder = version.folder.clone();
                            }
                        }
                    }
                    self.cache_map(map);
                    continue;
                }
                Event::MapHistory(map) => {
                    self.loading_maps.remove(&map.id);
                    if self.selected_map.as_ref() == Some(&map.id) {
                        if self
                            .version
                            .as_ref()
                            .is_none_or(|id| !map.versions.iter().any(|v| &v.content_id == id))
                        {
                            self.version = map
                                .suggested(self.settings.selected)
                                .map(|i| map.versions[i].content_id.clone());
                        }
                        self.status = "Map details ready.".into();
                    }
                    self.cache_map(map);
                    self.persist();
                    continue;
                }
                Event::MapFailure(id, error) => {
                    self.loading_maps.remove(&id);
                    if self.selected_map.as_ref() == Some(&id) {
                        self.status = error;
                        self.error = true;
                    }
                    continue;
                }
                Event::Preview(url, image) => {
                    self.previews.insert(
                        url.clone(),
                        self.ctx
                            .load_texture(url.clone(), image, egui::TextureOptions::LINEAR),
                    );
                    if self.previews.len() > 12 {
                        if let Some(old) = self.previews.keys().find(|u| **u != url).cloned() {
                            self.previews.remove(&old);
                            self.preview_requested.remove(&old);
                        }
                    }
                    continue;
                }
                Event::PreviewFailure(url) => {
                    self.preview_errors.insert(url);
                    continue;
                }
                Event::ServersError(community, message) => {
                    if community == self.settings.directory {
                        self.server_error = Some(message);
                    }
                    continue;
                }
                Event::Servers(community, s) => {
                    if community != self.settings.directory {
                        continue;
                    }
                    self.server_error = None;
                    self.servers = s;
                    // Reconcile legacy profiles and externally unpublished listings
                    // with the successful public directory snapshot, not URL presence.
                    if !self.busy {
                        let prefix =
                            format!("{}/servers/", self.settings.directory.trim_end_matches('/'));
                        for host in &mut self.hosts {
                            if let Some(id) = host
                                .listing_url
                                .as_deref()
                                .and_then(|url| url.strip_prefix(&prefix))
                            {
                                host.listing_published =
                                    Some(self.servers.iter().any(|server| server.id == id));
                            }
                        }
                    }
                    continue;
                }
                Event::Done(s) => {
                    self.publish_cancel = None;
                    self.lobby_signin_cancel = None;
                    self.status = s;
                    self.hosts = hosting::hosts();
                }
                Event::Error(s) => {
                    self.maps = workshop::library();
                    self.publish_cancel = None;
                    self.lobby_signin_cancel = None;
                    self.error = !s.starts_with("Cancelled.");
                    self.status = s;
                }
            }
            self.persist();
        }
    }
    fn choose_build(&mut self, b: Build) {
        self.settings.selected = b;
        self.version = None;
        self.persist();
    }
    fn install(&mut self) {
        if self.busy {
            return;
        }
        let b = self.settings.selected;
        self.install_build = Some(b);
        self.install_path = self.settings.folder(b);
        self.install_error = None;
    }
    fn install_dialog(&mut self, ctx: &egui::Context) {
        let Some(build) = self.install_build else {
            return;
        };
        let mut start = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::new("install-build-location")).show(ctx, |ui| {
            ui.set_width(460.);
            ui.label(RichText::new(format!("Install {}", build.title())).size(17.).strong());
            ui.add_space(8.);
            ui.label("Install location");
            ui.add(egui::Label::new(self.install_path.display().to_string()).wrap());
            if ui.button("Choose folder…").clicked() {
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title(format!("Choose a library for {}", build.title()))
                    .set_directory(&self.settings.library)
                    .pick_folder() {
                    self.install_path = folder.join("Builds").join(build.key()).join(build.manifest());
                    self.install_error = None;
                }
            }
            ui.add_space(8.);
            ui.label(RichText::new("Each build gets its own folder. You can keep Update 22 and Update 28 installed together, on the same drive or different drives.").color(MUTED));
            ui.checkbox(&mut self.settings.use_steam_client_downloads, "Download through my Steam app (experimental)");
            ui.label(RichText::new(if self.settings.use_steam_client_downloads {
                "Uses the account already signed into Steam. No separate QR login. Steam downloads to its own drive, then Commons verifies and copies the build here. Enough room is needed in both locations. Stop waiting leaves Steam downloading."
            } else { "Uses DepotDownloader with progress, cancellation and resume. Steam may request sign-in once." }).small().color(MUTED));
            if let Some(error) = &self.install_error {
                ui.add_space(6.);
                ui.label(RichText::new(error).color(Color32::from_rgb(240,130,125)));
            }
            ui.add_space(10.);
            ui.horizontal(|ui| {
                if Self::primary(ui, "Install").clicked() { start = true; }
                if ui.button("Cancel").clicked() { cancel = true; }
            });
        });
        if cancel {
            self.install_build = None;
        }
        if start {
            if let Err(error) =
                api::check_install_location(&self.settings, build, &self.install_path)
            {
                self.install_error = Some(error.to_string());
                return;
            }
            // Persist the choice before downloading so a restart can resume here.
            // Existing installations of the other build retain their own paths.
            self.settings
                .folders
                .insert(build.key().into(), self.install_path.clone());
            if let Err(error) =
                api::save_recoverable(&api::root().join("settings.json"), &self.settings)
            {
                self.install_error = Some(format!("Could not save this location: {error}"));
                return;
            }
            self.install_build = None;
            let settings = self.settings.clone();
            self.action_job(
                crate::flow::Action::Install(build),
                "Preparing your installation…",
                move |notice| {
                    Ok(Event::Installed(
                        build,
                        api::install_build(&settings, build, &notice)?,
                    ))
                },
            );
        }
    }
    fn play(&mut self) {
        if self.account.is_none() || self.account_base!=self.settings.directory {self.connect_account();return;}
        let s = self.settings.clone();
        let b = s.selected;
        let maps = self.maps.clone();
        let selection = self.selections.get(b.key()).cloned().unwrap_or_default();
        self.action_job(
            crate::flow::Action::Play(b),
            "Getting your game ready…",
            move |notice| {
                api::launch(&s, b, &maps, &selection, &notice)?;
                Ok(Event::Done(
                    "Game launched. Open Play Online and enable Community Servers.".into(),
                ))
            },
        );
    }
    fn check_updates(&mut self) {
        if self.checking_updates {
            return;
        }
        self.checking_updates = true;
        let tx = self.send.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let (release, message) = match crate::updates::check() {
                Ok(Some(r)) => {
                    let m = format!("Version {} is available.", r.version);
                    (Some(r), m)
                }
                Ok(None) => (None, "No newer published release is available.".into()),
                Err(e) => (None, format!("Could not check for updates: {e}")),
            };
            let _ = tx.send(Event::Release(release, message));
            ctx.request_repaint();
        });
    }
    fn retry(&mut self) {
        if let Some(action) = self.retry_action.clone() {
            match action {
                crate::flow::Action::Play(b) => {
                    self.settings.selected = b;
                    self.play();
                }
                crate::flow::Action::Install(b) | crate::flow::Action::Repair(b) => {
                    self.repair(b);
                }
                crate::flow::Action::Prepare(server) => {
                    self.prepare_server = Some(server);
                }
                crate::flow::Action::Map(m, v) => {
                    let settings = self.settings.clone();
                    let target = m.clone();
                    let version = v.clone();
                    self.action_job(
                        crate::flow::Action::Map(m, v),
                        "Resuming map download…",
                        move |notice| {
                            Ok(Event::Map(workshop::download_map(
                                &settings, &target, &version, &notice,
                            )?))
                        },
                    );
                }
                crate::flow::Action::Lobby(b) => {
                    self.settings.selected = b;
                    self.create_lobby();
                }
            }
        }
    }
    fn begin_prepare(&mut self, server: Server) {
        let settings = self.settings.clone();
        let target = server.clone();
        self.action_job(
            crate::flow::Action::Prepare(server),
            "Checking server requirements…",
            move |notice| {
                Ok(Event::Prepared(Box::new(crate::flow::prepare(
                    &settings, &target, &notice,
                )?)))
            },
        );
    }
    fn repair(&mut self, b: Build) {
        let settings = self.settings.clone();
        self.action_job(
            crate::flow::Action::Repair(b),
            "Repairing game files through Steam…",
            move |notice| {
                Ok(Event::Installed(
                    b,
                    api::install_build(&settings, b, &notice)?,
                ))
            },
        );
    }
    fn create_lobby(&mut self) {
        let settings = self.settings.clone();
        let build = settings.selected;
        let maps = self.maps.clone();
        let selection = self
            .selections
            .get(build.key())
            .cloned()
            .unwrap_or_default();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.lobby_signin_cancel = Some(cancel.clone());
        self.action_job(crate::flow::Action::Lobby(build),"Preparing a temporary lobby…",move|notice|{
            let config=crate::native_lobbies::check_community(&settings.directory)?;
            anyhow::ensure!(config["builds"][build.key()]["availableWorkers"].as_u64().unwrap_or(0)>0,"No temporary server is available for this build. Try a community server or another build.");
            if !crate::native_lobbies::has_account(&settings.directory){crate::native_lobbies::sign_in(&settings.directory,build,&notice,&cancel)?;}
            crate::tasks::check()?;api::launch(&settings,build,&maps,&selection,&notice)?;
            Ok(Event::Done("In Pavlov, choose Create Lobby, select a map and mode, then Start. The match uses an available community worker.".into()))
        });
    }
    fn workflow_dialogs(&mut self, ctx: &egui::Context) {
        if self.launcher_install_dialog {
            let mut install = false;
            let mut portable = false;
            egui::Modal::new(egui::Id::new("install-launcher")).show(ctx,|ui|{
                ui.set_width(410.);ui.heading("Install Pavlov Commons");ui.label("Keep one shortcut and update the launcher here. Your game builds, maps and settings are kept.");
                ui.horizontal_wrapped(|ui|{ui.label(self.launcher_path.display().to_string());if ui.button("Choose folder…").clicked(){if let Some(folder)=rfd::FileDialog::new().pick_folder(){self.launcher_path=folder.join("PavlovCommons");}}});
                ui.horizontal(|ui|{if ui.add_enabled(!self.busy,egui::Button::new("Install launcher")).clicked(){install=true;}
                if ui.button("Keep portable").clicked(){portable=true;}});
            });
            if portable {
                self.settings.install_prompt_seen = true;
                self.launcher_install_dialog = false;
                self.persist();
            }
            if install {
                let root = self.launcher_path.clone();
                self.launcher_install_dialog = false;
                self.job("Installing the launcher…", move |notice| {
                    crate::updates::install_current(&root, &notice)?;
                    Ok(Event::LauncherInstalled(root))
                });
            }
        }
        if let Some(server) = self.prepare_server.clone() {
            let mut start = false;
            let mut close = false;
            egui::Modal::new(egui::Id::new("prepare-server")).show(ctx,|ui|{
                ui.set_width(420.);ui.heading(&server.name);
                match crate::flow::plan(&server){Ok(plan)=>{
                    ui.label(format!("{} · {} required Workshop {}",plan.build.title(),plan.maps.len(),if plan.maps.len()==1{"map"}else{"maps"}));
                    if !api::installed(&self.settings,plan.build){ui.label("The required game build will be installed through Steam.");}
                    for map in &plan.maps{ui.label(format!("{} — host-selected revision",map.title));}
                    ui.label("Maps are prepared exactly as listed by the host. Compatibility is not automatically verified.");
                    ui.label("After launch, select this server in Pavlov's Community Servers tab.");
                    if ui.add_enabled(!self.busy&&server.online&&server.fresh(),egui::Button::new("Prepare & play")).clicked(){start=true;}
                },Err(e)=>{ui.label(e.to_string());}}
                if ui.button("Cancel").clicked(){close=true;}
            });
            if close || start {
                self.prepare_server = None;
            }
            if start {
                self.begin_prepare(server);
            }
        }
    }
    fn cache_map(&mut self, map: MapItem) {
        self.ensure_preview(&map);
        if let Some(old) = self.maps.iter_mut().find(|m| m.id == map.id) {
            *old = map;
        } else {
            self.maps.push(map);
        }
    }
    fn ensure_preview(&mut self, map: &MapItem) {
        let Some(url) = map.preview_url.clone() else {
            return;
        };
        self.ensure_image(url);
    }
    fn ensure_image(&mut self,url:String) {
        if !self.preview_requested.insert(url.clone()) {
            return;
        }
        let tx = self.send.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let event = match workshop::preview(&url) {
                Ok(image) => Event::Preview(url, image),
                Err(_) => Event::PreviewFailure(url),
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    }
    fn select_map(&mut self, id: String) {
        self.selected_map = Some(id.clone());
        self.version = None;
        self.error = false;
        let map = self
            .maps
            .iter()
            .find(|m| m.id == id)
            .or_else(|| self.results.iter().find(|m| m.id == id))
            .cloned();
        if let Some(map) = map {
            self.ensure_preview(&map);
            self.version = map
                .suggested(self.settings.selected)
                .map(|i| map.versions[i].content_id.clone());
            if map.versions.len() > 1 && !map.description.is_empty() {
                return;
            }
            if !self.loading_maps.insert(id.clone()) {
                return;
            }
            let s = self.settings.clone();
            let tx = self.send.clone();
            let ctx = self.ctx.clone();
            self.status = "Loading map details…".into();
            std::thread::spawn(move || {
                let result = (|| -> anyhow::Result<MapItem> {
                    let metadata = if map.preview_url.is_some() {
                        map.clone()
                    } else {
                        workshop::metadata(&id)?
                    };
                    let _ = tx.send(Event::MapMetadata(metadata.clone()));
                    ctx.request_repaint();
                    workshop::versions_prepared(&s, &map, false, metadata)
                })();
                let _ = tx.send(match result {
                    Ok(map) => Event::MapHistory(map),
                    Err(e) => Event::MapFailure(id, e.to_string()),
                });
                ctx.request_repaint();
            });
        }
    }
    fn search(&mut self) {
        let q = self.query.clone();
        let page = self.search_page;
        self.job("Searching Steam Workshop…", move |_| {
            if q.trim().starts_with("https://") || q.trim().parse::<u64>().is_ok() {
                return Ok(Event::Maps(workshop::SearchPage {
                    items: vec![workshop::metadata(&q)?],
                    page: 1,
                    total_pages: Some(1),
                    total_count: Some(1),
                }));
            }
            Ok(Event::Maps(workshop::search(&q, page)?))
        });
    }
    fn title(ui: &mut egui::Ui, title: &str, sub: &str) {
        ui.label(RichText::new(title).size(15.).strong());
        if !sub.is_empty() {
            ui.label(RichText::new(sub).size(11.).color(MUTED));
        }
        ui.add_space(5.);
    }
    fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
        ui.add_sized(
            [152., 25.],
            egui::Button::new(RichText::new(text).color(PAPER))
                .fill(ACCENT)
                .corner_radius(0),
        )
    }
    fn card() -> egui::Frame {
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 36, 50))
            .stroke(egui::Stroke::new(1_f32, Color32::from_rgb(47, 65, 84)))
            .corner_radius(0)
            .inner_margin(8.)
    }
    fn open_maps(&mut self) {
        self.page = Page::Maps;
        if self.results.is_empty() && !self.busy {
            self.search();
        }
    }
    fn toolbar(&mut self,ctx:&egui::Context){
        use crate::design::{self,Icon};
        egui::TopBottomPanel::top("window-title").exact_height(34.)
            .frame(egui::Frame::new().fill(Color32::from_rgb(22,32,50)).inner_margin(egui::Margin::symmetric(16,3)))
            .show(ctx,|ui|{
                let drag=ui.interact(ui.max_rect(),ui.id().with("drag-title"),egui::Sense::click_and_drag());
                if drag.drag_started(){ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);}
                if drag.double_clicked(){ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!ctx.input(|i|i.viewport().maximized.unwrap_or(false))));}
                ui.horizontal_centered(|ui|{
                    let (r,_)=ui.allocate_exact_size(Vec2::splat(26.),egui::Sense::hover());design::paint(ui.painter(),r,Icon::Brand,design::CYAN);
                    ui.add_space(3.);ui.label(RichText::new("Pavlov Commons").font(design::bold(15.5)).color(design::TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        if design::button(ui,"close",Vec2::new(34.,26.),Icon::Close,"Close Commons").clicked(){ctx.send_viewport_cmd(egui::ViewportCommand::Close);}
                        if design::button(ui,"maximize",Vec2::new(34.,26.),Icon::Maximize,"Maximize or restore").clicked(){ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!ctx.input(|i|i.viewport().maximized.unwrap_or(false))));}
                        if design::button(ui,"minimize",Vec2::new(34.,26.),Icon::Minimize,"Minimize").clicked(){ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));}
                    });
                });
            });
        egui::TopBottomPanel::top("toolbar").exact_height(43.)
            .frame(egui::Frame::new().fill(Color32::from_rgb(13,23,40)).inner_margin(egui::Margin::symmetric(18,4)))
            .show(ctx,|ui|{
                ui.horizontal_centered(|ui|{
                    if self.account.is_none()||self.account_base!=self.settings.directory{
                        if ui.button("Game setup").clicked(){self.page=Page::Builds;}
                        if ui.button("Community").clicked(){self.page=Page::Settings;}
                        return;
                    }
                    ui.spacing_mut().item_spacing.x=5.;
                    for (page,title) in [(Page::Library,"Play"),(Page::Maps,"Maps"),(Page::Servers,"Servers"),(Page::Host,"Host"),(Page::Settings,"Settings")]{
                        let (r,response)=ui.allocate_exact_size(Vec2::new(if title=="Settings"{80.}else{67.},34.),egui::Sense::click());
                        if response.hovered(){ui.painter().rect_filled(r,3,Color32::from_white_alpha(8));}
                        ui.painter().text(r.center()-Vec2::new(0.,1.),egui::Align2::CENTER_CENTER,title,if self.page==page{design::bold(14.5)}else{egui::FontId::proportional(14.5)},if self.page==page{design::TEXT}else{design::MUTED});
                        if self.page==page{ui.painter().line_segment([r.left_bottom()+Vec2::new(0.,3.),r.right_bottom()+Vec2::new(0.,3.)],egui::Stroke::new(2_f32,design::CYAN));}
                        if response.clicked(){if page==Page::Maps{self.open_maps();}else{self.page=page;}}
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        if let Some(account)=self.account.clone(){
                            let (r,response)=ui.allocate_exact_size(Vec2::new(119.,34.),egui::Sense::click());
                            if response.hovered(){ui.painter().rect_filled(r,5,Color32::from_white_alpha(8));}
                            let avatar=egui::Rect::from_center_size(egui::pos2(r.left()+17.,r.center().y),Vec2::splat(29.));
                            if let Some(texture)=account.avatar_url.as_ref().and_then(|url|self.previews.get(url)){
                                ui.put(avatar,egui::Image::new((texture.id(),avatar.size())).corner_radius(15));
                            }else{ui.painter().circle_filled(avatar.center(),14.5,Color32::from_rgb(51,71,94));ui.painter().text(avatar.center(),egui::Align2::CENTER_CENTER,account.display_name.chars().next().unwrap_or('S'),design::bold(15.),design::TEXT);}
                            let name_rect=egui::Rect::from_min_max(egui::pos2(r.left()+39.,r.top()),egui::pos2(r.right()-20.,r.bottom()));
                            ui.painter().with_clip_rect(name_rect).text(name_rect.left_center(),egui::Align2::LEFT_CENTER,&account.display_name,design::bold(13.),design::TEXT);
                            response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,format!("Steam account: {}",account.display_name)));
                            design::paint(ui.painter(),egui::Rect::from_center_size(egui::pos2(r.right()-10.,r.center().y),Vec2::splat(11.)),Icon::Chevron,design::MUTED);
                            let mut action=None;
                            egui::Popup::menu(&response).show(|ui|{
                                ui.label(RichText::new(&account.display_name).strong());ui.separator();
                                if ui.add_enabled(!self.busy,egui::Button::new("Change account")).clicked(){action=Some(true);ui.close();}
                                if ui.add_enabled(!self.busy,egui::Button::new("Sign out")).clicked(){action=Some(false);ui.close();}
                            });
                            if let Some(change)=action{self.disconnect_account(change);}
                        }
                        if matches!(self.page,Page::Maps|Page::Servers){
                            egui::ComboBox::from_id_salt("active-build").width(105.).selected_text(self.settings.selected.title()).show_ui(ui,|ui|{for build in Build::ALL{if ui.selectable_label(self.settings.selected==build,build.title()).clicked(){self.choose_build(build);}}});
                        }
                    });
                });
                let r=ui.max_rect();ui.painter().line_segment([r.left_bottom()+Vec2::new(-18.,4.),r.right_bottom()+Vec2::new(18.,4.)],egui::Stroke::new(1_f32,Color32::from_rgb(51,67,87)));
            });
    }
    fn refresh_build_catalog(&mut self) {
        if self.catalog_loading {
            return;
        }
        self.catalog_loading = true;
        self.catalog_message = "Fetching available builds…".into();
        let community = self.settings.directory.clone();
        let tx = self.send.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = crate::build_catalog::Catalog::fetch(&community);
            let _ = tx.send(Event::BuildCatalog(community, result));
            ctx.request_repaint();
        });
    }
    fn add_build_dialog(&mut self, ctx: &egui::Context) {
        if !self.add_build_open {
            return;
        }
        let mut choice = None;
        let mut close = false;
        let mut refresh = false;
        egui::Modal::new(egui::Id::new("add-build")).show(ctx, |ui| {
            ui.set_width(460.);
            ui.heading("Add a game build");
            ui.label("Choose a build. Steam downloads the matching version into its own folder.");
            ui.add_space(8.);
            let entries: Vec<_> = self
                .build_catalog
                .builds
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (key, entry) in entries {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.strong(&entry.label);
                        ui.label(
                            RichText::new(match entry.supported(&key) {
                                Some(b) if api::installed(&self.settings, b) => "Installed",
                                Some(_) => "Available · Steam ownership required",
                                None => "Requires a launcher update for compatibility",
                            })
                            .small()
                            .color(MUTED),
                        );
                    });
                    if let Some(build) = entry.supported(&key) {
                        let installed = api::installed(&self.settings, build);
                        if ui
                            .add_enabled(
                                !self.busy,
                                egui::Button::new(if installed { "Open" } else { "Install" }),
                            )
                            .clicked()
                        {
                            choice = Some((build, installed));
                        }
                    }
                });
            }
            ui.separator();
            ui.label(RichText::new(&self.catalog_message).small().color(MUTED));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!self.catalog_loading, egui::Button::new("Refresh builds"))
                    .clicked()
                {
                    refresh = true;
                }
                if self.catalog_loading {
                    ui.spinner();
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
        if refresh {
            self.refresh_build_catalog();
        }
        if close {
            self.add_build_open = false;
        }
        if let Some((build, installed)) = choice {
            self.add_build_open = false;
            self.choose_build(build);
            if installed {
                self.page = Page::Library;
            } else {
                self.install();
            }
        }
    }
    fn builds_view(&mut self, ui: &mut egui::Ui) {
        Self::title(
            ui,
            "Available builds",
            "Install separately through Steam, or import a downloaded build.",
        );
        egui::Grid::new("build-list")
            .striped(true)
            .spacing([16., 6.])
            .show(ui, |ui| {
                for title in ["Game", "Release", "Installation", "Location", "Action"] {
                    ui.strong(title);
                }
                ui.end_row();
                for b in Build::ALL {
                    ui.label(b.title());
                    ui.label(b.subtitle());
                    let installed = api::installed(&self.settings, b);
                    ui.label(if installed {
                        "Installed"
                    } else {
                        "Not installed"
                    });
                    let folder = self.settings.folder(b).display().to_string();
                    ui.add_sized([200., 20.], egui::Label::new(&folder).truncate())
                        .on_hover_text(&folder);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !self.busy,
                                egui::Button::new(if installed { "Select" } else { "Install" }),
                            )
                            .clicked()
                        {
                            self.choose_build(b);
                            if installed {
                                self.page = Page::Library;
                            } else {
                                self.install();
                            }
                        }
                        if installed && ui.button("Folder").clicked() {
                            let _ = open::that(self.settings.folder(b));
                        }
                        if installed
                            && ui
                                .add_enabled(!self.busy, egui::Button::new("Repair"))
                                .clicked()
                        {
                            self.repair(b);
                        }
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Import…"))
                            .clicked()
                        {
                            if let Some(p) = rfd::FileDialog::new()
                                .set_title(format!("Choose {}", b.title()))
                                .pick_folder()
                            {
                                self.job("Checking installation…", move |_| {
                                    Ok(Event::Installed(b, api::import_build(p, b)?))
                                });
                            }
                        }
                    });
                    ui.end_row();
                }
            });
    }
    fn library_actions(&mut self,ctx:&egui::Context){
        use crate::design::{self,Icon};
        if self.page!=Page::Library||self.account.is_none()||self.account_base!=self.settings.directory{return;}
        egui::TopBottomPanel::bottom("library-actions").exact_height(57.)
            .frame(egui::Frame::new().fill(Color32::from_rgb(14,24,41)).inner_margin(egui::Margin::symmetric(23,10)))
            .show(ctx,|ui|{
                ui.horizontal_centered(|ui|{
                    ui.spacing_mut().item_spacing.x=14.;let build=self.settings.selected;let installed=api::installed(&self.settings,build);
                    ui.label(RichText::new(build.title()).size(17.).color(design::TEXT));ui.separator();
                    ui.add_enabled_ui(!self.busy,|ui|{if design::labeled_button(ui,if installed{"Launch"}else{"Install"},Icon::Play,true,Vec2::new(120.,34.)).clicked(){if installed{self.play();}else{self.install();}}});
                    ui.separator();
                    ui.add_enabled_ui(!self.busy,|ui|{if design::labeled_button(ui,"Maps",Icon::Maps,false,Vec2::new(87.,34.)).clicked(){self.open_maps();}});
                    ui.separator();
                    ui.add_enabled_ui(installed,|ui|{if design::button(ui,"open-build-folder",Vec2::new(36.,34.),Icon::Folder,"Open game folder").clicked(){let _=open::that(self.settings.folder(build));}});
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        if let Some(notice)=crate::native_lobbies::last_notice(&self.settings.directory,build){let response=design::button(ui,"activity",Vec2::new(28.,32.),Icon::Info,"Recent activity");egui::Popup::menu(&response).show(|ui|{ui.set_max_width(300.);ui.add(egui::Label::new(notice).wrap());});}
                    });
                });
            });
    }
    fn library_view(&mut self,ui:&mut egui::Ui){
        let installed=Build::ALL.map(|build|api::installed(&self.settings,build));
        if let Some(action)=crate::library_ui::show(ui,&self.build_covers,self.settings.selected,installed,self.busy){
            use crate::library_ui::Action;
            match action{
                Action::Select(build)=>self.choose_build(build),
                Action::Launch(build)=>{self.choose_build(build);if api::installed(&self.settings,build){self.play();}else{self.install();}},
                Action::Maps(build)=>{self.choose_build(build);self.open_maps();},
                Action::Folder(build)=>{let _=open::that(self.settings.folder(build));},
                Action::Repair(build)=>self.repair(build),
                Action::Manage(build)=>{self.choose_build(build);self.page=Page::Builds;},
                Action::Add=>{self.add_build_open=true;self.refresh_build_catalog();},
            }
        }
        if self.retry_action.is_some() && !self.busy {
            ui.add_space(14.);
            ui.horizontal_wrapped(|ui| {
                ui.label("An unfinished task can be resumed.");
                if ui.button("Resume").clicked() {
                    self.retry();
                }
                if ui.button("Dismiss").clicked() {
                    self.retry_action = None;
                    let _ = std::fs::remove_file(api::root().join("pending-action.json"));
                }
            });
        }
    }
    fn stamp(time: Option<i64>) -> String {
        time.and_then(|v| chrono::DateTime::from_timestamp(v, 0))
            .map(|v| {
                v.with_timezone(&chrono::Local)
                    .format("%b %d, %Y")
                    .to_string()
            })
            .unwrap_or_else(|| "Not reported".into())
    }
    fn pair(ui: &mut egui::Ui, label: &str, value: impl Into<String>) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(label).color(MUTED));
            ui.label(value.into());
        });
    }
    fn map_details(&mut self, ui: &mut egui::Ui, map: &MapItem) {
        self.ensure_preview(map);
        ui.label(RichText::new(&map.title).size(17.).strong());
        ui.add_space(5.);
        if let Some(texture) = map
            .preview_url
            .as_ref()
            .and_then(|url| self.previews.get(url))
        {
            let width = ui.available_width().min(460.);
            let max_height = if ui.ctx().content_rect().height() < 750. {
                175.
            } else {
                220.
            };
            let height = (width * texture.size_vec2().y / texture.size_vec2().x).min(max_height);
            ui.add(
                egui::Image::new((texture.id(), texture.size_vec2()))
                    .fit_to_exact_size(Vec2::new(width, height))
                    .maintain_aspect_ratio(true),
            );
        } else {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 1, Color32::from_rgb(28, 43, 59));
            let label = if map
                .preview_url
                .as_ref()
                .is_some_and(|u| self.preview_errors.contains(u))
            {
                "Preview unavailable"
            } else if map.preview_url.is_some() {
                "Loading preview…"
            } else {
                "No preview supplied"
            };
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(12.),
                MUTED,
            );
        }
        ui.label(RichText::new("Current preview").size(10.).color(MUTED))
            .on_hover_text(
                "Steam does not supply historical preview images for each older upload.",
            );
        ui.horizontal(|ui| {
            if ui.link("Steam page").clicked() {
                if let Ok(url) = workshop::page(&map.id) {
                    let _ = open::that(url);
                }
            }
            if let Some(author) = &map.author_id {
                if ui.link("Author").clicked() {
                    if workshop::item_id(author).is_ok() {
                        let _ = open::that(format!("https://steamcommunity.com/profiles/{author}"));
                    }
                }
            }
        });
        ui.separator();
        let b = self.settings.selected;
        ui.horizontal(|ui| {
            ui.strong("Map version");
            ui.label(RichText::new(b.title()).color(ACCENT));
        });
        egui::ComboBox::from_id_salt("map-version-picker")
            .width((ui.available_width() - 12.).max(160.))
            .selected_text(
                self.version
                    .as_ref()
                    .and_then(|id| map.versions.iter().find(|v| &v.content_id == id))
                    .map(|v| v.picker_label())
                    .unwrap_or_else(|| "Choose an upload".into()),
            )
            .show_ui(ui, |ui| {
                for v in &map.versions {
                    let suffix = if map.tested(b, v) {
                        " · previously loaded"
                    } else {
                        ""
                    };
                    if ui
                        .selectable_label(
                            self.version.as_ref() == Some(&v.content_id),
                            format!("{}{suffix}", v.picker_label()),
                        )
                        .clicked()
                    {
                        self.version = Some(v.content_id.clone());
                    }
                }
            });
        ui.label(RichText::new("U22 / U28 are date hints, not compatibility guarantees.").small().color(MUTED))
            .on_hover_text("Labels use the nearest supported build date. Uploads after Update 28 stay labeled U28, including later legacy updates. All known uploads are shown.");
        if self.loading_maps.contains(&map.id) {
            ui.add(egui::Spinner::new().size(12.));
        }
        if map.versions.is_empty() {
            ui.label(
                RichText::new("No version history available yet. Try Refresh versions.")
                    .small()
                    .color(MUTED),
            );
        }
        if let Some(v) = self
            .version
            .as_ref()
            .and_then(|id| map.versions.iter().find(|v| &v.content_id == id))
            .cloned()
        {
            let tested = map.tested(b, &v);
            ui.label(
                RichText::new(if tested {
                    "Previously loaded on this build"
                } else {
                    "Compatibility unknown"
                })
                .small()
                .color(if tested { ACCENT } else { MUTED }),
            );
            let downloaded = v
                .folder
                .as_ref()
                .is_some_and(|p| p.join("commons-map.json").is_file());
            if downloaded {
                let used = self.selections.get(b.key()).and_then(|s| s.get(&map.id))
                    == Some(&v.content_id);
                if Self::primary(
                    ui,
                    if used {
                        "Selected for this build"
                    } else {
                        "Use this version"
                    },
                )
                .clicked()
                {
                    self.selections
                        .entry(b.key().into())
                        .or_default()
                        .insert(map.id.clone(), v.content_id.clone());
                    self.persist();
                    self.status = format!(
                        "Map selected for {}. It will be prepared automatically when you play.",
                        b.title()
                    );
                }
            } else if ui
                .add_enabled(
                    !self.busy,
                    egui::Button::new(RichText::new("Download version").color(PAPER)).fill(ACCENT),
                )
                .clicked()
            {
                let s = self.settings.clone();
                let m = map.clone();
                self.action_job(
                    crate::flow::Action::Map(m.clone(), v.clone()),
                    "Downloading map…",
                    move |n| Ok(Event::Map(workshop::download_map(&s, &m, &v, &n)?)),
                );
            }
        }
        if self.host_editor.is_some() {
            if let Some(version) = self
                .version
                .as_ref()
                .and_then(|id| map.versions.iter().find(|v| &v.content_id == id))
            {
                if let Some(folder) = version
                    .folder
                    .as_ref()
                    .filter(|p| p.join("LinuxServer.pak").is_file())
                {
                    if ui.button("Add to server rotation").clicked() {
                        let entry = HostMap {
                            id: map.id.clone(),
                            title: map.title.clone(),
                            content_id: version.content_id.clone(),
                            folder: folder.clone(),
                        };
                        self.host_editor.as_mut().unwrap().add(entry);
                        self.page = Page::Host;
                        self.status = "Map added to your server draft.".into();
                    }
                } else {
                    ui.label(
                        RichText::new("Download this version to add it to your server.")
                            .small()
                            .color(MUTED),
                    );
                }
            }
            if ui.link("Back to server editor").clicked() {
                self.page = Page::Host;
            }
        }
        if ui
            .add_enabled(
                !self.busy && !self.loading_maps.contains(&map.id),
                egui::Button::new("Refresh versions"),
            )
            .clicked()
        {
            let s = self.settings.clone();
            let m = map.clone();
            self.job("Refreshing versions…", move |_| {
                Ok(Event::Map(workshop::versions(&s, &m, true)?))
            });
        }
        ui.separator();
        Self::pair(ui, "Published", Self::stamp(map.created_at));
        Self::pair(ui, "Updated", Self::stamp(map.updated_at));
        if let Some(bytes) = map.file_size {
            Self::pair(
                ui,
                "Current upload",
                format!("{:.1} MB", bytes as f64 / 1_000_000.),
            );
        }
        Self::pair(ui, "Availability", map.availability.clone());
        if !map.tags.is_empty() {
            ui.label(RichText::new(map.tags.join(" · ")).small().color(ACCENT));
        }
        if !map.description.is_empty() {
            ui.add_space(6.);
            ui.strong("About this map");
            ui.label(&map.description);
        }
    }
    fn maps_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Workshop").size(16.).strong());
            ui.label(RichText::new(self.settings.selected.title()).color(MUTED));
        });
        ui.horizontal(|ui| {
            let response = ui.add_sized(
                [ui.available_width() - 90., 25.],
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search maps or paste a Workshop link"),
            );
            let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui
                .add_enabled(!self.busy, egui::Button::new("Search"))
                .clicked()
                || enter
            {
                self.search_page = 1;
                self.search();
            }
        });
        ui.horizontal(|ui| {
            if ui
                .selectable_value(&mut self.saved_only, false, "Browse Steam")
                .clicked()
                && self.results.is_empty()
                && !self.busy
            {
                self.search();
            }
            ui.selectable_value(&mut self.saved_only, true, "My library");
            ui.separator();
            ui.label(
                RichText::new(
                    self.total_maps
                        .map(|v| format!("{v} maps"))
                        .unwrap_or_else(|| "Steam Workshop".into()),
                )
                .small()
                .color(MUTED),
            );
            if !self.saved_only {
                if ui
                    .add_enabled(
                        !self.busy && self.search_page > 1,
                        egui::Button::new("Previous"),
                    )
                    .clicked()
                {
                    self.search_page -= 1;
                    self.search();
                }
                ui.label(
                    self.total_pages
                        .map(|n| format!("{} / {n}", self.search_page))
                        .unwrap_or_else(|| self.search_page.to_string()),
                );
                if ui
                    .add_enabled(
                        !self.busy
                            && self
                                .total_pages
                                .map(|n| self.search_page < n)
                                .unwrap_or(self.results.len() == 30),
                        egui::Button::new("Next"),
                    )
                    .clicked()
                {
                    self.search_page += 1;
                    self.search();
                }
            }
        });
        ui.add_space(5.);
        let items = if self.saved_only {
            self.maps.clone()
        } else {
            self.results.clone()
        };
        let height =
            (ui.ctx().content_rect().bottom() - ui.cursor().min.y - 35.).clamp(180., 1000.);
        let detail_width = (ui.available_width() * 0.4).clamp(290., 460.);
        let list_width = (ui.available_width() - detail_width - 15.).max(200.);
        let mut clicked = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(list_width, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    if items.is_empty() {
                        ui.label(
                            RichText::new(if self.busy {
                                "Loading maps…"
                            } else {
                                "No maps found. Try another search."
                            })
                            .color(MUTED),
                        );
                    }
                    egui_extras::TableBuilder::new(ui)
                        .id_salt("workshop-catalog")
                        .striped(true)
                        .resizable(true)
                        .sense(egui::Sense::click())
                        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                        .column(
                            egui_extras::Column::remainder()
                                .resizable(false)
                                .at_least(140.)
                                .clip(true),
                        )
                        .column(egui_extras::Column::initial(100.).range(75. ..=130.))
                        .column(egui_extras::Column::exact(65.))
                        .max_scroll_height(height - 28.)
                        .min_scrolled_height(height - 28.)
                        .header(26., |mut header| {
                            for title in ["Map", "Updated", "Local"] {
                                header.col(|ui| {
                                    ui.strong(title);
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(30., items.len(), |mut row| {
                                let map = &items[row.index()];
                                row.set_selected(self.selected_map.as_ref() == Some(&map.id));
                                row.col(|ui| {
                                    ui.add(egui::Label::new(&map.title).truncate())
                                        .on_hover_text(&map.title);
                                });
                                row.col(|ui| {
                                    ui.label(
                                        RichText::new(if map.updated_at.is_some() {
                                            Self::stamp(map.updated_at)
                                        } else {
                                            "—".into()
                                        })
                                        .small()
                                        .color(MUTED),
                                    );
                                });
                                row.col(|ui| {
                                    if map.versions.iter().any(|v| v.folder.is_some()) {
                                        ui.label(RichText::new("Saved").small().color(ACCENT));
                                    }
                                });
                                let response = row.response();
                                response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        &map.title,
                                    )
                                });
                                if response.clicked() {
                                    clicked = Some(map.id.clone());
                                }
                            });
                        });
                },
            );
            ui.separator();
            ui.allocate_ui_with_layout(
                Vec2::new(detail_width, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("workshop-inspector")
                        .max_height(height)
                        .show(ui, |ui| {
                            if let Some(map) = self
                                .selected_map
                                .as_ref()
                                .and_then(|id| {
                                    self.maps
                                        .iter()
                                        .find(|m| &m.id == id)
                                        .or_else(|| self.results.iter().find(|m| &m.id == id))
                                })
                                .cloned()
                            {
                                self.map_details(ui, &map);
                            } else {
                                ui.label(
                                    RichText::new("Select a map to see its preview and versions.")
                                        .color(MUTED),
                                );
                            }
                        });
                },
            );
        });
        if let Some(id) = clicked {
            self.select_map(id);
        }
    }
    fn server_game(s: &Server) -> String {
        Build::ALL
            .into_iter()
            .find(|b| s.matches(*b))
            .map(|b| b.title().to_owned())
            .unwrap_or_else(|| s.build.clone())
    }
    fn server_version(s: &Server) -> String {
        s.server_version
            .clone()
            .or_else(|| {
                s.configured_server_version
                    .as_ref()
                    .map(|v| format!("{v} (host setting)"))
            })
            .unwrap_or_else(|| "Not reported".into())
    }
    fn map_name(s: &Server) -> &str {
        let current = s.current_map.as_deref().unwrap_or("Not reported");
        let id = current.strip_prefix("UGC").unwrap_or(current);
        s.rotation
            .iter()
            .find(|m| m.id == id && !m.title.is_empty())
            .map(|m| m.title.as_str())
            .unwrap_or(current)
    }
    fn server_map_preview(&mut self, ui: &mut egui::Ui, s: &Server) {
        let id = s
            .current_map
            .as_deref()
            .and_then(|v| v.strip_prefix("UGC"))
            .or_else(|| s.rotation.first().map(|m| m.id.as_str()));
        let Some(id) = id else {
            return;
        };
        if let Some(map) = self
            .maps
            .iter()
            .find(|m| m.id == id)
            .cloned()
            .filter(|m| m.preview_url.is_some())
        {
            self.ensure_preview(&map);
            if let Some(texture) = map.preview_url.as_ref().and_then(|u| self.previews.get(u)) {
                ui.add(
                    egui::Image::new((texture.id(), texture.size_vec2()))
                        .max_size(Vec2::new(ui.available_width(), 150.)),
                );
                ui.label(
                    RichText::new("Current Steam preview; older revisions may differ.")
                        .small()
                        .color(MUTED),
                );
            }
        } else if self.server_metadata_requested.insert(id.to_owned()) {
            let id = id.to_owned();
            let tx = self.send.clone();
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                if let Ok(map) = workshop::metadata(&id) {
                    let _ = tx.send(Event::MapMetadata(map));
                    ctx.request_repaint();
                }
            });
        }
    }
    fn server_details(&mut self, ui: &mut egui::Ui, s: &Server) {
        ui.label(RichText::new(&s.name).size(17.).strong());
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.busy && s.fresh() && s.online,
                    egui::Button::new("Prepare & play"),
                )
                .clicked()
            {
                self.prepare_server = Some(s.clone());
            }
            let favorite = self.preferences.favorite(&self.settings.directory, &s.id);
            if ui
                .button(if favorite {
                    "Remove favorite"
                } else {
                    "Favorite"
                })
                .clicked()
            {
                self.preferences.toggle(&self.settings.directory, &s.id);
                self.persist();
            }
        });
        self.server_map_preview(ui, s);
        ui.label(RichText::new("How to join").small().color(ACCENT));
        if let Some(instructions) = &s.join_instructions {
            ui.label(instructions);
        } else {
            ui.label(
                "Join method unverified. Preparing files does not confirm an outside connection.",
            );
        }
        ui.horizontal(|ui| {
            if ui.button("Server page").clicked() {
                let _ = open::that(format!(
                    "{}/servers/{}",
                    self.settings.directory.trim_end_matches('/'),
                    s.id
                ));
            }
            if let Some(build) = Build::ALL.into_iter().find(|b| s.matches(*b)) {
                if ui.button("Open game build").clicked() {
                    self.choose_build(build);
                    self.page = Page::Library;
                }
            }
        });
        ui.add_space(10.);
        ui.separator();
        if let Some(name) = &s.owner_steam_name {
            ui.horizontal_wrapped(|ui| {
                ui.label("Hosted by");
                if let Some(id) = &s.owner_steam_id {
                    ui.hyperlink_to(name, format!("https://steamcommunity.com/profiles/{id}"));
                } else {
                    ui.label(name);
                }
            });
        }
        Self::pair(ui, "Game build", &Self::server_game(s));
        Self::pair(ui, "Game status", s.status_label());
        Self::pair(
            ui,
            "Host reporting",
            if s.fresh() {
                "Recent report"
            } else {
                "No recent report"
            },
        );
        Self::pair(
            ui,
            "Connection",
            if s.connection_mode.is_empty() {
                "Not reported"
            } else {
                &s.connection_mode
            },
        );
        Self::pair(
            ui,
            "Outside reachability",
            if s.reachability.is_empty() {
                "Not tested"
            } else {
                &s.reachability
            },
        );
        Self::pair(
            ui,
            "Join compatibility",
            if s.join_status.is_empty() {
                "Unverified"
            } else {
                &s.join_status
            },
        );
        Self::pair(
            ui,
            "Players",
            &s.players
                .filter(|_| s.fresh())
                .map(|n| {
                    s.capacity
                        .map(|c| format!("{n} / {c}"))
                        .unwrap_or_else(|| n.to_string())
                })
                .unwrap_or_else(|| "Unknown".into()),
        );
        let report = s
            .last_report
            .and_then(chrono::DateTime::from_timestamp_millis)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%b %d, %H:%M:%S")
                    .to_string()
            })
            .unwrap_or_else(|| "Not reported".into());
        Self::pair(ui, "Last update", &report);
        Self::pair(
            ui,
            "Region",
            if s.region.is_empty() {
                "Not reported"
            } else {
                &s.region
            },
        );
        ui.collapsing("Server details", |ui| {
            Self::pair(ui, "Server version", &Self::server_version(s));
            Self::pair(
                ui,
                "Address",
                if s.address.is_empty() {
                    "Not shared"
                } else {
                    &s.address
                },
            );
        });
        Self::pair(ui, "Current map", Self::map_name(s));
        ui.add_space(10.);
        ui.separator();
        ui.label(RichText::new("Map rotation").small().color(ACCENT));
        if s.rotation.is_empty() {
            ui.label(RichText::new("No maps listed.").color(MUTED));
        }
        for (i, map) in s.rotation.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{:02}", i + 1)).color(MUTED));
                if ui
                    .link(if map.title.is_empty() {
                        &map.id
                    } else {
                        &map.title
                    })
                    .clicked()
                {
                    let _ = open::that(format!(
                        "https://steamcommunity.com/sharedfiles/filedetails/?id={}",
                        map.id
                    ));
                }
            });
            if !map.mode.is_empty() {
                ui.label(RichText::new(&map.mode).small().color(MUTED));
            }
        }
    }
    fn servers_view(&mut self, ui: &mut egui::Ui) {
        if let Some(error) = self.server_error.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    Color32::from_rgb(240, 170, 100),
                    format!("Directory unavailable: {error}"),
                );
                if ui.button("Try again").clicked() {
                    self.refresh_servers();
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Community servers").size(17.).strong());
            if !self.server_all_builds {
                ui.label(
                    RichText::new(population(&self.servers, self.settings.selected))
                        .small()
                        .color(MUTED),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Refresh").clicked() {
                    self.refresh_servers();
                }
                if ui.link("Directory").clicked() {
                    let _ = open::that(&self.settings.directory);
                }
            });
        });
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.server_filter)
                    .hint_text("Find a server or map")
                    .desired_width((ui.available_width() - 330.).max(120.)),
            );
            ui.checkbox(&mut self.server_all_builds, "All builds");
            ui.checkbox(&mut self.server_online_only, "Online only");
            ui.checkbox(&mut self.favorites_only, "Favorites");
            egui::ComboBox::from_id_salt("server-order")
                .width(85.)
                .selected_text(["Name", "Players", "Status"][self.server_sort as usize])
                .show_ui(ui, |ui| {
                    for (i, name) in ["Name", "Players", "Status"].into_iter().enumerate() {
                        ui.selectable_value(&mut self.server_sort, i as u8, name);
                    }
                });
        });
        let query = self.server_filter.trim().to_lowercase();
        let mut servers: Vec<_> = self
            .servers
            .iter()
            .filter(|s| {
                (self.server_all_builds || s.matches(self.settings.selected))
                    && (!self.server_online_only || (s.fresh() && s.online))
                    && (!self.favorites_only
                        || self.preferences.favorite(&self.settings.directory, &s.id))
                    && (query.is_empty()
                        || s.name.to_lowercase().contains(&query)
                        || s.current_map
                            .as_deref()
                            .unwrap_or("")
                            .to_lowercase()
                            .contains(&query)
                        || s.rotation
                            .iter()
                            .any(|m| m.title.to_lowercase().contains(&query)))
            })
            .cloned()
            .collect();
        servers.sort_by(|a, b| {
            let primary = match self.server_sort {
                1 => b
                    .players
                    .filter(|_| b.fresh())
                    .cmp(&a.players.filter(|_| a.fresh())),
                2 => (b.fresh(), b.online).cmp(&(a.fresh(), a.online)),
                _ => std::cmp::Ordering::Equal,
            };
            primary
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.id.cmp(&b.id))
        });
        if !servers
            .iter()
            .any(|s| Some(&s.id) == self.selected_server.as_ref())
        {
            self.selected_server = servers.first().map(|s| s.id.clone());
        }
        ui.add_space(5.);
        ui.label(
            RichText::new(format!(
                "{} {} · {}",
                servers.len(),
                if servers.len() == 1 {
                    "listing"
                } else {
                    "listings"
                },
                if self.server_all_builds {
                    "All game builds"
                } else {
                    self.settings.selected.title()
                }
            ))
            .small()
            .color(MUTED),
        );
        ui.separator();
        if servers.is_empty() {
            ui.add_space(18.);
            if self.server_filter.is_empty() && !self.server_online_only {
                ui.strong("No community servers yet");
                ui.label(RichText::new("Host a server or check back later.").color(MUTED));
                if ui.button("Host a server").clicked() {
                    self.page = Page::Host;
                }
            } else {
                ui.label("No servers match your filters.");
            }
            return;
        }
        let wide = ui.available_width() > 860.;
        let height =
            (ui.ctx().viewport_rect().bottom() - ui.cursor().top() - 38.).clamp(230., 1200.);
        let width = ui.available_width();
        let detail_width = if wide { 300. } else { 0. };
        let table_width = if wide {
            width - detail_width - 15.
        } else {
            width
        };
        let table_height = if wide {
            height
        } else {
            (height * 0.56).max(135.)
        };
        let mut clicked = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(table_width, table_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    use egui_extras::{Column, TableBuilder};
                    TableBuilder::new(ui)
                        .id_salt("community-server-table")
                        .striped(true)
                        .resizable(true)
                        .sense(egui::Sense::click())
                        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                        .column(
                            Column::remainder()
                                .resizable(false)
                                .at_least(150.)
                                .clip(true),
                        )
                        .column(Column::initial(130.).at_least(70.).clip(true))
                        .column(Column::exact(66.))
                        .column(Column::exact(76.))
                        .column(Column::exact(98.))
                        .max_scroll_height(table_height - 30.)
                        .min_scrolled_height(table_height - 30.)
                        .auto_shrink([false, false])
                        .header(27., |mut row| {
                            for title in ["Server", "Current map", "Players", "Game", "Status"] {
                                row.col(|ui| {
                                    ui.strong(title);
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(34., servers.len(), |mut row| {
                                let s = &servers[row.index()];
                                row.set_selected(Some(&s.id) == self.selected_server.as_ref());
                                row.col(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "{}{}",
                                                if self
                                                    .preferences
                                                    .favorite(&self.settings.directory, &s.id)
                                                {
                                                    "* "
                                                } else {
                                                    ""
                                                },
                                                s.name
                                            ))
                                            .strong(),
                                        )
                                        .truncate(),
                                    );
                                });
                                row.col(|ui| {
                                    ui.add(egui::Label::new(Self::map_name(s)).truncate());
                                });
                                row.col(|ui| {
                                    ui.label(
                                        s.players
                                            .filter(|_| s.fresh())
                                            .map(|n| {
                                                s.capacity
                                                    .map(|c| format!("{n}/{c}"))
                                                    .unwrap_or_else(|| n.to_string())
                                            })
                                            .unwrap_or_else(|| "Unknown".into()),
                                    );
                                });
                                row.col(|ui| {
                                    ui.add(egui::Label::new(Self::server_game(s)).truncate());
                                });

                                row.col(|ui| {
                                    ui.label(
                                        RichText::new(s.status_label()).color(
                                            if s.fresh() && s.online { ACCENT } else { MUTED },
                                        ),
                                    );
                                });
                                let response = row.response();
                                response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        &s.name,
                                    )
                                });
                                if response.clicked() {
                                    clicked = Some(s.id.clone());
                                }
                            })
                        });
                    if servers.is_empty() {
                        ui.label(RichText::new("No servers match these filters.").color(MUTED));
                    }
                },
            );
            if wide {
                ui.separator();
                ui.allocate_ui_with_layout(
                    Vec2::new(detail_width, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("server-inspector-wide")
                            .max_height(height)
                            .show(ui, |ui| {
                                if let Some(s) = servers
                                    .iter()
                                    .find(|s| Some(&s.id) == self.selected_server.as_ref())
                                {
                                    self.server_details(ui, s);
                                }
                            });
                    },
                );
            }
        });
        if let Some(id) = clicked {
            self.selected_server = Some(id);
        }
        if !wide {
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("server-inspector-bottom")
                .max_height((height - table_height - 15.).max(100.))
                .show(ui, |ui| {
                    if let Some(s) = servers
                        .iter()
                        .find(|s| Some(&s.id) == self.selected_server.as_ref())
                    {
                        self.server_details(ui, s);
                    }
                });
        }
    }
    fn host_view(&mut self, ui: &mut egui::Ui) {
        if let Some(mut draft) = self.host_editor.take() {
            ui.label(
                RichText::new(if draft.original.is_some() {
                    "Edit server"
                } else {
                    "Create server"
                })
                .size(17.)
                .strong(),
            );
            ui.add_space(7.);
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(300.));
            });
            ui.horizontal(|ui| {
                ui.label("Game build");
                egui::ComboBox::from_id_salt("host-build")
                    .selected_text(draft.build.title())
                    .show_ui(ui, |ui| {
                        for build in Build::ALL {
                            ui.selectable_value(&mut draft.build, build, build.title());
                        }
                    });
                ui.label("Players");
                ui.add(egui::DragValue::new(&mut draft.capacity).range(1..=24));
                ui.label("Port");
                ui.add(egui::DragValue::new(&mut draft.port).range(1024..=65135));
            });
            if draft
                .original
                .as_ref()
                .is_some_and(|h| h.build != draft.build)
            {
                ui.label(
                    RichText::new(
                        "This build installs separately. Your previous build files are kept.",
                    )
                    .small()
                    .color(MUTED),
                );
            }
            ui.horizontal(|ui| {
                ui.label("Connection");
                egui::ComboBox::from_id_salt("host-connection")
                    .selected_text(draft.connection.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut draft.connection,
                            ConnectionMode::Relay,
                            "Automatic relay (recommended)",
                        );
                        ui.selectable_value(
                            &mut draft.connection,
                            ConnectionMode::Direct,
                            "Direct connection",
                        );
                    });
            });
            ui.label(RichText::new(if draft.connection==ConnectionMode::Relay {"Uses the community relay. No router port forwarding; public listing is optional."}else{"Uses your public IP. Forward UDP for your game port and the port 400 higher."}).small().color(MUTED));
            ui.add_space(8.);
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong("Map rotation");
                if ui.button("Add map").clicked() {
                    draft.picker = true;
                    draft.replace = None;
                }
                if ui.button("Browse Workshop").clicked() {
                    self.choose_build(draft.build);
                    self.open_maps();
                }
            });
            if draft.rotation.is_empty() {
                ui.label(
                    RichText::new("No maps selected. The server will start on Datacenter.")
                        .color(MUTED),
                );
            }
            let mut action = None;
            for (index, map) in draft.rotation.iter().enumerate() {
                let date = self
                    .maps
                    .iter()
                    .find(|m| m.id == map.id)
                    .and_then(|m| m.versions.iter().find(|v| v.content_id == map.content_id))
                    .map(|v| v.date())
                    .unwrap_or_else(|| "Saved version".into());
                Self::card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}.", index + 1)).color(MUTED));
                        ui.add(egui::Label::new(&map.title).truncate());
                        ui.label(RichText::new(date).small().color(MUTED));
                        if ui.small_button("Change").clicked() {
                            action = Some((index, 0));
                        }
                        if ui
                            .add_enabled(index > 0, egui::Button::new("↑"))
                            .on_hover_text("Move earlier")
                            .clicked()
                        {
                            action = Some((index, 1));
                        }
                        if ui
                            .add_enabled(index + 1 < draft.rotation.len(), egui::Button::new("↓"))
                            .on_hover_text("Move later")
                            .clicked()
                        {
                            action = Some((index, 2));
                        }
                        if ui.small_button("Remove").clicked() {
                            action = Some((index, 3));
                        }
                    });
                });
            }
            if let Some((index, kind)) = action {
                match kind {
                    0 => {
                        draft.picker = true;
                        draft.replace = Some(index);
                    }
                    1 => draft.rotation.swap(index, index - 1),
                    2 => draft.rotation.swap(index, index + 1),
                    _ => {
                        draft.rotation.remove(index);
                        draft.replace = None;
                    }
                }
            }
            if draft.rotation.len() > 1 {
                ui.label(RichText::new("This rotation stays saved, but starting pinned multi-map rotation is not verified yet. Use one map to host safely.").small().color(Color32::from_rgb(242,194,113)));
            }
            if !draft.rotation.is_empty() {
                ui.horizontal(|ui| {
                    ui.label("Game mode");
                    egui::ComboBox::from_id_salt("host-mode")
                        .selected_text(if draft.mode == "CUSTOM" {
                            "Custom game mode"
                        } else {
                            &draft.mode
                        })
                        .show_ui(ui, |ui| {
                            for (value, label) in [
                                ("CUSTOM", "Custom game mode"),
                                ("DM", "Deathmatch"),
                                ("TDM", "Team deathmatch"),
                                ("SND", "Search and destroy"),
                                ("GUN", "Gun game"),
                            ] {
                                ui.selectable_value(&mut draft.mode, value.to_owned(), label);
                            }
                        });
                });
            }
            if draft.picker {
                ui.add_space(7.);
                Self::card().show(ui, |ui| {
                    ui.strong(if draft.replace.is_some() {
                        "Choose a replacement map"
                    } else {
                        "Choose a downloaded map"
                    });
                    let mut pick = None;
                    egui::ScrollArea::vertical()
                        .id_salt("host-map-picker")
                        .max_height(220.)
                        .show(ui, |ui| {
                            let mut count = 0;
                            for map in &self.maps {
                                for version in &map.versions {
                                    if let Some(folder) = version
                                        .folder
                                        .as_ref()
                                        .filter(|p| p.join("LinuxServer.pak").is_file())
                                    {
                                        count += 1;
                                        ui.horizontal(|ui| {
                                            ui.label(&map.title);
                                            ui.label(
                                                RichText::new(version.date()).small().color(MUTED),
                                            );
                                            if ui
                                                .button(if draft.replace.is_some() {
                                                    "Use map"
                                                } else {
                                                    "Add"
                                                })
                                                .clicked()
                                            {
                                                pick = Some(HostMap {
                                                    id: map.id.clone(),
                                                    title: map.title.clone(),
                                                    content_id: version.content_id.clone(),
                                                    folder: folder.clone(),
                                                });
                                            }
                                        });
                                    }
                                }
                            }
                            if count == 0 {
                                ui.label("No server maps downloaded yet.");
                            }
                        });
                    if let Some(map) = pick {
                        draft.add(map);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Find and download maps").clicked() {
                            self.choose_build(draft.build);
                            self.open_maps();
                        }
                        if ui.button("Close picker").clicked() {
                            draft.picker = false;
                            draft.replace = None;
                        }
                    });
                });
            }
            ui.add_space(10.);
            ui.separator();
            let mut finished = false;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Save server").fill(ACCENT))
                    .clicked()
                {
                    let candidate = if let Some(old) = &draft.original {
                        hosting::edit(
                            &self.settings,
                            old,
                            &draft.name,
                            draft.build,
                            draft.port,
                            draft.capacity,
                            &draft.mode,
                            draft.rotation.clone(),
                        )
                    } else {
                        hosting::create(
                            &self.settings,
                            &draft.name,
                            draft.build,
                            draft.port,
                            draft.capacity,
                            draft.rotation.clone(),
                        )
                        .map(|mut h| {
                            if !h.rotation.is_empty() {
                                h.mode = draft.mode.clone();
                            }
                            h
                        })
                    };
                    let result = candidate.and_then(|mut host| {
                        host.connection = draft.connection;
                        let mut updated = self.hosts.clone();
                        if let Some(index) = updated.iter().position(|h| h.id == host.id) {
                            updated[index] = host;
                        } else {
                            updated.push(host);
                        }
                        hosting::store(&updated)?;
                        self.hosts = updated;
                        Ok(())
                    });
                    match result {
                        Ok(()) => {
                            finished = true;
                            self.error = false;
                            self.status =
                                "Server saved. Single-map hosting preserves its selected version."
                                    .into();
                        }
                        Err(error) => {
                            self.error = true;
                            self.status = error.to_string();
                        }
                    }
                }
                if ui.button("Cancel").clicked() {
                    finished = true;
                }
            });
            if !finished {
                self.host_editor = Some(draft);
            }
            return;
        }
        Self::title(ui, "Host a server", "");
        if ui.button("Create server").clicked() {
            self.host_editor = Some(HostEditor::new(self.settings.selected));
        }
        ui.add_space(7.);
        for host in self.hosts.clone() {
            let running = hosting::host_running(&host);
            Self::card().show(ui, |ui| {
                ui.label(RichText::new(&host.name).size(16.).strong());
                ui.label(
                    RichText::new(format!(
                        "{} · {} · {} {}",
                        host.build.title(),
                        if running { "Running" } else { "Stopped" },
                        host.rotation.len(),
                        if host.rotation.len() == 1 {
                            "map"
                        } else {
                            "maps"
                        }
                    ))
                    .color(MUTED),
                );
                if let Some(map) = host.rotation.first() {
                    ui.label(format!("Starts on {}", map.title));
                }
                ui.label(RichText::new(host.connection.label()).small().color(MUTED));
                if host.connection == ConnectionMode::Relay && running {
                    if let Ok(status) =
                        api::load::<serde_json::Value>(&host.folder.join("status.json"))
                    {
                        if let Some(message) = status["relay"]["message"].as_str() {
                            let color=match status["relay"]["state"].as_str(){Some("active")=>ACCENT,Some("unavailable")=>Color32::from_rgb(255,130,110),_=>Color32::from_rgb(235,190,100)};
                            ui.label(RichText::new(message).small().color(color));
                        }
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    let installed = host
                        .folder
                        .join("Game/Pavlov/Binaries/Linux/PavlovServer")
                        .is_file();
                    if !installed {
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Install server"))
                            .clicked()
                        {
                            let settings = self.settings.clone();
                            let h = host.clone();
                            self.job("Installing server…", move |notice| {
                                hosting::prepare(&settings, &h, &notice)?;
                                Ok(Event::Done("Server installed.".into()))
                            });
                        }
                    } else if running {
                        if ui.button("Stop").clicked() {
                            match hosting::stop(&host) {
                                Ok(()) => self.status = "Stopping server…".into(),
                                Err(error) => {
                                    self.status = error.to_string();
                                    self.error = true;
                                }
                            }
                        }
                    } else if ui
                        .add_enabled(!self.busy, egui::Button::new("Start"))
                        .clicked()
                    {
                        let settings = self.settings.clone();
                        let h = host.clone();
                        let cancel=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                        self.publish_cancel=Some(cancel.clone());
                        self.job("Preparing server maps…", move |notice| {
                            if h.connection==ConnectionMode::Relay && !crate::publishing::has_host_authorization(&settings,&h) {
                                if h.is_published(){crate::publishing::publish(&settings,&h,&notice,&cancel)?;}
                                else{crate::publishing::enroll_private(&settings,&h,&notice,&cancel)?;}
                            }
                            hosting::prepare(&settings, &h, &notice)?;
                            hosting::start(&h)?;
                            Ok(Event::Done("Server starting.".into()))
                        });
                    }
                    if installed && ui.button("Console").clicked() {
                        self.console_host = Some(host.id.clone());
                        self.console_text =
                            hosting::console_text(&host).unwrap_or_else(|e| e.to_string());
                        self.last_console = Instant::now();
                    }
                    if ui
                        .add_enabled(!running && !self.busy, egui::Button::new("Edit"))
                        .on_hover_text(
                            "Change the build, maps and rotation. Stop the server first.",
                        )
                        .clicked()
                    {
                        self.host_editor = Some(HostEditor::existing(host.clone()));
                    }
                    if host.connection==ConnectionMode::Relay && ui.add_enabled(!self.busy,egui::Button::new(if crate::publishing::has_host_authorization(&self.settings,&host){"Renew host authorization"}else{"Set up private relay"})).clicked() {
                        let settings=self.settings.clone();let h=host.clone();
                        let cancel=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));self.publish_cancel=Some(cancel.clone());
                        self.job("Opening Steam host setup…",move |notice| {
                            if h.is_published(){crate::publishing::publish(&settings,&h,&notice,&cancel)?;}
                            else{crate::publishing::enroll_private(&settings,&h,&notice,&cancel)?;}
                            Ok(Event::Done("Host authorized. Public listing visibility is kept as selected; start the server to connect its relay.".into()))
                        });
                    }
                    let mut published = host.is_published();
                    if ui
                        .add_enabled(
                            !self.busy,
                            egui::Checkbox::new(&mut published, "Public listing"),
                        )
                        .on_hover_text("Show this server in the community directory.")
                        .changed()
                    {
                        if published {
                            let settings = self.settings.clone();
                            let host = host.clone();
                            let cancel =
                                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                            self.publish_cancel = Some(cancel.clone());
                            self.job("Opening Steam publishing…", move |notice| {
                                let result =
                                    crate::publishing::publish(&settings, &host, &notice, &cancel);
                                if result
                                    .as_ref()
                                    .is_err_and(|e| e.to_string() == "Publishing cancelled.")
                                {
                                    return Ok(Event::Done("Publishing cancelled.".into()));
                                }
                                result?;
                                Ok(Event::Done(
                                    "Server published. Outside connection is not yet verified."
                                        .into(),
                                ))
                            });
                        } else {
                            let host = host.clone();
                            self.job("Unpublishing…", move |_| {
                                crate::publishing::unpublish(&host)?;
                                Ok(Event::Done(
                                    "Listing unpublished. Your server and enrollment are kept."
                                        .into(),
                                ))
                            });
                        }
                    }
                    if host.is_published() {
                        if let Some(link) = &host.listing_url {
                            if ui.button("Server page").clicked() {
                                let _ = open::that(link);
                            }
                        }
                    }
                    ui.menu_button("More", |ui| {
                        if ui.add_enabled(!self.busy,egui::Button::new("Revoke host authorization")).on_hover_text("Stops relay access and hides any public listing. A new Steam setup will be required.").clicked(){
                            let h=host.clone();self.job("Revoking host authorization…",move |_|{
                                crate::publishing::revoke_host(&h)?;Ok(Event::Done("Host authorization revoked. Automatic relay access is stopped.".into()))
                            });
                            ui.close();
                        }
                        if ui
                            .add_enabled(!running && !self.busy, egui::Button::new("Remove"))
                            .clicked()
                        {
                            self.delete_host = Some(host.id.clone());
                            ui.close();
                        }
                        if ui.button("Export Linux setup").clicked() {
                            ui.close();
                            if let Some(folder) = rfd::FileDialog::new()
                                .set_title("Save server setup")
                                .pick_folder()
                            {
                                match hosting::export(&host, &folder) {
                                    Ok(()) => self.status = "Setup exported.".into(),
                                    Err(error) => {
                                        self.status = error.to_string();
                                        self.error = true;
                                    }
                                }
                            }
                        }
                    });
                });
            });
            ui.add_space(7.);
        }
        if let Some(id) = self.delete_host.clone() {
            let mut close = false;
            egui::Modal::new(egui::Id::new("remove-host")).show(ui.ctx(),|ui| {
                ui.set_width(360.);ui.strong("Remove this server from the launcher?");
                ui.label("Downloaded files stay on disk. Any published listing must be unpublished separately.");
                ui.horizontal(|ui| {
                    if ui.button("Remove server").clicked() {
                        match hosting::without_host(&self.hosts,&id).and_then(|list|{hosting::store(&list)?;Ok(list)}) {Ok(list)=>{self.hosts=list;self.status="Server removed from the launcher.".into();close=true;},Err(error)=>{self.error=true;self.status=error.to_string();}}
                    }
                    if ui.button("Cancel").clicked() {close=true;}
                });
            });
            if close {
                self.delete_host = None;
            }
        }
    }
    fn settings_view(&mut self, ui: &mut egui::Ui) {
        Self::title(ui, "Settings", "");
        Self::card().show(ui, |ui| {
            ui.strong(format!("Launcher {}", env!("CARGO_PKG_VERSION")));
            if let Some(root) = self.settings.managed_root.clone() {
                ui.label(
                    RichText::new(root.display().to_string())
                        .small()
                        .color(MUTED),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Open launcher folder").clicked() {
                        let _ = open::that(&root);
                    }
                    if crate::updates::read_install(&root)
                        .ok()
                        .is_some_and(|i| i.previous.is_some())
                        && ui
                            .add_enabled(!self.busy, egui::Button::new("Restore previous version"))
                            .clicked()
                    {
                        match crate::updates::rollback(&root) {
                            Ok(()) => {
                                self.update_ready = true;
                                self.status =
                                    "Previous version restored. Restart the launcher when ready."
                                        .into();
                            }
                            Err(e) => {
                                self.error = true;
                                self.status = e.to_string();
                            }
                        }
                    }
                });
            } else if ui
                .add_enabled(
                    !self.busy,
                    egui::Button::new("Install launcher & shortcut…"),
                )
                .clicked()
            {
                self.launcher_install_dialog = true;
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !self.checking_updates,
                        egui::Button::new("Check for updates"),
                    )
                    .clicked()
                {
                    self.check_updates();
                }
                if self.checking_updates {
                    ui.spinner();
                } else {
                    ui.label(&self.update_message);
                }
            });
            if let (Some(release), Some(root)) = (
                self.update_release.clone(),
                self.settings.managed_root.clone(),
            ) {
                if !self.update_ready
                    && ui
                        .add_enabled(
                            !self.busy,
                            egui::Button::new(format!("Install update {}", release.version)),
                        )
                        .clicked()
                {
                    self.job("Downloading launcher update…", move |notice| {
                        crate::updates::apply(&root, &release, &notice)?;
                        Ok(Event::UpdateReady)
                    });
                }
            }
            if self.update_ready
                && ui
                    .add_enabled(!self.busy, egui::Button::new("Restart launcher"))
                    .clicked()
            {
                if let Some(root) = &self.settings.managed_root {
                    match crate::updates::start(root) {
                        Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => {
                            self.error = true;
                            self.status = e.to_string();
                        }
                    }
                }
            }
            ui.add_space(12.);
            ui.separator();
            ui.label(RichText::new("Community").strong());
            ui.add(egui::TextEdit::singleline(&mut self.settings.directory).desired_width(340.));

            if ui.small_button("Use Pavlov Commons default").clicked() {
                self.settings.directory = DEFAULT_COMMUNITY.into();
            }
            ui.add_space(12.);
            let build = self.settings.selected;
            ui.horizontal(|ui| {
                ui.label("Preferred region");
                let mut region =
                    crate::native_lobbies::region_preference(&self.settings.directory, build);
                let before = region.clone();
                egui::ComboBox::from_id_salt("account-region")
                    .selected_text(&region)
                    .show_ui(ui, |ui| {
                        for value in crate::native_lobbies::REGION_CHOICES {
                            ui.selectable_value(&mut region, value.into(), value);
                        }
                    });
                if region != before {
                    if let Err(error) = crate::native_lobbies::save_region_preference(
                        &self.settings.directory,
                        build,
                        &region,
                    ) {
                        self.error = true;
                        self.status = error.to_string();
                    }
                }
            });
            if let Some(notice) =
                crate::native_lobbies::last_notice(&self.settings.directory, build)
            {
                ui.label(RichText::new(notice).small().color(MUTED));
            }
            ui.add_space(12.);
            ui.collapsing("Download options", |ui| {
                ui.checkbox(&mut self.settings.use_steam_client_downloads, "Download game builds through my Steam app (experimental)");
                ui.horizontal(|ui| {
                    ui.label("Download connections");
                    ui.add(egui::DragValue::new(&mut self.settings.download_connections).range(1..=32));
                });
                ui.label(RichText::new("Default: 8. Try 16 on a fast connection, or 4 if downloads repeatedly time out. Cancel and Retry resumes saved files.").small().color(MUTED));
                let remembered = api::load::<String>(&api::root().join("steam-account.json"))
                    .unwrap_or_default();
                if !remembered.is_empty() {
                    ui.label(format!("Steam download account: {remembered}"));
                }
                ui.horizontal(|ui| {
                    ui.label("Steam account");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.steam_username)
                            .desired_width(200.)
                            .hint_text("Detected automatically"),
                    );
                });
                ui.label(
                    RichText::new("Steam may request Steam Guard when downloading games.")
                        .small()
                        .color(MUTED),
                );
                if ui.button("Open download log").clicked() {
                    let path = api::root().join("download.log");
                    if path.is_file() {
                        let _ = open::that(path);
                    } else {
                        self.status = "No download log yet.".into();
                    }
                }
            });
            ui.add_space(16.);
            if ui.button("Choose library folder").clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.settings.library = p;
                }
            }
            ui.label(
                RichText::new(self.settings.library.display().to_string())
                    .small()
                    .color(MUTED),
            );
            ui.add_space(6.);
            ui.collapsing("Help and troubleshooting", |ui| {
                ui.label("Save a support report with build, Steam, community and selected-map file checks. No account details, addresses, paths or raw logs are included. Nothing is uploaded.");
                if ui.add_enabled(!self.busy,egui::Button::new("Save support report…")).clicked(){
                    if let Some(path)=rfd::FileDialog::new().set_file_name("PavlovCommons-support.json").add_filter("Support report",&["json"]).save_file(){
                        let settings=self.settings.clone();
                        self.job("Checking setup and selected map files…",move |_|{
                            crate::diagnostics::export(&settings,&path)?;
                            Ok(Event::Done("Support report saved. Review it before sharing with support.".into()))
                        });
                    }
                }
            });
            ui.add_space(8.);
            if Self::primary(ui, "Save settings").clicked() {
                let community = self
                    .settings
                    .directory
                    .trim()
                    .trim_end_matches('/')
                    .to_owned();
                let valid = api::url(&community);
                match valid {
                    Ok(_) => {
                        self.settings.use_community(&community);
                        self.persist();
                        self.refresh_servers();
                        self.status = "Community and settings saved for both builds.".into();
                        self.error = false;
                    }
                    Err(e) => {
                        self.status = e.to_string();
                        self.error = true;
                    }
                }
            }
        });
    }
}
impl eframe::App for Launcher {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive();
        if self.last_join_failure_poll.elapsed() >= Duration::from_secs(1) {
            self.last_join_failure_poll=Instant::now();
            let now=chrono::Utc::now().timestamp_millis();
            for build in Build::ALL {
                if let Some(failure)=crate::native_lobbies::last_failure(&self.settings.directory,build) {
                    if (0..120000).contains(&(now-failure.at)) && self.seen_join_failures.insert(failure.id.clone()) {
                        self.join_failure=Some((build,failure));
                    }
                }
            }
        }
        if let Some((build,failure))=self.join_failure.clone() {
            let mut open=true;
            let mut dismiss=false;
            egui::Window::new(format!("Could not join — {}",build.title()))
                .id(egui::Id::new("join-failure"))
                .collapsible(false).resizable(false).open(&mut open).default_width(420.)
                .show(ctx,|ui| {
                    ui.add(egui::Label::new(&failure.message).wrap());
                    if let Some(id)=&failure.request_id {
                        ui.label(RichText::new(format!("Support reference: {id}")).small().color(MUTED));
                    }
                    dismiss=ui.button("Dismiss").clicked();
                });
            if dismiss || !open {self.join_failure=None;}
        }
        if self.account.is_some() && !crate::native_lobbies::has_account(&self.settings.directory) {
            self.account=None;
            let auto:bool=api::load(&api::root().join("auto-steam-signin.json")).unwrap_or(true);
            if auto&&!self.busy {self.connect_account();}
        }
        if self.last_servers.elapsed() > Duration::from_secs(30) {
            self.refresh_servers();
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        self.toolbar(ctx);
        self.add_build_dialog(ctx);
        self.install_dialog(ctx);
        self.workflow_dialogs(ctx);
        if let Some(id) = self.console_host.clone() {
            if let Some(host) = self.hosts.iter().find(|h| h.id == id) {
                if self.last_console.elapsed() >= Duration::from_secs(1) {
                    self.console_text =
                        hosting::console_text(host).unwrap_or_else(|e| e.to_string());
                    self.last_console = Instant::now();
                }
                let mut open = true;
                egui::Window::new(format!("Console — {}", host.name))
                    .id(egui::Id::new("server-console"))
                    .open(&mut open)
                    .default_size([700., 400.])
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(if hosting::host_running(host) {
                                "Running"
                            } else {
                                "Stopped"
                            });
                            if ui.button("Open log folder").clicked() {
                                let _ = open::that(&host.folder);
                            }
                        });
                        ui.label(
                            RichText::new(
                                "Live output from this PC. Server administration stays local.",
                            )
                            .small()
                            .color(MUTED),
                        );
                        if hosting::host_running(host) {
                            if let Ok(status) =
                                api::load::<serde_json::Value>(&host.folder.join("status.json"))
                            {
                                if host.connection == ConnectionMode::Relay {
                                    if let Some(message) = status["relay"]["message"].as_str() {
                                        ui.label(message);
                                    }
                                }
                            }
                            if let Ok(status) = crate::backend::load::<serde_json::Value>(
                                &host.folder.join("status.json"),
                            ) {
                                if status["udpForwarding"].is_object() {
                                    let sent = status["udpForwarding"]["clientPackets"]
                                        .as_u64()
                                        .unwrap_or(0);
                                    let replies = status["udpForwarding"]["serverPackets"]
                                        .as_u64()
                                        .unwrap_or(0);
                                    ui.label(format!(
                                        "Game traffic: {sent} packets sent · {replies} replies"
                                    ));
                                    if sent == 0 {
                                        ui.label(
                                            RichText::new(
                                                "Waiting for a connection to reach this PC.",
                                            )
                                            .small()
                                            .color(MUTED),
                                        );
                                    }
                                }
                            }
                        }
                        egui::ScrollArea::both()
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.console_text)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(f32::INFINITY)
                                        .interactive(false),
                                );
                            });
                    });
                if !open {
                    self.console_host = None;
                }
            } else {
                self.console_host = None;
            }
        }

        if self.busy
            || self.error
            || (self.page!=Page::Library && !matches!(
                self.status.as_str(),
                "Ready"
                    | "Map details ready."
                    | "Workshop catalog updated."
                    | "Map versions are ready."
            ))
        {
            egui::TopBottomPanel::bottom("status")
                .frame(
                    egui::Frame::new()
                        .fill(Color32::from_rgb(27, 38, 52))
                        .inner_margin(4.),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if self.busy {
                            ui.add(egui::Spinner::new().size(12.));
                        }
                        let steam_transfer = self.status.starts_with("Steam:");
                        if self.busy && ui.small_button(if steam_transfer { "Stop waiting" } else { "Cancel" }).clicked() {
                            for cancel in [
                                &self.cancel_task,
                                &self.lobby_signin_cancel,
                                &self.publish_cancel,
                            ]
                            .into_iter()
                            .flatten()
                            {
                                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                            self.status = if steam_transfer {
                                "Stopping Commons monitoring. Steam continues downloading independently.".into()
                            } else { "Cancelling… downloaded files are kept for resume.".into() };
                        }
                        if !self.busy
                            && self.error
                            && self.retry_action.is_some()
                            && ui.small_button("Retry").clicked()
                        {
                            self.retry();
                        }
                        ui.add(
                            egui::Label::new(RichText::new(&self.status).size(11.).color(
                                if self.error {
                                    Color32::from_rgb(240, 130, 125)
                                } else {
                                    MUTED
                                },
                            ))
                            .wrap(),
                        );
                    });
                });
        }
        self.library_actions(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(PAPER).inner_margin(if self.page==Page::Library{26.}else{12.}))
            .show(ctx, |ui| {
                if self.page==Page::Library{crate::design::background(ui.painter(),ui.max_rect().expand(26.));}
                egui::ScrollArea::vertical()
                    .id_salt("main")
                    .show(ui, |ui| {
                        if (self.account.is_none()||self.account_base!=self.settings.directory) && !matches!(self.page,Page::Builds|Page::Settings) {self.login_view(ui);return;}
                        match self.page {
                        Page::Library => self.library_view(ui),
                        Page::Builds => self.builds_view(ui),
                        Page::Maps => self.maps_view(ui),
                        Page::Servers => self.servers_view(ui),
                        Page::Host => self.host_view(ui),
                        Page::Settings => self.settings_view(ui),
                    }});
            });
    }
}

#[cfg(test)]
mod host_mode_tests {
    use super::*;
    #[test]
    fn selecting_a_workshop_map_preserves_the_chosen_game_mode() {
        let mut draft = HostEditor::new(Build::Update22);
        assert_eq!(draft.mode, "TDM");
        let map = HostMap {
            id: "123".into(),
            title: "Office".into(),
            content_id: "456".into(),
            folder: PathBuf::from("map"),
        };
        draft.add(map.clone());
        assert_eq!(draft.mode, "TDM");
        draft.rotation.clear();
        draft.mode = "SND".into();
        draft.add(map.clone());
        assert_eq!(draft.mode, "SND");
        draft.rotation.clear();
        draft.mode = "CUSTOM".into();
        draft.add(map);
        assert_eq!(draft.mode, "CUSTOM");
    }
}
