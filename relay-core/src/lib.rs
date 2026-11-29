//! TLS-authenticated, fixed-port UDP relay. Game bytes are never interpreted or patched.
pub mod host;
mod wire;
use anyhow::{Context, Result, ensure};
use quinn::{Connection, Endpoint};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    net::UdpSocket,
    sync::{Semaphore, mpsc, watch},
    task::JoinSet,
};

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServerSettings {
    pub bind: SocketAddr,
    pub certificate: PathBuf,
    pub private_key: PathBuf,
    pub authorization_url: String,
    pub port_start: u16,
    pub capacity: u16,
}
#[derive(Clone)]
pub struct ClientSettings {
    pub endpoint: SocketAddr,
    pub tls_name: String,
    pub ca_certificate: String,
    pub ticket: String,
    pub local_ports: [u16; 2],
}
#[derive(Clone, Default, Debug, Serialize)]
pub struct State {
    pub active: bool,
    pub sent: u64,
    pub received: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Auth {
    ticket: String,
    run_id: String,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Lease {
    server_id: String,
    game_port: u16,
    status_port: u16,
    expires_at: u64,
}
struct Guard(Connection);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.close(0u32.into(), b"Session ended");
    }
}
fn transport() -> Arc<quinn::TransportConfig> {
    let mut c = quinn::TransportConfig::default();
    c.max_concurrent_bidi_streams(1u8.into())
        .max_concurrent_uni_streams(0u8.into());
    c.max_idle_timeout(Some(Duration::from_secs(15).try_into().unwrap()))
        .keep_alive_interval(Some(Duration::from_secs(5)));
    c.datagram_receive_buffer_size(Some(1024 * 1024))
        .datagram_send_buffer_size(1024 * 1024);
    Arc::new(c)
}
pub fn server_endpoint(settings: &ServerSettings) -> Result<Endpoint> {
    let cert = std::fs::read(&settings.certificate)?;
    let key = std::fs::read(&settings.private_key)?;
    let certificates =
        rustls_pemfile::certs(&mut cert.as_slice()).collect::<std::result::Result<Vec<_>, _>>()?;
    let private =
        rustls_pemfile::private_key(&mut key.as_slice())?.context("Relay TLS key missing")?;
    let mut c = quinn::ServerConfig::with_single_cert(certificates, private)?;
    c.transport = transport();
    Ok(Endpoint::server(c, settings.bind)?)
}
async fn read_frame(recv: &mut quinn::RecvStream) -> Result<Vec<u8>> {
    let mut length = [0; 4];
    recv.read_exact(&mut length).await?;
    let length = u32::from_be_bytes(length) as usize;
    ensure!((1..=8192).contains(&length), "Invalid relay control frame");
    let mut data = vec![0; length];
    recv.read_exact(&mut data).await?;
    Ok(data)
}
async fn write_frame(send: &mut quinn::SendStream, value: &impl Serialize) -> Result<()> {
    let data = serde_json::to_vec(value)?;
    ensure!(data.len() <= 8192, "Relay control message too large");
    send.write_all(&(data.len() as u32).to_be_bytes()).await?;
    send.write_all(&data).await?;
    Ok(())
}
fn send_packet(conn: &Connection, sequence: &AtomicU32, channel: u8, peer: u64, data: &[u8]) {
    for frame in wire::frames(
        channel,
        peer,
        sequence.fetch_add(1, Ordering::Relaxed),
        data,
    ) {
        let _ = conn.send_datagram(frame);
    }
}
struct Rate {
    at: Instant,
    bytes: usize,
}
impl Rate {
    fn allow(&mut self, n: usize) -> bool {
        if self.at.elapsed() >= Duration::from_secs(1) {
            self.at = Instant::now();
            self.bytes = 0;
        }
        if self.bytes + n > 5 * 1024 * 1024 {
            return false;
        }
        self.bytes += n;
        true
    }
}
#[derive(Default)]
struct PublicPeers {
    forward: HashMap<(u8, SocketAddr), (u64, Instant)>,
    reverse: HashMap<(u8, u64), SocketAddr>,
    next: u64,
}
impl PublicPeers {
    fn get(&mut self, channel: u8, address: SocketAddr) -> Option<u64> {
        self.forward
            .retain(|_, (_, t)| t.elapsed() < Duration::from_secs(120));
        self.reverse
            .retain(|(c, id), addr| self.forward.get(&(*c, *addr)).is_some_and(|(n, _)| n == id));
        if let Some((id, t)) = self.forward.get_mut(&(channel, address)) {
            *t = Instant::now();
            return Some(*id);
        }
        if self.forward.keys().filter(|(c, _)| *c == channel).count() >= 64 {
            return None;
        }
        self.next = self.next.wrapping_add(1);
        self.forward
            .insert((channel, address), (self.next, Instant::now()));
        self.reverse.insert((channel, self.next), address);
        Some(self.next)
    }
}
async fn check(client: &reqwest::Client, url: &str, auth: &Auth, action: &str) -> Result<Lease> {
    let response = client
        .post(url)
        .json(&json!({"ticket":auth.ticket,"runId":auth.run_id,"action":action}))
        .send()
        .await?;
    ensure!(
        response.status().is_success(),
        "Relay authorization rejected"
    );
    let data = response.bytes().await?;
    ensure!(data.len() < 8192, "Invalid relay authorization response");
    Ok(serde_json::from_slice(&data)?)
}
pub async fn serve(
    endpoint: Endpoint,
    settings: ServerSettings,
    mut stop: watch::Receiver<bool>,
) -> Result<()> {
    let url = reqwest::Url::parse(&settings.authorization_url)?;
    ensure!(
        url.scheme() == "http"
            && url
                .host_str()
                .and_then(|h| h.parse::<std::net::IpAddr>().ok())
                .is_some_and(|ip| ip.is_loopback())
            && url.path() == "/authorize"
            && url.username().is_empty()
            && url.password().is_none(),
        "Authorization must use a private loopback endpoint"
    );
    ensure!(
        settings.capacity > 0
            && settings.capacity <= 200
            && settings.port_start >= 1024
            && settings.port_start as u32 + 400 + settings.capacity as u32 <= 65536,
        "Invalid public relay range"
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let limit = Arc::new(Semaphore::new(settings.capacity as usize + 16));
    let mut tasks = JoinSet::new();
    loop {
        tokio::select! {
         _=stop.changed()=>break,
         Some(incoming)=endpoint.accept()=>{
          if !incoming.remote_address_validated(){let _=incoming.retry();continue;}
          let Ok(permit)=limit.clone().try_acquire_owned()else{incoming.refuse();continue;};
          let client=client.clone();let config=settings.clone();
          tasks.spawn(async move {
           let _permit=permit;
           if let Ok(Ok(conn))=tokio::time::timeout(Duration::from_secs(5),incoming).await {
            let guard=Guard(conn.clone());let _=server_session(conn,client,config).await;drop(guard);
           }
          });
         },
         Some(_)=tasks.join_next()=>{},
        }
    }
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    endpoint.close(0u32.into(), b"Relay stopping");
    Ok(())
}
async fn server_session(
    conn: Connection,
    client: reqwest::Client,
    settings: ServerSettings,
) -> Result<()> {
    let (mut send, mut recv) =
        tokio::time::timeout(Duration::from_secs(5), conn.accept_bi()).await??;
    let auth: Auth = serde_json::from_slice(
        &tokio::time::timeout(Duration::from_secs(5), read_frame(&mut recv)).await??,
    )?;
    let lease = check(&client, &settings.authorization_url, &auth, "authorize").await?;
    ensure!(
        lease.expires_at
            > std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_millis() as u64,
        "Relay ticket expired"
    );
    ensure!(
        lease.game_port >= settings.port_start
            && (lease.game_port as u32) < settings.port_start as u32 + settings.capacity as u32
            && lease.status_port == lease.game_port + 400,
        "Relay allocation outside range"
    );
    let sockets = [
        Arc::new(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, lease.game_port)).await?),
        Arc::new(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, lease.status_port)).await?),
    ];
    check(&client, &settings.authorization_url, &auth, "ready").await?;
    write_frame(&mut send, &json!({"ok":true,"protocol":1})).await?;
    let peers = Arc::new(Mutex::new(PublicPeers::default()));
    let rate = Arc::new(Mutex::new(Rate {
        at: Instant::now(),
        bytes: 0,
    }));
    let sequence = Arc::new(AtomicU32::new(0));
    let ticket = Arc::new(Mutex::new(auth.clone()));
    let mut tasks = JoinSet::new();
    for channel in 0..2u8 {
        let socket = sockets[channel as usize].clone();
        let conn = conn.clone();
        let peers = peers.clone();
        let rate = rate.clone();
        let sequence = sequence.clone();
        tasks.spawn(async move {
            let mut bytes = vec![0; 65536];
            loop {
                let (n, address) = socket.recv_from(&mut bytes).await?;
                if !rate.lock().unwrap().allow(n) {
                    continue;
                }
                let peer = peers.lock().unwrap().get(channel, address);
                if let Some(peer) = peer {
                    send_packet(&conn, &sequence, channel, peer, &bytes[..n]);
                }
            }
            #[allow(unreachable_code)]
            Ok::<(), anyhow::Error>(())
        });
    }
    {
        let conn = conn.clone();
        let peers = peers.clone();
        let rate = rate.clone();
        let sockets = sockets.clone();
        tasks.spawn(async move {
            let mut assembler = wire::Assembler::default();
            loop {
                let bytes = conn.read_datagram().await?;
                if let Some((channel, peer, data)) = assembler.push(&bytes) {
                    if !rate.lock().unwrap().allow(data.len()) {
                        continue;
                    }
                    let address = peers.lock().unwrap().reverse.get(&(channel, peer)).copied();
                    if let Some(address) = address {
                        let _ = sockets[channel as usize].send_to(&data, address).await;
                    }
                }
            }
            #[allow(unreachable_code)]
            Ok::<(), anyhow::Error>(())
        });
    }
    {
        let conn = conn.clone();
        let client = client.clone();
        let url = settings.authorization_url.clone();
        let ticket = ticket.clone();
        let server_id = lease.server_id.clone();
        tasks.spawn(async move {
   let (tx,mut rx)=mpsc::channel(1);let mut readers=JoinSet::new();
   readers.spawn(async move {while let Ok(bytes)=read_frame(&mut recv).await {
    let Ok(next)=serde_json::from_slice::<Auth>(&bytes)else{break;};if tx.send(next).await.is_err(){break;}
   }});
   let mut tick=tokio::time::interval(Duration::from_secs(5));
   loop {tokio::select! {
    _=conn.closed()=>break,
    _=tick.tick()=>{let a=ticket.lock().unwrap().clone();check(&client,&url,&a,"ping").await?;},
    Some(next)=rx.recv()=>{
     let updated=check(&client,&url,&next,"authorize").await?;
     ensure!(updated.server_id==server_id&&updated.game_port==lease.game_port&&updated.status_port==lease.status_port&&next.run_id==auth.run_id,"Relay renewal changed session scope");
     check(&client,&url,&next,"ping").await?;*ticket.lock().unwrap()=next;
     write_frame(&mut send,&json!({"ok":true})).await?;
    }
   }} Ok::<(),anyhow::Error>(())
  });
    }
    tokio::select! {_=conn.closed()=>{},_=tasks.join_next()=>{}}
    conn.close(0u32.into(), b"Relay session ended");
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    let a = ticket.lock().unwrap().clone();
    let _ = check(&client, &settings.authorization_url, &a, "close").await;
    Ok(())
}
struct GamePeer {
    socket: Arc<UdpSocket>,
    seen: Arc<Mutex<Instant>>,
    worker: tokio::task::JoinHandle<()>,
}
impl Drop for GamePeer {
    fn drop(&mut self) {
        self.worker.abort();
    }
}
pub async fn client(
    config: ClientSettings,
    mut tickets: watch::Receiver<String>,
    mut stop: watch::Receiver<bool>,
    state: watch::Sender<State>,
) -> Result<()> {
    ensure!(
        config.ca_certificate.len() <= 16384
            && config.ticket.len() <= 4096
            && config.local_ports.iter().all(|p| *p >= 1024),
        "Invalid relay settings"
    );
    let mut roots = rustls::RootCertStore::empty();
    for cert in rustls_pemfile::certs(&mut config.ca_certificate.as_bytes()) {
        roots.add(cert?)?;
    }
    ensure!(!roots.is_empty(), "Relay certificate missing");
    let mut client = quinn::ClientConfig::with_root_certificates(Arc::new(roots))?;
    client.transport_config(transport());
    let mut endpoint = Endpoint::client((Ipv4Addr::UNSPECIFIED, 0).into())?;
    endpoint.set_default_client_config(client);
    let conn = tokio::time::timeout(
        Duration::from_secs(8),
        endpoint.connect(config.endpoint, &config.tls_name)?,
    )
    .await??;
    let _guard = Guard(conn.clone());
    let (mut send, mut recv) = conn.open_bi().await?;
    let run_id = uuid::Uuid::new_v4().to_string();
    write_frame(
        &mut send,
        &Auth {
            ticket: config.ticket,
            run_id: run_id.clone(),
        },
    )
    .await?;
    let reply: Value = serde_json::from_slice(
        &tokio::time::timeout(Duration::from_secs(5), read_frame(&mut recv)).await??,
    )?;
    ensure!(
        reply["ok"] == true && reply["protocol"] == 1,
        "Relay rejected connection"
    );
    let sent = Arc::new(AtomicU64::new(0));
    let received = Arc::new(AtomicU64::new(0));
    let sequence = Arc::new(AtomicU32::new(0));
    let mut tasks = JoinSet::new();
    {
        let conn = conn.clone();
        let sequence = sequence.clone();
        let sent = sent.clone();
        let received = received.clone();
        tasks.spawn(async move {
   let mut peers=HashMap::<(u8,u64),GamePeer>::new();let mut assembler=wire::Assembler::default();let mut expiry=tokio::time::interval(Duration::from_secs(1));
   loop {tokio::select! {
    _=expiry.tick()=>peers.retain(|_,p|p.seen.lock().unwrap().elapsed()<Duration::from_secs(120)&&!p.worker.is_finished()),
    incoming=conn.read_datagram()=>{
     let bytes=incoming?;let Some((channel,peer,data))=assembler.push(&bytes)else{continue;};
     if !peers.contains_key(&(channel,peer)) {
      if peers.keys().filter(|(c,_)|*c==channel).count()>=64{continue;}
      let socket=Arc::new(UdpSocket::bind((Ipv4Addr::LOCALHOST,0)).await?);socket.connect((Ipv4Addr::LOCALHOST,config.local_ports[channel as usize])).await?;
      let seen=Arc::new(Mutex::new(Instant::now()));let s=socket.clone();let c=conn.clone();let seq=sequence.clone();let time=seen.clone();let count=received.clone();
      let worker=tokio::spawn(async move {let mut b=vec![0;65536];loop {
       let Ok(n)=s.recv(&mut b).await else{break;};*time.lock().unwrap()=Instant::now();count.fetch_add(1,Ordering::Relaxed);send_packet(&c,&seq,channel,peer,&b[..n]);
      }});
      peers.insert((channel,peer),GamePeer{socket,seen,worker});
     }
     if let Some(p)=peers.get(&(channel,peer)){*p.seen.lock().unwrap()=Instant::now();if p.socket.send(&data).await.is_ok(){sent.fetch_add(1,Ordering::Relaxed);}}
    }
   }} #[allow(unreachable_code)] Ok::<(),anyhow::Error>(())
  });
    }
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let result = loop {
        tokio::select! {
         _=stop.changed()=>break Ok(()),
         error=conn.closed()=>break Err(anyhow::anyhow!("Relay disconnected: {error}")),
         Some(_)=tasks.join_next()=>break Err(anyhow::anyhow!("Relay game transport stopped")),
         _=tick.tick()=>{let _=state.send(State{active:true,sent:sent.load(Ordering::Relaxed),received:received.load(Ordering::Relaxed)});},
         changed=tickets.changed()=>{
          if changed.is_err(){break Err(anyhow::anyhow!("Relay authorization ended"));}
          let ticket=tickets.borrow_and_update().clone();write_frame(&mut send,&Auth{ticket,run_id:run_id.clone()}).await?;
          let answer:Value=serde_json::from_slice(&tokio::time::timeout(Duration::from_secs(5),read_frame(&mut recv)).await??)?;ensure!(answer["ok"]==true,"Relay renewal rejected");
         }
        }
    };
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    let _ = state.send(State::default());
    result
}
