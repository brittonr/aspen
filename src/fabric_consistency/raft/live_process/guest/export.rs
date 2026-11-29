//! G4 export from a running node: each request the actual application handler applied becomes one
//! committed-apply observation, projected into the ChaosControl `ChainObservation` shape with
//! inline projection bytes. Sequence numbers start at the launch's first sequence.

use super::*;
use crate::fabric_consistency::chaoscontrol::ChaosControlChainProjector;
use crate::fabric_consistency::chaoscontrol::ChaosControlConformanceProfile;
use crate::fabric_consistency::chaoscontrol::ChaosControlObservationMode;
use crate::fabric_consistency::chaoscontrol::CommittedApplyObservation;
use crate::fabric_consistency::chaoscontrol::conformance::wire;

pub(super) struct Exporter {
    projector: ChaosControlChainProjector,
    plan: chaoscontrol_smr::SmrWorkloadPlan,
    protocol: chaoscontrol_smr::observation::ProtocolProfile,
    participant: chaoscontrol_smr::observation::Participant,
    group_ref: String,
    next_sequence: u64,
    exported: u64,
    applied_seen: usize,
    /// Commands earlier incarnations exported; recovery replays them through the projector's chain
    /// without exporting them again.
    exported_through: usize,
}

impl Exporter {
    pub(super) fn new(
        input: &GuestInput,
        launch: &GuestLaunch,
        group: &crate::fabric_consistency::Group,
    ) -> crate::error::Result<Self> {
        let plan = chaoscontrol_smr::admit_profile(&input.workload)
            .map_err(|error| crate::error::Failure::invalid_harness(format!("guest workload profile: {error}")))?;
        let conformance = ChaosControlConformanceProfile {
            chaoscontrol_profile_ref: plan.profile_ref.clone(),
            observation_mode: ChaosControlObservationMode::Lossless,
            max_command_bytes: plan.profile.bounds.maximum_command_bytes,
            max_projected_observations: plan.profile.bounds.maximum_commands,
        };
        Ok(Self {
            projector: ChaosControlChainProjector::bind(conformance, &plan.profile.initial_state_ref)?,
            plan,
            protocol: input.protocol.clone(),
            participant: input.participant_for_guest(launch.guest_id)?.clone(),
            group_ref: group.binding_ref.clone(),
            next_sequence: launch.first_sequence,
            exported: 0,
            applied_seen: 0,
            exported_through: 0,
        })
    }

    pub(super) const fn exported(&self) -> u64 {
        self.exported
    }

    /// On recover, resume export after the commands the reopened node replayed from its retained
    /// state, but only as far as earlier incarnations exported them (`first_sequence - 1`
    /// observations). Replaying a retained command is not a new commit, and exporting it again
    /// would repeat an older command index after the replica's highest one, which ChaosControl's
    /// chain oracle reports as rollback. A command an earlier incarnation applied but never
    /// exported is still exported.
    ///
    /// When the retained state replays fewer commands than were exported (for example under a
    /// lying write cache), export resumes one command earlier: the last retained command is
    /// exported again with its identical facts below the replica's highest exported index, so the
    /// oracle reports rollback even when only the newest exported command was lost. With nothing
    /// retained, the first command the node applies again is exported: below the highest exported
    /// index it is a rollback, and with different facts a changed observation. Losing the only
    /// exported command and applying it again with identical facts stays undetected.
    // r[impl molten.testing.chaoscontrol_smr_profile]
    pub(super) fn resume_after_recovery(&mut self, replayed: usize) {
        let exported_before = usize::try_from(self.next_sequence.saturating_sub(1)).unwrap_or(usize::MAX);
        self.exported_through = if replayed < exported_before {
            replayed.saturating_sub(1)
        } else {
            exported_before
        };
    }

    /// Records for every request the handler applied since the last call. `observations` are the
    /// effect observations of the turn (or startup) that applied them; their `ApplyCommitted`
    /// evidence is the application receipt of each applied batch.
    pub(super) fn export(
        &mut self,
        applied_request_refs: &[String],
        observations: &[ReplicaEffectObservation],
        workload: &Workload,
    ) -> crate::error::Result<Vec<GuestRecord>> {
        let fresh = applied_request_refs.get(self.applied_seen..).unwrap_or_default();
        if fresh.is_empty() {
            return Ok(Vec::new());
        }
        let receipts = observations
            .iter()
            .filter(|observation| observation.kind == ReplicaEffectKind::ApplyCommitted)
            .map(|observation| observation.evidence_ref.clone())
            .collect::<Vec<_>>();
        let receipt_for = |offset: usize| match receipts.len() {
            1 => receipts.first().cloned(),
            count if count == fresh.len() => receipts.get(offset).cloned(),
            _ => None,
        };
        let mut records = Vec::with_capacity(fresh.len());
        for (offset, request_ref) in fresh.iter().enumerate() {
            let receipt = receipt_for(offset).ok_or_else(|| {
                crate::error::Failure::invalid_harness("applied request has no matching application receipt")
            })?;
            let position = self.applied_seen + offset + 1;
            let prefix = applied_request_refs.get(..position).unwrap_or_default();
            let (command_index, observation) = self.chain(request_ref, position, prefix, receipt, workload)?;
            if position > self.exported_through {
                records.push(self.bind(command_index, &observation)?);
            }
        }
        self.applied_seen = applied_request_refs.len();
        Ok(records)
    }

    /// Extend the projector's chain by one applied command.
    fn chain(
        &mut self,
        request_ref: &str,
        position: usize,
        applied_prefix: &[String],
        receipt_ref: String,
        workload: &Workload,
    ) -> crate::error::Result<(u64, crate::fabric_consistency::chaoscontrol::ChaosControlChainObservation)> {
        let command_ref = workload.command_ref(request_ref)?.to_string();
        let command_index = u64::try_from(position).map_err(|_| guest_error("command index does not fit u64"))?;
        let committed = CommittedApplyObservation {
            group_ref: self.group_ref.clone(),
            replica_ref: self.participant.participant_ref.clone(),
            command_index,
            operation_ref: request_ref.to_string(),
            command_bytes: command_bytes(request_ref, &command_ref, workload.command_schema_ref())?,
            command_ref,
            application_state_ref: application_state_ref(applied_prefix)?,
            lifecycle_generation: self.participant.generation,
            application_receipt_ref: receipt_ref,
        };
        Ok((command_index, self.projector.project(&committed)?))
    }

    /// Bind one chain observation to the next source sequence as an observation record.
    fn bind(
        &mut self,
        command_index: u64,
        observation: &crate::fabric_consistency::chaoscontrol::ChaosControlChainObservation,
    ) -> crate::error::Result<GuestRecord> {
        let context = wire::ProjectionContext {
            group_ref: self.group_ref.clone(),
            source_sequence: self.next_sequence,
            boundary_ref: labelled_ref("molten-chaoscontrol-guest-boundary-v1", command_index)?,
            scheduler_ref: labelled_ref("molten-chaoscontrol-guest-unbound-scheduler-v1", 0)?,
            transition_class_ref: labelled_ref("molten-chaoscontrol-guest-committed-apply-v1", 0)?,
        };
        let bound = wire::project(&self.protocol, &self.plan, &context, observation)
            .map_err(|issue| guest_error(&format!("wire projection: {issue}")))?;
        let mut envelope = bound.envelope;
        // The ChaosControl VMM binds the scheduler position when it collects the envelope.
        envelope.scheduler_ref = String::new();
        self.next_sequence = self.next_sequence.checked_add(1).ok_or_else(|| guest_error("sequence overflow"))?;
        self.exported += 1;
        Ok(GuestRecord::Observation {
            envelope,
            apply: bound.apply,
        })
    }
}

fn guest_error(message: &str) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(format!("guest export: {message}"))
}

fn labelled_ref(label: &'static str, index: u64) -> crate::error::Result<String> {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record(label, vec![
        crate::preserves_rail::u64_value(index),
    ]))
}

/// Canonical bytes of one proposed command: request, command and schema identities.
fn command_bytes(request_ref: &str, command_ref: &str, schema_ref: &str) -> crate::error::Result<Vec<u8>> {
    crate::preserves_rail::canonical_bytes(&crate::preserves_rail::record(
        "molten-chaoscontrol-guest-command-v1",
        vec![
            crate::preserves_rail::string(request_ref),
            crate::preserves_rail::string(command_ref),
            crate::preserves_rail::string(schema_ref),
        ],
    ))
}

/// The live handler's state projection after exactly `applied` commands.
fn application_state_ref(applied: &[String]) -> crate::error::Result<String> {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record("live-cluster-application-state-v1", vec![
        crate::preserves_rail::sequence(applied.iter().map(crate::preserves_rail::string).collect()),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(source_sequence, command_index)` of every record exported by guest 0 recovered at
    /// `first_sequence` with `replayed` retained commands, once its handler has applied the first
    /// `applied` workload requests.
    fn recovered_exports(first_sequence: u64, replayed: usize, applied: usize) -> Vec<(u64, u64)> {
        let input = crate::fabric_consistency::chaoscontrol::conformance::cohort::tests::fixture_input(
            [1_u8, 2, 3].map(|host| std::net::SocketAddr::from(([10, 0, 0, host], 7_400))),
        );
        let launch = GuestLaunch {
            input: std::path::PathBuf::new(),
            guest_id: 0,
            mode: GuestMode::Recover,
            data: std::path::PathBuf::new(),
            first_sequence,
        };
        let group = crate::fabric_consistency::raft::tests::active_group();
        let workload = Workload::new(&input, "node-a").expect("workload");
        let mut exporter = Exporter::new(&input, &launch, &group).expect("exporter");
        exporter.resume_after_recovery(replayed);
        let applied_request_refs = input
            .requests
            .iter()
            .take(applied)
            .map(|label| request_refs(label).expect("refs").0)
            .collect::<Vec<_>>();
        let receipt = ReplicaEffectObservation {
            sequence: 0,
            kind: ReplicaEffectKind::ApplyCommitted,
            evidence_ref: crate::fabric_consistency::raft::tests::test_ref("guest-export-receipt"),
        };
        let records = exporter.export(&applied_request_refs, &[receipt], &workload).expect("export");
        records
            .iter()
            .filter_map(|record| match record {
                GuestRecord::Observation { envelope, apply } => {
                    Some((envelope.source_sequence, apply.chain.command_index))
                }
                _ => None,
            })
            .collect()
    }

    // r[verify molten.testing.chaoscontrol_smr_profile]
    #[test]
    fn a_full_replay_exports_only_commands_no_earlier_incarnation_exported() {
        assert_eq!(recovered_exports(3, 2, 2), Vec::new(), "both replayed commands were exported");
        assert_eq!(recovered_exports(2, 2, 2), vec![(2, 2)], "the second replayed command was never exported");
    }

    // r[verify molten.testing.chaoscontrol_smr_profile]
    #[test]
    fn a_short_replay_exports_the_last_retained_command_again_as_a_rollback() {
        // Two commands were exported (first sequence 3), but the retained state replays only the
        // first: it is exported again below the highest exported index 2, which is a rollback.
        assert_eq!(recovered_exports(3, 1, 1), vec![(3, 1)]);
        assert_eq!(recovered_exports(3, 1, 2), vec![(3, 1), (4, 2)]);
        // Nothing retained: the first command applied again is exported below index 2.
        assert_eq!(recovered_exports(3, 0, 1), vec![(3, 1)]);
    }
}
