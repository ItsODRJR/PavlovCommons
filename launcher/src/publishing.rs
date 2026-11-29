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
}
fn path(h: &Host) -> PathBuf {
    root().join("Publications").join(format!("{}.json", h.id))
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
    let base = settings.directory.trim_end_matches('/').to_owned();
    let origin = url(&base)?;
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
        });
    // Keep the server-scoped token local; a publish retry reuses enrollment.
    store_private(&path(host), &credential)?;
    let client = http()?;
    let created = response(client.post(format!("{base}/api/steam/device")).json(&json!({
        "hostId":host.id,"name":host.name,"gameBuild":host.build.key(),"port":host.port,"capacity":host.capacity,
        "credentialHash":format!("{:x}",Sha256::digest(credential.token.as_bytes())),
        "rotation":host.rotation.iter().map(|m|json!({"id":m.id,"title":m.title,"mode":host.mode,"contentId":m.content_id})).collect::<Vec<_>>()
    })).send()?)?;
    let id = created["id"].as_str().context("Publish request missing")?;
    let proof = created["proof"]
        .as_str()
        .context("Publish credential missing")?;
    let browser = authorization_target(
        &origin,
        created["authorizationUrl"]
            .as_str()
            .context("Steam sign-in link missing")?,
        id,
    )?;
    open::that(browser.as_str())?;
    let _ = notice.send("Sign in with Steam in your browser, review the server, then press Publish. No Commons account needed.".into());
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
            if state["state"] != "published" {
                anyhow::bail!("Publishing cancelled.");
            }
        }
        let result = response(
            client
                .post(format!("{base}/api/steam/poll"))
                .json(&json!({"id":id,"proof":proof}))
                .send()?,
        )?;
        if result["state"] == "published" {
            let server_id = result["serverId"]
                .as_str()
                .context("Listing identity missing")?;
            ensure!(
                uuid::Uuid::parse_str(server_id).is_ok(),
                "Invalid listing identity"
            );
            credential.server_id = Some(server_id.into());
            store_private(&path(host), &credential)?;
            let mut hosts = hosting::hosts();
            if let Some(h) = hosts.iter_mut().find(|h| h.id == host.id) {
                h.listing_url = Some(format!("{base}/servers/{server_id}"));
                hosting::store(&hosts)?;
            }
            if hosting::host_running(host) {
                report(host);
            }
            return Ok(());
        }
    }
    anyhow::bail!("Publishing expired. Press Publish listing to try again.")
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
    Ok(())
}
pub fn report(host: &Host) {
    let Ok(c) = load::<Credential>(&path(host)) else {
        return;
    };
    let Some(id) = c.server_id else {
        return;
    };
    if url(&c.community).is_err() {
        return;
    }
    // A running process cannot tell us players, the loaded map or joinability.
    let payload = json!({"source":"unknown","gameStatus":"unknown","players":null,"currentMap":null,"build":null,"port":host.port});
    let result = (|| -> Result<()> {
        let reply = http()?
            .post(format!("{}/api/servers/{id}/heartbeat", c.community))
            .bearer_auth(c.token)
            .json(&payload)
            .send()?;
        ensure!(
            reply.status().is_success(),
            "Directory report rejected (HTTP {}). Publish this listing again to restore reporting.",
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
