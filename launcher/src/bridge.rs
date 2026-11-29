//! Read-only loopback discovery adapter. No credentials, player sessions, or administration.
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
const LOCAL: &str = "http://127.0.0.1:3107";
fn fingerprint(upstream: &str) -> String {
    format!("{:x}", Sha256::digest(upstream.as_bytes()))
}
fn response(stream: &mut TcpStream, status: u16, body: &[u8]) -> Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status} Response\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    Ok(())
}
fn handle(mut stream: TcpStream, upstream: &str) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut header = Vec::new();
    let mut byte = [0; 1];
    while !header.ends_with(b"\r\n\r\n") {
        if header.len() >= 8192 {
            return response(&mut stream, 431, b"{}");
        }
        stream.read_exact(&mut byte)?;
        header.push(byte[0]);
    }
    let header = String::from_utf8(header)?;
    let mut lines = header.lines();
    let request = lines.next().context("Missing request")?;
    let parts: Vec<_> = request.split_whitespace().collect();
    let mut length = 0usize;
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("transfer-encoding") {
                return response(&mut stream, 400, b"{}");
            }
            if key.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse()?;
            }
        }
    }
    if length > 32768 {
        return response(&mut stream, 413, b"{}");
    }
    if length > 0 {
        let mut discard = vec![0; length];
        stream.read_exact(&mut discard)?;
    }
    if parts.len() != 3 {
        return response(&mut stream, 400, b"{}");
    }
    // The tested Update 28 routing copy pads its URL with slashes to preserve
    // byte length. Treat these as an origin-form path, never another host.
    let normalized = format!(
        "/{}",
        parts[1]
            .split('?')
            .next()
            .unwrap_or("")
            .trim_start_matches('/')
    );
    if parts[0] == "GET" && normalized == "/_commons/health" {
        return response(&mut stream,200,serde_json::to_vec(&serde_json::json!({"service":"commons-discovery","upstream":fingerprint(upstream)}))?.as_slice());
    }
    let path =
        match (parts[0], normalized.as_str()) {
            ("GET", "/v1/servers") => "/v1/servers",
            ("POST", "/servers/v1/list") => "/servers/v1/list",
            _ => return response(
                &mut stream,
                501,
                b"{\"error\":\"Discovery only; sessions and administration are not implemented\"}",
            ),
        };
    let client = crate::backend::http()?;
    let target = format!("{}{path}", upstream.trim_end_matches('/'));
    let reply = if path == "/v1/servers" {
        client.get(target).send()?
    } else {
        client.post(target).json(&serde_json::json!({})).send()?
    };
    let status = reply.status().as_u16();
    let mut body = Vec::new();
    reply.take(524289).read_to_end(&mut body)?;
    ensure!(body.len() <= 524288, "Discovery response too large");
    let _: serde_json::Value = serde_json::from_slice(&body)?;
    response(&mut stream, status, &body)
}
pub fn serve(upstream: &str) -> Result<()> {
    crate::backend::url(upstream)?;
    let listener = TcpListener::bind("127.0.0.1:3107")?;
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if active.fetch_add(1, Ordering::SeqCst) >= 32 {
            active.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let upstream = upstream.to_owned();
        let active = active.clone();
        std::thread::spawn(move || {
            let _ = handle(stream, &upstream);
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}
pub fn ensure_running(upstream: &str) -> Result<&'static str> {
    crate::backend::url(upstream)?;
    let health = || -> Result<()> {
        let v: serde_json::Value = crate::backend::http()?
            .get(format!("{LOCAL}/_commons/health"))
            .send()?
            .error_for_status()?
            .json()?;
        ensure!(
            v["service"] == "commons-discovery"
                && v["upstream"].as_str() == Some(&fingerprint(upstream)),
            "Another community connection is already using port 3107. Close its helper before switching communities."
        );
        Ok(())
    };
    if health().is_ok() {
        return Ok(LOCAL);
    }
    // Do not replace or stop an existing unrelated listener.
    let listener=TcpListener::bind("127.0.0.1:3107").context("Port 3107 is already in use. Close the older local community bridge before using a VPS community.")?;
    drop(listener);
    crate::backend::hidden(
        std::process::Command::new(std::env::current_exe()?).args(["--discovery-bridge", upstream]),
    )
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .spawn()?;
    for _ in 0..30 {
        if health().is_ok() {
            return Ok(LOCAL);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!("The local discovery helper could not start.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_refuses_authentication_and_forwards_only_public_discovery() {
        let remote = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = remote.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut s, _) = remote.accept().unwrap();
                let mut b = [0; 4096];
                let n = s.read(&mut b).unwrap();
                let text = String::from_utf8_lossy(&b[..n]);
                assert!(
                    text.starts_with("GET /v1/servers ")
                        || text.starts_with("POST /servers/v1/list ")
                );
                assert!(!text.to_lowercase().contains("authorization:"));
                response(&mut s, 200, b"{\"servers\":[]}").unwrap();
            }
        });
        let local = TcpListener::bind("127.0.0.1:0").unwrap();
        let localaddr = local.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            for _ in 0..3 {
                let (s, _) = local.accept().unwrap();
                handle(s, &format!("http://{addr}")).unwrap();
            }
        });
        for (request, expected) in [
            (
                "GET /v1/servers HTTP/1.1\r\nAuthorization: Bearer private\r\n\r\n",
                "200",
            ),
            (
                "POST //////servers/v1/list HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}",
                "200",
            ),
            ("POST /auth HTTP/1.1\r\nContent-Length: 0\r\n\r\n", "501"),
        ] {
            let mut s = TcpStream::connect(localaddr).unwrap();
            s.write_all(request.as_bytes()).unwrap();
            let mut reply = String::new();
            s.read_to_string(&mut reply).unwrap();
            assert!(reply.starts_with(&format!("HTTP/1.1 {expected}")));
        }
        worker.join().unwrap();
        server.join().unwrap();
    }
}
