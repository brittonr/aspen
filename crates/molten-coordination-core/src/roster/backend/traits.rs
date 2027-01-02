//! Engine capability traits and the in-process raft control-plane engine that implements them.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::submission::CommandScreen;

pub trait ConsensusEngineReadback {
    fn descriptor(&self) -> crate::roster::denial::Result<super::types::ConsensusEngineDescriptor>;
    fn readback_summary(&self) -> crate::roster::denial::Result<String>;
}

pub trait ConsensusEngineProposal {
    /// The transition `envelope_value` would commit; `screen` classifies a command that does not
    /// parse.
    fn propose_transition(
        &self,
        runtime: &crate::roster::types::ControlRegistryRuntime,
        envelope_value: &molten_preserves_core::model::PackedValue,
        screen: &dyn CommandScreen,
    ) -> crate::roster::denial::Result<crate::roster::types::ControlRegistryTransition>;
}

pub trait ConsensusEngineRead {
    fn read(
        &self,
        input: &crate::roster::types::ControlRegistryReadInput<'_>,
    ) -> crate::roster::denial::Result<crate::roster::types::RaftReadReceipt>;
}

pub trait ConsensusEngineSnapshot {
    fn snapshot(
        &self,
        input: &crate::roster::types::RaftSnapshotInput,
    ) -> crate::roster::denial::Result<crate::roster::types::RaftSnapshot>;
}

pub trait ConsensusEngineRecovery {
    fn recover(
        &self,
        input: &crate::roster::types::RaftRecoveryInput,
    ) -> crate::roster::denial::Result<crate::roster::types::RaftRecoveryReceipt>;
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
        runtime: &mut crate::roster::types::ControlRegistryRuntime,
        envelope_value: &molten_preserves_core::model::PackedValue,
        screen: &dyn CommandScreen,
    ) -> crate::roster::denial::Result<crate::roster::types::ControlRegistryProposal>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaftControlPlaneEngine;

impl ConsensusEngineReadback for RaftControlPlaneEngine {
    fn descriptor(&self) -> crate::roster::denial::Result<super::types::ConsensusEngineDescriptor> {
        super::catalog::default_raft_engine_descriptor()
    }

    fn readback_summary(&self) -> crate::roster::denial::Result<String> {
        Ok(super::intake::consensus_engine_readback_summary(&self.descriptor()?))
    }
}

impl ConsensusEngineProposal for RaftControlPlaneEngine {
    fn propose_transition(
        &self,
        runtime: &crate::roster::types::ControlRegistryRuntime,
        envelope_value: &molten_preserves_core::model::PackedValue,
        screen: &dyn CommandScreen,
    ) -> crate::roster::denial::Result<crate::roster::types::ControlRegistryTransition> {
        crate::roster::submission::propose_control_registry_transition_kernel(runtime, envelope_value, screen)
    }
}

impl ConsensusEngineRead for RaftControlPlaneEngine {
    fn read(
        &self,
        input: &crate::roster::types::ControlRegistryReadInput<'_>,
    ) -> crate::roster::denial::Result<crate::roster::types::RaftReadReceipt> {
        crate::roster::lookup::read_control_registry(input)
    }
}

impl ConsensusEngineSnapshot for RaftControlPlaneEngine {
    fn snapshot(
        &self,
        input: &crate::roster::types::RaftSnapshotInput,
    ) -> crate::roster::denial::Result<crate::roster::types::RaftSnapshot> {
        crate::roster::checkpoint::snapshot_control_registry(input)
    }
}

impl ConsensusEngineRecovery for RaftControlPlaneEngine {
    fn recover(
        &self,
        input: &crate::roster::types::RaftRecoveryInput,
    ) -> crate::roster::denial::Result<crate::roster::types::RaftRecoveryReceipt> {
        crate::roster::checkpoint::recover_control_registry(input)
    }
}

impl ControlPlaneConsensusEngine for RaftControlPlaneEngine {
    fn propose(
        &self,
        runtime: &mut crate::roster::types::ControlRegistryRuntime,
        envelope_value: &molten_preserves_core::model::PackedValue,
        screen: &dyn CommandScreen,
    ) -> crate::roster::denial::Result<crate::roster::types::ControlRegistryProposal> {
        let transition = self.propose_transition(runtime, envelope_value, screen)?;
        crate::roster::submission::apply_control_registry_transition(runtime, &transition);
        Ok(transition.proposal)
    }
}

/// Parameters for reporting an unsupported consensus engine capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsupportedCapabilityInput<'a> {
    pub engine_profile: &'a str,
    pub capability: &'a str,
}

pub fn unsupported_consensus_capability(input: UnsupportedCapabilityInput<'_>) -> crate::roster::denial::Result<()> {
    Err(crate::roster::denial::RegistryError::UnsupportedCapability {
        engine: input.engine_profile.to_owned(),
        capability: input.capability.to_owned(),
    })
}
