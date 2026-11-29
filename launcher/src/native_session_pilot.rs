//! Explicit developer opt-in to the separate loopback coordinator, never a public API override.
#![cfg_attr(not(feature = "developer-tools"), allow(dead_code))]
use crate::model::Build;
use anyhow::{Result, ensure};
use serde::Deserialize;
use std::io::Read;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    enabled: bool,
    origin: String,
    token: String,
}
pub fn client_route(method: &str, path: &str) -> bool {
    method == "POST"
        && [
            "/sessions/v1/create",
            "/sessions/v1/status",
            "/sessions/v1/join",
            "/sessions/v1/cancel",
        ]
        .contains(&path)
}
pub fn client_route_for(build: Build, method: &str, path: &str) -> bool {
    if build == Build::Update28 {
        return client_route(method, path);
    }
    let p: Vec<_> = path.split('/').filter(|v| !v.is_empty()).collect();
    match p.as_slice() {
        ["v2", "server", "find", _, _, _] => method == "POST",
        ["v1", "server", "find", "status" | "cancel", _] => method == "GET",
        ["v1", "server", "join", _, _] | ["v1", "server", "get", "full", _] => method == "GET",
        _ => false,
    }
}
fn origin(config: &Config) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(&config.origin)?;
    ensure!(
        url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some_and(|p| p >= 1024)
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "Native pilot must use a literal loopback origin"
    );
    ensure!(
        config.token.len() == 64 && config.token.bytes().all(|c| c.is_ascii_hexdigit()),
        "Native pilot credential rejected"
    );
    Ok(url)
}
#[cfg(test)]
fn send(config: &Config, path: &str, body: &[u8]) -> Result<(u16, Vec<u8>)> {
    send_method(config, "POST", path, body)
}
fn send_method(config: &Config, method: &str, path: &str, body: &[u8]) -> Result<(u16, Vec<u8>)> {
    ensure!(config.enabled, "Native session pilot is disabled");
    let base = origin(config)?;
    ensure!(body.len() <= 32768, "Native session request too large");
    let response = crate::backend::http()?
        .request(
            reqwest::Method::from_bytes(method.as_bytes())?,
            base.join(path)?,
        )
        .bearer_auth(&config.token)
        .header("Content-Type", "application/json")
        .body(body.to_vec())
        .timeout(std::time::Duration::from_secs(3))
        .send()?;
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    response.take(32769).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 32768, "Native pilot response too large");
    let _: serde_json::Value = serde_json::from_slice(&bytes)?;
    Ok((status, bytes))
}
pub fn forward_for(
    build: Build,
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<Option<(u16, Vec<u8>)>> {
    if !client_route_for(build, method, path) {
        return Ok(None);
    }
    let file = crate::backend::root().join(if build == Build::Update22 {
        "Diagnostics/native-session-pilot-update22.json"
    } else {
        "Diagnostics/native-session-pilot.json"
    });
    if !file.is_file() {
        return Ok(None);
    }
    let config: Config = crate::backend::load(&file)?;
    if !config.enabled {
        return Ok(None);
    }
    Ok(Some(send_method(&config, method, path, body)?))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_client_session_routes_can_reach_the_pilot() {
        assert!(client_route("POST", "/sessions/v1/create"));
        for path in [
            "/sessions/v1/server/report",
            "/sessions/v1/server/dispatch",
            "/api/enroll",
            "https://evil.example",
        ] {
            assert!(!client_route("POST", path));
        }
        assert!(!client_route("GET", "/sessions/v1/status"));
        assert!(client_route_for(
            Build::Update22,
            "GET",
            "/v1/server/find/status/known-session"
        ));
        assert!(client_route_for(
            Build::Update22,
            "POST",
            "/v2/server/find/datacenter/TDM/America"
        ));
        assert!(!client_route_for(
            Build::Update22,
            "POST",
            "/sessions/v1/create"
        ));
        assert!(!client_route_for(
            Build::Update28,
            "GET",
            "/v1/server/find/status/known-session"
        ));
        assert!(!client_route_for(
            Build::Update22,
            "GET",
            "/v1/server/query/America/19320/private-key"
        ));
        assert!(!client_route_for(
            Build::Update22,
            "GET",
            "/v1/server/report/id/key/America/map/label/TDM/1"
        ));
    }
    #[test]
    fn private_pilot_credentials_cannot_be_sent_to_remote_or_redirect_origins() {
        for address in [
            "https://public.example:3130",
            "http://localhost:3130",
            "http://127.0.0.1:3130/path",
            "http://user@127.0.0.1:3130",
            "http://127.0.0.1:3130/?target=remote",
        ] {
            assert!(
                origin(&Config {
                    enabled: true,
                    origin: address.into(),
                    token: "a".repeat(64)
                })
                .is_err()
            );
        }
        assert!(
            origin(&Config {
                enabled: true,
                origin: "http://127.0.0.1:3130".into(),
                token: "a".repeat(64)
            })
            .is_ok()
        );
    }
    #[test]
    fn scoped_http_forwarding_preserves_the_native_request_body() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            connection
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut header = Vec::new();
            let mut byte = [0];
            while !header.ends_with(b"\r\n\r\n") {
                connection.read_exact(&mut byte).unwrap();
                header.push(byte[0]);
                assert!(header.len() < 8192);
            }
            let header = String::from_utf8(header).unwrap();
            assert!(header.starts_with("POST /sessions/v1/create "));
            assert!(
                header
                    .to_lowercase()
                    .contains(&format!("authorization: bearer {}", "a".repeat(64)))
            );
            let length = header
                .lines()
                .find_map(|line| {
                    line.split_once(':')
                        .filter(|(key, _)| key.eq_ignore_ascii_case("content-length"))
                        .map(|(_, v)| v.trim().parse::<usize>().unwrap())
                })
                .unwrap();
            let mut body = vec![0; length];
            connection.read_exact(&mut body).unwrap();
            assert_eq!(body, b"{\"map\":\"datacenter\"}");
            let reply = b"{\"result\":\"Success\",\"session\":{\"status\":\"Pending\"}}";
            write!(
                connection,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                reply.len()
            )
            .unwrap();
            connection.write_all(reply).unwrap();
        });
        let config = Config {
            enabled: true,
            origin: format!("http://{address}"),
            token: "a".repeat(64),
        };
        let (status, reply) =
            send(&config, "/sessions/v1/create", b"{\"map\":\"datacenter\"}").unwrap();
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&reply).unwrap()["session"]["status"],
            "Pending"
        );
        worker.join().unwrap();
    }
}
