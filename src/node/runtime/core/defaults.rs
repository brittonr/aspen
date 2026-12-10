use super::*;

pub(super) const MAX_NODE_ADAPTERS: usize = 16;
pub(super) const MAX_NODE_SOURCE_GATE_RECEIPTS: usize = 16;
pub(super) const MAX_NODE_DIAGNOSTICS: usize = 64;

const _: () = assert!(MAX_NODE_ADAPTERS >= REQUIRED_RUNTIME_ADAPTERS.len());
const _: () = assert!(MAX_NODE_SOURCE_GATE_RECEIPTS > 0);
