use super::*;

type AtomicU64 = std::sync::atomic::AtomicU64;
type Ordering = std::sync::atomic::Ordering;
type PathBuf = std::path::PathBuf;
type PredicateDecision = crate::engine::PredicateDecision;
type RuntimeSnapshotAuthorityState = crate::engine::RuntimeSnapshotAuthorityState;
type TestCase = hegel::TestCase;

fn temp_dir(label: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("molten-{label}-{}-{id}", std::process::id()));
    match std::fs::remove_dir_all(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("remove stale temp dir {path:?}: {error}"),
    }
    std::fs::create_dir_all(&path).expect("create temp dir");
    path
}

mod compare;
mod coverage;
mod effectlog;
mod fixture;
mod freshness;
mod multiturn;
mod worldpromotion;
