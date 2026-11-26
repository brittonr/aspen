//! Protocol-session tests through the shell surface, with Trellis's verified projection bound.

mod branches;
mod kinds;
mod lifecycle;
mod parity;
mod typed;

use super::*;

type TestCase = hegel::TestCase;
type Value = molten_preserves_core::model::PackedValue;
type Result<T> = crate::error::Result<T>;
type ListInput = crate::catalog::ListInput;
type VisibilityInput = crate::catalog::VisibilityInput;
type OperationReceiptValueInput<'a> = molten_protocol_session_core::conversation::OperationReceiptValueInput<'a>;

const PROTOCOL_TRANSITION_SEND_MISMATCH: &str =
    molten_protocol_session_core::conversation::PROTOCOL_TRANSITION_SEND_MISMATCH;
const PROTOCOL_TRANSITION_NEXT_BINDING: &str =
    molten_protocol_session_core::conversation::PROTOCOL_TRANSITION_NEXT_BINDING;
const FACADE_NON_CLAIM_CHORUS: &str = molten_protocol_session_core::conversation::FACADE_NON_CLAIM_CHORUS;
const FACADE_NON_CLAIM_JSON: &str = molten_protocol_session_core::conversation::FACADE_NON_CLAIM_JSON;

fn record(label: &str, fields: Vec<Value>) -> Value {
    molten_preserves_core::build::record(label, fields)
}

fn string(value: &str) -> Value {
    molten_preserves_core::build::string(value)
}

/// The shell `IOValue` of a kernel value, for ledger, catalog, and text helpers.
fn io(value: &Value) -> preserves::IOValue {
    crate::preserves_rail::iovalue_from_packed(value).expect("iovalue of packed value")
}

fn to_text(value: &Value) -> Result<String> {
    crate::preserves_rail::to_text(&io(value))
}

fn test_ref(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&record("protocol-test-ref", vec![string(label)]))
}

fn auth() -> Vec<String> {
    vec![test_ref("authority")]
}

fn resources() -> Vec<String> {
    vec![test_ref("resource")]
}

fn operation_receipt_value(input: &OperationReceiptValueInput<'_>) -> Result<Value> {
    molten_protocol_session_core::conversation::operation_receipt_value(input)
        .map_err(crate::error::Failure::from_kernel)
}

fn gate_input(lifecycle: &RequestResponseLifecycle) -> ProtocolSessionGateInput {
    let operations = &lifecycle.operations;
    ProtocolSessionGateInput {
        install_receipt: lifecycle.install.value.clone(),
        initial_states: lifecycle.initial_states.iter().map(|state| state.value.clone()).collect(),
        operation_receipts: operations.iter().map(|operation| operation.receipt.value.clone()).collect(),
        messages: operations
            .iter()
            .filter_map(|operation| operation.message.as_ref().map(|message| message.value.clone()))
            .collect(),
        next_states: operations
            .iter()
            .filter_map(|operation| operation.next_state.as_ref().map(|state| state.value.clone()))
            .collect(),
    }
}

fn temp_dir(label: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_molten_temp_dirs();
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("molten-protocol-{label}-{}-{id}", std::process::id()));
    if path.exists() {
        std::fs::remove_dir_all(&path).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&path).expect("create temp dir");
    path
}
