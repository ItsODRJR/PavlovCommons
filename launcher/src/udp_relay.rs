//! Fixed-destination UDP transport for an owned WSL game process.
//! No remote configuration, administration, arbitrary destinations or player-count inference.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const MAX_PEERS: usize = 64;
const IDLE: Duration = Duration::from_secs(120);
#[derive(Default)]
struct Counts {
    received: AtomicU64,
    returned: AtomicU64,
    dropped: AtomicU64,
}
struct Peer {
    socket: UdpSocket,
    seen: Instant,
}
pub struct Relay {
    stop: Arc<AtomicBool>,
    counts: Arc<Counts>,
    workers: Vec<thread::JoinHandle<()>>,
}
impl Relay {
    #[cfg(test)]
    pub fn game(ip: Ipv4Addr, port: u16) -> Result<Self> {
        Self::game_mode(ip, port, true)
    }
    pub fn game_mode(ip: Ipv4Addr, port: u16, public: bool) -> Result<Self> {
        ensure!(ip.is_private(), "Linux returned an unexpected game address");
        ensure!((1024..=65135).contains(&port), "Invalid game port");
        let mut pairs = Vec::new();
        // Bind all listeners before starting anything. Never replace a listener.
        for p in [port, port + 400] {
            let listener = UdpSocket::bind((if public {Ipv4Addr::UNSPECIFIED}else{Ipv4Addr::LOCALHOST}, p))
                .with_context(|| format!("Game UDP port {p} is already in use. Stop the other host or choose another port."))?;
            pairs.push((listener, SocketAddr::from((ip, p))));
        }
        Self::start(pairs)
    }
    fn start(pairs: Vec<(UdpSocket, SocketAddr)>) -> Result<Self> {
        for (listener, _) in &pairs {
            listener.set_nonblocking(true)?;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let counts = Arc::new(Counts::default());
        let workers = pairs
            .into_iter()
            .map(|(listener, target)| {
                let stop = stop.clone();
                let counts = counts.clone();
                thread::spawn(move || serve(listener, target, stop, counts))
            })
            .collect();
        Ok(Self {
            stop,
            counts,
            workers,
        })
    }
    pub fn snapshot(&self) -> Value {
        json!({"clientPackets":self.counts.received.load(Ordering::Relaxed),"serverPackets":self.counts.returned.load(Ordering::Relaxed),"droppedPackets":self.counts.dropped.load(Ordering::Relaxed)})
    }
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.shutdown();
    }
}
fn serve(listener: UdpSocket, target: SocketAddr, stop: Arc<AtomicBool>, counts: Arc<Counts>) {
    let mut peers = HashMap::<SocketAddr, Peer>::new();
    let mut buffer = [0u8; 65536];
    while !stop.load(Ordering::Relaxed) {
        peers.retain(|_, peer| peer.seen.elapsed() < IDLE);
        for _ in 0..64 {
            let (n, client) = match listener.recv_from(&mut buffer) {
                Ok(value) => value,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    counts.dropped.fetch_add(1, Ordering::Relaxed);
                    break;
                }
            };
            if !peers.contains_key(&client) {
                if peers.len() >= MAX_PEERS {
                    counts.dropped.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                let socket = (|| -> std::io::Result<UdpSocket> {
                    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
                    socket.connect(target)?; // Kernel accepts replies only from this exact game endpoint.
                    socket.set_nonblocking(true)?;
                    Ok(socket)
                })();
                let Ok(socket) = socket else {
                    counts.dropped.fetch_add(1, Ordering::Relaxed);
                    continue;
                };
                peers.insert(
                    client,
                    Peer {
                        socket,
                        seen: Instant::now(),
                    },
                );
            }
            let peer = peers.get_mut(&client).unwrap();
            peer.seen = Instant::now();
            if peer.socket.send(&buffer[..n]).is_ok() {
                counts.received.fetch_add(1, Ordering::Relaxed);
            } else {
                counts.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
        for (client, peer) in &mut peers {
            for _ in 0..16 {
                match peer.socket.recv(&mut buffer) {
                    Ok(n) => {
                        peer.seen = Instant::now();
                        if listener.send_to(&buffer[..n], client).is_ok() {
                            counts.returned.fetch_add(1, Ordering::Relaxed);
                        } else {
                            counts.dropped.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Err(_) => break,
                }
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_public_targets_and_bounds_the_number_of_client_sockets() {
        assert!(Relay::game(Ipv4Addr::new(8, 8, 8, 8), 17828).is_err());
        let game = UdpSocket::bind("127.0.0.1:0").unwrap();
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        let local = listener.local_addr().unwrap();
        let relay = Relay::start(vec![(listener, game.local_addr().unwrap())]).unwrap();
        let clients: Vec<_> = (0..65)
            .map(|_| UdpSocket::bind("127.0.0.1:0").unwrap())
            .collect();
        for client in &clients {
            client.send_to(b"hello", local).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while relay.counts.received.load(Ordering::Relaxed)
            + relay.counts.dropped.load(Ordering::Relaxed)
            < 65
        {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(relay.snapshot()["clientPackets"], 64);
        assert_eq!(relay.snapshot()["droppedPackets"], 1);
    }
    #[test]
    fn isolates_clients_rejects_unrelated_replies_and_releases_listener() {
        let game = UdpSocket::bind("127.0.0.1:0").unwrap();
        game.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        let local = listener.local_addr().unwrap();
        let relay = Relay::start(vec![(listener, game.local_addr().unwrap())]).unwrap();
        let a = UdpSocket::bind("127.0.0.1:0").unwrap();
        let b = UdpSocket::bind("127.0.0.1:0").unwrap();
        for client in [&a, &b] {
            client
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
        }
        a.send_to(b"a", local).unwrap();
        b.send_to(b"b", local).unwrap();
        let mut bytes = [0; 64];
        let mut destinations = HashMap::new();
        for _ in 0..2 {
            let (n, from) = game.recv_from(&mut bytes).unwrap();
            destinations.insert(bytes[..n].to_vec(), from);
        }
        assert_ne!(destinations[b"a".as_slice()], destinations[b"b".as_slice()]);
        let unrelated = UdpSocket::bind("127.0.0.1:0").unwrap();
        unrelated
            .send_to(b"spoof", destinations[b"a".as_slice()])
            .unwrap();
        game.send_to(b"reply-a", destinations[b"a".as_slice()])
            .unwrap();
        game.send_to(b"reply-b", destinations[b"b".as_slice()])
            .unwrap();
        let n = a.recv(&mut bytes).unwrap();
        assert_eq!(&bytes[..n], b"reply-a");
        let n = b.recv(&mut bytes).unwrap();
        assert_eq!(&bytes[..n], b"reply-b");
        assert_eq!(relay.snapshot()["clientPackets"], 2);
        drop(relay);
        assert!(UdpSocket::bind(local).is_ok());
    }
}
