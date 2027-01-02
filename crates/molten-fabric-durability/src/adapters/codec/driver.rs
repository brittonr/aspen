use crate::adapters::*;

impl DurableCommandShell for RedbDurableStateAdapter {
    fn profile_id(&self) -> &str {
        &self.profile.profile.profile_id
    }

    fn execute_command(
        &mut self,
        command: &DurablePortCommand,
    ) -> molten_transport_fabric::fabric::BoundaryResult<TransitionEnvelope> {
        let result = match command {
            DurablePortCommand::Append(request) => self.append(request),
            DurablePortCommand::Flush { generation, durability } => self.flush(*generation, *durability),
            DurablePortCommand::Truncate {
                generation,
                retain_from_sequence,
                authority_ref,
            } => self.truncate(molten_core::fabric_durability::LogTruncationInput {
                generation: *generation,
                retain_from_sequence: *retain_from_sequence,
                authority_ref: authority_ref.as_deref(),
            }),
            DurablePortCommand::AtomicBatch(request) => self.apply_batch(request),
            DurablePortCommand::Snapshot { request, bytes } => self.create_snapshot(request, bytes),
            DurablePortCommand::RetireSupersededSnapshots {
                generation,
                keep_snapshot_ref,
                authority_ref,
            } => self.retire_superseded_snapshots(*generation, keep_snapshot_ref, authority_ref.as_deref()),
            DurablePortCommand::TruncateSnapshotCovered {
                generation,
                snapshot_ref,
                retain_from_sequence,
                authority_ref,
            } => self.truncate_snapshot_covered(&molten_core::fabric_durability::CoveredTruncationInput {
                generation: *generation,
                snapshot_ref,
                retain_from_sequence: *retain_from_sequence,
                authority_ref: authority_ref.as_deref(),
            }),
            DurablePortCommand::Effect(command) => self.apply_effect(command),
        };
        let envelope =
            result.map_err(|error| molten_transport_fabric::fabric::BoundaryError::storage(error.to_string()))?;
        debug_assert_eq!(envelope.profile_ref, self.profile.profile_ref);
        debug_assert!(!envelope.transition_ref.is_empty());
        Ok(envelope)
    }
}

impl DurableCommandShell for SimulatedDurableStateAdapter {
    fn profile_id(&self) -> &str {
        &self.profile.profile.profile_id
    }

    fn execute_command(
        &mut self,
        command: &DurablePortCommand,
    ) -> molten_transport_fabric::fabric::BoundaryResult<TransitionEnvelope> {
        let result = match command {
            DurablePortCommand::Append(request) => self.append(request, None),
            DurablePortCommand::Flush { generation, durability } => self.flush(*generation, *durability),
            DurablePortCommand::Truncate {
                generation,
                retain_from_sequence,
                authority_ref,
            } => self.truncate(molten_core::fabric_durability::LogTruncationInput {
                generation: *generation,
                retain_from_sequence: *retain_from_sequence,
                authority_ref: authority_ref.as_deref(),
            }),
            DurablePortCommand::AtomicBatch(request) => self.apply_batch(request, None),
            DurablePortCommand::Snapshot { request, .. } => self.create_snapshot(request),
            DurablePortCommand::RetireSupersededSnapshots {
                generation,
                keep_snapshot_ref,
                authority_ref,
            } => self.retire_superseded_snapshots(*generation, keep_snapshot_ref, authority_ref.as_deref()),
            DurablePortCommand::TruncateSnapshotCovered {
                generation,
                snapshot_ref,
                retain_from_sequence,
                authority_ref,
            } => self.truncate_snapshot_covered(&molten_core::fabric_durability::CoveredTruncationInput {
                generation: *generation,
                snapshot_ref,
                retain_from_sequence: *retain_from_sequence,
                authority_ref: authority_ref.as_deref(),
            }),
            DurablePortCommand::Effect(command) => self.apply_effect(command),
        };
        let envelope =
            result.map_err(|error| molten_transport_fabric::fabric::BoundaryError::storage(error.to_string()))?;
        debug_assert_eq!(envelope.profile_ref, self.profile.profile_ref);
        debug_assert!(!envelope.transition_ref.is_empty());
        Ok(envelope)
    }
}
