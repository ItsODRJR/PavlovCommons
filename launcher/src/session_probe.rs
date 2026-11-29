//! Developer-only observation: no credentials, headers, or JSON values are recorded.
use serde_json::{Value, json};
use std::io::Write;
fn shape(value: &Value, depth: usize) -> Value {
    if depth > 5 {
        return json!("nested");
    }
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .take(80)
                .map(|(k, v)| {
                    (
                        if k.len() <= 80
                            && k.bytes()
                                .next()
                                .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
                            && k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                        {
                            k.clone()
                        } else {
                            "<dynamic-key>".into()
                        },
                        shape(v, depth + 1),
                    )
                })
                .collect(),
        ),
        Value::Array(items) => {
            json!({"type":"array","length":items.len(),"item":items.first().map(|v|shape(v,depth+1))})
        }
        Value::String(v) => json!({"type":"string","length":v.len()}),
        Value::Number(_) => json!("number"),
        Value::Bool(_) => json!("boolean"),
        Value::Null => Value::Null,
    }
}
pub fn record(method: &str, path: &str, body: &[u8], response_status: u16) {
    let path = if path.starts_with("/v2/server/find/") {
        "/v2/server/find/:map/:mode/:region"
    } else if path.starts_with("/v1/server/find/status/") {
        "/v1/server/find/status/:session"
    } else if path.starts_with("/v1/server/find/cancel/") {
        "/v1/server/find/cancel/:session"
    } else if path.starts_with("/v1/server/join/") {
        "/v1/server/join/:session/:player"
    } else if path.starts_with("/v1/server/get/full/") {
        "/v1/server/get/full/:session"
    } else {
        path
    };
    if !cfg!(feature = "developer-tools")
        || ![
            "/sessions/v1/create",
            "/sessions/v1/join",
            "/sessions/v1/status",
            "/sessions/v1/cancel",
            "/sessions/v1/server/report",
            "/v2/server/find/:map/:mode/:region",
            "/v1/server/find/status/:session",
            "/v1/server/find/cancel/:session",
            "/v1/server/join/:session/:player",
            "/v1/server/get/full/:session",
        ]
        .contains(&path)
    {
        return;
    }
    eprintln!("Native lobby: {method} {path} -> HTTP {response_status}");
    let schema = serde_json::from_slice::<Value>(body)
        .ok()
        .map(|v| shape(&v, 0));
    let row = json!({"time":chrono::Utc::now().to_rfc3339(),"method":method,"path":path,"bytes":body.len(),"schema":schema,"response":response_status,"scope":"request shape only; native gameplay unverified"});
    let folder = crate::backend::root().join("Diagnostics");
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let path = folder.join("native-session-shapes.jsonl");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        return;
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
    {
        let _ = writeln!(file, "{row}");
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_values_and_credentials_are_not_recorded() {
        let value = json!({"ticket":"private-credential-value","players":[{"id":"private-user-id"}],"76561198000000000":"redact-dynamic-id","count":12345});
        let output = shape(&value, 0).to_string();
        assert!(!output.contains("private-credential-value"));
        assert!(!output.contains("private-user-id"));
        assert!(!output.contains("12345"));
        assert!(!output.contains("76561198000000000"));
        assert!(output.contains("ticket"));
    }
}
