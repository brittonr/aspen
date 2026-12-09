use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod compaction;
mod lifecycle;
mod writes;

const PROFILE_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const VALUE_SCHEMA_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const VALUE_REF: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const OTHER_VALUE_REF: &str = "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const SNAPSHOT_REF: &str = "blake3:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const ORDERED_REF: &str = "blake3:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const AUTHORITY_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const OPERATION_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const GENERATION: u64 = 1;
const STALE_GENERATION: u64 = 2;
const PROFILE_LIMIT: u64 = 16;
const OPERATION_BYTE_LIMIT: u64 = 128;
const NAMESPACE_BYTE_LIMIT: u64 = 1_024;
const FIRST_SEQUENCE: u64 = 0;
const SECOND_SEQUENCE: u64 = 1;
const EXPIRY_TICK: u64 = 8;
const EXPECTED_ORDERED_ENTRY_COUNT: usize = 2;

fn profile(kind: DurableAdapterKind) -> DurableStateProfile {
    DurableStateProfile {
        schema: DURABLE_STATE_PROFILE_SCHEMA.to_string(),
        profile_id: kind.as_str().to_string(),
        profile_ref: PROFILE_REF.to_string(),
        adapter_kind: kind,
        supported_levels: vec![
            DurabilityLevel::Buffered,
            DurabilityLevel::ProcessLoss,
            DurabilityLevel::MachineLoss,
        ],
        max_namespaces: PROFILE_LIMIT,
        max_log_records: PROFILE_LIMIT,
        max_ordered_entries: PROFILE_LIMIT,
        max_operation_bytes: OPERATION_BYTE_LIMIT,
        max_namespace_bytes: NAMESPACE_BYTE_LIMIT,
        max_batch_operations: PROFILE_LIMIT,
        max_snapshots: PROFILE_LIMIT,
        max_effect_transactions: PROFILE_LIMIT,
        non_claims: REQUIRED_DURABILITY_NON_CLAIMS.to_vec(),
    }
}

pub(crate) fn descriptor() -> DurableNamespaceDescriptor {
    DurableNamespaceDescriptor {
        schema: DURABLE_STATE_NAMESPACE_SCHEMA.to_string(),
        profile_ref: PROFILE_REF.to_string(),
        adapter_id: "adapter-a".to_string(),
        namespace_id: "namespace-a".to_string(),
        generation: GENERATION,
        value_schema_ref: VALUE_SCHEMA_REF.to_string(),
        atomicity_domain: AtomicityDomain {
            domain_id: "domain-a".to_string(),
            adapter_id: "adapter-a".to_string(),
            namespace_id: "namespace-a".to_string(),
            generation: GENERATION,
            object_classes: vec![
                DurableObjectClass::LogRecord,
                DurableObjectClass::OrderedValue,
                DurableObjectClass::Snapshot,
                DurableObjectClass::Checkpoint,
                DurableObjectClass::EffectTransaction,
            ],
            max_operations: PROFILE_LIMIT,
            max_bytes: OPERATION_BYTE_LIMIT,
            supported_levels: vec![
                DurabilityLevel::Buffered,
                DurabilityLevel::ProcessLoss,
                DurabilityLevel::MachineLoss,
            ],
        },
        retention_authority_ref: Some(AUTHORITY_REF.to_string()),
        quota_bytes: NAMESPACE_BYTE_LIMIT,
    }
}

fn state() -> DurableState {
    DurableState::empty(descriptor())
}

fn append_request(sequence: u64, durability: DurabilityLevel, value_ref: &str) -> AppendRequest {
    AppendRequest {
        adapter_id: "adapter-a".to_string(),
        namespace_id: "namespace-a".to_string(),
        generation: GENERATION,
        expected_sequence: sequence,
        value: format!("record-{sequence}").into_bytes(),
        value_ref: value_ref.to_string(),
        durability,
    }
}
