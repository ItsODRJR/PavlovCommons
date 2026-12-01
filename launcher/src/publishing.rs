use crate::{backend::*, hosting, model::*};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

#[derive(Clone, Serialize, Deserialize)]
struct Credential {
    community: String,
    server_id: Option<String>,
    token: String,
    #[serde(default)]
    expires_at: Option<i64>,
}
fn path(h: &Host) -> PathBuf {
    root().join("Publications").join(format!("{}.json", h.id))
}
pub(crate) fn relay_credential(h: &Host) -> Result<(String, String, String)> {
    let c: Credential = load(&path(h)).context("Choose Set up private relay and approve Steam host enrollment. Public listing can stay off.")?;
    url(&c.community)?;
    if let Some(expiry) = c.expires_at {
        ensure!(
            expiry > chrono::Utc::now().timestamp_millis(),
            "Host authorization expired. Renew Steam host setup; Public listing can stay off."
        );
    }
    Ok((
        c.community,
        c.server_id
            .context("Complete private Steam host setup before using Automatic relay.")?,
        c.token,
    ))
}
pub fn has_host_authorization(settings: &Settings, host: &Host) -> bool {
    load::<Credential>(&path(host)).is_ok_and(|c| {
        c.community == settings.directory.trim_end_matches('/')
            && c.server_id.is_some()
            && c.expires_at
                .is_some_and(|t| t > chrono::Utc::now().timestamp_millis())
    })
}
pub fn enroll_private(
    settings: &Settings,
    host: &Host,
    notice: &Sender<String>,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<()> {
    configure(settings, host, notice, cancel, false)
}
fn store_private(path: &std::path::Path, credential: &Credential) -> Result<()> {
    let parent = path.parent().context("Publication folder missing")?;
    std::fs::create_dir_all(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
    }
    save(path, credential)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}
fn response(reply: reqwest::blocking::Response) -> Result<Value> {
    let status = reply.status();
    ensure!(
        status.as_u16() != 404,
        "This community needs the Steam publishing update on its directory server."
    );
    let value: Value = reply
        .json()
        .context("This community needs the Steam publishing update on its directory server.")?;
    ensure!(
        status.is_success(),
        "{}",
        value["error"]
            .as_str()
            .unwrap_or("Community request failed.")
    );
    Ok(value)
}
#[cfg(test)]
fn authorization_target(origin: &reqwest::Url, target: &str, flow: &str) -> Result<reqwest::Url> {
    let browser = reqwest::Url::parse(target)?;
    let query: Vec<_> = browser.query_pairs().collect();
    ensure!(
        browser.origin() == origin.origin()
            && browser.path() == "/api/steam/start"
            && browser.username().is_empty()
            && browser.password().is_none()
            && browser.fragment().is_none()
            && query.len() == 1
            && query[0].0 == "flow"
            && query[0].1 == flow,
        "Community returned an unexpected sign-in link."
    );
    Ok(browser)
}
pub fn publish(
    settings: &Settings,
    host: &Host,
    notice: &Sender<String>,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<()> {
    configure(settings, host, notice, cancel, true)
}
fn configure(
    settings: &Settings,
    host: &Host,
    notice: &Sender<String>,
    cancel: &std::sync::atomic::AtomicBool,
    public_listing: bool,
) -> Result<()> {
    let base = settings.directory.trim_end_matches('/').to_owned();
    if host.connection == ConnectionMode::Relay {
        let ready = http()?.get(format!("{base}/api/relay/config")).send()?;
        ensure!(
            ready.status().is_success() && ready.json::<Value>()?["enabled"] == true,
            "This community has not enabled relay hosting yet. Choose Direct connection for port-forwarded hosting."
        );
    }
    url(&base)?;
    if !public_listing {
        let capabilities = response(http()?.get(format!("{base}/api/steam/config")).send()?)?;
        ensure!(
            capabilities["privateHostEnrollment"] == true,
            "This community needs the private host enrollment update. Public listing was not changed."
        );
    }
    let mut credential = load::<Credential>(&path(host))
        .ok()
        .filter(|c| c.community == base)
        .unwrap_or_else(|| Credential {
            community: base.clone(),
            server_id: None,
            token: format!(
                "{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            ),
            expires_at: None,
        });
    // Keep the server-scoped token local; a publish retry reuses enrollment.
    store_private(&path(host), &credential)?;
    let client = http()?;
    let account=crate::native_lobbies::session_token(&base,host.build)?;
    let created = response(client.post(format!("{base}/api/steam/device")).bearer_auth(&account).json(&json!({
        "hostId":host.id,"name":host.name,"gameBuild":host.build.key(),"port":host.port,"capacity":host.capacity,
        "connectionMode":host.connection.key(),"purpose":if public_listing {"publish"} else {"enroll"},
        "credentialHash":format!("{:x}",Sha256::digest(credential.token.as_bytes())),
        "rotation":host.rotation.iter().map(|m|json!({"id":m.id,"title":m.title,"mode":host.mode,"contentId":m.content_id})).collect::<Vec<_>>()
    })).send()?)?;
    let id = created["id"].as_str().context("Publish request missing")?;
    let proof = created["proof"]
        .as_str()
        .context("Publish credential missing")?;
    ensure!(created["authentication"]=="launcher-session","This community needs an update to reuse your Steam account for hosting.");
    let action=if public_listing {"publish"}else{"enroll"};
    response(client.post(format!("{base}/api/steam/{action}")).bearer_auth(&account).json(&json!({"id":id,"proof":proof})).send()?)?;
    let _=notice.send(if public_listing {"Publishing your server…"}else{"Setting up private hosting…"}.into());
    let deadline = Instant::now() + Duration::from_secs(600);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_secs(3));
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            let state = response(
                client
                    .post(format!("{base}/api/steam/cancel"))
                    .json(&json!({"id":id,"proof":proof}))
                    .send()?,
            )?;
            if !["published", "enrolled"].contains(&state["state"].as_str().unwrap_or("")) {
                anyhow::bail!("Publishing cancelled.");
            }
        }
        let result = response(
            client
                .post(format!("{base}/api/steam/poll"))
                .json(&json!({"id":id,"proof":proof}))
                .send()?,
        )?;
        if ["published", "enrolled"].contains(&result["state"].as_str().unwrap_or("")) {
            let server_id = result["serverId"]
                .as_str()
                .context("Listing identity missing")?;
            ensure!(
                uuid::Uuid::parse_str(server_id).is_ok(),
                "Invalid listing identity"
            );
            credential.server_id = Some(server_id.into());
            credential.expires_at = result["authorizationExpiresAt"].as_i64();
            store_private(&path(host), &credential)?;
            let mut hosts = hosting::hosts();
            if let Some(h) = hosts.iter_mut().find(|h| h.id == host.id) {
                h.listing_url = Some(format!("{base}/servers/{server_id}"));
                h.listing_published = Some(result["published"] == true);
                hosting::store(&hosts)?;
            }
            if hosting::host_running(host) {
                report(host);
            }
            return Ok(());
        }
    }
    anyhow::bail!("Steam host setup expired. Start setup again; visibility was not changed.")
}
pub fn unpublish(host: &Host) -> Result<()> {
    let c: Credential = load(&path(host)).context("This server has no saved publication.")?;
    url(&c.community)?;
    response(
        http()?
            .post(format!("{}/api/steam/unpublish", c.community))
            .bearer_auth(c.token)
            .json(&json!({"serverId":c.server_id}))
            .send()?,
    )?;
    let mut hosts = hosting::hosts();
    if let Some(saved) = hosts.iter_mut().find(|h| h.id == host.id) {
        saved.listing_published = Some(false);
        // Keep the stable listing URL, identity and enrollment for republishing.
        hosting::store(&hosts)?;
    }
    Ok(())
}
pub fn revoke_host(host: &Host) -> Result<()> {
    let mut c: Credential =
        load(&path(host)).context("This server has no saved host enrollment.")?;
    url(&c.community)?;
    response(
        http()?
            .post(format!("{}/api/steam/revoke", c.community))
            .bearer_auth(&c.token)
            .json(&json!({"serverId":c.server_id}))
            .send()?,
    )?;
    // Explicit revocation retires the old credential permanently; a later
    // browser-approved setup uses a fresh key while retaining the server ID.
    c.token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    c.expires_at = Some(0);
    store_private(&path(host), &c)?;
    let mut hosts = hosting::hosts();
    if let Some(saved) = hosts.iter_mut().find(|h| h.id == host.id) {
        saved.listing_published = Some(false);
        hosting::store(&hosts)?;
    }
    Ok(())
}
fn telemetry_payload(port: u16, status: &Value, now: i64) -> Value {
    let fresh = status["time"]
        .as_i64()
        .is_some_and(|t| now >= t && now - t < 5000);
    let state = if fresh && status["running"] == false {
        "offline"
    } else if fresh {
        status["gameStatus"]
            .as_str()
            .filter(|s| ["online", "offline", "unknown"].contains(s))
            .unwrap_or("unknown")
    } else {
        "unknown"
    };
    // Keep the existing protocol source for compatibility with deployed directories.
    // The extra observation label is explicit; no player counts are inferred.
    json!({"source":"unknown","observation":"current-process-and-log","gameStatus":state,
        "hostRunning":fresh && status["running"]==true && status["stopping"]!=true,
        "currentMap":if state=="online" {status["currentMap"].as_str()}else{None},
        "players":null,"build":if fresh {status["build"].as_str()}else{None},"port":port})
}
static REPORT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub fn report(host: &Host) {
    let _guard = REPORT_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let Ok(c) = load::<Credential>(&path(host)) else {
        return;
    };
    let Some(id) = c.server_id else {
        return;
    };
    if url(&c.community).is_err() {
        return;
    }
    let status = load::<Value>(&host.folder.join("status.json")).unwrap_or(Value::Null);
    let mut payload = telemetry_payload(host.port, &status, chrono::Utc::now().timestamp_millis());
    if host.connection == ConnectionMode::Relay {
        payload["relayState"] = json!(if status["running"] == true
            && status["relay"]["state"] == "active"
        {
            "active"
        } else {
            "unavailable"
        });
    }
    let result = (|| -> Result<()> {
        let reply = http()?
            .post(format!("{}/api/servers/{id}/heartbeat", c.community))
            .bearer_auth(c.token)
            .timeout(Duration::from_secs(5))
            .json(&payload)
            .send()?;
        ensure!(
            reply.status().is_success(),
            "Host report rejected (HTTP {}). Check or renew Steam host setup; Public listing can stay off.",
            reply.status().as_u16()
        );
        Ok(())
    })();
    let text = result.err().map(|e| e.to_string()).unwrap_or_default();
    let _ = std::fs::write(host.folder.join("publication-error.txt"), text);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn telemetry_uses_fresh_observations_and_keeps_unobserved_player_counts_unknown() {
        let status = json!({"time":1000,"running":true,"gameStatus":"online","currentMap":"UGC123","build":"Update 22","players":99});
        let payload = telemetry_payload(17828, &status, 1100);
        assert_eq!(payload["gameStatus"], "online");
        assert_eq!(payload["currentMap"], "UGC123");
        assert!(payload["players"].is_null());
        assert_eq!(payload["build"], "Update 22");
        assert_eq!(payload["hostRunning"], true);
        for now in [999, 6100] {
            let p = telemetry_payload(17828, &status, now);
            assert_eq!(p["gameStatus"], "unknown");
            assert_eq!(p["hostRunning"], false);
            assert!(p["currentMap"].is_null());
            assert!(p["build"].is_null());
        }
        let stopped =
            json!({"time":1000,"running":false,"gameStatus":"online","currentMap":"UGC123"});
        let p = telemetry_payload(17828, &stopped, 1100);
        assert_eq!(p["gameStatus"], "offline");
        assert!(p["currentMap"].is_null());
        let crashed = json!({"time":1000,"running":true,"gameStatus":"offline","currentMap":null});
        assert_eq!(
            telemetry_payload(17828, &crashed, 1100)["gameStatus"],
            "offline"
        );
    }
    #[test]
    fn browser_auth_is_bound_to_the_selected_community_and_request() {
        let origin = url("https://community.example").unwrap();
        assert!(
            authorization_target(
                &origin,
                "https://community.example/api/steam/start?flow=expected",
                "expected"
            )
            .is_ok()
        );
        for value in [
            "https://evil.example/api/steam/start?flow=expected",
            "http://community.example/api/steam/start?flow=expected",
            "https://community.example/api/steam/start?flow=other",
            "https://community.example/operator?flow=expected",
            "https://user:password@community.example/api/steam/start?flow=expected",
            "https://community.example/api/steam/start?flow=expected&flow=other",
        ] {
            assert!(authorization_target(&origin, value, "expected").is_err());
        }
    }
}
