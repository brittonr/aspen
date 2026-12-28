//! Multi-Raft host multiplexing independent static (`live-raft-static-v1`,
//! `live-raft-static-5-v1`) and dynamic (`live-raft-dynamic-v1`) Raft groups over
//! group-scoped Redb namespaces with strict cross-group and cross-profile isolation.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

use std::collections::BTreeMap;

use molten_raft_core::model::ReadMode;
use molten_raft_core::model::ReplicaEvent;
use molten_raft_core::model::ReplicaState;
use molten_raft_core::multiraft::MultiRaftError;
use molten_raft_core::multiraft::MultiRaftGroupId;
use molten_raft_core::multiraft::MultiRaftGroupSummary;
use molten_raft_core::multiraft::MultiRaftRouter;
use molten_raft_core::reconfig::CommittedRemovalProof;
use molten_raft_core::reconfig::ConfigChange;

use super::learner::LearnerCatchUpReceipt;
use super::learner::LearnerSnapshotBundle;
use super::learner::build_learner_install_event;
use super::learner::ensure_learner_caught_up_for_promotion;
use super::learner::extract_learner_snapshot_bundle;
use super::persist::GroupStorageContext;
use super::persist::apply_loaded_group_state;
use super::persist::collect_outbound_frames;
use super::persist::persist_step_effects;
use super::registration::build_initial_group_state;
use super::registration::derive_next_config_ref;
use super::registration::validate_scoped_frame_ingress;
use super::types::MultiRaftGroupConfig;
use super::types::MultiRaftReconfigReceipt;
use super::types::MultiRaftRuntimeError;
use super::types::MultiRaftStepReport;
use super::types::ReconfigAuthorization;
use super::types::ScopedWireFrame;
use crate::identity::MoltenRaftIdentity;
use crate::identity::content_ref_bytes;
use crate::identity::labeled_ref;
use crate::store::MultiRaftRedbStore;

/// Multi-Raft host multiplexing isolated Raft groups by `(group_id, profile_id, generation)`
/// over one shared [`MultiRaftRedbStore`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]
pub struct MultiRaftNodeHost {
    identity: MoltenRaftIdentity,
    router: MultiRaftRouter,
    store: MultiRaftRedbStore,
    groups: BTreeMap<MultiRaftGroupId, GroupStorageContext>,
}

impl std::fmt::Debug for MultiRaftNodeHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MultiRaftNodeHost").field("group_count", &self.router.group_count()).finish()
    }
}

impl MultiRaftNodeHost {
    #[must_use]
    pub fn new(store: MultiRaftRedbStore) -> Self {
        Self {
            identity: MoltenRaftIdentity,
            router: MultiRaftRouter::new(),
            store,
            groups: BTreeMap::new(),
        }
    }

    pub fn in_memory() -> Result<Self, MultiRaftRuntimeError> {
        Ok(Self::new(MultiRaftRedbStore::in_memory()?))
    }

    /// Register a static (`live-raft-static-v1` / `live-raft-static-5-v1`) or dynamic
    /// (`live-raft-dynamic-v1`) consensus group, recovering any persisted Redb state for its
    /// `(group_id, profile_id, generation)` namespace.
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    // r[impl molten.consensus.live_raft_static_voter_counts]
    pub fn register_group(
        &mut self,
        cfg: MultiRaftGroupConfig,
    ) -> Result<MultiRaftGroupSummary, MultiRaftRuntimeError> {
        let command_schema_ref = labeled_ref("molten-raft-command-schema", &cfg.command_schema);
        let (base_replica, initial_config) = build_initial_group_state(&cfg, &self.identity)?;
        let ns_store = self.store.open_group(cfg.routing_key)?;
        let loaded = ns_store.load_group_state()?;
        let recovered = apply_loaded_group_state(
            base_replica,
            loaded,
            initial_config.as_ref(),
            cfg.min_safe_voters,
            &self.identity,
        )?;

        let group_id = cfg.routing_key.group_id;
        self.router.register_scoped_group(cfg.routing_key, recovered.replica, None)?;
        self.groups.insert(group_id, GroupStorageContext {
            store: ns_store,
            payloads: recovered.payloads,
            snapshot_bytes: recovered.snapshot_bytes,
            command_schema_ref,
        });
        self.summary(group_id)
    }

    pub fn summary(&self, group_id: MultiRaftGroupId) -> Result<MultiRaftGroupSummary, MultiRaftRuntimeError> {
        self.router.summaries().remove(&group_id).ok_or(unknown_group(group_id))
    }

    #[must_use]
    pub fn summaries(&self) -> BTreeMap<MultiRaftGroupId, MultiRaftGroupSummary> {
        self.router.summaries()
    }

    #[must_use]
    pub fn group_state(&self, group_id: MultiRaftGroupId) -> Option<&ReplicaState> {
        self.router.group_state(group_id)
    }

    #[must_use]
    pub fn group_table_namespace(&self, group_id: MultiRaftGroupId) -> Option<String> {
        self.groups.get(&group_id).map(|ctx| ctx.store.table_namespace())
    }

    /// Extract a verifiable [`LearnerSnapshotBundle`] from this host's persisted snapshot on
    /// `group_id`.
    pub fn export_learner_snapshot_bundle(
        &self,
        group_id: MultiRaftGroupId,
    ) -> Result<LearnerSnapshotBundle, MultiRaftRuntimeError> {
        let state = self.router.group_state(group_id).ok_or(unknown_group(group_id))?;
        let bytes = self.groups.get(&group_id).and_then(|ctx| ctx.snapshot_bytes.as_deref());
        extract_learner_snapshot_bundle(state, bytes)
    }

    /// Step a local event on `group_id`, persisting effects atomically to its Redb namespace.
    pub fn step_group(
        &mut self,
        group_id: MultiRaftGroupId,
        event: ReplicaEvent,
    ) -> Result<MultiRaftStepReport, MultiRaftRuntimeError> {
        self.step_group_with_snapshot(group_id, event, None)
    }

    /// Deliver an inbound [`ScopedWireFrame`], enforcing `(group_id, profile_id, generation)`,
    /// `group_binding_ref`, and BLAKE3 payload digests strictly fail-closed before stepping.
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    // r[impl molten.consensus.live_raft_static_voter_counts]
    pub fn deliver_scoped_frame(
        &mut self,
        frame: ScopedWireFrame,
    ) -> Result<MultiRaftStepReport, MultiRaftRuntimeError> {
        let group_id = frame.routing_key.group_id;
        let expected_key = self.router.routing_key(group_id).ok_or(unknown_group(group_id))?;
        let expected_binding = self
            .router
            .group_state(group_id)
            .map(|state| state.profile.group_binding_ref.clone())
            .unwrap_or_default();
        validate_scoped_frame_ingress(expected_key, &expected_binding, &frame)?;
        if let Some(ctx) = self.groups.get_mut(&group_id) {
            for (command_ref, bytes) in frame.command_payloads {
                ctx.payloads.insert(command_ref, bytes);
            }
        }
        let event = if expected_key.profile.is_dynamic()
            && (!frame.config_entries.is_empty() || frame.snapshot_config.is_some())
        {
            ReplicaEvent::DynamicMessage {
                envelope: frame.envelope,
                config_entries: frame.config_entries,
                snapshot_config: frame.snapshot_config.map(Box::new),
            }
        } else {
            ReplicaEvent::Message {
                envelope: frame.envelope,
            }
        };
        self.step_group_with_snapshot(group_id, event, frame.snapshot_bytes.as_deref())
    }

    /// Propose a data command payload into `group_id`.
    pub fn propose_command(
        &mut self,
        group_id: MultiRaftGroupId,
        request_ref: String,
        payload: Vec<u8>,
    ) -> Result<MultiRaftStepReport, MultiRaftRuntimeError> {
        let command_ref = content_ref_bytes(&payload);
        let command_schema_ref = {
            let ctx = self.groups.get_mut(&group_id).ok_or(unknown_group(group_id))?;
            ctx.payloads.insert(command_ref.clone(), payload);
            ctx.command_schema_ref.clone()
        };
        self.step_group(group_id, ReplicaEvent::Propose {
            request_ref,
            command_ref,
            command_schema_ref,
        })
    }

    /// Propose an authorized Raft §4.1 single-server reconfiguration on a `live-raft-dynamic-v1`
    /// group, deriving a canonical BLAKE3 packed-Preserves `config_ref`.
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    pub fn propose_reconfig(
        &mut self,
        group_id: MultiRaftGroupId,
        request_ref: String,
        change: ConfigChange,
        auth: &ReconfigAuthorization,
    ) -> Result<(MultiRaftReconfigReceipt, MultiRaftStepReport), MultiRaftRuntimeError> {
        auth.validate(group_id)?;
        let routing_key = self.router.routing_key(group_id).ok_or(unknown_group(group_id))?;
        if routing_key.profile.is_static() {
            return Err(MultiRaftRuntimeError::StaticProfileForbidsDynamicOp {
                group_id,
                profile: routing_key.profile,
            });
        }
        let state = self.router.group_state(group_id).ok_or(unknown_group(group_id))?;
        if let ConfigChange::PromoteVoter(ref learner_id) = change {
            ensure_learner_caught_up_for_promotion(state, learner_id)?;
        }
        let next_config_ref = derive_next_config_ref(&self.identity, state, &change)?;
        let report = self.step_group(group_id, ReplicaEvent::ProposeConfigChange {
            request_ref,
            change,
            config_ref: next_config_ref,
        })?;
        let updated = self.router.group_state(group_id).ok_or(unknown_group(group_id))?;
        let dynamic = updated
            .dynamic_membership
            .as_ref()
            .ok_or_else(|| MultiRaftRuntimeError::InvalidGroupConfig("missing dynamic membership state".to_owned()))?;
        let receipt = MultiRaftReconfigReceipt {
            group_id,
            routing_key,
            log_index: updated.log.last().map_or(0, |e| e.index),
            term: updated.current_term,
            config_epoch: dynamic.active_config().config_epoch,
            config_ref: dynamic.active_config().config_ref.clone(),
            voters: dynamic.active_config().voters.clone(),
            learners: dynamic.active_config().learners.clone(),
        };
        Ok((receipt, report))
    }

    /// Install a verified learner snapshot bundle onto a non-voting learner group replica.
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    pub fn install_verified_learner_snapshot(
        &mut self,
        group_id: MultiRaftGroupId,
        leader_state: &ReplicaState,
        bundle: &LearnerSnapshotBundle,
    ) -> Result<(LearnerCatchUpReceipt, MultiRaftStepReport), MultiRaftRuntimeError> {
        let learner_id = self
            .router
            .group_state(group_id)
            .map(|state| state.node_id.clone())
            .ok_or(unknown_group(group_id))?;
        let (event, receipt) = build_learner_install_event(leader_state, &learner_id, bundle)?;
        let report = self.step_group_with_snapshot(group_id, event, Some(&bundle.bytes))?;
        Ok((receipt, report))
    }

    /// Capture a durable group snapshot with its `SnapshotConfigBoundary` and persist it
    /// atomically.
    pub fn create_group_snapshot(
        &mut self,
        group_id: MultiRaftGroupId,
        snapshot_bytes: Vec<u8>,
    ) -> Result<MultiRaftStepReport, MultiRaftRuntimeError> {
        let application_state_ref = content_ref_bytes(&snapshot_bytes);
        self.step_group_with_snapshot(
            group_id,
            ReplicaEvent::CreateSnapshot { application_state_ref },
            Some(&snapshot_bytes),
        )
    }

    /// Evaluate a Raft read barrier on `group_id`, explicitly denying `ReadMode::Lease`
    /// fail-closed.
    pub fn read_index(
        &mut self,
        group_id: MultiRaftGroupId,
        request_ref: String,
        mode: ReadMode,
    ) -> Result<MultiRaftStepReport, MultiRaftRuntimeError> {
        if mode == ReadMode::Lease {
            return Err(MultiRaftRuntimeError::UnsupportedReadMode {
                mode,
                reason: "ReadMode::Lease is denied fail-closed without admitted clock/timing assumptions".to_owned(),
            });
        }
        self.step_group(group_id, ReplicaEvent::Read { request_ref, mode })
    }

    /// Advance a rebuilding dynamic member's authoritative committed configuration `C_auth` past
    /// a removed voter using a verified [`CommittedRemovalProof`].
    pub fn advance_rebuild_config(
        &mut self,
        group_id: MultiRaftGroupId,
        proof: CommittedRemovalProof,
    ) -> Result<MultiRaftStepReport, MultiRaftRuntimeError> {
        self.step_group(group_id, ReplicaEvent::AdvanceRebuildConfig { proof: Box::new(proof) })
    }

    fn step_group_with_snapshot(
        &mut self,
        group_id: MultiRaftGroupId,
        event: ReplicaEvent,
        transient_snapshot_bytes: Option<&[u8]>,
    ) -> Result<MultiRaftStepReport, MultiRaftRuntimeError> {
        let output = self.router.route_event(group_id, event, &self.identity)?;
        let next_state = self.router.group_state(group_id).ok_or(unknown_group(group_id))?;
        let ctx = self.groups.get_mut(&group_id).ok_or(unknown_group(group_id))?;
        persist_step_effects(ctx, next_state, &output.effects, transient_snapshot_bytes)?;
        let outbound_frames = collect_outbound_frames(output.routing_key, ctx, next_state, &output.effects);
        Ok(MultiRaftStepReport {
            group_id,
            routing_key: output.routing_key,
            summary: output.summary,
            outbound_frames,
            effects: output.effects,
        })
    }
}

const fn unknown_group(group_id: MultiRaftGroupId) -> MultiRaftRuntimeError {
    MultiRaftRuntimeError::Router(MultiRaftError::UnknownGroup(group_id))
}
