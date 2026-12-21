//! Lease-fenced multi-node [`ClusterActorRouter`] with deterministic `B -> C -> B`
//! failover, idempotent zero-duplicate side-effect execution, and automatic
//! [`QuarantineReplayCapsule`] emission on actor trap, budget breach, or replay divergence.

use std::collections::BTreeMap;
use std::fmt;

use preserves::IOValue;

/// Canonical schema identifier for emitted quarantine replay capsules.
pub const QUARANTINE_CAPSULE_SCHEMA_V1: &str = "aspen.actor-quarantine-replay-capsule.v1";
/// Canonical Preserves record label for emitted quarantine replay capsules.
pub const QUARANTINE_CAPSULE_RECORD_LABEL: &str = "actor-quarantine-replay-capsule-v1";

/// Operational state of a cluster node tracked by [`ClusterActorRouter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClusterNodeState {
    Healthy,
    Partitioned,
    Crashed,
    Draining,
}

impl ClusterNodeState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Partitioned => "partitioned",
            Self::Crashed => "crashed",
            Self::Draining => "draining",
        }
    }
}

/// Monotonic epoch-fenced placement lease assigning one actor to exactly one owner node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorPlacementLease {
    pub actor_id: String,
    pub owner_node: String,
    pub placement_epoch: u64,
    pub granted_tick: u64,
    pub expires_at_tick: u64,
    pub fence_digest: String,
}

impl ActorPlacementLease {
    /// Returns `true` when the lease is active at logical `tick` (`tick < expires_at_tick`).
    pub const fn is_active_at(&self, tick: u64) -> bool {
        tick < self.expires_at_tick
    }

    /// Returns `true` when the lease has expired at logical `tick` (`tick >= expires_at_tick`).
    pub const fn is_expired_at(&self, tick: u64) -> bool {
        tick >= self.expires_at_tick
    }
}

/// Committed durable log entry for an addressable actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorLogEntry {
    pub actor_id: String,
    pub seq: u64,
    pub placement_epoch: u64,
    pub owner_node: String,
    pub command_id: String,
    pub payload: Vec<u8>,
    pub after_state_bytes: Vec<u8>,
    pub after_state_ref: String,
    pub effect_ref: String,
    pub effect_response_ref: String,
    pub output_ref: String,
}

/// Parameter bundle for executing a fenced command on a cluster node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorExecutionRequest<'a> {
    pub actor_id: &'a str,
    pub node_id: &'a str,
    pub presented_epoch: u64,
    pub command_id: &'a str,
    pub payload: &'a [u8],
    pub now_tick: u64,
}

/// Durable snapshot checkpoint for an actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorSnapshot {
    pub actor_id: String,
    pub last_seq: u64,
    pub state_bytes: Vec<u8>,
    pub state_ref: String,
}

/// Structured cause of automatic actor quarantine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuarantineReason {
    ActorTrap {
        detail: String,
    },
    BudgetExceeded {
        budget_kind: String,
        observed: u64,
        limit: u64,
    },
    ReplayDivergence {
        expected_state_ref: String,
        actual_state_ref: String,
    },
}

impl QuarantineReason {
    pub const fn kind_str(&self) -> &'static str {
        match self {
            Self::ActorTrap { .. } => "actor-trap",
            Self::BudgetExceeded { .. } => "budget-exceeded",
            Self::ReplayDivergence { .. } => "replay-divergence",
        }
    }

    pub fn detail_string(&self) -> String {
        match self {
            Self::ActorTrap { detail } => detail.clone(),
            Self::BudgetExceeded {
                budget_kind,
                observed,
                limit,
            } => format!("{budget_kind}:observed={observed}:limit={limit}"),
            Self::ReplayDivergence {
                expected_state_ref,
                actual_state_ref,
            } => format!("expected={expected_state_ref}:actual={actual_state_ref}"),
        }
    }
}

/// Sealed replay capsule emitted automatically when an actor traps, breaches budget,
/// or diverges during execution/failover replay.
///
/// [`QuarantineReplayCapsule::canonical_value`] encodes the exact Preserves record
/// ingested by `molten-playback` (`first_divergence` inspection) and `molten-world-replay`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuarantineReplayCapsule {
    pub schema: String,
    pub capsule_ref: String,
    pub actor_id: String,
    pub node_id: String,
    pub placement_epoch: u64,
    pub failed_seq: u64,
    pub reason: QuarantineReason,
    pub expected_state_ref: String,
    pub actual_state_ref: String,
    pub input_ref: String,
    pub effect_request_ref: String,
    pub effect_response_ref: String,
    pub policy_decision_ref: String,
    pub action_ref: String,
    pub receipt_ref: String,
    pub output_ref: String,
    pub replayed_log_len: usize,
}

impl QuarantineReplayCapsule {
    /// Encodes the capsule as a canonical Preserves record for `molten-playback`
    /// and `molten-world-replay` ingestion.
    pub fn canonical_value(&self) -> IOValue {
        molten_preserves_shell::record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
            molten_preserves_shell::string(&self.schema),
            molten_preserves_shell::string(&self.actor_id),
            molten_preserves_shell::string(&self.node_id),
            molten_preserves_shell::u64_value(self.placement_epoch),
            molten_preserves_shell::u64_value(self.failed_seq),
            molten_preserves_shell::string(self.reason.kind_str()),
            molten_preserves_shell::string(self.reason.detail_string()),
            molten_preserves_shell::string(&self.expected_state_ref),
            molten_preserves_shell::string(&self.actual_state_ref),
            molten_preserves_shell::string(&self.input_ref),
            molten_preserves_shell::string(&self.effect_request_ref),
            molten_preserves_shell::string(&self.effect_response_ref),
            molten_preserves_shell::string(&self.policy_decision_ref),
            molten_preserves_shell::string(&self.action_ref),
            molten_preserves_shell::string(&self.receipt_ref),
            molten_preserves_shell::string(&self.output_ref),
        ])
    }
}

/// Output produced by applying one deterministic actor command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorStepResult {
    pub new_state: Vec<u8>,
    pub effect_request_ref: String,
    pub effect_response_ref: String,
    pub output_ref: String,
}

/// Deterministic actor state-transition port executed under [`ClusterActorRouter`] fencing.
pub trait ClusterActorHandler {
    fn apply(&mut self, state: &[u8], command_id: &str, payload: &[u8]) -> Result<ActorStepResult, QuarantineReason>;
}

/// Receipt returned when an actor command commits or is deduplicated cleanly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorExecutionReceipt {
    pub actor_id: String,
    pub node_id: String,
    pub placement_epoch: u64,
    pub seq: u64,
    pub command_id: String,
    pub after_state_ref: String,
    pub output_ref: String,
    pub deduplicated: bool,
}

/// Receipt emitted on a lease-fenced failover or graceful drain/failback (`B -> C` or `C -> B`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailoverReceipt {
    pub actor_id: String,
    pub previous_owner: String,
    pub previous_epoch: u64,
    pub new_owner: String,
    pub new_epoch: u64,
    pub replayed_entries: usize,
    pub verified_state_ref: String,
    pub lease: ActorPlacementLease,
}

/// Fail-closed errors returned by [`ClusterActorRouter`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClusterRouterError {
    ZeroLeaseDuration,
    UnknownNode(String),
    NodeUnavailable {
        node_id: String,
        state: ClusterNodeState,
    },
    UnknownActor(String),
    ActorAlreadyPlaced(String),
    ActorQuarantined {
        actor_id: String,
        capsule_ref: String,
    },
    StalePlacementEpoch {
        actor_id: String,
        node_id: String,
        presented_epoch: u64,
        current_epoch: u64,
    },
    NotLeaseOwner {
        actor_id: String,
        presented_node: String,
        actual_owner: String,
    },
    LeaseNotExpired {
        actor_id: String,
        current_owner: String,
        expires_at_tick: u64,
        now_tick: u64,
    },
    LeaseExpired {
        actor_id: String,
        owner_node: String,
        expires_at_tick: u64,
        now_tick: u64,
    },
    SameSourceAndTargetNode(String),
    EpochOverflow {
        actor_id: String,
    },
    SequenceOverflow {
        actor_id: String,
    },
    Quarantined(Box<QuarantineReplayCapsule>),
}

impl fmt::Display for ClusterRouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroLeaseDuration => f.write_str("lease duration must be strictly positive"),
            Self::UnknownNode(node) => write!(f, "unknown cluster node '{node}'"),
            Self::NodeUnavailable { node_id, state } => {
                write!(f, "cluster node '{node_id}' is unavailable (state={})", state.as_str())
            }
            Self::UnknownActor(actor) => write!(f, "unknown actor '{actor}'"),
            Self::ActorAlreadyPlaced(actor) => write!(f, "actor '{actor}' is already placed"),
            Self::ActorQuarantined { actor_id, capsule_ref } => {
                write!(f, "actor '{actor_id}' is quarantined (capsule={capsule_ref})")
            }
            Self::StalePlacementEpoch {
                actor_id,
                node_id,
                presented_epoch,
                current_epoch,
            } => write!(
                f,
                "stale placement epoch for actor '{actor_id}' on node '{node_id}': presented {presented_epoch}, current {current_epoch}"
            ),
            Self::NotLeaseOwner {
                actor_id,
                presented_node,
                actual_owner,
            } => write!(f, "node '{presented_node}' is not lease owner of actor '{actor_id}' (owner='{actual_owner}')"),
            Self::LeaseNotExpired {
                actor_id,
                current_owner,
                expires_at_tick,
                now_tick,
            } => write!(
                f,
                "lease for actor '{actor_id}' on '{current_owner}' has not expired (now={now_tick}, expires={expires_at_tick})"
            ),
            Self::LeaseExpired {
                actor_id,
                owner_node,
                expires_at_tick,
                now_tick,
            } => write!(
                f,
                "lease for actor '{actor_id}' on '{owner_node}' expired at tick {expires_at_tick} (now={now_tick})"
            ),
            Self::SameSourceAndTargetNode(node) => {
                write!(f, "failback source and target node must be distinct (both '{node}')")
            }
            Self::EpochOverflow { actor_id } => {
                write!(f, "placement epoch overflow for actor '{actor_id}'")
            }
            Self::SequenceOverflow { actor_id } => {
                write!(f, "sequence counter overflow for actor '{actor_id}'")
            }
            Self::Quarantined(capsule) => write!(
                f,
                "actor '{}' quarantined on '{}' at epoch {} seq {} ({})",
                capsule.actor_id,
                capsule.node_id,
                capsule.placement_epoch,
                capsule.failed_seq,
                capsule.reason.kind_str()
            ),
        }
    }
}

impl std::error::Error for ClusterRouterError {}

#[derive(Clone, Debug)]
struct NodeLocalReplica {
    last_seq: u64,
    state_bytes: Vec<u8>,
}

/// Multi-node actor placement router enforcing monotonic epoch fencing, lease-gated
/// deterministic `B -> C -> B` failover, idempotent replay, and automatic quarantine.
pub struct ClusterActorRouter {
    lease_duration_ticks: u64,
    nodes: BTreeMap<String, ClusterNodeState>,
    leases: BTreeMap<String, ActorPlacementLease>,
    initial_states: BTreeMap<String, Vec<u8>>,
    committed_logs: BTreeMap<String, Vec<ActorLogEntry>>,
    snapshots: BTreeMap<String, ActorSnapshot>,
    node_replicas: BTreeMap<(String, String), NodeLocalReplica>,
    applied_commands: BTreeMap<(String, String), ActorExecutionReceipt>,
    quarantines: BTreeMap<String, QuarantineReplayCapsule>,
}

impl ClusterActorRouter {
    /// Creates a new router with a fixed logical lease duration in ticks.
    pub fn new(lease_duration_ticks: u64) -> Result<Self, ClusterRouterError> {
        if lease_duration_ticks == 0 {
            return Err(ClusterRouterError::ZeroLeaseDuration);
        }
        Ok(Self {
            lease_duration_ticks,
            nodes: BTreeMap::new(),
            leases: BTreeMap::new(),
            initial_states: BTreeMap::new(),
            committed_logs: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            node_replicas: BTreeMap::new(),
            applied_commands: BTreeMap::new(),
            quarantines: BTreeMap::new(),
        })
    }

    /// Registers a healthy cluster node.
    pub fn register_node(&mut self, node_id: impl Into<String>) {
        self.nodes.insert(node_id.into(), ClusterNodeState::Healthy);
    }

    /// Updates a registered node's operational state (e.g. `Crashed`, `Partitioned`, `Healthy`,
    /// `Draining`).
    pub fn set_node_state(&mut self, node_id: &str, state: ClusterNodeState) -> Result<(), ClusterRouterError> {
        let Some(entry) = self.nodes.get_mut(node_id) else {
            return Err(ClusterRouterError::UnknownNode(node_id.to_string()));
        };
        *entry = state;
        if matches!(state, ClusterNodeState::Crashed) {
            self.node_replicas.retain(|(node, _), _| node != node_id);
        }
        Ok(())
    }

    /// Returns a node's current state.
    pub fn node_state(&self, node_id: &str) -> Option<ClusterNodeState> {
        self.nodes.get(node_id).copied()
    }

    /// Places a new addressable actor on `owner_node` at monotonic `placement_epoch = 1`.
    pub fn place_actor(
        &mut self,
        actor_id: impl Into<String>,
        owner_node: impl Into<String>,
        initial_state: Vec<u8>,
        now_tick: u64,
    ) -> Result<ActorPlacementLease, ClusterRouterError> {
        let actor_id = actor_id.into();
        let owner_node = owner_node.into();
        self.require_healthy_node(&owner_node)?;
        if self.leases.contains_key(&actor_id) {
            return Err(ClusterRouterError::ActorAlreadyPlaced(actor_id));
        }
        let state_ref = blake3_ref(&initial_state);
        let lease = build_lease(&actor_id, &owner_node, 1, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.clone(), lease.clone());
        self.initial_states.insert(actor_id.clone(), initial_state.clone());
        self.committed_logs.insert(actor_id.clone(), Vec::new());
        self.snapshots.insert(actor_id.clone(), ActorSnapshot {
            actor_id: actor_id.clone(),
            last_seq: 0,
            state_bytes: initial_state.clone(),
            state_ref,
        });
        self.node_replicas.insert((owner_node, actor_id), NodeLocalReplica {
            last_seq: 0,
            state_bytes: initial_state,
        });
        Ok(lease)
    }

    /// Returns the active placement lease for `actor_id`.
    pub fn lease(&self, actor_id: &str) -> Option<&ActorPlacementLease> {
        self.leases.get(actor_id)
    }

    /// Returns the committed durable log for `actor_id`.
    pub fn committed_log(&self, actor_id: &str) -> Option<&[ActorLogEntry]> {
        self.committed_logs.get(actor_id).map(Vec::as_slice)
    }

    /// Returns the current durable snapshot for `actor_id`.
    pub fn snapshot(&self, actor_id: &str) -> Option<&ActorSnapshot> {
        self.snapshots.get(actor_id)
    }

    /// Returns all emitted [`QuarantineReplayCapsule`] records indexed by `actor_id`.
    pub fn quarantines(&self) -> &BTreeMap<String, QuarantineReplayCapsule> {
        &self.quarantines
    }

    /// Renews an actor's placement lease for the current healthy owner at the exact current epoch.
    pub fn renew_lease(
        &mut self,
        actor_id: &str,
        node_id: &str,
        presented_epoch: u64,
        now_tick: u64,
    ) -> Result<ActorPlacementLease, ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        self.require_healthy_node(node_id)?;
        let current = self.require_lease(actor_id)?.clone();
        validate_epoch_and_owner(&current, node_id, presented_epoch)?;
        if current.is_expired_at(now_tick) {
            return Err(ClusterRouterError::LeaseExpired {
                actor_id: actor_id.to_string(),
                owner_node: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick,
            });
        }
        let renewed = build_lease(actor_id, node_id, current.placement_epoch, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.to_string(), renewed.clone());
        Ok(renewed)
    }

    /// Executes one command against `req.actor_id` on `req.node_id` under strict epoch + lease
    /// fencing.
    ///
    /// - Rejects stale epochs with [`ClusterRouterError::StalePlacementEpoch`].
    /// - Deduplicates already-committed `command_id`s with zero duplicate side effects.
    /// - Automatically emits a [`QuarantineReplayCapsule`] on actor trap, budget breach, or
    ///   divergence.
    pub fn execute_on_node<H: ClusterActorHandler>(
        &mut self,
        req: &ActorExecutionRequest<'_>,
        handler: &mut H,
    ) -> Result<ActorExecutionReceipt, ClusterRouterError> {
        let actor_id = req.actor_id;
        let node_id = req.node_id;
        let command_id = req.command_id;
        let payload = req.payload;
        self.ensure_not_quarantined(actor_id)?;
        let current = self.require_lease(actor_id)?.clone();
        validate_epoch_and_owner(&current, node_id, req.presented_epoch)?;
        self.require_healthy_node(node_id)?;
        if current.is_expired_at(req.now_tick) {
            return Err(ClusterRouterError::LeaseExpired {
                actor_id: actor_id.to_string(),
                owner_node: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick: req.now_tick,
            });
        }

        if let Some(existing) = self.applied_commands.get(&(actor_id.to_string(), command_id.to_string())) {
            let mut dedup = existing.clone();
            dedup.deduplicated = true;
            return Ok(dedup);
        }

        let snapshot = self
            .snapshots
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let next_seq = snapshot.last_seq.checked_add(1).ok_or_else(|| ClusterRouterError::SequenceOverflow {
            actor_id: actor_id.to_string(),
        })?;
        let input_ref = blake3_ref(payload);

        match handler.apply(&snapshot.state_bytes, command_id, payload) {
            Ok(step) => {
                let after_state_ref = blake3_ref(&step.new_state);
                let entry = ActorLogEntry {
                    actor_id: actor_id.to_string(),
                    seq: next_seq,
                    placement_epoch: current.placement_epoch,
                    owner_node: node_id.to_string(),
                    command_id: command_id.to_string(),
                    payload: payload.to_vec(),
                    after_state_bytes: step.new_state.clone(),
                    after_state_ref: after_state_ref.clone(),
                    effect_ref: step.effect_request_ref,
                    effect_response_ref: step.effect_response_ref,
                    output_ref: step.output_ref.clone(),
                };
                if let Some(log) = self.committed_logs.get_mut(actor_id) {
                    log.push(entry);
                }
                self.snapshots.insert(actor_id.to_string(), ActorSnapshot {
                    actor_id: actor_id.to_string(),
                    last_seq: next_seq,
                    state_bytes: step.new_state.clone(),
                    state_ref: after_state_ref.clone(),
                });
                self.node_replicas.insert((node_id.to_string(), actor_id.to_string()), NodeLocalReplica {
                    last_seq: next_seq,
                    state_bytes: step.new_state,
                });
                let receipt = ActorExecutionReceipt {
                    actor_id: actor_id.to_string(),
                    node_id: node_id.to_string(),
                    placement_epoch: current.placement_epoch,
                    seq: next_seq,
                    command_id: command_id.to_string(),
                    after_state_ref,
                    output_ref: step.output_ref,
                    deduplicated: false,
                };
                self.applied_commands.insert((actor_id.to_string(), command_id.to_string()), receipt.clone());
                Ok(receipt)
            }
            Err(reason) => {
                let (expected_ref, actual_ref) = match &reason {
                    QuarantineReason::ReplayDivergence {
                        expected_state_ref,
                        actual_state_ref,
                    } => (expected_state_ref.clone(), actual_state_ref.clone()),
                    _ => (
                        snapshot.state_ref.clone(),
                        domain_ref("aspen.quarantine-state.v1", &[
                            actor_id.as_bytes(),
                            command_id.as_bytes(),
                            reason.detail_string().as_bytes(),
                        ]),
                    ),
                };
                let log_len = self.committed_logs.get(actor_id).map_or(0, Vec::len);
                let capsule = build_quarantine_capsule(QuarantineCapsuleInput {
                    actor_id,
                    node_id,
                    placement_epoch: current.placement_epoch,
                    failed_seq: next_seq,
                    lease_fence_digest: &current.fence_digest,
                    command_id,
                    reason,
                    expected_state_ref: expected_ref,
                    actual_state_ref: actual_ref,
                    input_ref,
                    effect_request_ref: domain_ref("aspen.actor-effect-request.v1", &[
                        actor_id.as_bytes(),
                        command_id.as_bytes(),
                        payload,
                    ]),
                    effect_response_ref: domain_ref("aspen.actor-effect-response.v1", &[
                        node_id.as_bytes(),
                        &current.placement_epoch.to_le_bytes(),
                        &next_seq.to_le_bytes(),
                        command_id.as_bytes(),
                    ]),
                    output_ref: domain_ref("aspen.actor-output.v1", &[
                        actor_id.as_bytes(),
                        &next_seq.to_le_bytes(),
                        command_id.as_bytes(),
                    ]),
                    replayed_log_len: log_len,
                });
                self.quarantines.insert(actor_id.to_string(), capsule.clone());
                Err(ClusterRouterError::Quarantined(Box::new(capsule)))
            }
        }
    }

    /// Fails over `actor_id` to `target_node` once the previous lease has expired (or the
    /// previous owner is `Draining`), replaying the committed log/snapshot onto `target_node`
    /// and advancing `placement_epoch` monotonically.
    pub fn failover_actor<H: ClusterActorHandler>(
        &mut self,
        actor_id: &str,
        target_node: &str,
        now_tick: u64,
        replay_handler: &mut H,
    ) -> Result<FailoverReceipt, ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        self.require_healthy_node(target_node)?;
        let current = self.require_lease(actor_id)?.clone();
        let owner_is_draining = self.nodes.get(&current.owner_node) == Some(&ClusterNodeState::Draining);
        if !owner_is_draining && !current.is_expired_at(now_tick) {
            return Err(ClusterRouterError::LeaseNotExpired {
                actor_id: actor_id.to_string(),
                current_owner: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick,
            });
        }
        self.transfer_ownership(actor_id, &current, target_node, now_tick, replay_handler)
    }

    /// Performs a graceful drain and failback (`C -> B`) after `target_node` recovers and
    /// rejoins healthy, guaranteeing zero duplicate side effects and monotonic epoch fencing.
    pub fn drain_and_failback<H: ClusterActorHandler>(
        &mut self,
        actor_id: &str,
        source_node: &str,
        target_node: &str,
        now_tick: u64,
        replay_handler: &mut H,
    ) -> Result<FailoverReceipt, ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        if source_node == target_node {
            return Err(ClusterRouterError::SameSourceAndTargetNode(source_node.to_string()));
        }
        self.require_healthy_node(source_node)?;
        self.require_healthy_node(target_node)?;
        let current = self.require_lease(actor_id)?.clone();
        if current.owner_node != source_node {
            return Err(ClusterRouterError::NotLeaseOwner {
                actor_id: actor_id.to_string(),
                presented_node: source_node.to_string(),
                actual_owner: current.owner_node,
            });
        }
        self.set_node_state(source_node, ClusterNodeState::Draining)?;
        let result = self.transfer_ownership(actor_id, &current, target_node, now_tick, replay_handler);
        self.set_node_state(source_node, ClusterNodeState::Healthy)?;
        result
    }

    fn transfer_ownership<H: ClusterActorHandler>(
        &mut self,
        actor_id: &str,
        current: &ActorPlacementLease,
        target_node: &str,
        now_tick: u64,
        replay_handler: &mut H,
    ) -> Result<FailoverReceipt, ClusterRouterError> {
        let log = self
            .committed_logs
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let snapshot = self
            .snapshots
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let initial_state = self
            .initial_states
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();

        let existing_replica = self.node_replicas.get(&(target_node.to_string(), actor_id.to_string())).cloned();
        let (start_seq, mut state_bytes) = match existing_replica {
            Some(rep) if rep.last_seq <= snapshot.last_seq => (rep.last_seq, rep.state_bytes),
            _ => {
                // Replay from the actor's persisted initial_state so non-empty initial states
                // survive full failover and cold-node replay faithfully.
                if log.is_empty() {
                    (snapshot.last_seq, snapshot.state_bytes.clone())
                } else {
                    (0, initial_state)
                }
            }
        };

        let new_epoch = current.placement_epoch.checked_add(1).ok_or_else(|| ClusterRouterError::EpochOverflow {
            actor_id: actor_id.to_string(),
        })?;
        let mut replayed = 0usize;
        for entry in log.iter().filter(|e| e.seq > start_seq) {
            match replay_handler.apply(&state_bytes, &entry.command_id, &entry.payload) {
                Ok(step) => {
                    let observed_ref = blake3_ref(&step.new_state);
                    if observed_ref != entry.after_state_ref {
                        let reason = QuarantineReason::ReplayDivergence {
                            expected_state_ref: entry.after_state_ref.clone(),
                            actual_state_ref: observed_ref.clone(),
                        };
                        let capsule = build_quarantine_capsule(QuarantineCapsuleInput {
                            actor_id,
                            node_id: target_node,
                            placement_epoch: new_epoch,
                            failed_seq: entry.seq,
                            lease_fence_digest: &current.fence_digest,
                            command_id: &entry.command_id,
                            reason,
                            expected_state_ref: entry.after_state_ref.clone(),
                            actual_state_ref: observed_ref,
                            input_ref: blake3_ref(&entry.payload),
                            effect_request_ref: step.effect_request_ref,
                            effect_response_ref: step.effect_response_ref,
                            output_ref: step.output_ref,
                            replayed_log_len: replayed,
                        });
                        self.quarantines.insert(actor_id.to_string(), capsule.clone());
                        return Err(ClusterRouterError::Quarantined(Box::new(capsule)));
                    }
                    state_bytes = step.new_state;
                    replayed = replayed.saturating_add(1);
                }
                Err(reason) => {
                    let actual_ref = domain_ref("aspen.quarantine-replay-error.v1", &[
                        actor_id.as_bytes(),
                        entry.command_id.as_bytes(),
                        reason.detail_string().as_bytes(),
                    ]);
                    let capsule = build_quarantine_capsule(QuarantineCapsuleInput {
                        actor_id,
                        node_id: target_node,
                        placement_epoch: new_epoch,
                        failed_seq: entry.seq,
                        lease_fence_digest: &current.fence_digest,
                        command_id: &entry.command_id,
                        reason,
                        expected_state_ref: entry.after_state_ref.clone(),
                        actual_state_ref: actual_ref,
                        input_ref: blake3_ref(&entry.payload),
                        effect_request_ref: entry.effect_ref.clone(),
                        effect_response_ref: entry.effect_response_ref.clone(),
                        output_ref: entry.output_ref.clone(),
                        replayed_log_len: replayed,
                    });
                    self.quarantines.insert(actor_id.to_string(), capsule.clone());
                    return Err(ClusterRouterError::Quarantined(Box::new(capsule)));
                }
            }
        }

        let verified_state_ref = blake3_ref(&state_bytes);
        if verified_state_ref != snapshot.state_ref {
            let reason = QuarantineReason::ReplayDivergence {
                expected_state_ref: snapshot.state_ref.clone(),
                actual_state_ref: verified_state_ref.clone(),
            };
            let last_entry = log.last();
            let capsule = build_quarantine_capsule(QuarantineCapsuleInput {
                actor_id,
                node_id: target_node,
                placement_epoch: new_epoch,
                failed_seq: snapshot.last_seq,
                lease_fence_digest: &current.fence_digest,
                command_id: last_entry.map_or("snapshot-verification", |e| e.command_id.as_str()),
                reason,
                expected_state_ref: snapshot.state_ref.clone(),
                actual_state_ref: verified_state_ref,
                input_ref: last_entry.map_or_else(|| blake3_ref(&snapshot.state_bytes), |e| blake3_ref(&e.payload)),
                effect_request_ref: last_entry.map_or_else(
                    || {
                        domain_ref("aspen.snapshot-effect-request.v1", &[
                            actor_id.as_bytes(),
                            &snapshot.last_seq.to_le_bytes(),
                        ])
                    },
                    |e| e.effect_ref.clone(),
                ),
                effect_response_ref: last_entry.map_or_else(
                    || {
                        domain_ref("aspen.snapshot-effect-response.v1", &[
                            actor_id.as_bytes(),
                            &snapshot.last_seq.to_le_bytes(),
                        ])
                    },
                    |e| e.effect_response_ref.clone(),
                ),
                output_ref: last_entry.map_or_else(
                    || domain_ref("aspen.snapshot-output.v1", &[actor_id.as_bytes(), &snapshot.state_bytes]),
                    |e| e.output_ref.clone(),
                ),
                replayed_log_len: replayed,
            });
            self.quarantines.insert(actor_id.to_string(), capsule.clone());
            return Err(ClusterRouterError::Quarantined(Box::new(capsule)));
        }

        self.node_replicas.insert((target_node.to_string(), actor_id.to_string()), NodeLocalReplica {
            last_seq: snapshot.last_seq,
            state_bytes,
        });

        let lease = build_lease(actor_id, target_node, new_epoch, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.to_string(), lease.clone());
        Ok(FailoverReceipt {
            actor_id: actor_id.to_string(),
            previous_owner: current.owner_node.clone(),
            previous_epoch: current.placement_epoch,
            new_owner: target_node.to_string(),
            new_epoch,
            replayed_entries: replayed,
            verified_state_ref,
            lease,
        })
    }

    fn require_healthy_node(&self, node_id: &str) -> Result<(), ClusterRouterError> {
        let Some(&state) = self.nodes.get(node_id) else {
            return Err(ClusterRouterError::UnknownNode(node_id.to_string()));
        };
        if state != ClusterNodeState::Healthy {
            return Err(ClusterRouterError::NodeUnavailable {
                node_id: node_id.to_string(),
                state,
            });
        }
        Ok(())
    }

    fn require_lease(&self, actor_id: &str) -> Result<&ActorPlacementLease, ClusterRouterError> {
        self.leases.get(actor_id).ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))
    }

    fn ensure_not_quarantined(&self, actor_id: &str) -> Result<(), ClusterRouterError> {
        if let Some(capsule) = self.quarantines.get(actor_id) {
            return Err(ClusterRouterError::ActorQuarantined {
                actor_id: actor_id.to_string(),
                capsule_ref: capsule.capsule_ref.clone(),
            });
        }
        Ok(())
    }
}

fn validate_epoch_and_owner(
    current: &ActorPlacementLease,
    node_id: &str,
    presented_epoch: u64,
) -> Result<(), ClusterRouterError> {
    if presented_epoch != current.placement_epoch {
        return Err(ClusterRouterError::StalePlacementEpoch {
            actor_id: current.actor_id.clone(),
            node_id: node_id.to_string(),
            presented_epoch,
            current_epoch: current.placement_epoch,
        });
    }
    if current.owner_node != node_id {
        return Err(ClusterRouterError::NotLeaseOwner {
            actor_id: current.actor_id.clone(),
            presented_node: node_id.to_string(),
            actual_owner: current.owner_node.clone(),
        });
    }
    Ok(())
}

fn build_lease(
    actor_id: &str,
    owner_node: &str,
    placement_epoch: u64,
    granted_tick: u64,
    lease_duration_ticks: u64,
) -> ActorPlacementLease {
    let expires_at_tick = granted_tick.saturating_add(lease_duration_ticks);
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"aspen.actor-placement-lease.v1\0");
    hasher.update(actor_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(owner_node.as_bytes());
    hasher.update(&placement_epoch.to_le_bytes());
    hasher.update(&granted_tick.to_le_bytes());
    hasher.update(&expires_at_tick.to_le_bytes());
    let fence_digest = format!("blake3:{}", hasher.finalize().to_hex());
    ActorPlacementLease {
        actor_id: actor_id.to_string(),
        owner_node: owner_node.to_string(),
        placement_epoch,
        granted_tick,
        expires_at_tick,
        fence_digest,
    }
}

struct QuarantineCapsuleInput<'a> {
    actor_id: &'a str,
    node_id: &'a str,
    placement_epoch: u64,
    failed_seq: u64,
    lease_fence_digest: &'a str,
    command_id: &'a str,
    reason: QuarantineReason,
    expected_state_ref: String,
    actual_state_ref: String,
    input_ref: String,
    effect_request_ref: String,
    effect_response_ref: String,
    output_ref: String,
    replayed_log_len: usize,
}

fn build_quarantine_capsule(input: QuarantineCapsuleInput<'_>) -> QuarantineReplayCapsule {
    let policy_decision_ref = domain_ref("aspen.quarantine-policy.v1", &[
        input.actor_id.as_bytes(),
        input.node_id.as_bytes(),
        &input.placement_epoch.to_le_bytes(),
        input.reason.kind_str().as_bytes(),
    ]);
    let action_ref = domain_ref("aspen.quarantine-action.v1", &[
        input.actor_id.as_bytes(),
        &input.failed_seq.to_le_bytes(),
        input.command_id.as_bytes(),
        input.input_ref.as_bytes(),
    ]);
    let receipt_ref = domain_ref("aspen.quarantine-receipt.v1", &[
        input.lease_fence_digest.as_bytes(),
        &input.failed_seq.to_le_bytes(),
        input.effect_request_ref.as_bytes(),
        input.effect_response_ref.as_bytes(),
    ]);

    let mut capsule = QuarantineReplayCapsule {
        schema: QUARANTINE_CAPSULE_SCHEMA_V1.to_string(),
        capsule_ref: String::new(),
        actor_id: input.actor_id.to_string(),
        node_id: input.node_id.to_string(),
        placement_epoch: input.placement_epoch,
        failed_seq: input.failed_seq,
        reason: input.reason,
        expected_state_ref: input.expected_state_ref,
        actual_state_ref: input.actual_state_ref,
        input_ref: input.input_ref,
        effect_request_ref: input.effect_request_ref,
        effect_response_ref: input.effect_response_ref,
        policy_decision_ref,
        action_ref,
        receipt_ref,
        output_ref: input.output_ref,
        replayed_log_len: input.replayed_log_len,
    };
    let canonical = capsule.canonical_value();
    capsule.capsule_ref = molten_preserves_shell::canonical_hash(&canonical).unwrap_or_else(|_| {
        domain_ref("aspen.quarantine-capsule.v1", &[capsule.actor_id.as_bytes(), &capsule.failed_seq.to_le_bytes()])
    });
    capsule
}

fn domain_ref(domain: &str, parts: &[&[u8]]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.as_bytes());
    hasher.update(b"\0");
    for part in parts {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn blake3_ref(bytes: &[u8]) -> String {
    molten_preserves_shell::content_ref_from_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct AccumulatorHandler {
        side_effects: Vec<String>,
        inject_trap_on: Option<String>,
        inject_budget_on: Option<String>,
        corrupt_replay_on: Option<String>,
    }

    impl ClusterActorHandler for AccumulatorHandler {
        fn apply(
            &mut self,
            state: &[u8],
            command_id: &str,
            payload: &[u8],
        ) -> Result<ActorStepResult, QuarantineReason> {
            if self.inject_trap_on.as_deref() == Some(command_id) {
                return Err(QuarantineReason::ActorTrap {
                    detail: format!("wasm-unreachable:{command_id}"),
                });
            }
            if self.inject_budget_on.as_deref() == Some(command_id) {
                return Err(QuarantineReason::BudgetExceeded {
                    budget_kind: "fuel".into(),
                    observed: 100_001,
                    limit: 100_000,
                });
            }
            let current = if state.len() == 8 {
                let mut buf = [0u8; 8];
                buf.copy_from_slice(state);
                u64::from_le_bytes(buf)
            } else {
                0
            };
            let delta = if payload.len() == 8 {
                let mut buf = [0u8; 8];
                buf.copy_from_slice(payload);
                u64::from_le_bytes(buf)
            } else {
                1
            };
            let next = if self.corrupt_replay_on.as_deref() == Some(command_id) {
                current.saturating_add(delta).saturating_add(999)
            } else {
                current.saturating_add(delta)
            };
            self.side_effects.push(command_id.to_string());
            let new_state = next.to_le_bytes().to_vec();
            Ok(ActorStepResult {
                effect_request_ref: blake3_ref(command_id.as_bytes()),
                effect_response_ref: blake3_ref(&new_state),
                output_ref: blake3_ref(&new_state),
                new_state,
            })
        }
    }

    fn exec_req<'a>(
        actor_id: &'a str,
        node_id: &'a str,
        presented_epoch: u64,
        command_id: &'a str,
        payload: &'a [u8],
        now_tick: u64,
    ) -> ActorExecutionRequest<'a> {
        ActorExecutionRequest {
            actor_id,
            node_id,
            presented_epoch,
            command_id,
            payload,
            now_tick,
        }
    }

    #[test]
    fn lease_fenced_b_to_c_to_b_failover_preserves_nonzero_initial_state_and_has_zero_duplicates() {
        let mut router = ClusterActorRouter::new(10).unwrap();
        router.register_node("node-a");
        router.register_node("node-b");
        router.register_node("node-c");

        // Place actor with non-zero initial state (42) to prove failover replay preserves initial_state!
        let lease_b1 = router.place_actor("actor-ledger", "node-b", 42u64.to_le_bytes().to_vec(), 0).unwrap();
        assert_eq!(lease_b1.placement_epoch, 1);

        let mut handler = AccumulatorHandler::default();
        let p5 = 5u64.to_le_bytes();
        let r1 = router
            .execute_on_node(&exec_req("actor-ledger", "node-b", 1, "cmd-1", &p5, 1), &mut handler)
            .unwrap();
        assert_eq!(r1.seq, 1);
        assert!(!r1.deduplicated);

        // Retrying cmd-1 on Node B is deduplicated with zero duplicate side effects.
        let r1_dup = router
            .execute_on_node(&exec_req("actor-ledger", "node-b", 1, "cmd-1", &p5, 2), &mut handler)
            .unwrap();
        assert!(r1_dup.deduplicated);
        assert_eq!(handler.side_effects, vec!["cmd-1"]);

        // Node B crashes at tick 3. Failover before lease expiry (tick 9) is denied!
        router.set_node_state("node-b", ClusterNodeState::Crashed).unwrap();
        let mut replay_handler = AccumulatorHandler::default();
        let too_early = router.failover_actor("actor-ledger", "node-c", 9, &mut replay_handler);
        assert!(matches!(too_early, Err(ClusterRouterError::LeaseNotExpired { .. })));

        // At tick 10 lease expires; Node C replays from initial_state (42) + cmd-1 (+5 => 47) at epoch 2.
        let failover_c = router.failover_actor("actor-ledger", "node-c", 10, &mut replay_handler).unwrap();
        assert_eq!(failover_c.previous_owner, "node-b");
        assert_eq!(failover_c.new_owner, "node-c");
        assert_eq!(failover_c.new_epoch, 2);
        assert_eq!(failover_c.replayed_entries, 1);

        // Node C commits cmd-2 (+7 => 54).
        let p7 = 7u64.to_le_bytes();
        let r2 = router
            .execute_on_node(&exec_req("actor-ledger", "node-c", 2, "cmd-2", &p7, 11), &mut handler)
            .unwrap();
        assert_eq!(r2.seq, 2);

        // drain_and_failback rejects same source/target and unhealthy source.
        assert!(matches!(
            router.drain_and_failback("actor-ledger", "node-c", "node-c", 12, &mut replay_handler),
            Err(ClusterRouterError::SameSourceAndTargetNode(_))
        ));

        // Node B recovers and tries stale epoch 1 -> rejected with StalePlacementEpoch!
        router.set_node_state("node-b", ClusterNodeState::Healthy).unwrap();
        let p1 = 1u64.to_le_bytes();
        let stale = router.execute_on_node(&exec_req("actor-ledger", "node-b", 1, "cmd-stale", &p1, 12), &mut handler);
        assert!(matches!(
            stale,
            Err(ClusterRouterError::StalePlacementEpoch {
                presented_epoch: 1,
                current_epoch: 2,
                ..
            })
        ));

        // Unhealthy source node in drain_and_failback is rejected fail-closed.
        router.set_node_state("node-c", ClusterNodeState::Partitioned).unwrap();
        assert!(matches!(
            router.drain_and_failback("actor-ledger", "node-c", "node-b", 13, &mut replay_handler),
            Err(ClusterRouterError::NodeUnavailable { .. })
        ));
        router.set_node_state("node-c", ClusterNodeState::Healthy).unwrap();

        // Graceful drain & failback C -> B at tick 13 (epoch 3), replaying from initial_state (42).
        let mut failback_replay = AccumulatorHandler::default();
        let failback_b =
            router.drain_and_failback("actor-ledger", "node-c", "node-b", 13, &mut failback_replay).unwrap();
        assert_eq!(failback_b.new_owner, "node-b");
        assert_eq!(failback_b.new_epoch, 3);
        assert_eq!(failback_b.replayed_entries, 2);

        // Node C stale epoch 2 is now fenced out too!
        let p3 = 3u64.to_le_bytes();
        let stale_c = router.execute_on_node(&exec_req("actor-ledger", "node-c", 2, "cmd-3", &p3, 14), &mut handler);
        assert!(matches!(
            stale_c,
            Err(ClusterRouterError::StalePlacementEpoch {
                presented_epoch: 2,
                current_epoch: 3,
                ..
            })
        ));

        // Retrying cmd-2 on Node B after failback is deduplicated; cmd-3 (+8 => 62) commits cleanly!
        let r2_dup = router
            .execute_on_node(&exec_req("actor-ledger", "node-b", 3, "cmd-2", &p7, 14), &mut handler)
            .unwrap();
        assert!(r2_dup.deduplicated);
        let p8 = 8u64.to_le_bytes();
        let r3 = router
            .execute_on_node(&exec_req("actor-ledger", "node-b", 3, "cmd-3", &p8, 15), &mut handler)
            .unwrap();
        assert_eq!(r3.seq, 3);
        assert_eq!(handler.side_effects, vec!["cmd-1", "cmd-2", "cmd-3"]);
        let snap = router.snapshot("actor-ledger").unwrap();
        assert_eq!(snap.state_bytes, 62u64.to_le_bytes());
    }

    #[test]
    fn trap_budget_exceeded_and_replay_divergence_emit_quarantine_replay_capsules_with_real_refs() {
        let mut router = ClusterActorRouter::new(10).unwrap();
        router.register_node("node-b");
        router.register_node("node-c");
        let p1 = 1u64.to_le_bytes();
        let p4 = 4u64.to_le_bytes();

        // 1. Actor trap -> automatic quarantine capsule with real execution-derived BLAKE3 refs.
        router.place_actor("actor-trap", "node-b", 0u64.to_le_bytes().to_vec(), 0).unwrap();
        let mut trap_h = AccumulatorHandler {
            inject_trap_on: Some("bad-cmd".into()),
            ..Default::default()
        };
        let err = router
            .execute_on_node(&exec_req("actor-trap", "node-b", 1, "bad-cmd", &p1, 1), &mut trap_h)
            .unwrap_err();
        let ClusterRouterError::Quarantined(capsule) = err else {
            panic!("expected quarantine capsule, got {err:?}");
        };
        assert_eq!(capsule.schema, QUARANTINE_CAPSULE_SCHEMA_V1);
        assert_eq!(capsule.reason.kind_str(), "actor-trap");
        assert!(capsule.capsule_ref.starts_with("blake3:"));
        assert_ne!(capsule.effect_request_ref, blake3_ref(b"quarantine:effect-request"));
        assert_ne!(capsule.effect_response_ref, blake3_ref(b"quarantine:effect-response"));
        assert_ne!(capsule.action_ref, blake3_ref(b"quarantine:action"));
        assert_ne!(capsule.receipt_ref, blake3_ref(b"quarantine:receipt"));
        // Subsequent execution on quarantined actor is blocked fail-closed.
        let blocked = router.execute_on_node(&exec_req("actor-trap", "node-b", 1, "ok-cmd", &p1, 2), &mut trap_h);
        assert!(matches!(blocked, Err(ClusterRouterError::ActorQuarantined { .. })));

        // 2. Budget exceeded -> automatic quarantine capsule.
        router.place_actor("actor-budget", "node-b", 0u64.to_le_bytes().to_vec(), 0).unwrap();
        let mut budget_h = AccumulatorHandler {
            inject_budget_on: Some("heavy-cmd".into()),
            ..Default::default()
        };
        let err = router
            .execute_on_node(&exec_req("actor-budget", "node-b", 1, "heavy-cmd", &p1, 1), &mut budget_h)
            .unwrap_err();
        assert!(matches!(
            err,
            ClusterRouterError::Quarantined(c) if c.reason.kind_str() == "budget-exceeded"
        ));

        // 3. Replay divergence on failover -> automatic quarantine capsule carries actual step refs!
        router.place_actor("actor-div", "node-b", 10u64.to_le_bytes().to_vec(), 0).unwrap();
        let mut good_h = AccumulatorHandler::default();
        router.execute_on_node(&exec_req("actor-div", "node-b", 1, "cmd-1", &p4, 1), &mut good_h).unwrap();
        router.set_node_state("node-b", ClusterNodeState::Crashed).unwrap();
        let mut buggy_replay = AccumulatorHandler {
            corrupt_replay_on: Some("cmd-1".into()),
            ..Default::default()
        };
        let div_err = router.failover_actor("actor-div", "node-c", 10, &mut buggy_replay).unwrap_err();
        let ClusterRouterError::Quarantined(div_cap) = div_err else {
            panic!("expected divergence quarantine capsule, got {div_err:?}");
        };
        assert_eq!(div_cap.reason.kind_str(), "replay-divergence");
        assert_ne!(div_cap.expected_state_ref, div_cap.actual_state_ref);
        assert_eq!(div_cap.effect_request_ref, blake3_ref(b"cmd-1"));
        assert_eq!(div_cap.input_ref, blake3_ref(&p4));
    }
}
