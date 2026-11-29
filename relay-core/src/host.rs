//! Linux/outbound-agent entry point. Reads the existing server-scoped enrollment file.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::watch;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub directory: String,
    pub server_id: String,
    pub token: String,
}
async fn post(client: &reqwest::Client, id: &Identity, action: &str, body: Value) -> Result<Value> {
    let r = client
        .post(format!(
            "{}/api/servers/{}/{action}",
            id.directory.trim_end_matches('/'),
            id.server_id
        ))
        .bearer_auth(&id.token)
        .json(&body)
        .send()
        .await?;
    ensure!(
        r.status().is_success(),
        "Community rejected relay request (HTTP {})",
        r.status().as_u16()
    );
    let bytes = r.bytes().await?;
    ensure!(bytes.len() < 32768, "Invalid relay reply");
    Ok(serde_json::from_slice(&bytes)?)
}
fn settings(v: &Value, id: &Identity, port: u16) -> Result<crate::ClientSettings> {
    let directory = reqwest::Url::parse(&id.directory)?;
    ensure!(
        directory.username().is_empty()
            && directory.password().is_none()
            && directory.query().is_none()
            && directory.fragment().is_none(),
        "Invalid community URL"
    );
    let local = directory
        .host_str()
        .is_some_and(|h| h == "localhost" || h == "127.0.0.1");
    ensure!(
        directory.scheme() == "https" || (local && directory.scheme() == "http"),
        "Community HTTPS required"
    );
    let ip = v["host"]
        .as_str()
        .context("Relay host missing")?
        .parse::<std::net::Ipv4Addr>()?;
    ensure!(
        (!ip.is_private() && !ip.is_loopback() && !ip.is_multicast() && !ip.is_unspecified())
            || (local && ip.is_loopback()),
        "Relay must have a public address"
    );
    ensure!(
        v["protocol"] == 1 && v["transport"] == "quic" && (1024..=65135).contains(&port),
        "Invalid relay protocol or game port"
    );
    let quic = v["quicPort"]
        .as_u64()
        .filter(|p| (1024..=65535).contains(p))
        .context("Invalid relay endpoint")? as u16;
    Ok(crate::ClientSettings {
        endpoint: (ip, quic).into(),
        tls_name: v["tlsName"]
            .as_str()
            .context("Relay TLS name missing")?
            .into(),
        ca_certificate: v["caCertificate"]
            .as_str()
            .context("Relay certificate missing")?
            .into(),
        ticket: v["ticket"].as_str().context("Relay ticket missing")?.into(),
        local_ports: [port, port + 400],
    })
}
pub async fn connect(
    id: Identity,
    port: u16,
    mut stop: watch::Receiver<bool>,
    state: watch::Sender<crate::State>,
) -> Result<()> {
    // Validate the community before sending a credential anywhere.
    let url = reqwest::Url::parse(&id.directory)?;
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && (url.scheme() == "https"
                || (url.scheme() == "http"
                    && [Some("127.0.0.1"), Some("localhost")].contains(&url.host_str()))),
        "Invalid community URL"
    );
    ensure!(
        uuid::Uuid::parse_str(&id.server_id).is_ok()
            && id.token.len() == 64
            && id.token.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid relay enrollment"
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    post(
        &client,
        &id,
        "connection",
        json!({"mode":"relay","port":port}),
    )
    .await?;
    let lease = post(&client, &id, "relay", json!({})).await?;
    let config = settings(&lease, &id, port)?;
    let (ticket_tx, tickets) = watch::channel(config.ticket.clone());
    let (out, mut observed) = watch::channel(crate::State::default());
    let transport = crate::client(config, tickets, stop.clone(), out);
    tokio::pin!(transport);
    let mut refresh = tokio::time::interval(Duration::from_secs(30));
    refresh.tick().await;
    let mut status = tokio::time::interval(Duration::from_secs(5));
    let result = loop {
        tokio::select! {
         result=&mut transport=>break result,
         _=stop.changed()=>break Ok(()),
         changed=observed.changed()=>if changed.is_ok(){let _=state.send(observed.borrow_and_update().clone());},
         _=status.tick()=>{let active=observed.borrow().active;post(&client,&id,"relay-status",json!({"state":if active{"active"}else{"unavailable"}})).await?;},
         _=refresh.tick()=>{let lease=post(&client,&id,"relay",json!({})).await?;let config=settings(&lease,&id,port)?;let _=ticket_tx.send(config.ticket);},
        }
    };
    let _ = post(&client, &id, "relay-status", json!({"state":"unavailable"})).await;
    let _ = state.send(crate::State::default());
    result
}
