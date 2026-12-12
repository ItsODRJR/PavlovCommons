//! Loopback discovery and authenticated HTTPS native-lobby adapter.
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
fn fingerprint(upstream: &str) -> String {
    format!("{:x}", Sha256::digest(upstream.as_bytes()))
}
fn native_json_type(value: &str) -> bool {
    value.trim().split(';').next().is_some_and(|mime| {
        mime.eq_ignore_ascii_case("application/json") || mime.eq_ignore_ascii_case("text/json")
    })
}
fn legacy_client_version(value: &str) -> bool {
    value.trim().strip_prefix("0.60.").is_some_and(|patch| {
        !patch.is_empty() && patch.len() <= 4 && patch.bytes().all(|c| c.is_ascii_digit())
    })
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
fn handle(mut stream: TcpStream, upstream: &str, build: crate::model::Build) -> Result<()> {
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
    let mut browser_origin = false;
    let mut native_json = false;
    let mut legacy_version = false;
    let mut host=String::new();
    let mut host_count=0;
    let mut length_count=0;
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            {
                if key.eq_ignore_ascii_case("origin") {
                    browser_origin = true;
                }
                if key.eq_ignore_ascii_case("content-type") {
                    native_json = native_json_type(value);
                }
                if key.eq_ignore_ascii_case("version") {
                    legacy_version = legacy_client_version(value);
                }
            }
            if key.eq_ignore_ascii_case("host") { host=value.trim().to_owned();host_count+=1; }
            if key.eq_ignore_ascii_case("transfer-encoding") {
                return response(&mut stream, 400, b"{}");
            }
            if key.eq_ignore_ascii_case("content-length") {
                length_count+=1;
                if length_count>1 { return response(&mut stream,400,b"{}"); }
                length = value.trim().parse()?;
            }
        }
    }
    if length > 32768 {
        return response(&mut stream, 413, b"{}");
    }
    let mut body = vec![0; length];
    if length > 0 {
        stream.read_exact(&mut body)?;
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
        return response(&mut stream,200,serde_json::to_vec(&serde_json::json!({"service":"commons-discovery","protocol":17,"gameBuild":build.key(),"upstream":fingerprint(upstream),"nativeLobbies":build!=crate::model::Build::Update23,"nativeSessionProbe":cfg!(feature="developer-tools")}))?.as_slice());
    }
    if build == crate::model::Build::Update23 && crate::native_lobbies::client_route_for(build,parts[0],&normalized) {
        return response(&mut stream,503,b"{\"result\":\"Error\",\"error\":\"Update 23 temporary lobbies need a verified Update 23 worker on this community.\"}");
    }
    if crate::native_lobbies::client_route_for(build, parts[0], &normalized) {
        if browser_origin
            || host_count!=1 || host!=format!("127.0.0.1:{}",stream.local_addr()?.port())
            || !(native_json
                || (build == crate::model::Build::Update22 && parts[0] == "GET" && legacy_version))
        {
            #[cfg(any(test,feature="developer-tools"))]
            crate::session_probe::record(parts[0], &normalized, &body, 403);
            return response(&mut stream,403,b"{\"result\":\"Error\",\"error\":\"Native pilot origin or content type rejected\"}");
        }
        // Production requests must reach the account/error adapter even when
        // sign-in expired. It authenticates before remote operations and keeps
        // local error notices cancellable without granting lobby access.
        if !cfg!(feature="developer-tools") || crate::native_lobbies::has_authorization(upstream,build) {
            return match crate::native_lobbies::forward_for(upstream,build,parts[0],&normalized,&body) {
                Ok((status,reply))=>response(&mut stream,status,&reply),
                Err(error)=>response(&mut stream,503,&serde_json::to_vec(&serde_json::json!({"result":"Error","error":error.to_string().chars().take(300).collect::<String>()}))?),
            };
        }
        #[cfg(feature="developer-tools")]
        match crate::native_session_pilot::forward_for(build, parts[0], &normalized, &body) {
            Ok(Some((status, reply))) => {
                crate::session_probe::record(parts[0], &normalized, &body, status);
                return response(&mut stream, status, &reply);
            }
            Ok(None) => {}
            Err(_) => {
                crate::session_probe::record(parts[0], &normalized, &body, 503);
                return response(
                    &mut stream,
                    503,
                    b"{\"result\":\"Error\",\"error\":\"Local session pilot unavailable\"}",
                );
            }
        }
        return response(&mut stream,401,b"{\"result\":\"Error\",\"error\":\"Sign in with Steam for this build in launcher Settings.\"}");
    }
    #[cfg(any(test, feature = "developer-tools"))]
    crate::session_probe::record(parts[0], &normalized, &body, 501);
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
    let target = if build == crate::model::Build::Update23 {format!("{}/v1/builds/update23/servers",upstream.trim_end_matches('/'))}else{format!("{}{path}", upstream.trim_end_matches('/'))};
    let reply = if path == "/v1/servers" {
        client.get(target).send()?
    } else {
        client.post(target).json(&serde_json::json!({})).send()?
    };
    let status = reply.status().as_u16();
    let mut body = Vec::new();
    reply.take(524289).read_to_end(&mut body)?;
    ensure!(body.len() <= 524288, "Discovery response too large");
    let mut value: serde_json::Value = serde_json::from_slice(&body)?;
    if status == 200 {
        let routes = local_routes(upstream, build);
        rewrite_owned(&mut value, &routes);
    }
    response(&mut stream, status, &serde_json::to_vec(&value)?)
}
fn local_routes(upstream: &str, build: crate::model::Build) -> Vec<(String, u16, u16)> {
    let Ok(origin) = reqwest::Url::parse(upstream) else {
        return Vec::new();
    };
    crate::hosting::hosts()
        .into_iter()
        .filter(|h| h.build == build)
        .filter_map(|h| {
            let listing = reqwest::Url::parse(h.listing_url.as_deref()?).ok()?;
            if listing.origin() != origin.origin() {
                return None;
            }
            let id = uuid::Uuid::parse_str(listing.path().strip_prefix("/servers/")?).ok()?;
            let status =
                crate::backend::load::<serde_json::Value>(&h.folder.join("status.json")).ok()?;
            let age = chrono::Utc::now().timestamp_millis() - status["time"].as_i64()?;
            if !(0..5000).contains(&age)
                || status["running"] != true
                || status["gameStatus"] != "online"
                || status["localGameAddress"].as_str() != Some(&format!("127.0.0.1:{}", h.port))
            {
                return None;
            }
            let public_port = if h.connection == crate::model::ConnectionMode::Relay {
                status["relay"]["publicPort"]
                    .as_u64()
                    .and_then(|p| u16::try_from(p).ok())?
            } else {
                h.port
            };
            Some((id.simple().to_string(), public_port, h.port))
        })
        .collect()
}
fn rewrite_owned(value: &mut serde_json::Value, routes: &[(String, u16, u16)]) {
    if let Some(servers) = value["servers"].as_array_mut() {
        for server in servers {
            if let Some((_, _, local)) = routes.iter().find(|(hash, port, _)| {
                server["hash"].as_str() == Some(hash)
                    && server["port"].as_u64() == Some(*port as u64)
            }) {
                server["ip"] = serde_json::json!("127.0.0.1");
                server["port"] = serde_json::json!(local);
            }
        }
    }
}
pub fn serve(upstream: &str, port: u16) -> Result<()> {
    crate::backend::url(upstream)?;
    ensure!(
        [3107, 3115, 3116, 3118].contains(&port) || (cfg!(feature = "developer-tools") && port == 3117),
        "Invalid local discovery port"
    );
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))?;
    let build = if port == 3118 {crate::model::Build::Update23} else if port == 3116 {
        crate::model::Build::Update22
    } else {
        crate::model::Build::Update28
    };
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
            let _ = handle(stream, &upstream, build);
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}
pub fn ensure_running(upstream: &str, build: crate::model::Build) -> Result<&'static str> {
    // Serialize launch and replacement attempts from UI/background tasks.
    static START: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _start=START.lock().unwrap_or_else(|e|e.into_inner());
    crate::backend::url(upstream)?;
    let (local, port) = if build == crate::model::Build::Update23 {("http://127.0.0.1:3118",3118)} else if build == crate::model::Build::Update22 {
        ("http://127.0.0.1:3116", 3116)
    } else {
        ("http://127.0.0.1:3107", 3107)
    };
    let health = || -> Result<()> {
        let mut bytes=Vec::new();
        crate::backend::http()?
            .get(format!("{local}/_commons/health"))
            .timeout(Duration::from_millis(700))
            .send()?
            .error_for_status()?
            .take(4097).read_to_end(&mut bytes)?;
        ensure!(bytes.len()<=4096,"Invalid listener health response.");
        let v: serde_json::Value=serde_json::from_slice(&bytes)?;
        ensure!(
            v["service"] == "commons-discovery"
                && v["protocol"] == 17
                && v["nativeLobbies"] == (build!=crate::model::Build::Update23)
                && v["gameBuild"] == build.key()
                && v["upstream"].as_str() == Some(&fingerprint(upstream)),
            "Another community connection is using this local discovery port."
        );
        Ok(())
    };
    if health().is_ok() {
        return Ok(local);
    }
    if TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,port)).is_err() {
        if let Err(error)=crate::listener_owner::replace(port) {
            if health().is_ok() {return Ok(local);}
            if TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,port)).is_err(){return Err(error);}
        }
        // Another launcher may have finished starting while we inspected it.
        if health().is_ok() { return Ok(local); }
    }
    let listener=TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,port)).context("The community connection port is still busy. Try Play again.")?;
    drop(listener);
    crate::backend::hidden(std::process::Command::new(std::env::current_exe()?).args([
        "--discovery-bridge",
        upstream,
        &port.to_string(),
    ]))
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .spawn()?;
    for _ in 0..30 {
        if health().is_ok() {
            return Ok(local);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!("The local discovery helper could not start.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update23_does_not_claim_lobby_support_or_contact_another_build_worker() {
        let local=TcpListener::bind("127.0.0.1:0").unwrap();let addr=local.local_addr().unwrap();
        let task=std::thread::spawn(move||{for _ in 0..2 {let (stream,_)=local.accept().unwrap();handle(stream,"https://unreachable.example",crate::model::Build::Update23).unwrap();}});
        for (method,path,status,fragment) in [
            ("GET","/_commons/health",200,"\"nativeLobbies\":false"),
            ("POST","/v2/server/find/datacenter/TDM/America",503,"verified Update 23 worker"),
        ] {
            let mut socket=TcpStream::connect(addr).unwrap();
            write!(socket,"{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}").unwrap();
            let mut reply=String::new();socket.read_to_string(&mut reply).unwrap();
            assert!(reply.starts_with(&format!("HTTP/1.1 {status}")));assert!(reply.contains(fragment));
        }
        task.join().unwrap();
    }
    #[test]
    fn native_forwarding_rejects_browser_origins_wrong_hosts_and_worker_routes() {
        let local=TcpListener::bind("127.0.0.1:0").unwrap();let addr=local.local_addr().unwrap();
        let task=std::thread::spawn(move||{for _ in 0..4 {let (s,_)=local.accept().unwrap();handle(s,"https://community.example",crate::model::Build::Update28).unwrap();}});
        for (extra,path,expected) in [
            (format!("Host: {addr}\r\nOrigin: https://evil.example\r\nContent-Type: application/json\r\n"),"/sessions/v1/create",403),
            ("Host: rebinding.example\r\nContent-Type: application/json\r\n".into(),"/sessions/v1/create",403),
            (format!("Host: {addr}\r\nContent-Type: text/plain\r\n"),"/sessions/v1/create",403),
            (format!("Host: {addr}\r\nContent-Type: application/json\r\n"),"/sessions/v1/server/dispatch",501),
        ] {
            let mut s=TcpStream::connect(addr).unwrap();write!(s,"POST {path} HTTP/1.1\r\n{extra}Content-Length: 2\r\n\r\n{{}}").unwrap();
            let mut reply=String::new();s.read_to_string(&mut reply).unwrap();assert!(reply.starts_with(&format!("HTTP/1.1 {expected}")));
        }
        task.join().unwrap();
    }
    #[cfg(feature = "developer-tools")]
    #[test]
    fn native_json_accepts_measured_u28_type_without_accepting_browser_form_types() {
        for value in ["text/json", "application/json", " text/json; charset=utf-8"] {
            assert!(native_json_type(value));
        }
        for value in [
            "text/plain",
            "application/x-www-form-urlencoded",
            "multipart/form-data",
            "text/jsonp",
            "",
        ] {
            assert!(!native_json_type(value));
        }
        assert!(legacy_client_version("0.60.10"));
        assert!(!legacy_client_version(""));
        assert!(!legacy_client_version("0.95.30"));
        assert!(!legacy_client_version("0.60.invalid"));
    }
    #[test]
    #[cfg(not(feature = "developer-tools"))]
    fn missing_sign_in_shows_a_cancellable_notice_without_remote_access() {
        let local = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = local.local_addr().unwrap();
        let community = format!("https://{}.invalid", uuid::Uuid::new_v4());
        let worker = std::thread::spawn(move || {
            for _ in 0..4 {
                let (stream, _) = local.accept().unwrap();
                handle(stream, &community, crate::model::Build::Update28).unwrap();
            }
        });
        let request = |path: &str, body: serde_json::Value| {
            let body = serde_json::to_string(&body).unwrap();
            let mut stream = TcpStream::connect(address).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(stream, "POST {path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: text/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            let mut reply = String::new();
            stream.read_to_string(&mut reply).unwrap();
            let (header, body) = reply.split_once("\r\n\r\n").unwrap();
            (header.to_owned(), serde_json::from_str::<serde_json::Value>(body).unwrap())
        };
        let (header, created) = request("/sessions/v1/create", serde_json::json!({"map":"UGC123"}));
        assert!(header.starts_with("HTTP/1.1 200"));
        assert!(created["session"]["progressMessage"].as_str().unwrap().contains("Sign in with Steam"));
        let id = created["session"]["id"].as_str().unwrap();
        let (_, polled) = request("/sessions/v1/status", serde_json::json!({"id":id}));
        assert_eq!(polled, created);
        let (header, _) = request("/sessions/v1/join", serde_json::json!({"id":id}));
        assert!(header.starts_with("HTTP/1.1 503"));
        let (_, cancelled) = request("/sessions/v1/cancel", serde_json::json!({"id":id}));
        assert_eq!(cancelled["session"]["status"], "Ended");
        assert!(created["session"].get("key").is_none());
        worker.join().unwrap();
    }
    #[test]
    fn only_owned_matching_ports_change_in_the_local_response() {
        let original = serde_json::json!({"result":"Success","servers":[
            {"hash":"owned","ip":"8.8.8.8","port":17828},
            {"hash":"owned","ip":"8.8.8.8","port":17829},
            {"hash":"other","ip":"9.9.9.9","port":17828}]});
        let mut local = original.clone();
        rewrite_owned(&mut local, &[("owned".into(), 17828, 17777)]);
        assert_eq!(local["servers"][0]["ip"], "127.0.0.1");
        assert_eq!(local["servers"][0]["port"], 17777);
        assert_eq!(local["servers"][1], original["servers"][1]);
        assert_eq!(local["servers"][2], original["servers"][2]);
        assert_eq!(local["result"], "Success");
        assert_eq!(original["servers"][0]["ip"], "8.8.8.8");
    }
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
                handle(s, &format!("http://{addr}"), crate::model::Build::Update28).unwrap();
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
