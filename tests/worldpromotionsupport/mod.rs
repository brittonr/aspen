#![allow(dead_code, reason = "shared helper module serves two integration binaries")]

pub mod command;
pub mod head;
mod material;
pub mod signed;

mod helpers {
    pub use super::command::run_promote;
    pub use super::command::run_promote_output;
    pub use super::command::run_success;
    pub use super::head::seed;
    pub use super::material::publish_intent;
    pub use super::material::reference_for_adapter;
    pub use super::signed::fixtures;
}

mod domain_types {
    pub use molten::world_promotion::LocalRolloutLedger;
    pub use molten::world_promotion::WorldPromotionBookkeepingPort;
    pub use molten_core::world_head::TipBranchId;
    pub use molten_core::world_head::WorldHeadPolicyRef;
    pub use molten_node_host::node_state::DirectoryRoot;
    pub use molten_node_host::node_state::NamespaceKind;
    pub use molten_node_host::node_state::RelativePath;
}

pub use domain_types::*;
pub use helpers::*;

pub(crate) type TestResult<T = ()> = Result<T, String>;

pub(crate) fn fail(context: &str, error: impl std::fmt::Debug) -> String {
    format!("{context}: {error:?}")
}

pub(crate) fn path_str(path: &std::path::Path) -> TestResult<&str> {
    path.to_str().ok_or_else(|| format!("non-utf8 path: {}", path.display()))
}

pub(crate) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(crate) fn write(path: &std::path::Path, value: serde_json::Value) -> TestResult {
    let bytes = serde_json::to_vec(&value).map_err(|err| fail("json", err))?;
    std::fs::write(path, bytes).map_err(|err| fail("write", err))
}

pub(crate) fn read(path: &std::path::Path) -> TestResult<serde_json::Value> {
    let bytes = std::fs::read(path).map_err(|err| fail("read fixture", err))?;
    serde_json::from_slice(&bytes).map_err(|err| fail("json", err))
}
