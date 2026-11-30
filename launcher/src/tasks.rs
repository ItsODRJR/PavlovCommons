use anyhow::{Result, ensure};
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
thread_local! { static CANCEL:RefCell<Option<Arc<AtomicBool>>>=const {RefCell::new(None)}; }
pub fn attach(token: Arc<AtomicBool>) {
    CANCEL.with(|v| *v.borrow_mut() = Some(token));
}
pub fn cancelled() -> bool {
    CANCEL.with(|v| {
        v.borrow()
            .as_ref()
            .is_some_and(|v| v.load(Ordering::Relaxed))
    })
}
pub fn check() -> Result<()> {
    ensure!(
        !cancelled(),
        "Cancelled. Your downloaded files are kept so you can resume."
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_is_scoped_to_the_owned_task() {
        let a = Arc::new(AtomicBool::new(false));
        attach(a.clone());
        assert!(check().is_ok());
        a.store(true, Ordering::Relaxed);
        assert!(check().is_err());
        assert!(!std::thread::spawn(cancelled).join().unwrap());
    }
}
