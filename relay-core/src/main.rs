use anyhow::{Context, Result};
#[tokio::main]
async fn main() -> Result<()> {
    let path = std::env::args().nth(1).context(
        "Usage: commons-relay relay.json OR commons-relay host agent-config.json game-port",
    )?;
    if path == "host" {
        let identity = std::env::args().nth(2).context("Agent config missing")?;
        let port = std::env::args()
            .nth(3)
            .context("Game port missing")?
            .parse::<u16>()?;
        let (_stop, stop) = tokio::sync::watch::channel(false);
        loop {
            let config = serde_json::from_slice::<commons_relay::host::Identity>(&std::fs::read(
                &identity,
            )?)?;
            let (state, mut observed) =
                tokio::sync::watch::channel(commons_relay::State::default());
            let output = tokio::spawn(async move {
                let mut active = false;
                while observed.changed().await.is_ok() {
                    let now = observed.borrow_and_update().active;
                    if now != active {
                        println!(
                            "{}",
                            if now {
                                "Relay connected"
                            } else {
                                "Relay unavailable"
                            }
                        );
                        active = now;
                    }
                }
            });
            if commons_relay::host::connect(config, port, stop.clone(), state)
                .await
                .is_err()
            {
                eprintln!("Relay unavailable; retrying with the saved enrollment.");
            }
            output.abort();
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
    }
    let settings: commons_relay::ServerSettings = serde_json::from_slice(&std::fs::read(path)?)?;
    let endpoint = commons_relay::server_endpoint(&settings)?;
    let (_keep, stop) = tokio::sync::watch::channel(false);
    println!("Commons relay listening on {}", endpoint.local_addr()?);
    commons_relay::serve(endpoint, settings, stop).await
}
