//! Engine capability traits and the in-process raft control-plane engine that implements them.

use crate::registry::error::RegistryError;
use crate::registry::error::Result;
use crate::registry::propose::CommandScreen;
use crate::registry::propose::apply_control_registry_transition;
use crate::registry::propose::propose_control_registry_transition_core;
use crate::registry::read::read_control_registry;
use crate::registry::snapshot::recover_control_registry;
use crate::registry::snapshot::snapshot_control_registry;
use crate::registry::types::ControlRegistryProposal;
use crate::registry::types::ControlRegistryReadInput;
use crate::registry::types::ControlRegistryRuntime;
use crate::registry::types::ControlRegistryTransition;
use crate::registry::types::RaftReadReceipt;
use crate::registry::types::RaftRecoveryInput;
use crate::registry::types::RaftRecoveryReceipt;
use crate::registry::types::RaftSnapshot;
use crate::registry::types::RaftSnapshotInput;

pub trait ConsensusEngineReadback {
    fn descriptor(&self) -> Result<super::types::ConsensusEngineDescriptor>;
    fn readback_summary(&self) -> Result<String>;
}

pub trait ConsensusEngineProposal {
    /// The transition `envelope_value` would commit; `screen` classifies a command that does not
    /// parse.
    fn propose_transition(
        &self,
        runtime: &ControlRegistryRuntime,
        envelope_value: &molten_preserves_core::model::PackedValue,
        screen: &dyn CommandScreen,
    ) -> Result<ControlRegistryTransition>;
}

pub trait ConsensusEngineRead {
    fn read(&self, input: &ControlRegistryReadInput<'_>) -> Result<RaftReadReceipt>;
}

pub trait ConsensusEngineSnapshot {
    fn snapshot(&self, input: &RaftSnapshotInput) -> Result<RaftSnapshot>;
}

pub trait ConsensusEngineRecovery {
    fn recover(&self, input: &RaftRecoveryInput) -> Result<RaftRecoveryReceipt>;
}

pub trait ControlPlaneConsensusEngine:
    ConsensusEngineReadback
    + ConsensusEngineProposal
    + ConsensusEngineRead
    + ConsensusEngineSnapshot
    + ConsensusEngineRecovery
{
    fn propose(
        &self,
        runtime: &mut ControlRegistryRuntime,
        envelope_value: &molten_preserves_core::model::PackedValue,
        screen: &dyn CommandScreen,
    ) -> Result<ControlRegistryProposal> {
        let transition = self.propose_transition(runtime, envelope_value, screen)?;
        apply_control_registry_transition(runtime, &transition);
        Ok(transition.proposal)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaftControlPlaneEngine;

impl ConsensusEngineReadback for RaftControlPlaneEngine {
    fn descriptor(&self) -> Result<super::types::ConsensusEngineDescriptor> {
        super::descriptor::default_raft_engine_descriptor()
    }

    fn readback_summary(&self) -> Result<String> {
        Ok(super::admission::consensus_engine_readback_summary(&self.descriptor()?))
    }
}

impl ConsensusEngineProposal for RaftControlPlaneEngine {
    fn propose_transition(
        &self,
        runtime: &ControlRegistryRuntime,
        envelope_value: &molten_preserves_core::model::PackedValue,
        screen: &dyn CommandScreen,
    ) -> Result<ControlRegistryTransition> {
        propose_control_registry_transition_core(runtime, envelope_value, screen)
    }
}

impl ConsensusEngineRead for RaftControlPlaneEngine {
    fn read(&self, input: &ControlRegistryReadInput<'_>) -> Result<RaftReadReceipt> {
        read_control_registry(input)
    }
}

impl ConsensusEngineSnapshot for RaftControlPlaneEngine {
    fn snapshot(&self, input: &RaftSnapshotInput) -> Result<RaftSnapshot> {
        snapshot_control_registry(input)
    }
}

impl ConsensusEngineRecovery for RaftControlPlaneEngine {
    fn recover(&self, input: &RaftRecoveryInput) -> Result<RaftRecoveryReceipt> {
        recover_control_registry(input)
    }
}

impl ControlPlaneConsensusEngine for RaftControlPlaneEngine {}

pub fn unsupported_consensus_capability(engine_profile: &str, capability: &str) -> Result<()> {
    Err(RegistryError::UnsupportedCapability {
        engine: engine_profile.to_owned(),
        capability: capability.to_owned(),
    })
}
