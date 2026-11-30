//! Reproduce the production OpenSSL CA-as-leaf error without disabling TLS checks.
use commons_relay::{ClientSettings, ServerSettings, State};
use std::{
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::watch;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn openssl_server_leaf_succeeds_and_ca_as_leaf_is_rejected() {
    let root = std::env::temp_dir().join(format!("commons-leaf-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&root).unwrap();
    for ca in [true, false] {
        let key = root.join(if ca { "ca-key.pem" } else { "leaf-key.pem" });
        let cert = root.join(if ca { "ca-cert.pem" } else { "leaf-cert.pem" });
        let status = Command::new("openssl")
            .args([
                "req",
                "-new",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-nodes",
                "-days",
                "1",
                "-subj",
                "/CN=localhost",
                "-addext",
                "subjectAltName=DNS:localhost",
                "-addext",
                if ca {
                    "basicConstraints=critical,CA:TRUE"
                } else {
                    "basicConstraints=critical,CA:FALSE"
                },
                "-addext",
                "keyUsage=critical,digitalSignature,keyEncipherment",
                "-addext",
                "extendedKeyUsage=serverAuth",
                "-keyout",
            ])
            .arg(&key)
            .arg("-out")
            .arg(&cert)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("OpenSSL is required for the deployment certificate regression");
        assert!(status.success());
        let settings = ServerSettings {
            bind: "127.0.0.1:0".parse().unwrap(),
            certificate: cert.clone(),
            private_key: key,
            authorization_url: "http://127.0.0.1:9/authorize".into(),
            port_start: 24000,
            capacity: 1,
        };
        let endpoint = commons_relay::server_endpoint(&settings).unwrap();
        let address = endpoint.local_addr().unwrap();
        let accepted = Arc::new(AtomicBool::new(false));
        let observed = accepted.clone();
        let server = tokio::spawn(async move {
            if let Some(incoming) = endpoint.accept().await {
                if let Ok(connection) = incoming.await {
                    if connection.accept_bi().await.is_ok() {
                        observed.store(true, Ordering::Relaxed);
                    }
                    connection.close(0u32.into(), b"TLS fixture complete");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        });
        let (_tickets, tickets) = watch::channel("fixture-not-a-production-ticket".to_owned());
        let (_stop, stop) = watch::channel(false);
        let (state, _) = watch::channel(State::default());
        let result = tokio::time::timeout(
            Duration::from_secs(8),
            commons_relay::client(
                ClientSettings {
                    endpoint: address,
                    tls_name: "localhost".into(),
                    ca_certificate: std::fs::read_to_string(cert).unwrap(),
                    ticket: "fixture-not-a-production-ticket".into(),
                    local_ports: [24000, 24400],
                },
                tickets,
                stop,
                state,
            ),
        )
        .await
        .unwrap();
        tokio::time::timeout(Duration::from_secs(3), server)
            .await
            .unwrap()
            .unwrap();
        if ca {
            assert!(!accepted.load(Ordering::Relaxed));
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("CaUsedAsEndEntity")
            );
        } else {
            assert!(
                accepted.load(Ordering::Relaxed),
                "actual relay client did not complete TLS with the corrected server leaf"
            );
            // The fixture closes before application authorization; no game session is claimed.
            assert!(
                !result
                    .unwrap_err()
                    .to_string()
                    .contains("invalid peer certificate")
            );
        }
    }
    std::fs::remove_dir_all(root).unwrap();
}
