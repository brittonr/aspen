pub(in super::super) type IoValue = preserves::IOValue;
pub(in super::super) type Failure = crate::failures::Failure;
pub(in super::super) type Record<T> = preserves::Record<T>;
pub(in super::super) type Result<T> = crate::failures::Result<T>;
pub(in super::super) type Value<T> = preserves::Value<T>;

pub(in super::super) const NODE_ADAPTER_RECEIPT_SCHEMA: &str = crate::codec::NODE_ADAPTER_RECEIPT_SCHEMA;
pub(in super::super) const NODE_CONFIG_SCHEMA: &str = crate::codec::NODE_CONFIG_SCHEMA;
pub(in super::super) const NODE_CONTROL_RECEIPT_SCHEMA: &str = crate::codec::NODE_CONTROL_RECEIPT_SCHEMA;
pub(in super::super) const NODE_CONTROL_REQUEST_SCHEMA: &str = crate::codec::NODE_CONTROL_REQUEST_SCHEMA;
pub(in super::super) const NODE_STARTUP_RECEIPT_SCHEMA: &str = crate::codec::NODE_STARTUP_RECEIPT_SCHEMA;

pub(in super::super) fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

pub(in super::super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

pub(in super::super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

pub(in super::super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

pub(in super::super) fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::codec::value_to_iovalue(value)
}

mod inputs {
    pub use molten_service_fsm_core::bindings::ConfigValueInput;
    pub use molten_service_fsm_core::bindings::NodeAdapterBinding;
    pub use molten_service_fsm_core::bindings::REQUIRED_RUNTIME_ADAPTERS;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct NodeRuntimeStartInput {
        pub config_value: super::IoValue,
        pub identity_receipt_ref: String,
        pub index_receipt_refs: Vec<String>,
        pub source_gate_receipt_refs: Vec<String>,
        pub source_gate_receipt_values: Vec<super::IoValue>,
        pub profile_metadata_refs: Vec<String>,
        pub capability_receipt_refs: Vec<String>,
        pub resource_receipt_refs: Vec<String>,
        pub version_refs: Vec<String>,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct AdapterLifecycleReceiptInput<'a> {
        pub operation: &'a str,
        pub decision: &'a str,
        pub adapter: &'a NodeAdapterBinding,
        pub index_receipt_refs: &'a [String],
        pub resource_receipt_refs: &'a [String],
        pub diagnostics: &'a [String],
    }

    #[derive(Debug, Clone, Copy)]
    pub struct StartupReceiptValueInput<'a> {
        pub decision: &'a str,
        pub config: &'a super::NodeConfig,
        pub identity_receipt_ref: &'a str,
        pub adapter_receipts: &'a [super::NodeAdapterReceiptRef],
        pub source_gate_receipt_refs: &'a [String],
        pub source_gate_validation_refs: &'a [String],
        pub profile_metadata_refs: &'a [String],
        pub capability_receipt_refs: &'a [String],
        pub resource_receipt_refs: &'a [String],
        pub version_refs: &'a [String],
        pub diagnostics: &'a [String],
        /// The source gate is an unqualified fixture, not authenticated Octet evidence.
        pub is_unqualified_fixture_gate: bool,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct ControlRequestValueInput<'a> {
        pub operation: &'a str,
        pub target_ref: Option<&'a str>,
        pub payload_ref: Option<&'a str>,
        pub authority_refs: &'a [String],
        pub policy_refs: &'a [String],
        pub resource_refs: &'a [String],
        pub evidence_refs: &'a [String],
    }

    #[derive(Debug, Clone, Copy)]
    pub struct ControlReceiptValueInput<'a> {
        pub decision: &'a str,
        pub request: &'a super::ControlRequest,
        pub startup_receipt_ref: &'a str,
        pub authority_receipt_refs: &'a [String],
        pub resource_receipt_refs: &'a [String],
        pub subreceipt_refs: &'a [String],
        pub diagnostics: &'a [String],
    }

    #[derive(Debug, Clone, Copy)]
    pub struct ShutdownReceiptValueInput<'a> {
        pub decision: &'a str,
        pub startup_receipt_ref: &'a str,
        pub adapter_receipts: &'a [super::NodeAdapterReceiptRef],
        pub drained_job_refs: &'a [String],
        pub index_receipt_refs: &'a [String],
        pub diagnostics: &'a [String],
    }

    #[derive(Debug, Clone, Copy)]
    pub struct HealthReceiptValueInput<'a> {
        pub decision: &'a str,
        pub startup_receipt_ref: &'a str,
        pub shutdown_receipt_ref: Option<&'a str>,
        pub adapter_receipts: &'a [super::NodeAdapterReceiptRef],
        pub index_receipt_refs: &'a [String],
        pub head_refs: &'a [String],
        pub open_job_refs: &'a [String],
        pub replay_is_eligible: bool,
        pub diagnostics: &'a [String],
    }

    #[derive(Debug, Clone, Copy)]
    pub struct RestartHealthReceiptValueInput<'a> {
        pub startup_receipt: &'a super::NodeStartupReceipt,
        pub shutdown_receipt_ref: Option<&'a str>,
        pub index_receipt_refs: &'a [String],
        pub head_refs: &'a [String],
        pub open_job_refs: &'a [String],
        pub diagnostics: &'a [String],
    }
}

pub use self::inputs::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeAdapterReceiptRef {
    pub name: String,
    pub receipt_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeRuntimeStart {
    pub decision: String,
    pub config: NodeConfig,
    pub adapter_receipt_values: Vec<IoValue>,
    pub adapter_receipts: Vec<NodeAdapterReceiptRef>,
    pub startup_receipt: NodeStartupReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRequest {
    pub request_ref: String,
    pub operation: String,
    pub target_ref: Option<String>,
    pub payload_ref: Option<String>,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub request_ref: String,
    pub startup_receipt_ref: String,
    pub authority_receipt_refs: Vec<String>,
    pub resource_receipt_refs: Vec<String>,
    pub subreceipt_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub checks: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeShutdownReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub startup_receipt_ref: String,
    pub adapters: Vec<NodeAdapterReceiptRef>,
    pub drained_job_refs: Vec<String>,
    pub index_receipt_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub checks: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeHealthReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub startup_receipt_ref: String,
    pub shutdown_receipt_ref: Option<String>,
    pub adapters: Vec<NodeAdapterReceiptRef>,
    pub index_receipt_refs: Vec<String>,
    pub head_refs: Vec<String>,
    pub open_job_refs: Vec<String>,
    pub replay_status: String,
    pub diagnostics: Vec<String>,
    pub checks: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeConfig {
    pub config_ref: String,
    pub identity_ref: String,
    pub state_root_ref: String,
    pub adapters: Vec<NodeAdapterBinding>,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_profile_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeStartupReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub config_ref: String,
    pub identity_receipt_ref: String,
    pub adapters: Vec<NodeAdapterReceiptRef>,
    pub policy_refs: Vec<String>,
    pub source_gate_receipt_refs: Vec<String>,
    pub source_gate_validation_refs: Vec<String>,
    pub profile_metadata_refs: Vec<String>,
    pub capability_receipt_refs: Vec<String>,
    pub resource_receipt_refs: Vec<String>,
    pub version_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub checks: Vec<String>,
    pub value: IoValue,
}

/// A named adapter bound to its canonical profile ref, built by the service FSM kernel.
pub fn node_adapter_binding(name: &str, profile_ref: &str) -> Result<NodeAdapterBinding> {
    molten_service_fsm_core::bindings::node_adapter_binding(
        molten_service_fsm_core::bindings::NodeAdapterBindingInput { name, profile_ref },
    )
    .map_err(Failure::from_kernel)
}

/// The canonical `<node-config-v1 ...>` value the service FSM kernel builds, as an `IOValue`.
pub fn node_config_value(input: &ConfigValueInput<'_>) -> Result<IoValue> {
    let value = molten_service_fsm_core::bindings::node_config_value(input).map_err(Failure::from_kernel)?;
    crate::codec::iovalue_from_packed(&value)
}
