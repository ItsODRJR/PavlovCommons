//! Automatic outbound tunnel; never falls back to advertising the host's home IP.
use crate::{model::*, publishing};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use tokio::sync::watch;

pub struct Worker {
    stop: Arc<AtomicBool>,
    snapshot: Arc<Mutex<Value>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Worker {
    pub fn start(h: &Host) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let snapshot = Arc::new(Mutex::new(
            json!({"synced":false,"state":"unavailable","message":if h.connection==ConnectionMode::Relay{"Complete private Steam host setup to enable relay. Public listing can stay off."}else{"Direct connection"}}),
        ));
        let host = h.clone();
        let ending = stop.clone();
        let state = snapshot.clone();
        let thread = thread::spawn(move || {
            if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                runtime.block_on(run(host, ending, state));
            }
        });
        Self {
            stop,
            snapshot,
            thread: Some(thread),
        }
    }
    pub fn snapshot(&self) -> Value {
        self.snapshot.lock().unwrap().clone()
    }
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.shutdown();
    }
}
fn update(
    state: &Arc<Mutex<Value>>,
    synced: bool,
    status: &str,
    message: &str,
    port: Option<u64>,
    counts: Option<commons_relay::State>,
) {
    *state.lock().unwrap() = json!({"synced":synced,"state":status,"message":message,"publicPort":port,"traffic":counts});
}
async fn request(
    client: &reqwest::Client,
    base: &str,
    id: &str,
    token: &str,
    action: &str,
    body: Value,
) -> Result<Value> {
    let mut r = client
        .post(format!("{base}/api/servers/{id}/{action}"))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await?;
    let status = r.status();
    let mut bytes = Vec::new();
    while let Some(chunk) = r.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= 32768,
            "Invalid community relay response"
        );
        bytes.extend_from_slice(&chunk);
    }
    let value: Value =
        serde_json::from_slice(&bytes).context("Invalid community relay response")?;
    ensure!(
        status.is_success(),
        "{} (HTTP {})",
        value["error"].as_str().unwrap_or(
            "Community relay unavailable; check private host setup and that the server is running."
        ),
        status.as_u16()
    );
    Ok(value)
}
fn client_settings(value: &Value, base: &str, h: &Host) -> Result<commons_relay::ClientSettings> {
    let ip = value["host"]
        .as_str()
        .context("Relay address missing")?
        .parse::<std::net::Ipv4Addr>()?;
    let local = reqwest::Url::parse(base)?
        .host_str()
        .is_some_and(|host| host == "127.0.0.1" || host == "localhost");
    ensure!(
        (!ip.is_private() && !ip.is_loopback() && !ip.is_unspecified() && !ip.is_multicast())
            || (local && ip.is_loopback()),
        "Relay must use a public address"
    );
    let port = value["quicPort"]
        .as_u64()
        .filter(|p| (1024..=65535).contains(p))
        .context("Invalid relay port")? as u16;
    let name = value["tlsName"]
        .as_str()
        .context("Relay TLS name missing")?
        .to_owned();
    let ca = value["caCertificate"]
        .as_str()
        .context("Relay certificate missing")?
        .to_owned();
    ensure!(
        ca.len() <= 16384 && !ca.contains("PRIVATE KEY"),
        "Invalid relay certificate"
    );
    let ticket = value["ticket"]
        .as_str()
        .filter(|s| s.len() <= 4096)
        .context("Relay ticket missing")?
        .to_owned();
    ensure!(
        value["protocol"] == 1 && value["transport"] == "quic",
        "Unsupported community relay protocol"
    );
    Ok(commons_relay::ClientSettings {
        endpoint: (ip, port).into(),
        tls_name: name,
        ca_certificate: ca,
        ticket,
        local_ports: [h.port, h.port + 400],
    })
}
async fn run(h: Host, stop: Arc<AtomicBool>, state: Arc<Mutex<Value>>) {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return;
    };
    let mut synced_identity = None;
    while !stop.load(Ordering::Relaxed) {
        let result=async {
   let (base,id,token)=publishing::relay_credential(&h)?;
   // The opaque identity stays in memory and is never written to logs/status.
   let identity=(base.clone(),id.clone(),token.clone());
   if synced_identity.as_ref()!=Some(&identity) {
    if h.connection==ConnectionMode::Direct {
     // Older directories already support direct hosting and have no mode endpoint.
     let response=client.post(format!("{base}/api/servers/{id}/connection")).bearer_auth(&token).json(&json!({"mode":"direct","port":h.port})).send().await?;
     ensure!(response.status().is_success() || response.status()==reqwest::StatusCode::NOT_FOUND,"Direct connection could not be saved (HTTP {})",response.status().as_u16());
    }else{request(&client,&base,&id,&token,"connection",json!({"mode":"relay","port":h.port})).await?;}
    synced_identity=Some(identity);
   }
   if h.connection==ConnectionMode::Direct {update(&state,true,"direct","Direct connection",None,None);return Ok::<(),anyhow::Error>(());}
   let lease=request(&client,&base,&id,&token,"relay",json!({})).await?;
   let config=client_settings(&lease,&base,&h)?;
   let public_port=lease["gamePort"].as_u64().filter(|p|(1024..=65135).contains(p)).context("Invalid public relay port")?;
   update(&state,true,"connecting","Connecting to community relay…",Some(public_port),None);
   let (tickets,ticket_rx)=watch::channel(config.ticket.clone());let (ending,ending_rx)=watch::channel(false);let (observed,mut observed_rx)=watch::channel(commons_relay::State::default());
   let transport=commons_relay::client(config,ticket_rx,ending_rx,observed);tokio::pin!(transport);
   let mut refresh=tokio::time::interval(Duration::from_secs(30));refresh.tick().await;
   let mut polling=tokio::time::interval(Duration::from_millis(100));
   let outcome=loop {tokio::select! {
    result=&mut transport=>break result,
    _=polling.tick()=>if stop.load(Ordering::Relaxed){let _=ending.send(true);break Ok(());},
    _=refresh.tick()=>{
     let renewed=request(&client,&base,&id,&token,"relay",json!({})).await;
     match renewed.and_then(|v|client_settings(&v,&base,&h).map(|v|v.ticket)) {
      Ok(ticket)=>{let _=tickets.send(ticket);},Err(error)=>break Err(error),
     }
    },
    _=observed_rx.changed()=>{
     let now=observed_rx.borrow_and_update().clone();
     if now.active {update(&state,true,"active","Relay connected",Some(public_port),Some(now));}
    }
   }};
   // Dropping the transport closes QUIC and all local game socket tasks.
   outcome
  }.await;
        if let Err(error) = result {
            update(
                &state,
                synced_identity.is_some(),
                "unavailable",
                &error.to_string(),
                None,
                None,
            );
        }
        for _ in 0..50 {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    update(
        &state,
        synced_identity.is_some(),
        "unavailable",
        "Relay stopped",
        None,
        None,
    );
}
