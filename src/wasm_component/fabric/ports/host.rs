//! Bounded in-memory host port serving all seventeen `aspen:fabric@1.0.0` operations with
//! deterministic canonical packed Preserves responses.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

const MAX_STATE_KEYS: usize = 1_024;
const MAX_BLOBS: usize = 1_024;
const MAX_ASSERTIONS: usize = 1_024;
const MAX_TIMERS: usize = 1_024;

struct State {
    actor_id: String,
    logical_now_ms: u64,
    assertions: std::collections::BTreeMap<String, Vec<u8>>,
    kv_state: std::collections::BTreeMap<String, Vec<u8>>,
    blobs: std::collections::BTreeMap<String, Vec<u8>>,
    timers: std::collections::BTreeMap<String, Vec<u8>>,
    telemetry_count: u64,
}

/// Deterministic in-memory port serving all 17 `aspen:fabric@1.0.0` operations with canonical
/// packed Preserves responses.
pub struct InMemory {
    state: std::sync::Mutex<State>,
}

impl InMemory {
    pub fn new(actor_id: impl Into<String>, logical_now_ms: u64) -> Self {
        Self {
            state: std::sync::Mutex::new(State {
                actor_id: actor_id.into(),
                logical_now_ms,
                assertions: std::collections::BTreeMap::new(),
                kv_state: std::collections::BTreeMap::new(),
                blobs: std::collections::BTreeMap::new(),
                timers: std::collections::BTreeMap::new(),
                telemetry_count: 0,
            }),
        }
    }

    pub fn telemetry_count(&self) -> u64 {
        self.state.lock().map(|guard| guard.telemetry_count).unwrap_or(0)
    }

    fn handle_sync(&self, dispatch: &super::HostDispatch) -> Result<Vec<u8>, super::HostPortError> {
        let mut guard = self.state.lock().map_err(|_| super::HostPortError::ExecutionFault {
            detail: "fabric host lock poisoned".to_string(),
        })?;
        let value = execute_operation(&mut guard, dispatch)?;
        Ok(molten_preserves_core::writer::encode_canonical(&value))
    }
}

impl super::FabricHostPort for InMemory {
    fn execute(&self, dispatch: super::HostDispatch) -> super::HostFuture<'_, Result<Vec<u8>, super::HostPortError>> {
        Box::pin(async move { self.handle_sync(&dispatch) })
    }
}

fn execute_operation(
    guard: &mut State,
    dispatch: &super::HostDispatch,
) -> Result<molten_preserves_core::model::PackedValue, super::HostPortError> {
    match dispatch.operation {
        molten_wasm_policy_core::fabric::Operation::DataspaceAssert
        | molten_wasm_policy_core::fabric::Operation::DataspaceRetract
        | molten_wasm_policy_core::fabric::Operation::DataspaceQuery
        | molten_wasm_policy_core::fabric::Operation::ActorSend
        | molten_wasm_policy_core::fabric::Operation::ActorCall
        | molten_wasm_policy_core::fabric::Operation::ActorSelfId
        | molten_wasm_policy_core::fabric::Operation::TelemetryEmit => execute_messaging_and_dataspace(guard, dispatch),
        molten_wasm_policy_core::fabric::Operation::StateGet
        | molten_wasm_policy_core::fabric::Operation::StatePut
        | molten_wasm_policy_core::fabric::Operation::StateDelete
        | molten_wasm_policy_core::fabric::Operation::StateCheckpointRoot
        | molten_wasm_policy_core::fabric::Operation::BlobGet
        | molten_wasm_policy_core::fabric::Operation::BlobPut
        | molten_wasm_policy_core::fabric::Operation::BlobHas
        | molten_wasm_policy_core::fabric::Operation::TimeLogicalNow
        | molten_wasm_policy_core::fabric::Operation::TimeScheduleTimer
        | molten_wasm_policy_core::fabric::Operation::TimeCancelTimer => execute_storage_and_time(guard, dispatch),
    }
}

fn execute_messaging_and_dataspace(
    guard: &mut State,
    dispatch: &super::HostDispatch,
) -> Result<molten_preserves_core::model::PackedValue, super::HostPortError> {
    match dispatch.operation {
        molten_wasm_policy_core::fabric::Operation::DataspaceAssert => {
            insert_bounded(&mut guard.assertions, InsertSpec {
                max_entries: MAX_ASSERTIONS,
                domain: "dataspace",
                key: &dispatch.request_ref,
                payload: &dispatch.request_bytes,
                response_label: "dataspace-assert-ok",
            })
        }
        molten_wasm_policy_core::fabric::Operation::DataspaceRetract => {
            Ok(bool_record("dataspace-retract-ok", guard.assertions.remove(&dispatch.resource).is_some()))
        }
        molten_wasm_policy_core::fabric::Operation::DataspaceQuery => {
            let count = u64::try_from(guard.assertions.len()).map_err(|_| super::HostPortError::ExecutionFault {
                detail: "dataspace assertion count overflow".to_string(),
            })?;
            Ok(u64_record("dataspace-query-ok", count))
        }
        molten_wasm_policy_core::fabric::Operation::ActorSend => {
            Ok(string_record(crate::codec::FieldLabel("actor-send-ok"), &dispatch.request_ref))
        }
        molten_wasm_policy_core::fabric::Operation::ActorCall => {
            Ok(molten_preserves_core::build::record("actor-call-ok", vec![
                molten_preserves_core::build::string(&dispatch.resource),
                molten_preserves_core::build::string(&dispatch.request_ref),
            ]))
        }
        molten_wasm_policy_core::fabric::Operation::ActorSelfId => {
            Ok(string_record(crate::codec::FieldLabel("actor-self-id-ok"), &guard.actor_id))
        }
        molten_wasm_policy_core::fabric::Operation::TelemetryEmit => {
            guard.telemetry_count = guard.telemetry_count.saturating_add(1);
            Ok(u64_record("telemetry-emit-ok", guard.telemetry_count))
        }
        molten_wasm_policy_core::fabric::Operation::StateGet
        | molten_wasm_policy_core::fabric::Operation::StatePut
        | molten_wasm_policy_core::fabric::Operation::StateDelete
        | molten_wasm_policy_core::fabric::Operation::StateCheckpointRoot
        | molten_wasm_policy_core::fabric::Operation::BlobGet
        | molten_wasm_policy_core::fabric::Operation::BlobPut
        | molten_wasm_policy_core::fabric::Operation::BlobHas
        | molten_wasm_policy_core::fabric::Operation::TimeLogicalNow
        | molten_wasm_policy_core::fabric::Operation::TimeScheduleTimer
        | molten_wasm_policy_core::fabric::Operation::TimeCancelTimer => execute_storage_and_time(guard, dispatch),
    }
}

fn execute_storage_and_time(
    guard: &mut State,
    dispatch: &super::HostDispatch,
) -> Result<molten_preserves_core::model::PackedValue, super::HostPortError> {
    match dispatch.operation {
        molten_wasm_policy_core::fabric::Operation::StateGet => {
            Ok(bool_record("state-get-ok", guard.kv_state.contains_key(&dispatch.resource)))
        }
        molten_wasm_policy_core::fabric::Operation::StatePut => insert_bounded(&mut guard.kv_state, InsertSpec {
            max_entries: MAX_STATE_KEYS,
            domain: "state",
            key: &dispatch.resource,
            payload: &dispatch.request_bytes,
            response_label: "state-put-ok",
        }),
        molten_wasm_policy_core::fabric::Operation::StateDelete => {
            Ok(bool_record("state-delete-ok", guard.kv_state.remove(&dispatch.resource).is_some()))
        }
        molten_wasm_policy_core::fabric::Operation::StateCheckpointRoot => Ok(checkpoint_root_record(&guard.kv_state)),
        molten_wasm_policy_core::fabric::Operation::BlobGet => {
            Ok(bool_record("blob-get-ok", guard.blobs.contains_key(&dispatch.resource)))
        }
        molten_wasm_policy_core::fabric::Operation::BlobPut => insert_bounded(&mut guard.blobs, InsertSpec {
            max_entries: MAX_BLOBS,
            domain: "blob",
            key: &dispatch.request_ref,
            payload: &dispatch.request_bytes,
            response_label: "blob-put-ok",
        }),
        molten_wasm_policy_core::fabric::Operation::BlobHas => {
            Ok(bool_record("blob-has-ok", guard.blobs.contains_key(&dispatch.resource)))
        }
        molten_wasm_policy_core::fabric::Operation::TimeLogicalNow => {
            Ok(u64_record("time-logical-now-ok", guard.logical_now_ms))
        }
        molten_wasm_policy_core::fabric::Operation::TimeScheduleTimer => {
            insert_bounded(&mut guard.timers, InsertSpec {
                max_entries: MAX_TIMERS,
                domain: "timer",
                key: &dispatch.request_ref,
                payload: &dispatch.request_bytes,
                response_label: "time-schedule-ok",
            })
        }
        molten_wasm_policy_core::fabric::Operation::TimeCancelTimer => {
            Ok(bool_record("time-cancel-ok", guard.timers.remove(&dispatch.resource).is_some()))
        }
        molten_wasm_policy_core::fabric::Operation::DataspaceAssert
        | molten_wasm_policy_core::fabric::Operation::DataspaceRetract
        | molten_wasm_policy_core::fabric::Operation::DataspaceQuery
        | molten_wasm_policy_core::fabric::Operation::ActorSend
        | molten_wasm_policy_core::fabric::Operation::ActorCall
        | molten_wasm_policy_core::fabric::Operation::ActorSelfId
        | molten_wasm_policy_core::fabric::Operation::TelemetryEmit => execute_messaging_and_dataspace(guard, dispatch),
    }
}

struct InsertSpec<'a> {
    max_entries: usize,
    domain: &'a str,
    key: &'a str,
    payload: &'a [u8],
    response_label: &'a str,
}

fn insert_bounded(
    map: &mut std::collections::BTreeMap<String, Vec<u8>>,
    spec: InsertSpec<'_>,
) -> Result<molten_preserves_core::model::PackedValue, super::HostPortError> {
    if !map.contains_key(spec.key) && map.len() >= spec.max_entries {
        return Err(super::HostPortError::ExecutionFault {
            detail: format!("{} store capacity reached", spec.domain),
        });
    }
    map.insert(spec.key.to_string(), spec.payload.to_vec());
    Ok(string_record(crate::codec::FieldLabel(spec.response_label), spec.key))
}

fn checkpoint_root_record(
    kv_state: &std::collections::BTreeMap<String, Vec<u8>>,
) -> molten_preserves_core::model::PackedValue {
    let keys: Vec<String> = kv_state.keys().cloned().collect();
    let root_value = molten_preserves_core::build::refs_sequence(&keys);
    let root_ref =
        molten_preserves_core::identity::domain_value_ref("molten.fabric.state-root.v1", &root_value).into_string();
    string_record(crate::codec::FieldLabel("state-checkpoint-root-ok"), &root_ref)
}

fn string_record(label: crate::codec::FieldLabel<'_>, value: &str) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label.as_str(), vec![molten_preserves_core::build::string(value)])
}

fn bool_record(label: &str, is_true: bool) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::bool_value(
        molten_preserves_core::build::BooleanAtom::from(is_true),
    )])
}

fn u64_record(label: &str, value: u64) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::u64_value(value)])
}
