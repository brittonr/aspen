pub(crate) mod denials;
pub(crate) mod routing;

use molten_fabric_execution::cluster_router::ClusterActorHandler;

pub(crate) type TestResult<T> = core::result::Result<T, String>;

pub(crate) const MAX_ACTOR_ENVELOPE_BYTES: usize = 4_096;

pub(crate) fn b3(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(crate) struct ReceiptSpec<'a> {
    pub(crate) scenario: &'a str,
    pub(crate) initial_state: &'a str,
    pub(crate) planted_fault: &'a str,
    pub(crate) observed_outcome: &'a str,
    pub(crate) pass_predicate: &'a str,
    pub(crate) is_passed: bool,
}

pub(crate) fn emit_receipt(spec: &ReceiptSpec<'_>) -> TestResult<String> {
    if !spec.is_passed {
        return Err(format!("actor receipt failed predicate for {}", spec.scenario));
    }
    let val = molten_preserves_shell::record("molten-c3-actor-cluster-receipt-v1", vec![
        molten_preserves_shell::string(spec.scenario),
        molten_preserves_shell::string(spec.initial_state),
        molten_preserves_shell::string(spec.planted_fault),
        molten_preserves_shell::string(spec.observed_outcome),
        molten_preserves_shell::string(spec.pass_predicate),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&val).map_err(|e| e.to_string())?;
    if !receipt_ref.starts_with("blake3:") || receipt_ref.len() != 71 {
        return Err(format!("invalid canonical receipt ref: {receipt_ref}"));
    }
    println!("c3_actor_receipt scenario={} ref={receipt_ref} outcome={}", spec.scenario, spec.observed_outcome);
    Ok(receipt_ref)
}

#[derive(Default)]
pub(crate) struct BoundedOrdersHandler {
    pub(crate) applied: Vec<String>,
    pub(crate) corrupt_replay_on: Option<String>,
}

impl ClusterActorHandler for BoundedOrdersHandler {
    fn apply(
        &mut self,
        state: &[u8],
        command_id: &str,
        payload: &[u8],
    ) -> Result<
        molten_fabric_execution::cluster_router::ActorStepResult,
        molten_fabric_execution::cluster_router::QuarantineReason,
    > {
        if payload.len() > MAX_ACTOR_ENVELOPE_BYTES {
            return Err(molten_fabric_execution::cluster_router::QuarantineReason::BudgetExceeded {
                budget_kind: "envelope-bytes".to_owned(),
                max_allowed: MAX_ACTOR_ENVELOPE_BYTES as u64,
                observed: payload.len() as u64,
            });
        }
        let text = String::from_utf8(payload.to_vec()).map_err(|_| {
            molten_fabric_execution::cluster_router::QuarantineReason::ActorTrap {
                detail: "poison-non-utf8-envelope".to_owned(),
            }
        })?;
        if text.starts_with("POISON:") {
            return Err(molten_fabric_execution::cluster_router::QuarantineReason::ActorTrap {
                detail: format!("poison-command:{text}"),
            });
        }
        let mut lines: Vec<String> = String::from_utf8(state.to_vec())
            .map_err(|_| molten_fabric_execution::cluster_router::QuarantineReason::ActorTrap {
                detail: "corrupt-actor-state".to_owned(),
            })?
            .lines()
            .filter(|l| !l.is_empty())
            .map(ToString::to_string)
            .collect();
        if self.corrupt_replay_on.as_deref() == Some(command_id) {
            lines.push("DIVERGED".to_owned());
        } else {
            lines.push(text);
        }
        self.applied.push(command_id.to_owned());
        let new_state = lines.join("\n").into_bytes();
        let output_ref = format!("blake3:{}", blake3::hash(&new_state).to_hex());
        assert!(payload.len() <= MAX_ACTOR_ENVELOPE_BYTES);
        assert!(!self.applied.is_empty());
        Ok(molten_fabric_execution::cluster_router::ActorStepResult {
            effect_request_ref: format!("blake3:{}", blake3::hash(command_id.as_bytes()).to_hex()),
            effect_response_ref: output_ref.clone(),
            output_ref,
            new_state,
        })
    }
}

pub(crate) struct EpochSpec<'a> {
    pub(crate) membership_epoch: u64,
    pub(crate) placement_epoch: u64,
    pub(crate) fencing_token: u64,
    pub(crate) active_nodes: &'a [&'a str],
    pub(crate) unavailable_nodes: &'a [&'a str],
}

pub(crate) fn committed_epoch(spec: EpochSpec<'_>) -> molten_core::fabric_membership::CommittedEpochToken {
    molten_core::fabric_membership::CommittedEpochToken {
        schema: molten_core::fabric_membership::COMMITTED_EPOCH_TOKEN_SCHEMA.to_owned(),
        membership_epoch: spec.membership_epoch,
        placement_epoch: spec.placement_epoch,
        raft_term: 5,
        raft_log_index: spec.placement_epoch.saturating_mul(100),
        fencing_token: spec.fencing_token,
        commit_receipt_ref: b3(&format!("epoch-{}-{}", spec.membership_epoch, spec.placement_epoch)),
        active_nodes: spec.active_nodes.iter().map(|s| (*s).to_owned()).collect(),
        unavailable_nodes: spec.unavailable_nodes.iter().map(|s| (*s).to_owned()).collect(),
    }
}

pub(crate) struct PlacementSpec<'a> {
    pub(crate) uri: &'a str,
    pub(crate) owner: &'a str,
    pub(crate) epoch: u64,
    pub(crate) inc: u64,
}

pub(crate) fn committed_placement(
    spec: PlacementSpec<'_>,
) -> TestResult<molten_core::addressable_actor::CommittedEntityPlacement> {
    let PlacementSpec { uri, owner, epoch, inc } = spec;
    Ok(molten_core::addressable_actor::CommittedEntityPlacement {
        schema: molten_core::addressable_actor::ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_owned(),
        actor_uri: molten_core::addressable_actor::EntityLocator::parse(uri).map_err(|e| format!("{e:?}"))?,
        owner_node: owner.to_owned(),
        fence: molten_core::addressable_actor::EntityIncarnationFence {
            placement_epoch: epoch,
            incarnation_id: inc,
        },
        authority: molten_core::addressable_actor::EntityPlacementAuthority::CommittedRaft {
            membership_epoch: epoch,
            raft_term: 5,
            raft_log_index: epoch.saturating_mul(100),
            commit_receipt_ref: b3(&format!("place-{uri}-{owner}-{epoch}")),
        },
    })
}

pub(crate) fn setup_router(uri: &str) -> TestResult<molten_fabric_execution::cluster_router::ClusterActorRouter> {
    let mut router = molten_fabric_execution::cluster_router::ClusterActorRouter::new(20).map_err(|e| e.to_string())?;
    router
        .commit_membership_epoch(committed_epoch(EpochSpec {
            membership_epoch: 1,
            placement_epoch: 1,
            fencing_token: 10,
            active_nodes: &["node-a", "node-b", "node-c"],
            unavailable_nodes: &[],
        }))
        .map_err(|e| e.to_string())?;
    let p = committed_placement(PlacementSpec {
        uri,
        owner: "node-b",
        epoch: 1,
        inc: 1,
    })?;
    router.admit_committed_actor_placement(p, b"init=ok".to_vec(), 0).map_err(|e| e.to_string())?;
    assert!(router.committed_epoch().is_some());
    assert!(router.actor_placement(uri).is_some());
    Ok(router)
}

pub(crate) struct ActorHarness {
    pub(crate) router: molten_fabric_execution::cluster_router::ClusterActorRouter,
    pub(crate) handler: BoundedOrdersHandler,
    pub(crate) transport: molten_fabric_execution::cluster_router::RecordingForwardTransport,
}

impl ActorHarness {
    pub(crate) fn new(uri: &str) -> TestResult<Self> {
        Ok(Self {
            router: setup_router(uri)?,
            handler: BoundedOrdersHandler::default(),
            transport: molten_fabric_execution::cluster_router::RecordingForwardTransport::new(),
        })
    }

    pub(crate) fn invoke(
        &mut self,
        request: &molten_fabric_execution::cluster_router::ClusterInvocationRequest<'_>,
    ) -> Result<
        molten_fabric_execution::cluster_router::ClusterInvocationReceipt,
        molten_fabric_execution::cluster_router::ClusterRouterError,
    > {
        self.router.invoke_actor_uri(request, &mut self.handler, &mut self.transport)
    }
}
