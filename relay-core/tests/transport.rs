use commons_relay::{ClientSettings, ServerSettings, State};
use serde_json::json;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, UdpSocket},
    sync::watch,
};

struct Files(PathBuf);
impl Drop for Files {
    fn drop(&mut self) {
        let root = self.0.canonicalize().unwrap();
        assert!(root.starts_with(std::env::temp_dir().canonicalize().unwrap()));
        std::fs::remove_dir_all(root).unwrap();
    }
}
async fn receive(socket: &UdpSocket, expected: &[u8]) {
    let mut buffer = vec![0; 65536];
    let n = tokio::time::timeout(Duration::from_secs(4), socket.recv(&mut buffer))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buffer[..n], expected);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn encrypted_udp_round_trip_isolates_players_fragments_and_revokes() {
    let files = Files(std::env::temp_dir().join(format!("commons-quic-{}", uuid::Uuid::new_v4())));
    std::fs::create_dir_all(&files.0).unwrap();
    let certificate = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    std::fs::write(files.0.join("cert.pem"), certificate.cert.pem()).unwrap();
    std::fs::write(
        files.0.join("key.pem"),
        certificate.signing_key.serialize_pem(),
    )
    .unwrap();
    let game_port = (21000..60000)
        .find(|port| {
            std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, *port)).is_ok()
                && std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, *port + 400)).is_ok()
        })
        .unwrap();
    let auth_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let auth_address = auth_listener.local_addr().unwrap();
    let revoked = Arc::new(AtomicBool::new(false));
    let check = revoked.clone();
    let authorizer = tokio::spawn(async move {
        loop {
            let (mut socket, _) = auth_listener.accept().await.unwrap();
            let revoked = check.clone();
            tokio::spawn(async move {
                let mut data = Vec::new();
                let mut buffer = [0; 4096];
                let mut body_at = None;
                let mut length = 0;
                loop {
                    let n = socket.read(&mut buffer).await.unwrap();
                    if n == 0 {
                        return;
                    }
                    data.extend_from_slice(&buffer[..n]);
                    assert!(data.len() < 16384);
                    if body_at.is_none() {
                        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                            let header = String::from_utf8_lossy(&data[..end]);
                            length = header
                                .lines()
                                .find_map(|l| {
                                    l.to_lowercase()
                                        .strip_prefix("content-length:")
                                        .map(str::trim)
                                        .and_then(|n| n.parse::<usize>().ok())
                                })
                                .unwrap();
                            body_at = Some(end + 4);
                        }
                    }
                    if body_at.is_some_and(|start| data.len() >= start + length) {
                        break;
                    }
                }
                let request: serde_json::Value =
                    serde_json::from_slice(&data[body_at.unwrap()..]).unwrap();
                let allowed =
                    !revoked.load(Ordering::Relaxed) && request["ticket"] == "fixture-ticket";
                let body=if allowed {json!({"serverId":"fixture","gamePort":game_port,"statusPort":game_port+400,"expiresAt":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64+120000})}else{json!({"error":"Revoked"})}.to_string();
                let response = format!(
                    "HTTP/1.1 {} Response\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    if allowed { 200 } else { 401 },
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    let settings = ServerSettings {
        bind: "127.0.0.1:0".parse().unwrap(),
        certificate: files.0.join("cert.pem"),
        private_key: files.0.join("key.pem"),
        authorization_url: format!("http://{auth_address}/authorize"),
        port_start: game_port,
        capacity: 1,
    };
    let endpoint = commons_relay::server_endpoint(&settings).unwrap();
    let endpoint_address = endpoint.local_addr().unwrap();
    let (stop_server, server_stop) = watch::channel(false);
    let server = tokio::spawn(commons_relay::serve(endpoint, settings, server_stop));
    let mut echo_workers = Vec::new();
    let mut local_ports = Vec::new();
    for _ in 0..2 {
        let echo = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        local_ports.push(echo.local_addr().unwrap().port());
        echo_workers.push(tokio::spawn(async move {
            let mut b = vec![0; 65536];
            loop {
                let (n, a) = echo.recv_from(&mut b).await.unwrap();
                echo.send_to(&b[..n], a).await.unwrap();
            }
        }));
    }
    let client_settings = ClientSettings {
        endpoint: endpoint_address,
        tls_name: "localhost".into(),
        ca_certificate: certificate.cert.pem(),
        ticket: "fixture-ticket".into(),
        local_ports: [local_ports[0], local_ports[1]],
    };
    let (tickets, ticket_rx) = watch::channel("fixture-ticket".to_owned());
    let (_stop, stop) = watch::channel(false);
    let (state, mut observed) = watch::channel(State::default());
    let host = tokio::spawn(commons_relay::client(
        client_settings.clone(),
        ticket_rx,
        stop,
        state,
    ));
    tokio::time::timeout(Duration::from_secs(5), async {
        while !observed.borrow().active {
            observed.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    let a = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let b = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let status = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    a.connect((std::net::Ipv4Addr::LOCALHOST, game_port))
        .await
        .unwrap();
    b.connect((std::net::Ipv4Addr::LOCALHOST, game_port))
        .await
        .unwrap();
    status
        .connect((std::net::Ipv4Addr::LOCALHOST, game_port + 400))
        .await
        .unwrap();
    a.send(b"player-a").await.unwrap();
    b.send(b"player-b").await.unwrap();
    status.send(b"status").await.unwrap();
    receive(&a, b"player-a").await;
    receive(&b, b"player-b").await;
    receive(&status, b"status").await;
    let large = vec![0x5a; 65000];
    a.send(&large).await.unwrap();
    receive(&a, &large).await;
    tickets.send("fixture-ticket".to_owned()).unwrap();
    // A valid replacement ticket renews the existing connection without dropping its player socket.
    tokio::time::sleep(Duration::from_millis(100)).await;
    a.send(b"after-renew").await.unwrap();
    receive(&a, b"after-renew").await;
    revoked.store(true, Ordering::Relaxed);
    assert!(
        tokio::time::timeout(Duration::from_secs(8), host)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, game_port)).is_ok());
    let bad_cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let mut bad = client_settings;
    bad.ca_certificate = bad_cert.cert.pem();
    let (_t, t) = watch::channel("fixture-ticket".into());
    let (_s, s) = watch::channel(false);
    let (state, _) = watch::channel(State::default());
    assert!(commons_relay::client(bad, t, s, state).await.is_err());
    stop_server.send(true).unwrap();
    server.await.unwrap().unwrap();
    authorizer.abort();
    for task in echo_workers {
        task.abort();
    }
}
