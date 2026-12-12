//! Never expose pointers across JNI. Removal prevents new lookups while
//! in-flight calls retain their own reference until they release the session.
use crate::session::HelperSession;
use std::{
    collections::HashMap,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{Arc, LazyLock, Mutex},
};

type SharedSession = Arc<Mutex<HelperSession>>;

#[derive(Default)]
struct Registry {
    last_id: i64,
    sessions: HashMap<i64, SharedSession>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Default::default);

pub(super) fn create() -> i64 {
    catch_unwind(|| {
        let session = Arc::new(Mutex::new(HelperSession::new()));
        let mut registry = REGISTRY.lock().ok()?;
        let id = registry.last_id.checked_add(1)?;
        registry.last_id = id;
        registry.sessions.insert(id, session);
        Some(id)
    })
    .ok()
    .flatten()
    .unwrap_or(0)
}

pub(super) fn destroy(id: i64) {
    let _ = catch_unwind(|| {
        let removed = REGISTRY.lock().ok()?.sessions.remove(&id);
        drop(removed);
        Some(())
    });
}

pub(super) fn with_session<T>(
    id: i64,
    default: impl FnOnce() -> T,
    f: impl FnOnce(&mut HelperSession) -> T,
) -> T {
    catch_unwind(AssertUnwindSafe(|| {
        let session = REGISTRY.lock().ok()?.sessions.get(&id)?.clone();
        let mut guard = session.lock().ok()?;
        Some(f(&mut guard))
    }))
    .ok()
    .flatten()
    .unwrap_or_else(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_handles_never_alias_new_sessions() {
        let id = create();
        assert!(id > 0);
        destroy(id);
        destroy(id);
        let next = create();
        assert_ne!(next, id);
        for invalid in [0, -1, id] {
            assert!(!with_session(invalid, || false, |_| true));
        }
        assert!(with_session(next, || false, |_| true));
        destroy(next);
    }

    #[test]
    fn close_does_not_interrupt_a_running_call() {
        let id = create();
        let (entered, ready) = std::sync::mpsc::channel();
        let (resume, wait) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            with_session(
                id,
                || false,
                |session| {
                    entered.send(()).unwrap();
                    wait.recv().unwrap();
                    session.reset();
                    true
                },
            )
        });
        ready.recv().unwrap();
        destroy(id);
        assert!(!with_session(id, || false, |_| true));
        resume.send(()).unwrap();
        assert!(worker.join().unwrap());
    }
}
