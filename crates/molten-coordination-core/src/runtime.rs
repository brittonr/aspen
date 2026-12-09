//! The coordination runtime: committed state, its in-process control registry, applied operations,
//! and the clock port that samples coordination time.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::time::CoordinationClockPort;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoordinationApplyResult {
    pub receipt: crate::receipt::CoordinationReceipt,
    pub request: crate::request::CoordinationRequest,
    pub token: Option<crate::tokens::FencingToken>,
    pub state_snapshot: crate::snapshot::CoordinationStateSnapshot,
    pub assertions: Vec<crate::assertion::CoordinationStatusAssertion>,
    pub raft_commit_ref: Option<String>,
    pub raft_read_receipt: Option<crate::registry::RaftReadReceipt>,
    pub evidence_values: Vec<molten_preserves_core::model::PackedValue>,
    /// The clock sample a committed mutation recorded; `None` for reads, denials, and replays.
    /// Replaying the committed requests with these samples reproduces the committed state.
    pub time_sample: Option<crate::time::CoordinationTimeSample>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoordinationFixtureRun {
    pub decision: String,
    pub manifest_ref: String,
    pub final_state_ref: String,
    pub receipt_refs: Vec<String>,
    pub assertion_refs: Vec<String>,
    pub evidence_values: Vec<molten_preserves_core::model::PackedValue>,
    pub report_value: molten_preserves_core::model::PackedValue,
}

/// A runtime step's failure: the clock port's own infrastructure error, returned with its class
/// before any receipt or operation is recorded, or a coordination refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError<E> {
    Clock(E),
    Coordination(crate::error::CoordinationError),
}

impl<E> From<crate::error::CoordinationError> for RuntimeError<E> {
    fn from(error: crate::error::CoordinationError) -> Self {
        Self::Coordination(error)
    }
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// The coordination state machine and the clock port it samples. The clock is private: it is read
/// through [`CoordinationRuntime::clock`], sampled once per admitted mutation, and replaced only by
/// a committed clock basis transition. Which clocks a runtime may hold is the shell's decision:
/// construction and basis transitions take the port's [`CoordinationClockPort::Admission`], which
/// only the shell that implements the port can create.
#[derive(Debug)]
pub struct CoordinationRuntime<C> {
    clock: C,
    pub manifest: crate::manifest::CoordinationServiceManifest,
    pub raft: crate::registry::ControlRegistryRuntime,
    pub state: crate::state::CoordinationState,
    pub applied_operations: alloc::collections::BTreeMap<String, CoordinationApplyResult>,
    pub receipts: Vec<crate::receipt::CoordinationReceipt>,
    pub assertions: Vec<crate::assertion::CoordinationStatusAssertion>,
    pub tokens: Vec<crate::tokens::FencingToken>,
    pub next_sequence: u64,
}

impl<C: CoordinationClockPort> CoordinationRuntime<C> {
    /// A runtime whose in-process control registry runs `control_group_manifest_value`, which the
    /// coordination manifest's `control_group_ref` must name. Committed time starts at tick
    /// zero on the clock's basis. `_admission` is the shell's proof that it admitted `clock`.
    pub fn build(
        manifest_value: &molten_preserves_core::model::PackedValue,
        control_group_manifest_value: &molten_preserves_core::model::PackedValue,
        clock: C,
        _admission: C::Admission,
    ) -> crate::error::Result<Self> {
        let manifest = crate::manifest::parse_coordination_service_manifest(manifest_value)?;
        let control_group_ref = crate::values::canonical_hash(control_group_manifest_value);
        if manifest.control_group_ref != control_group_ref {
            return Err(invalid!(
                "coordination manifest control group {} does not match the bound control-registry group {control_group_ref}",
                manifest.control_group_ref
            ));
        }
        let raft = crate::registry::new_control_registry_model_runtime(control_group_manifest_value)?;
        let time_basis_ref = clock.time_basis_ref().to_owned();
        Ok(Self {
            clock,
            manifest,
            raft,
            state: crate::state::CoordinationState {
                next_fencing_token: 1,
                time_basis_ref,
                ..crate::state::CoordinationState::default()
            },
            applied_operations: alloc::collections::BTreeMap::new(),
            receipts: Vec::new(),
            assertions: Vec::new(),
            tokens: Vec::new(),
            next_sequence: 1,
        })
    }

    pub(crate) fn sample_clock(&mut self) -> core::result::Result<crate::time::CoordinationTimeSample, C::Error> {
        self.clock.sample()
    }
}

impl<C> CoordinationRuntime<C> {
    pub fn clock(&self) -> &C {
        &self.clock
    }

    /// Installs the clock of a committed basis transition.
    pub(crate) fn install_transition_clock(&mut self, clock: C) {
        self.clock = clock;
    }

    /// Kernel unit tests only: replaces the clock without a committed basis transition, as fixtures
    /// move time. No feature compiles it into a library build.
    #[cfg(test)]
    pub(crate) fn install_clock_for_test(&mut self, clock: C) {
        self.clock = clock;
    }

    /// Advances the control-registry client sequence of the next proposal.
    pub(crate) fn advance_sequence(&mut self) -> crate::error::Result<()> {
        self.next_sequence = self
            .next_sequence
            .checked_add(1)
            .ok_or(crate::error::CoordinationError::Denied("coordination raft sequence overflow"))?;
        Ok(())
    }
}
