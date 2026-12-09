//! Content-derived names: store member paths, local pending refs, and the upgrade state snapshot
//! identity. The shell parses each member path into its store locator.

use molten_preserves_core::build::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `blake3_<hex>.preserves` for a canonical ref.
pub fn filename_for_ref(value_ref: &str) -> Result<String> {
    let hex = molten_preserves_core::identity::ref_digest(value_ref).map_err(|error| {
        let nested = molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX;
        KernelError::invalid_harness(format!("unsupported ref {value_ref}: {nested}{error}, got {value_ref}"))
    })?;
    Ok(format!("blake3_{hex}.preserves"))
}

pub fn plan_member(plan_ref: &str) -> Result<String> {
    Ok(format!("plans/{}", filename_for_ref(plan_ref)?))
}

pub fn receipt_member(receipt_ref: &str) -> Result<String> {
    Ok(format!("receipts/{}", filename_for_ref(receipt_ref)?))
}

pub fn name_pointer_member(name: &str) -> Result<String> {
    let key = canonical_hash(&record("upgrade-name-pointer-key", vec![string(name)]));
    Ok(format!("names/{}", filename_for_ref(&key)?))
}

pub fn status_member(session_id: &str, task_id: &str) -> Result<String> {
    let session = canonical_hash(&record("upgrade-session-status-key", vec![string(session_id)]));
    let task = canonical_hash(&record("upgrade-task-status-key", vec![string(task_id)]));
    Ok(format!("status/{}/{}", filename_for_ref(&session)?, filename_for_ref(&task)?))
}

/// A ref local to one plan task, such as its pending receipt.
pub fn local_ref(kind: &str, plan_ref: &str, task_id: &str) -> String {
    canonical_hash(&record("upgrade-local-ref", vec![string(kind), string(plan_ref), string(task_id)]))
}

/// The identity of one store file's text inside a state snapshot.
pub fn state_file_ref(text: &str) -> String {
    canonical_hash(&record("upgrade-state-file-v1", vec![string(text)]))
}

/// The identity of the store state: its `(member path, file ref)` entries ordered by path.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn state_snapshot_ref(mut entries: Vec<(String, String)>) -> String {
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let files = entries.iter().map(|(path, content_ref)| record("file", vec![string(path), string(content_ref)]));
    canonical_hash(&record("upgrade-state-snapshot-v1", vec![sequence(files.collect())]))
}
