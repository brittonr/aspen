//! Status facts of committed state, the engine-currentness wrapper, and the admission gate every
//! request passes before a transition is evaluated.

use molten_preserves_core::bounded::PushLimited;
use molten_preserves_core::bounded::VecSink;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const COORDINATION_NAMESPACE_PREFIX: &str = "coordination";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceKey<'a> {
    pub service: &'a str,
    pub key: &'a str,
}

/// The current status of one key of one primitive.
pub fn status_fact_for(
    state: &crate::committed::ControlState,
    manifest: &crate::charter::ControlServiceManifest,
    target: ServiceKey<'_>,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    match target.service {
        crate::vocab::SERVICE_LOCK => Ok(state.locks.get(target.key).map_or_else(
            || {
                molten_preserves_core::build::record("lock-free", vec![molten_preserves_core::build::string(
                    target.key,
                )])
            },
            |lock| {
                let token_ref = molten_preserves_core::build::string(&lock.token_ref);
                molten_preserves_core::build::record("lock-held", vec![
                    molten_preserves_core::build::string(target.key),
                    molten_preserves_core::build::string(&lock.owner),
                    molten_preserves_core::build::u64_value(lock.token),
                    token_ref,
                    molten_preserves_core::build::u64_value(lock.lease_expires_at),
                ])
            },
        )),
        crate::vocab::SERVICE_QUEUE => {
            let depth = state.queues.get(target.key).map_or(Ok(0), |values| {
                crate::mechanics::len_u64(values.len(), "coordination vector length overflow")
            })?;
            Ok(molten_preserves_core::build::record("queue-depth", vec![
                molten_preserves_core::build::string(target.key),
                molten_preserves_core::build::u64_value(depth),
            ]))
        }
        crate::vocab::SERVICE_SEMAPHORE => {
            let used = state
                .semaphores
                .get(target.key)
                .map_or(Ok(0), |values| crate::mechanics::len_u64(values.len(), "coordination set length overflow"))?;
            let available = manifest.max_semaphore_holders.saturating_sub(used);
            Ok(molten_preserves_core::build::record("semaphore-available", vec![
                molten_preserves_core::build::string(target.key),
                molten_preserves_core::build::u64_value(available),
            ]))
        }
        crate::vocab::SERVICE_RATE_LIMIT => {
            let used = state.rates.get(target.key).copied().unwrap_or(0);
            Ok(molten_preserves_core::build::record("rate-limit", vec![
                molten_preserves_core::build::string(target.key),
                molten_preserves_core::build::u64_value(used),
                molten_preserves_core::build::u64_value(manifest.max_rate_acquisitions),
            ]))
        }
        other => membership_status_fact(state, manifest, ServiceKey {
            service: other,
            key: target.key,
        }),
    }
}

fn membership_status_fact(
    state: &crate::committed::ControlState,
    manifest: &crate::charter::ControlServiceManifest,
    target: ServiceKey<'_>,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    match target.service {
        crate::vocab::SERVICE_ELECTION => Ok(state.elections.get(target.key).map_or_else(
            || {
                molten_preserves_core::build::record("no-leader", vec![molten_preserves_core::build::string(
                    target.key,
                )])
            },
            |election| {
                let token_ref = molten_preserves_core::build::string(&election.token_ref);
                let expires = molten_preserves_core::build::u64_value(election.lease_expires_at);
                molten_preserves_core::build::record("leader", vec![
                    molten_preserves_core::build::string(target.key),
                    molten_preserves_core::build::string(&election.leader),
                    molten_preserves_core::build::u64_value(election.token),
                    token_ref,
                    expires,
                ])
            },
        )),
        crate::vocab::SERVICE_BARRIER => Ok(state.barriers.get(target.key).map_or_else(
            || {
                molten_preserves_core::build::record("barrier", vec![
                    molten_preserves_core::build::string(target.key),
                    molten_preserves_core::build::string("waiting"),
                    molten_preserves_core::build::u64_value(manifest.barrier_parties),
                ])
            },
            |barrier| {
                let status =
                    molten_preserves_core::build::string(crate::capture::barrier_status(if barrier.is_released {
                        crate::capture::BarrierReleaseState::Released
                    } else {
                        crate::capture::BarrierReleaseState::Waiting
                    }));
                molten_preserves_core::build::record("barrier", vec![
                    molten_preserves_core::build::string(target.key),
                    status,
                    molten_preserves_core::build::u64_value(barrier.required),
                ])
            },
        )),
        crate::vocab::SERVICE_REGISTRY => Ok(state.registry.get(target.key).map_or_else(
            || {
                molten_preserves_core::build::record("service-unregistered", vec![
                    molten_preserves_core::build::string(target.key),
                ])
            },
            |entry| {
                molten_preserves_core::build::record("service-registered", vec![
                    molten_preserves_core::build::string(target.key),
                    molten_preserves_core::build::string(&entry.endpoint_ref),
                    molten_preserves_core::build::string(&entry.evidence_ref),
                ])
            },
        )),
        _ => Err(crate::denial::ControlError::Denied("unsupported coordination status service")),
    }
}

/// The control-registry namespace of one primitive service.
pub fn control_namespace(service: &str) -> String {
    format!("{COORDINATION_NAMESPACE_PREFIX}:{service}")
}

/// The engine epoch the in-process control registry runs.
pub const fn active_engine_epoch() -> u64 {
    crate::roster::INITIAL_CONSENSUS_ENGINE_EPOCH
}

// r[impl molten.coordination.engine_agnostic_evidence]
pub(crate) fn active_engine_epoch_gate(
    raft: &crate::roster::ControlRegistryRuntime,
    operation: &str,
) -> crate::denial::Result<crate::roster::ConsensusEngineEpochGateReceipt> {
    Ok(crate::roster::consensus_engine_epoch_gate(&crate::roster::ConsensusEngineEpochGateInput {
        operation: operation.to_owned(),
        active_profile: raft.manifest.algorithm_profile.clone(),
        active_engine_epoch: active_engine_epoch(),
        presented_profile: raft.manifest.algorithm_profile.clone(),
        presented_engine_epoch: active_engine_epoch(),
        activation_receipt_ref: Some(raft.manifest.manifest_ref.clone()),
    })?)
}

/// A status fact wrapped with the engine profile, version, epoch, and currentness it was observed
/// under.
pub fn engine_status_fact(
    manifest: &crate::roster::RaftGroupManifest,
    engine_epoch: u64,
    fact: &molten_preserves_core::model::PackedValue,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("engine-currentness", vec![
        molten_preserves_core::build::record("profile", vec![molten_preserves_core::build::string(
            &manifest.algorithm_profile,
        )]),
        molten_preserves_core::build::record("version", vec![molten_preserves_core::build::string(
            &manifest.admitted_profile_version,
        )]),
        molten_preserves_core::build::record("engine-epoch", vec![molten_preserves_core::build::u64_value(
            engine_epoch,
        )]),
        molten_preserves_core::build::record("currentness", vec![molten_preserves_core::build::string(
            &manifest.manifest_ref,
        )]),
        molten_preserves_core::build::record("fact", vec![fact.clone()]),
    ])
}

// r[impl molten.coordination.local_stale_boundaries]
/// Admission diagnostics: undeclared service, missing evidence, missing operation id, a local-stale
/// or linearizable mode the in-process runtime cannot honour, and the active engine epoch gate.
pub(crate) fn collect_admission_diagnostics(
    manifest: &crate::charter::ControlServiceManifest,
    raft: &crate::roster::ControlRegistryRuntime,
    request: &crate::petition::ControlRequest,
    diagnostics: &mut impl VecSink<String>,
) -> crate::denial::Result<()> {
    let mut sink = molten_preserves_core::bounded::DiagnosticSink::new(
        diagnostics,
        crate::vocab::MAX_COORDINATION_DIAGNOSTICS,
        "coordination diagnostics",
    );
    if manifest.services.iter().all(|service| service != &request.service) {
        sink.push(format!("coordination service {} not declared in manifest", request.service))?;
    }
    let evidence = [
        (request.authority_refs.is_empty(), "coordination request missing authority evidence"),
        (request.policy_refs.is_empty(), "coordination request missing policy evidence"),
        (request.resource_refs.is_empty(), "coordination request missing resource evidence"),
    ];
    for (is_missing, diagnostic) in evidence {
        if is_missing {
            sink.push(diagnostic)?;
        }
    }
    let is_mutation = request.operation != crate::vocab::OP_READ;
    if is_mutation && request.operation_id_ref.is_empty() {
        sink.push("coordination mutating request missing operation id")?;
    }
    if is_mutation && request.read_consistency_mode == crate::vocab::READ_CONSISTENCY_LOCAL_STALE {
        sink.push("local-stale coordination read cannot authorize protected action")?;
    }
    // r[impl molten.coordination.read_consistency_modes]
    if request.read_consistency_mode == crate::vocab::READ_CONSISTENCY_LINEARIZABLE {
        sink.push(format!(
            "linearizable coordination consistency unsupported by the in-process coordination runtime: {}",
            crate::roster::IN_PROCESS_REGISTRY_LINEARIZABLE_UNSUPPORTED
        ))?;
    }
    let engine_gate = active_engine_epoch_gate(raft, &request.operation)?;
    if engine_gate.decision != "pass" {
        engine_gate.diagnostics.into_iter().try_for_each(|diagnostic| sink.push(diagnostic))?;
    }
    debug_assert!(!request.service.is_empty());
    debug_assert!(!request.operation.is_empty());
    Ok(())
}

/// The canonical refs of a transition's output facts.
pub(crate) fn transition_output_refs(
    values: &[molten_preserves_core::model::PackedValue],
) -> crate::denial::Result<Vec<String>> {
    let mut refs = Vec::new();
    for value in values {
        refs.push_limited(
            crate::values::canonical_hash(value),
            crate::vocab::MAX_COORDINATION_REFS,
            "coordination transition output refs",
        )?;
    }
    Ok(refs)
}
