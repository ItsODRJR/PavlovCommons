//! Local failure notices use the native waiting screen, with a working Cancel.
//! These IDs never allocate a VPS worker and never contain a join credential.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
#[derive(Default)]
struct Notices {
    errors: BTreeMap<(String, String), (Instant, String, bool)>,
    cancelled: BTreeMap<String, Instant>,
}
static NOTICES: OnceLock<Mutex<Notices>> = OnceLock::new();
fn notices() -> &'static Mutex<Notices> {
    NOTICES.get_or_init(Mutex::default)
}
pub fn cancelled(base: &str) {
    let mut n = notices().lock().unwrap();
    n.cancelled
        .retain(|_, v| v.elapsed() < Duration::from_secs(30));
    n.cancelled.insert(base.into(), Instant::now());
}
fn text(error: &str, recent: bool) -> &'static str {
    let lower = error.to_ascii_lowercase();
    if error.contains("Sign in with Steam") || error.contains("HTTP 401") {
        "Sign in with Steam in Commons, then cancel and try again."
    } else if lower.contains("timed out") {
        "Server setup timed out. Cancel and try again."
    } else if lower.contains("worker crashed") {
        "Game server crashed. Cancel and try another map version or mode."
    } else if lower.contains("selected map could not") || lower.contains("content unavailable") {
        "Server could not prepare this map. Cancel and try another version."
    } else if error.contains("Steam is still downloading") {
        "Steam is still downloading. Cancel and try again."
    } else if lower.contains("too many lobby requests") || lower.contains("rate limit") {
        "Too many requests. Wait a moment, cancel and try again."
    } else if lower.contains("previous lobby is still preparing") {
        "Your previous lobby is still preparing. Cancel it before starting again."
    } else if lower.contains("no worker collected") {
        "No server became available in time. Cancel and try again."
    } else if recent {
        "Server still shutting down. Cancel and try again."
    } else if error.contains("HTTP 429") {
        "All game servers are busy. Cancel and try again."
    } else if error.contains("HTTP 503") {
        "Server not ready. Cancel and try again."
    } else {
        "Error occurred. Cancel and try again."
    }
}
pub fn pending(id: &str, message: &str) -> Value {
    json!({"result":"Success","session":{"id":id,"status":"Pending","progress":0,"progressMessage":message}})
}
pub fn message(base: &str, error: &str) -> String {
    let n = notices().lock().unwrap();
    let lower = error.to_ascii_lowercase();
    let recovering =
        lower.contains("recover") || lower.contains("shutting down") || lower.contains("stopping");
    let reason = crate::join_feedback::reason(error);
    if reason.code != "reason_not_reported"
        && reason.code != "no_capacity"
        && reason.code != "service_unavailable"
    {
        return crate::join_feedback::vr_message(error);
    }
    if reason.code == "reason_not_reported"
        && (!recovering
            || !n
                .cancelled
                .get(base)
                .is_some_and(|v| v.elapsed() < Duration::from_secs(15)))
    {
        return crate::join_feedback::vr_message(error);
    }
    text(
        error,
        n.cancelled
            .get(base)
            .is_some_and(|v| v.elapsed() < Duration::from_secs(15))
            && recovering,
    )
    .into()
}
pub fn create(base: &str, error: &str) -> Value {
    let message = message(base, error);
    let id = uuid::Uuid::new_v4().to_string();
    let mut n = notices().lock().unwrap();
    n.errors
        .retain(|_, (at, _, _)| at.elapsed() < Duration::from_secs(300));
    // Retain short-lived cancellation tombstones for repeated native Cancel
    // callbacks. New attempts always receive a fresh, unjoinable notice ID.
    while n.errors.len() >= 32 {
        let key = n.errors.keys().next().cloned().unwrap();
        n.errors.remove(&key);
    }
    n.errors.insert(
        (base.into(), id.clone()),
        (Instant::now(), message.clone(), false),
    );
    pending(&id, &message)
}
pub fn reply(base: &str, path: &str, id: &str) -> Option<Value> {
    if !["/sessions/v1/status", "/sessions/v1/cancel"].contains(&path) {
        return None;
    }
    let mut n = notices().lock().unwrap();
    let key = (base.into(), id.into());
    let (_, message, cancelled) = n.errors.get_mut(&key)?;
    if path.ends_with("/cancel") {
        *cancelled = true;
    }
    if *cancelled {
        return Some(json!({"result":"Success","session":{"id":id,"status":"Ended","progress":0}}));
    }
    Some(pending(id, message))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failures_distinguish_capacity_throttling_queue_and_engine_crashes() {
        assert!(text("HTTP 429: Too many lobby requests", false).contains("Too many requests"));
        assert!(
            text("HTTP 429: Your previous lobby is still preparing", false)
                .contains("previous lobby")
        );
        assert!(
            text(
                "HTTP 410: No worker collected this request before the deadline",
                false
            )
            .contains("available in time")
        );
        assert!(text("The selected map could not keep its server running: the original game worker crashed",false).contains("crashed"));
        assert!(text("HTTP 429: All workers occupied", false).contains("busy"));
    }
    #[test]
    fn failed_create_keeps_a_cancellable_vr_notice_without_allocating_or_joining() {
        let base = format!("https://{}.invalid", uuid::Uuid::new_v4());
        cancelled(&base);
        let first = create(&base, "HTTP 503: worker recovering");
        let id = first["session"]["id"].as_str().unwrap();
        assert!(
            first["session"]["progressMessage"]
                .as_str()
                .unwrap()
                .contains("shutting down")
        );
        assert!(first["session"].get("key").is_none());
        assert!(reply("https://other.invalid", "/sessions/v1/status", id).is_none());
        assert!(reply(&base, "/sessions/v1/join", id).is_none());
        assert_eq!(
            reply(&base, "/sessions/v1/cancel", id).unwrap()["session"]["status"],
            "Ended"
        );
        assert_eq!(
            reply(&base, "/sessions/v1/cancel", id).unwrap()["session"]["status"],
            "Ended"
        );
        assert_eq!(
            reply(&base, "/sessions/v1/status", id).unwrap()["session"]["status"],
            "Ended"
        );
        assert_ne!(create(&base, "HTTP 503")["session"]["id"], id);
        assert_eq!(
            text("HTTP 429: busy", false),
            "All game servers are busy. Cancel and try again."
        );
    }
}
