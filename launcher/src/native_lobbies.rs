//! Production HTTPS native-lobby client. Player tokens are never pilot/worker keys.
use crate::{backend, model::Build};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::{
        atomic::AtomicBool,
        mpsc::Sender,
    },
    time::Duration,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Credential {
    community: String,
    build: String,
    token: String,
    expires_at: i64,
    #[serde(default)] steam_id:Option<String>,
}
fn valid_secret(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn origin(value: &str) -> Result<reqwest::Url> {
    let u = reqwest::Url::parse(value)?;
    ensure!(
        u.scheme() == "https"
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && u.path() == "/"
            && u.query().is_none()
            && u.fragment().is_none(),
        "Native lobbies require a plain HTTPS community origin."
    );
    Ok(u)
}
fn directory() -> Result<PathBuf> {
    let p = backend::root().join("NativeLobbies");
    fs::create_dir_all(&p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&p, fs::Permissions::from_mode(0o700))?;
    }
    Ok(p)
}
fn path(base: &str, build: Build) -> Result<PathBuf> {
    let u = origin(base)?;
    Ok(directory()?.join(format!(
        "{}-{}.dat",
        format!(
            "{:x}",
            Sha256::digest(u.origin().ascii_serialization().as_bytes())
        ),
        build.key()
    )))
}
#[cfg(windows)]
mod protected {
    use super::*;
    #[repr(C)]
    struct Blob {
        size: u32,
        data: *mut u8,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            input: *const Blob,
            description: *const u16,
            entropy: *const Blob,
            reserved: *const std::ffi::c_void,
            prompt: *const std::ffi::c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            input: *const Blob,
            description: *mut *mut u16,
            entropy: *const Blob,
            reserved: *const std::ffi::c_void,
            prompt: *const std::ffi::c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(memory: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
    pub fn transform(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>> {
        ensure!(bytes.len() <= 16384, "Lobby authorization file too large.");
        let input = Blob {
            size: bytes.len() as u32,
            data: bytes.as_ptr() as *mut u8,
        };
        let mut output = Blob {
            size: 0,
            data: std::ptr::null_mut(),
        };
        // DPAPI binds this secret to the current Windows user. Never use machine scope.
        let ok = unsafe {
            if encrypt {
                CryptProtectData(
                    &input,
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &input,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1,
                    &mut output,
                )
            }
        };
        ensure!(
            ok != 0,
            "Windows could not protect or unlock this lobby authorization."
        );
        let result =
            unsafe { std::slice::from_raw_parts(output.data, output.size as usize).to_vec() };
        unsafe {
            LocalFree(output.data.cast());
        }
        Ok(result)
    }
}
fn store(c: &Credential, build: Build) -> Result<()> {
    let destination = path(&c.community, build)?;
    let bytes = serde_json::to_vec(c)?;
    #[cfg(windows)]
    let bytes = protected::transform(&bytes, true)?;
    let pending = destination.with_extension(format!("{}.pending", uuid::Uuid::new_v4()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&pending)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    // Reuse the launcher's Windows rename retry behavior without exposing plaintext.
    let mut tries = 0;
    loop {
        match fs::rename(&pending, &destination) {
            Ok(()) => break,
            Err(e)
                if tries < 20
                    && matches!(
                        e.kind(),
                        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::AlreadyExists
                    ) =>
            {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                let _ = fs::remove_file(&pending);
                return Err(e.into());
            }
        }
    }
    Ok(())
}
fn load(base: &str, build: Build) -> Result<Credential> {
    let p = path(base, build)?;
    ensure!(
        fs::metadata(&p)?.len() <= 16384,
        "Lobby authorization file too large."
    );
    let bytes = fs::read(p)?;
    #[cfg(windows)]
    let bytes = protected::transform(&bytes, false)?;
    let c: Credential = serde_json::from_slice(&bytes)?;
    ensure!(
        origin(&c.community)?.origin() == origin(base)?.origin()
            && c.build == build.key()
            && valid_secret(&c.token)
            && c.expires_at > chrono::Utc::now().timestamp_millis(),
        "Sign in with Steam again to reconnect your account."
    );
    Ok(c)
}
pub fn has_authorization(base: &str, build: Build) -> bool {
    load(base, build).is_ok()
}
pub fn has_account(base: &str) -> bool {
    Build::ALL
        .into_iter()
        .any(|build| has_authorization(base, build))
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Account {
    pub steam_id: String,
    pub display_name: String,
    #[serde(default)] pub avatar_url: Option<String>,
}
pub fn account(base: &str) -> Option<Account> {
    if !has_account(base) { return None; }
    let account: Account=backend::load(&local_file(base,Build::Update28,"account").ok()?).ok()?;
    (account.steam_id.len()==17 && account.steam_id.starts_with("7656119")
        && account.steam_id.bytes().all(|b|b.is_ascii_digit())
        && !account.display_name.is_empty() && account.display_name.len()<=320
        && !account.display_name.chars().any(char::is_control)).then_some(account)
}
pub fn reuse_steam_account(base:&str,build:Build,steam_id:&str)->bool {
    if account(base).is_none_or(|a|a.steam_id!=steam_id) {return false;}
    if let Ok(c)=load(base,build) {
        return c.steam_id.as_deref()==Some(steam_id) && c.expires_at>chrono::Utc::now().timestamp_millis()+3600000;
    }
    if !Build::ALL.into_iter().any(|b|load(base,b).is_ok_and(|c|c.steam_id.as_deref()==Some(steam_id)&&c.expires_at>chrono::Utc::now().timestamp_millis()+3600000)) {return false;}
    authorize_build(base,build).is_ok()
}
// Retry only the cancellation of an exact authenticated allocation. Never
// retry Create: that could allocate duplicate game servers after a lost reply.
fn retryable_cancel(error:&anyhow::Error)->bool{
    let text=error.to_string();
    text.contains("HTTPS lobby service is unavailable")||text.contains("HTTP 429")||(500..=504).any(|code|text.contains(&format!("HTTP {code}")))
}
fn retry_cancel(base:&str,build:Build,session:&str,body:Value,token:String)->bool{
    use std::sync::{Mutex,OnceLock};
    static ACTIVE:OnceLock<Mutex<std::collections::BTreeSet<String>>>=OnceLock::new();
    if uuid::Uuid::parse_str(session).is_err(){return false;}
    let key=format!("{base}|{}|{session}",build.key());
    let active=ACTIVE.get_or_init(Mutex::default);
    {let mut jobs=active.lock().unwrap();if jobs.contains(&key){return true;}if jobs.len()>=32{return false;}jobs.insert(key.clone());}
    let base=base.to_owned();
    std::thread::spawn(move||{
        for delay in [1,2,4,8]{
            std::thread::sleep(Duration::from_secs(delay));
            match api(&base,&format!("/api/lobbies/{}/request",build.key()),Some(&body),Some(&token)){
                Ok(_)=>{let _=save_notice(&base,build,"Previous lobby cancellation confirmed.");break;},
                Err(error)=>{
                    let text=error.to_string();
                    if text.contains("HTTP 404")||text.contains("HTTP 410"){break;}
                    if !retryable_cancel(&error){let _=save_notice(&base,build,"Could not finish cancelling the previous lobby. Check Steam sign-in and try again.");break;}
                    if delay==8{let _=save_notice(&base,build,"Still waiting for the server to shut down. Please try again shortly.");}
                }
            }
        }
        active.lock().unwrap().remove(&key);
    });
    true
}
pub fn connect_steam_ticket(base: &str, build: Build, ticket: &str, expected_steam: &str) -> Result<()> {
    ensure!((80..=8192).contains(&ticket.len()) && ticket.len()%2==0 && ticket.bytes().all(|c|c.is_ascii_hexdigit()),"Steam returned an invalid session ticket.");
    let mut body=json!({"build":build.key(),"ticket":ticket});
    if let Ok(c)=load(base,build) {body["existingToken"]=json!(c.token);}
    let v=api(base,"/api/lobbies/auth/steam-client",Some(&body),None)?;
    let profile:Account=serde_json::from_value(v["account"].clone()).context("Steam profile missing.")?;
    ensure!(profile.steam_id==expected_steam && profile.steam_id.len()==17 && profile.steam_id.starts_with("7656119") && profile.steam_id.bytes().all(|b|b.is_ascii_digit()),"Steam identity was not verified.");
    let credential=Credential {community:origin(base)?.origin().ascii_serialization(),build:build.key().into(),token:v["token"].as_str().context("Steam sign-in missing.")?.into(),expires_at:v["expiresAt"].as_i64().context("Steam sign-in expiry missing.")?,steam_id:Some(profile.steam_id.clone())};
    ensure!(valid_secret(&credential.token) && v["build"]==build.key() && credential.expires_at>chrono::Utc::now().timestamp_millis(),"Invalid community sign-in.");
    for other in Build::ALL {
        if let Ok(old)=load(base,other) {
            if old.steam_id.as_deref()!=Some(profile.steam_id.as_str()) {
                let _=api(base,&format!("/api/lobbies/{}/logout",other.key()),Some(&json!({})),Some(&old.token));
                let _=fs::remove_file(path(base,other)?);
            }
        }
    }
    store(&credential,build)?;
    backend::save(&local_file(base,Build::Update28,"account")?,&profile)?;
    Ok(())
}
fn authorize_build(base: &str, build: Build) -> Result<Credential> {
    if let Ok(c) = load(base, build) {
        return Ok(c);
    }
    let existing = Build::ALL
        .into_iter()
        .find_map(|other| load(base, other).ok())
        .context("Sign in with Steam in Settings to play with your community.")?;
    let v = api(
        base,
        &format!("/api/lobbies/{}/authorize-build", existing.build),
        Some(&json!({"build":build.key()})),
        Some(&existing.token),
    )
    .context("Your community needs an update to reuse Steam sign-in between builds.")?;
    let c = Credential {
        community: existing.community,
        build: build.key().into(),
        token: v["token"]
            .as_str()
            .context("Community sign-in response missing.")?
            .into(),
        expires_at: v["expiresAt"]
            .as_i64()
            .context("Community sign-in expiry missing.")?,
        steam_id:existing.steam_id,
    };
    ensure!(
        v["build"] == build.key()
            && valid_secret(&c.token)
            && c.expires_at <= existing.expires_at
            && c.expires_at > chrono::Utc::now().timestamp_millis(),
        "Community returned an invalid sign-in authorization."
    );
    store(&c, build)?;
    Ok(c)
}
pub fn prepare_account(base: &str, build: Build) -> Result<()> {
    authorize_build(base, build)?;
    Ok(())
}
pub(crate) fn session_token(base:&str,build:Build)->Result<String> {let build=if build==Build::Update23 {Build::Update28}else{build};Ok(authorize_build(base,build)?.token)}
pub fn sign_out_account(base: &str) -> Result<()> {
    let mut failures = Vec::new();
    for build in Build::ALL {
        if has_authorization(base, build) {
            if let Err(e) = sign_out(base, build) {
                failures.push(e.to_string());
            }
        }
    }
    ensure!(
        failures.is_empty(),
        "Could not finish signing out. Check your connection and try again."
    );
    Ok(())
}

fn api(base: &str, path: &str, body: Option<&Value>, token: Option<&str>) -> Result<Value> {
    let u = origin(base)?;
    ensure!(
        path.starts_with("/api/lobbies/") && !path.contains(['?', '#']),
        "Invalid native lobby API path."
    );
    let mut req = backend::http()?
        .request(
            if body.is_some() {
                reqwest::Method::POST
            } else {
                reqwest::Method::GET
            },
            u.join(path)?,
        )
        .timeout(Duration::from_secs(if path=="/api/lobbies/auth/steam-client" {20}else{8}));
    if let Some(body) = body {
        ensure!(
            serde_json::to_vec(body)?.len() <= 32768,
            "Native lobby request too large."
        );
        req = req.json(body);
    }
    if let Some(t) = token {
        ensure!(valid_secret(t), "Invalid lobby authorization.");
        req = req.bearer_auth(t);
    }
    let reply = req
        .send()
        .context("The HTTPS lobby service is unavailable.")?;
    let status = reply.status();
    let request_id = reply
        .headers()
        .get("X-Commons-Request-Id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| uuid::Uuid::parse_str(v).is_ok())
        .map(str::to_owned);
    let mut bytes = Vec::new();
    reply.take(32769).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 32768, "Lobby response too large.");
    let value: Value = serde_json::from_slice(&bytes).context("Invalid lobby service response.")?;
    ensure!(
        status.is_success(),
        "HTTP {}{}: {}",
        status.as_u16(),
        request_id
            .map(|id| format!(" (request {id})"))
            .unwrap_or_default(),
        value["error"].as_str().unwrap_or("Lobby request failed.")
    );
    Ok(value)
}
pub fn check_community(base: &str) -> Result<Value> {
    let v = api(base, "/api/lobbies/config", None, None)?;
    ensure!(
        v["protocol"] == 1
            && v["region"] == "America"
            && v["regionPreferences"]
                .as_array()
                .is_some_and(|choices| choices.contains(&json!("Europe"))
                    && choices.contains(&json!("Asia-Pacific"))),
        "This community does not support the new native lobby client."
    );
    Ok(v)
}
pub const REGION_CHOICES: [&str; 4] = ["Game selection", "America", "Europe", "Asia-Pacific"];
fn local_file(base: &str, build: Build, kind: &str) -> Result<PathBuf> {
    let community = origin(base)?.origin().ascii_serialization();
    Ok(directory()?.join(format!(
        "{}-{:x}-{}.json",
        kind,
        Sha256::digest(community.as_bytes()),
        build.key()
    )))
}
pub fn region_preference(base: &str, build: Build) -> String {
    local_file(base, build, "region")
        .ok()
        .and_then(|p| backend::load::<Value>(&p).ok())
        .and_then(|v| {
            v["region"]
                .as_str()
                .filter(|r| REGION_CHOICES.contains(r))
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "Game selection".into())
}
pub fn save_region_preference(base: &str, build: Build, region: &str) -> Result<()> {
    ensure!(
        REGION_CHOICES.contains(&region),
        "Invalid region preference."
    );
    backend::save(
        &local_file(base, build, "region")?,
        &json!({"region":region}),
    )
}
fn save_notice(base: &str, build: Build, notice: &str) -> Result<()> {
    backend::save(
        &local_file(base, build, "notice")?,
        &json!({"notice":notice.chars().take(300).collect::<String>()}),
    )
}
fn save_failure(base: &str, build: Build, method:&str, path:&str, error: &str) -> Result<()> {
    let attempted = if build == Build::Update28 {
        method=="POST" && matches!(path,"/sessions/v1/create"|"/sessions/v1/status"|"/sessions/v1/join")
    } else { (method=="POST" && path.starts_with("/v2/server/find/"))
        || (method=="GET" && (path.starts_with("/v1/server/find/status/") || path.starts_with("/v1/server/join/"))) };
    if !attempted {return Ok(());}

    static WRITE:std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard=WRITE.lock().unwrap_or_else(|e|e.into_inner());
    let failure=crate::join_feedback::record(error);
    let previous=last_failure(base,build);
    if previous.is_some_and(|p|p.code==failure.code && p.message==failure.message && (0..60000).contains(&(failure.at-p.at))) {return Ok(());}
    backend::save(&local_file(base,build,"join-failure")?,&failure)?;
    save_notice(base,build,&failure.message)
}
pub fn last_failure(base:&str,build:Build)->Option<crate::join_feedback::Failure> {
    local_file(base,build,"join-failure").ok().and_then(|path|backend::load(&path).ok())
}
pub fn last_notice(base: &str, build: Build) -> Option<String> {
    local_file(base, build, "notice")
        .ok()
        .and_then(|p| backend::load::<Value>(&p).ok())
        .and_then(|v| v["notice"].as_str().map(|s| s.chars().take(300).collect()))
}
pub fn sign_in(base: &str, build: Build, notice: &Sender<String>, cancel: &AtomicBool) -> Result<()> {
    crate::steam_account::connect(base,build,notice,cancel)
}
pub fn sign_out(base: &str, build: Build) -> Result<()> {
    let c = load(base, build)?;
    api(
        base,
        &format!("/api/lobbies/{}/logout", build.key()),
        Some(&json!({})),
        Some(&c.token),
    )?;
    fs::remove_file(path(base, build)?)?;
    Ok(())
}
pub fn client_route_for(build: Build, method: &str, path: &str) -> bool {
    if path.len() > 2048 || path.contains(['?', '#', '%', '\\']) {
        return false;
    }
    if build == Build::Update28 {
        return method == "POST"
            && [
                "/sessions/v1/create",
                "/sessions/v1/status",
                "/sessions/v1/join",
                "/sessions/v1/cancel",
            ]
            .contains(&path);
    }
    let p: Vec<_> = path.split('/').collect();
    match p.as_slice() {
        ["", "v2", "server", "find", map, mode, region] => {
            method == "POST"
                && ["America", "Europe", "Asia", "AsiaPacific", "Asia-Pacific"].contains(region)
                && map.len() <= 64
                && mode.len() <= 64
                && !map.is_empty()
                && !mode.is_empty()
                && map.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && mode.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        }
        ["", "v1", "server", "find", "status" | "cancel", id]
        | ["", "v1", "server", "get", "full", id] => {
            method == "GET" && uuid::Uuid::parse_str(id).is_ok()
        }
        ["", "v1", "server", "join", id, steam] => {
            method == "GET"
                && uuid::Uuid::parse_str(id).is_ok()
                && steam.len() == 17
                && steam.bytes().all(|b| b.is_ascii_digit())
        }
        _ => false,
    }
}
fn workshop_item(build: Build, path: &str, body: &Value) -> Result<Option<String>> {
    let map = if build == Build::Update28 && path == "/sessions/v1/create" {
        body["map"].as_str().unwrap_or("")
    } else if build == Build::Update22 && path.starts_with("/v2/server/find/") {
        path.split('/')
            .skip(4)
            .take(2)
            .find(|v| v.to_ascii_uppercase().starts_with("UGC"))
            .unwrap_or("")
    } else {
        ""
    };
    if !map.to_ascii_uppercase().starts_with("UGC") {
        return Ok(None);
    }
    let id = crate::workshop::item_id(&map[3..])?;
    Ok(Some(id))
}
pub fn forward_for(
    base: &str,
    build: Build,
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<(u16, Vec<u8>)> {
    if (build == Build::Update28 && method == "POST" && path == "/sessions/v1/create")
        || (build == Build::Update22 && method == "POST" && path.starts_with("/v2/server/find/") && client_route_for(build,method,path)) {
        if let Ok(path)=local_file(base,build,"join-failure") {let _=std::fs::remove_file(path);}
    }
    let result = forward_request(base, build, method, path, body);
    if build == Build::Update22 {
        if let Err(error) = &result {
            let _ = save_failure(base, build, method,path, &error.to_string());
            if method == "POST" && path.starts_with("/v2/server/find/") && client_route_for(build, method, path) {
                let notice = crate::lobby_feedback::create(base, &error.to_string());
                return Ok((200, serde_json::to_vec(&json!({"id":notice["session"]["id"]}))?));
            }
            if method == "GET" && path.starts_with("/v1/server/find/status/") {
                let message = crate::lobby_feedback::message(base, &error.to_string());
                return Ok((200, serde_json::to_vec(&json!({"status":"PENDING","progressMessage":message,"progress":0}))?));
            }
        }
    }

    if let Err(error) = &result {
        let _ = save_failure(base, build, method,path, &error.to_string());
        if build == Build::Update28 && method == "POST" && path == "/sessions/v1/create"
            && body.len() <= 24576 && serde_json::from_slice::<Value>(body).is_ok_and(|v| v.is_object()) {
            return Ok((200, serde_json::to_vec(&crate::lobby_feedback::create(base, &error.to_string()))?));
        }
    }
    result
}
fn forward_request(
    base: &str,
    build: Build,
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<(u16, Vec<u8>)> {
    ensure!(
        client_route_for(build, method, path),
        "Unsupported native client operation."
    );
    ensure!(body.len() <= 24576, "Native request too large.");
    let mut body: Value = if body.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(body)?
    };
    ensure!(body.is_object(), "Native request must be a JSON object.");
    if build == Build::Update28 {
        if let Some(reply) = body["id"].as_str().and_then(|id| crate::lobby_feedback::reply(base, path, id)) {
            return Ok((200, serde_json::to_vec(&reply)?));
        }
    }
    if build == Build::Update22 && method == "GET" {
        let notice_path = if path.starts_with("/v1/server/find/status/") {Some("/sessions/v1/status")}
            else if path.starts_with("/v1/server/find/cancel/") {Some("/sessions/v1/cancel")} else {None};
        if let Some(notice_path) = notice_path {
            if let Some(reply) = crate::lobby_feedback::reply(base,notice_path,path.rsplit('/').next().unwrap_or("")) {
                let native = if notice_path.ends_with("cancel") {json!({"result":"OK"})}
                    else {json!({"status":"PENDING","progressMessage":reply["session"]["progressMessage"],"progress":0})};
                return Ok((200,serde_json::to_vec(&native)?));
            }
        }
    }
    let c = authorize_build(base, build)?;
    let region = region_preference(base, build);
    let mut request_path = path.to_owned();
    if region != "Game selection" {
        if build == Build::Update28 && path == "/sessions/v1/create" {
            body["region"] = json!(region);
        } else if build == Build::Update22 && path.starts_with("/v2/server/find/") {
            let mut pieces: Vec<&str> = path.split('/').collect();
            pieces[6] = &region;
            request_path = pieces.join("/");
        }
    }
    let selected =
        backend::load(&backend::root().join(format!("native-workshop-{}.json", build.key())))
            .unwrap_or_default();
    if build == Build::Update28 && path == "/sessions/v1/create" {
        if let Some(label) = body.as_object_mut().and_then(|o| o.remove("mapLabel")) {
            let label = label.as_str().context("Invalid selected map label.")?;
            let alias = body["map"].as_str().unwrap_or("").to_owned();
            if !alias.to_ascii_uppercase().starts_with("UGC") {
                let configuration = api(base, "/api/lobbies/config", None, None)?;
                let stock = configuration["builds"][build.key()]["stockMaps"]
                    .as_array()
                    .context("Your community must publish its installed stock map catalog.")?;
                if !stock
                    .iter()
                    .any(|v| v.as_str().is_some_and(|v| v.eq_ignore_ascii_case(&alias)))
                {
                    save_notice(
                        base,
                        build,
                        "Identifying the selected Workshop map through Steam…",
                    )?;
                    let id = crate::workshop_revision::resolve_label(label, &selected)?;
                    body["map"] = json!(format!("UGC{id}"));
                }
            }
        }
    }
    let item = workshop_item(build, &request_path, &body)?;
    let revision = if let Some(id) = &item {
        Some(crate::workshop_revision::resolve(&id, &selected)?)
    } else {
        None
    };
    let revision_notice = revision
        .as_ref()
        .map(|r| format!("{}: revision {}.", r.source, r.manifest));
    if let Some(message) = &revision_notice {
        let _ = save_notice(base, build, message);
    }
    let mut envelope = json!({"method":method,"path":request_path,"body":body});
    if let Some(revision) = &revision {
        envelope["workshopManifestId"] = json!(revision.manifest);
        envelope["clientContentReady"] = json!(revision.local_ready);
    }
    let status_request =
        path == "/sessions/v1/status" || path.starts_with("/v1/server/find/status/");
    let cancel_request =
        path == "/sessions/v1/cancel" || path.starts_with("/v1/server/find/cancel/");
    let session = if build == Build::Update28 {
        envelope["body"]["id"].as_str()
    } else {
        path.rsplit('/').next()
    }
    .unwrap_or("")
    .to_owned();
    if cancel_request {
        crate::lobby_content::cancel(base, build, &session);
    }
    if status_request {
        match crate::lobby_content::state(base, build, &session) {
            Some(crate::lobby_content::State::Ready) => {
                envelope["clientContentReady"] = json!(true)
            }
            Some(crate::lobby_content::State::Pending(_)) => {
                envelope["clientContentReady"] = json!(false)
            }
            Some(crate::lobby_content::State::Failed(message)) => {
                let cancel = if build == Build::Update28 {
                    json!({"method":"POST","path":"/sessions/v1/cancel","body":{"id":session}})
                } else {
                    json!({"method":"GET","path":format!("/v1/server/find/cancel/{session}"),"body":{}})
                };
                // Release this authenticated creator's reservation; never leave a
                // failed local download consuming community capacity.
                let _ = api(
                    base,
                    &format!("/api/lobbies/{}/request", build.key()),
                    Some(&cancel),
                    Some(&c.token),
                );
                crate::lobby_content::cancel(base, build, &session);
                anyhow::bail!("{message}");
            }
            None => {}
        }
    }
    let result = api(
        base,
        &format!("/api/lobbies/{}/request", build.key()),
        Some(&envelope),
        Some(&c.token),
    );
    let mut v = match result {
        Ok(v) => v,
        Err(error) => {
            if cancel_request && (error.to_string().contains("HTTP 404")||error.to_string().contains("HTTP 410")||
                (retryable_cancel(&error)&&retry_cancel(base,build,&session,envelope.clone(),c.token.clone()))){
                crate::lobby_feedback::cancelled(base);
                let _=save_notice(base,build,"Cancelling the lobby on the server. Cleanup will retry if the connection was interrupted.");
                let reply=if build==Build::Update28{json!({"result":"Success","session":{"id":session,"status":"Ended","progress":0}})}else{json!({"result":"OK"})};
                return Ok((200,serde_json::to_vec(&reply)?));
            }
            let _ = save_failure(base, build, method,path, &error.to_string());
            if build == Build::Update28 && path == "/sessions/v1/create" {
                return Ok((200, serde_json::to_vec(&crate::lobby_feedback::create(base, &error.to_string()))?));
            }
            if build == Build::Update28 && status_request && uuid::Uuid::parse_str(&session).is_ok() {
                let message = crate::lobby_feedback::message(base, &error.to_string());
                return Ok((200, serde_json::to_vec(&crate::lobby_feedback::pending(&session, &message))?));
            }
            return Err(error);
        }
    };
    if cancel_request { crate::lobby_feedback::cancelled(base); }
    let creating = path == "/sessions/v1/create" || path.starts_with("/v2/server/find/");
    let mut client_message = None;
    if creating || status_request {
        if let (Some(map), Some(manifest), Some(id)) = (
            v["selection"]["map"].as_str(),
            v["selection"]["workshopManifestId"].as_str(),
            v["lobbyId"].as_str(),
        ) {
            if let Some(item) = map.strip_prefix("UGC") {
                let client = match crate::lobby_content::start(base, build, id, item, manifest) {
                    Ok(client) => client,
                    Err(error) => {
                        if creating {
                            let cancel = if build == Build::Update28 { json!({"method":"POST","path":"/sessions/v1/cancel","body":{"id":id}}) }
                                else { json!({"method":"GET","path":format!("/v1/server/find/cancel/{id}"),"body":{}}) };
                            let _ = api(base, &format!("/api/lobbies/{}/request", build.key()), Some(&cancel), Some(&c.token));
                        }
                        return Err(error);
                    }
                };
                match client {
                    crate::lobby_content::State::Pending(message) => {
                        client_message = Some(message);
                        if status_request {
                            // Do not expose the native join credential until this
                            // player's matching client package is installed.
                            v["native"] = if build == Build::Update28 {
                                json!({"result":"Success","session":{"id":id,"status":"InProgress","progress":0}})
                            } else {
                                json!({"status":"FULFILLING"})
                            };
                        }
                    }
                    crate::lobby_content::State::Failed(message) => {
                        client_message = Some(message);
                        if status_request {
                            v["native"] = if build == Build::Update28 {
                                json!({"result":"Success","session":{"id":id,"status":"InProgress","progress":0}})
                            } else { json!({"status":"FULFILLING"}) };
                        }
                    }
                    crate::lobby_content::State::Ready => {}
                }
            }
        }
    }
    if status_request && build == Build::Update22 {
        let (message, progress) = in_game_progress(&v, client_message.as_deref());
        v["native"]["progressMessage"] = json!(message);
        v["native"]["progress"] = json!(progress);
    }
    if status_request && build == Build::Update28 {
        let (message, progress) = in_game_progress(&v, client_message.as_deref());
        if v["native"]["session"].is_object() {
            v["native"]["session"]["progressMessage"] = json!(message);
            v["native"]["session"]["progress"] = json!(progress);
            if let Some(map) = v["selection"]["map"].as_str().map(str::to_owned) {
                if map.strip_prefix("UGC").is_some_and(|id| crate::workshop::item_id(id).is_ok()) {
                    v["native"]["session"]["clientMap"] = json!(map);
                }
            }
        }
    }
    if let Some(message) = client_message {
        let _ = save_notice(base, build, &message);
    } else if let Some(notice) = v["routing"]["notice"].as_str() {
        let message = v["contentPreparation"]["message"]
            .as_str()
            .map(|m| format!("{m} {notice}"))
            .unwrap_or_else(|| notice.to_owned());
        let message = revision_notice
            .as_ref()
            .map(|r| format!("{message} {r}"))
            .unwrap_or(message);
        let _ = save_notice(base, build, &message);
    }
    let native = v.get("native").context("Native response missing.")?;
    if path == "/sessions/v1/create" || path.starts_with("/v2/server/find/") {
        let id = v["lobbyId"].as_str().context("Lobby identity missing.")?;
        ensure!(uuid::Uuid::parse_str(id).is_ok(), "Invalid lobby identity.");
        backend::save(
            &directory()?.join(format!(
                "last-{}-{}.json",
                format!("{:x}", Sha256::digest(c.community.as_bytes())),
                build.key()
            )),
            &json!({"id":id}),
        )?;
    }
    Ok((200, serde_json::to_vec(native)?))
}

// These strings go to the original VR lobby modal, not a launcher-only overlay.
// Native startup percentages are coarse milestones, not measured downloads.
// Preserve an indeterminate spinner unless Steam supplied an actual byte ratio.
fn in_game_progress(response: &Value, local: Option<&str>) -> (String, f64) {
    let (mut message,ratio)=progress_stage(response,local);
    if local.is_none() {
        let server=&response["serverPreparation"];
        if let Some(seconds)=server["elapsedSeconds"].as_u64().filter(|s|*s<=86400) {
            let elapsed=if seconds<60 {format!("{seconds}s")}else{format!("{}m {:02}s",seconds/60,seconds%60)};
            message=format!("{} — {elapsed}",message.trim_end_matches("..."));
            if server["heartbeatAgeSeconds"].as_u64().is_some_and(|s|s>=20) {
                message=format!("Waiting for a server update — {elapsed}. Cancel to retry.");
            }else if server["updateAgeSeconds"].as_u64().is_some_and(|s|s>=30) && matches!(server["stage"].as_str(),Some("downloading")) {
                message=format!("Waiting for Steam download data — {elapsed}. Still checking.");
            }
        }
    }
    (message,ratio)
}
fn progress_stage(response: &Value, local: Option<&str>) -> (String, f64) {
    if let Some(local) = local {
        if local.starts_with("Installing ") && local.contains(" through Steam") {
            if let Some(percent) = local.rsplit_once(' ').and_then(|(_, s)| s.strip_suffix('%')).and_then(|s| s.parse::<u32>().ok()).filter(|n| *n <= 100) {
                return (format!("Downloading map to your PC ({percent}%)"), percent as f64 / 100.0);
            }
        }
        let text = if local.starts_with("Previous map download is stopping") { "Previous map download is stopping..." }
            else if local.starts_with("Subscribing ") { "Preparing map in Steam..." }
            else if local.starts_with("Map setup failed:") { return (crate::join_feedback::vr_message(local),0.0); }
            else { "Preparing map on your PC..." };
        return (text.into(), 0.0);
    }
    let preparation = &response["contentPreparation"];
    let stage = preparation["state"].as_str();
    if matches!(stage, Some("downloading" | "staging")) {
        if let (Some(done), Some(total)) = (preparation["downloaded"].as_u64(), preparation["total"].as_u64()) {
            if total > 0 && total <= 1073741824 && done <= total {
                let percent = done.saturating_mul(100) / total;
                let label = if stage == Some("downloading") { "Downloading map on server" } else { "Copying map to server" };
                return (format!("{label} ({percent}%, {:.1}/{:.1} MB)",done as f64/1048576.0,total as f64/1048576.0), done as f64 / total as f64);
            }
        }
    }
    if let Some(stage)=response["serverPreparation"]["stage"].as_str() {
        let text=match stage {
            "waiting"=>"Waiting for an available game server...",
            "restarting"=>"Restarting the worker for your lobby...",
            "checking"=>"Checking the server's map cache...",
            "downloading"=>"Connecting to Steam to download the map...",
            "staging"=>"Copying the map to your game server...",
            "verifying"=>"Checking the map files on the server...",
            "starting"=>"Launching the game server process...",
            "initializing"=>"Initializing the game engine...",
            "steam"=>"Connecting the game server to Steam...",
            "dispatching"=>"Assigning your lobby to the game server...",
            "loading"=>"Loading your map on the game server...",
            "ready"=>"Server ready. Connecting...",
            _=>"Preparing the game server...",
        };
        return (text.into(),0.0);
    }
    let text = match stage {
        Some("queued") => "Preparing map on server...",
        Some("downloading") => "Downloading map on server...",
        Some("staging") => "Preparing map on server...",
        Some("verifying") => "Verifying map on server...",
        Some("loading") => "Loading map on server...",
        Some("ready") => "Connecting to server...",
        _ => match response["native"]["session"]["status"].as_str() {
            Some("Dispatching") => "Starting game server...",
            Some("InProgress") => "Loading map on server...",
            Some("Fullfilled") => "Connecting to server...",
            _ => "Waiting for a game server...",
        }
    };
    (text.into(), 0.0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn cancellation_retries_only_transient_transport_failures(){
        for text in ["The HTTPS lobby service is unavailable.","HTTP 429","HTTP 503"]{assert!(super::retryable_cancel(&anyhow::anyhow!("{text}")));}
        for text in ["HTTP 401","HTTP 403","HTTP 400","Invalid lobby authorization","Invalid JSON"]{assert!(!super::retryable_cancel(&anyhow::anyhow!("{text}")));}
    }

    use super::*;
    #[test]
    fn u22_preparation_feedback_includes_real_percent_and_elapsed_time() {
        let response=json!({"native":{"status":"FULFILLING"},"serverPreparation":{"stage":"downloading","elapsedSeconds":42,"heartbeatAgeSeconds":1},"contentPreparation":{"state":"downloading","downloaded":1048576,"total":4194304}});
        let (message,progress)=in_game_progress(&response,None);
        assert!(message.contains("25%"));assert!(message.contains("42s"));assert_eq!(progress,0.25);
    }
    #[test]
    fn vr_startup_stages_show_time_and_distinguish_a_missing_heartbeat() {
        let response=json!({"serverPreparation":{"stage":"initializing","elapsedSeconds":23,"heartbeatAgeSeconds":2}});
        assert_eq!(in_game_progress(&response,None),("Initializing the game engine — 23s".into(),0.0));
        let response=json!({"serverPreparation":{"stage":"loading","elapsedSeconds":65,"heartbeatAgeSeconds":21}});
        assert_eq!(in_game_progress(&response,None),("Waiting for a server update — 1m 05s. Cancel to retry.".into(),0.0));
        let response=json!({"serverPreparation":{"stage":"downloading","elapsedSeconds":65,"heartbeatAgeSeconds":1,"updateAgeSeconds":31},"contentPreparation":{"state":"downloading","downloaded":64,"total":100}});
        let (message,ratio)=in_game_progress(&response,None);
        assert!(message.contains("Waiting for Steam download data"));assert_eq!(ratio,0.64);
    }
    #[test]
    fn vr_progress_shows_real_downloads_and_never_treats_worker_milestones_as_percentages() {
        let response = json!({"contentPreparation":{"state":"loading"},"native":{"session":{"progress":0.9,"status":"InProgress","key":"preserved"}}});
        assert_eq!(in_game_progress(&response, None), ("Loading map on server...".into(), 0.0));
        assert_eq!(in_game_progress(&response, Some("Installing a map through Steam… 64%")), ("Downloading map to your PC (64%)".into(), 0.64));
        for invalid in ["Installing map through Steam… 101%", "Installing map through Steam… NaN%", "Preparing map… 99%"] {
            assert_eq!(in_game_progress(&response, Some(invalid)).1, 0.0);
        }
        assert_eq!(in_game_progress(&json!({"contentPreparation":{"state":"downloading"}}), None), ("Downloading map on server...".into(), 0.0));
        assert_eq!(in_game_progress(&json!({"contentPreparation":{"state":"downloading","downloaded":640,"total":1000}}), None), ("Downloading map on server (64%, 0.0/0.0 MB)".into(), 0.64));
        assert_eq!(in_game_progress(&json!({"contentPreparation":{"state":"downloading","downloaded":1001,"total":1000}}), None).1, 0.0);
    }
    #[cfg(windows)]
    #[test]
    fn windows_authorization_is_dpapi_ciphertext_for_the_current_user() {
        let plaintext = b"test-only lobby authorization";
        let encrypted = protected::transform(plaintext, true).unwrap();
        assert_ne!(encrypted, plaintext);
        assert_eq!(protected::transform(&encrypted, false).unwrap(), plaintext);
    }
    #[test]
    fn remote_authentication_requires_https_without_redirect_or_userinfo_targets() {
        for v in [
            "http://example.test",
            "http://127.0.0.1:4130",
            "https://user:pass@example.test",
            "https://example.test/path",
            "https://example.test/?token=x",
            "https://example.test/#x",
        ] {
            assert!(origin(v).is_err());
        }
        assert!(origin("https://community.example").is_ok());
    }
    #[test]
    fn worker_routes_and_build_crossovers_are_never_forwarded() {
        assert!(client_route_for(
            Build::Update28,
            "POST",
            "/sessions/v1/create"
        ));
        for p in [
            "/sessions/v1/server/dispatch",
            "/sessions/v1/server/report",
            "/api/enroll",
            "https://evil.example",
            "/v1/server/query/America/19320/private",
        ] {
            assert!(!client_route_for(Build::Update28, "POST", p));
            assert!(!client_route_for(Build::Update22, "GET", p));
        }
        assert!(!client_route_for(
            Build::Update22,
            "POST",
            "/sessions/v1/create"
        ));
        for region in ["America", "Europe", "Asia", "AsiaPacific", "Asia-Pacific"] {
            for selection in ["datacenter/SND", "sand/DM", "CUSTOM/UGC1773275497"] {
                assert!(client_route_for(
                    Build::Update22,
                    "POST",
                    &format!("/v2/server/find/{selection}/{region}")
                ));
            }
        }
        for path in [
            "/v2/server/find/../SND/Europe",
            "/v2/server/find/datacenter/SND;quit/Europe",
            "/v2/server/find/UGC1%2fquit/CUSTOM/Asia",
            "/v2/server/find/datacenter/SND/Other",
        ] {
            assert!(!client_route_for(Build::Update22, "POST", path));
        }
        assert!(client_route_for(
            Build::Update22,
            "POST",
            "/v2/server/find/datacenter/SND/America"
        ));
    }
}

#[cfg(test)]
mod workshop_revision_tests {
    use super::*;
    #[test]
    fn forwards_any_ingame_workshop_id_without_a_launcher_selection_lock() {
        assert_eq!(
            workshop_item(
                Build::Update22,
                "/v2/server/find/CUSTOM/UGC2711689367/Europe",
                &json!({})
            )
            .unwrap()
            .as_deref(),
            Some("2711689367")
        );
        assert_eq!(
            workshop_item(
                Build::Update28,
                "/sessions/v1/create",
                &json!({"map":"UGC999"})
            )
            .unwrap()
            .as_deref(),
            Some("999")
        );
        assert!(
            workshop_item(
                Build::Update28,
                "/sessions/v1/create",
                &json!({"map":"bunker"})
            )
            .unwrap()
            .is_none()
        );
    }
    #[test]
    fn failed_join_notices_are_scoped_deduplicated_and_do_not_capture_metadata_errors() {
        let base=format!("https://{}.invalid",uuid::Uuid::new_v4());let build=Build::Update22;
        save_failure(&base,build,"GET","/v1/server/get/full/0","HTTP 400").unwrap();
        assert!(last_failure(&base,build).is_none());
        save_failure(&base,build,"POST","/v2/server/find/datacenter/SND/America","HTTP 503: private-secret-token").unwrap();
        let first=last_failure(&base,build).unwrap();
        assert!(!first.message.contains("private-secret-token"));
        save_failure(&base,build,"POST","/v2/server/find/datacenter/SND/America","HTTP 503: same failure").unwrap();
        assert_eq!(last_failure(&base,build).unwrap().id,first.id);
        assert!(last_failure(&base,Build::Update28).is_none());
        save_notice(&base,build,"Later progress").unwrap();
        assert_eq!(last_failure(&base,build).unwrap().id,first.id);
        for suffix in ["join-failure","notice"] {let _=std::fs::remove_file(local_file(&base,build,suffix).unwrap());}
    }

}
