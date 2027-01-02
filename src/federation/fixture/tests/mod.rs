use super::*;

mod core;
#[path = "locator.rs"]
mod finder;

type AtomicCounter = std::sync::atomic::AtomicU64;
type AtomicOrdering = std::sync::atomic::Ordering;

fn create_dir_all(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}

fn remove_dir_all(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::remove_dir_all(path)
}

fn source_inventory_spec() -> InventorySignSpec<'static> {
    InventorySignSpec {
        peer: "peer:source",
        signer: "peer:source",
        trust: TrustKey {
            trust_root: "root",
            key: "key",
        },
    }
}

fn ref_for(label: &str) -> String {
    canonical_hash(&record("federation-test-ref", vec![string(label)])).expect("test ref")
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_temp_dirs();
    static TEMP_DIR_COUNTER: AtomicCounter = AtomicCounter::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        remove_dir_all(&dir).expect("remove stale temp dir");
    }
    create_dir_all(&dir).expect("create temp dir");
    dir
}
