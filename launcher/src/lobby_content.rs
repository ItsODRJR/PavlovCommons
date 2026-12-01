//! Session-scoped client preparation. Never hold an in-game HTTP request open
//! while Steam downloads content, and never dispatch a worker before it is ready.
use crate::{backend, model::Build};
use anyhow::{Result, ensure};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Clone)]
pub enum State {
    Pending(String),
    Ready,
    Failed(String),
}
struct Job {
    state: Arc<Mutex<State>>,
    cancel: Arc<AtomicBool>,
    started: Instant,
}
static JOBS: OnceLock<Mutex<BTreeMap<String, Job>>> = OnceLock::new();
static PREPARATION: Mutex<()> = Mutex::new(());
fn jobs() -> &'static Mutex<BTreeMap<String, Job>> {
    JOBS.get_or_init(Mutex::default)
}
fn key(base: &str, build: Build, session: &str) -> String {
    format!("{base}/{}/{session}", build.key())
}
pub fn state(base: &str, build: Build, session: &str) -> Option<State> {
    jobs()
        .lock()
        .unwrap()
        .get(&key(base, build, session))
        .filter(|j| !j.cancel.load(Ordering::Relaxed))
        .map(|j| j.state.lock().unwrap().clone())
}
pub fn cancel(base: &str, build: Build, session: &str) {
    if let Some(job) = jobs().lock().unwrap().get(&key(base, build, session)) {
        // Keep the job registered until its owned Steam child has exited. A new
        // lobby must not activate another upload while cancellation unwinds.
        job.cancel.store(true, Ordering::Relaxed);
    }
}
pub fn start(base: &str, build: Build, session: &str, id: &str, manifest: &str) -> Result<State> {
    ensure!(
        uuid::Uuid::parse_str(session).is_ok(),
        "Invalid lobby identity"
    );
    let id = crate::workshop::item_id(id)?;
    let manifest = crate::workshop::item_id(manifest)?;
    let mut registry = jobs().lock().unwrap();
    let key = key(base, build, session);
    if let Some(job) = registry.get(&key) {
        ensure!(!job.cancel.load(Ordering::Relaxed), "The previous map download is stopping. Create a new lobby.");
        return Ok(job.state.lock().unwrap().clone());
    }
    registry.retain(|_, job| {
        if job.started.elapsed() > Duration::from_secs(900) {
            job.cancel.store(true, Ordering::Relaxed);
            false
        } else {
            true
        }
    });
    // Steam content is shared between game instances. Serialize modifications
    // rather than activating two different revisions over the same installed item.
    ensure!(
        !registry
            .values()
            .any(|j| !j.cancel.load(Ordering::Relaxed) && matches!(*j.state.lock().unwrap(), State::Pending(_))),
        "Steam is preparing another lobby map. Wait for it to finish."
    );
    let stopping = registry.values().any(|j| j.cancel.load(Ordering::Relaxed) && matches!(*j.state.lock().unwrap(), State::Pending(_)));
    registry.retain(|_, j| !j.cancel.load(Ordering::Relaxed) && matches!(*j.state.lock().unwrap(), State::Pending(_)));
    let state = Arc::new(Mutex::new(State::Pending(
        if stopping { "Previous map download is stopping..." } else { "Preparing this map on your PC through Steam…" }.into(),
    )));
    let cancel = Arc::new(AtomicBool::new(false));
    registry.insert(
        key,
        Job {
            state: state.clone(),
            cancel: cancel.clone(),
            started: Instant::now(),
        },
    );
    let result_state = state.clone();
    std::thread::spawn(move || {
        crate::tasks::attach(cancel);
        let (tx, rx) = mpsc::channel();
        let progress_state = result_state.clone();
        let progress = std::thread::spawn(move || {
            for message in rx {
                *progress_state.lock().unwrap() = State::Pending(message);
            }
        });
        // A new Start may arrive while the cancelled child's shutdown unwinds.
        // Queue preparation behind it instead of failing after VPS reservation.
        let result = {
            let _guard = PREPARATION.lock().unwrap();
            crate::tasks::check().and_then(|_| crate::workshop::prepare_lobby_map(&backend::settings(), build, &id, &manifest, &tx))
        };
        drop(tx);
        let _ = progress.join();
        *result_state.lock().unwrap() = match result {
            Ok(()) => State::Ready,
            Err(e) => State::Failed(format!("Map setup failed: {e}")),
        };
    });
    let initial = state.lock().unwrap().clone();
    Ok(initial)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_and_readiness_are_bound_to_community_build_and_session() {
        let session = uuid::Uuid::new_v4().to_string();
        let base = "https://lobby-content-test.invalid";
        let token = Arc::new(AtomicBool::new(false));
        jobs().lock().unwrap().insert(key(base, Build::Update28, &session), Job {
            state: Arc::new(Mutex::new(State::Pending("Steam download".into()))),
            cancel: token.clone(), started: Instant::now(),
        });
        assert!(matches!(state(base, Build::Update28, &session), Some(State::Pending(_))));
        assert!(state(base, Build::Update22, &session).is_none());
        assert!(state("https://other.invalid", Build::Update28, &session).is_none());
        cancel(base, Build::Update22, &session);
        assert!(!token.load(Ordering::Relaxed));
        cancel(base, Build::Update28, &session);
        assert!(token.load(Ordering::Relaxed));
        assert!(state(base, Build::Update28, &session).is_none());
        jobs().lock().unwrap().remove(&key(base, Build::Update28, &session));
    }
}
