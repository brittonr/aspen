//! Committed coordination clock basis transitions (clock epoch changes).

use crate::chronology::CoordinationClockPort;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::CommandScreen;

const COORDINATION_CLOCK_TRANSITION_SCHEMA: &str = "molten.coordination.clock-transition.v1";
const COORDINATION_CLOCK_NAMESPACE: &str = "coordination:clock";
const COORDINATION_CLOCK_REGISTRY_NAME: &str = "time-basis";
const COORDINATION_CLOCK_SESSION: &str = "coordination:clock-transition";

/// A committed change of coordination time basis (a clock epoch change).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlClockTransition {
    pub transition_ref: String,
    /// The retiring basis and its ticks at the shared reading (the last committed sample if the
    /// retiring clock no longer reads, as after a restart).
    pub from: crate::chronology::ControlTimeSample,
    /// The new basis and its ticks at that same reading: the start of the new basis.
    pub to: crate::chronology::ControlTimeSample,
    pub before_state_ref: String,
    pub after_state_ref: String,
    pub raft_commit_ref: String,
    pub value: molten_preserves_core::model::PackedValue,
    pub evidence_values: Vec<molten_preserves_core::model::PackedValue>,
}

fn admit_transition(
    state: &crate::committed::ControlState,
    next_time_basis_ref: &str,
    authority_refs: &[String],
) -> crate::denial::Result<()> {
    if next_time_basis_ref == state.time_basis_ref {
        return Err(crate::denial::ControlError::Denied(
            "coordination clock is already on the committed time basis; a clock transition needs a new basis",
        ));
    }
    if authority_refs.is_empty() {
        return Err(crate::denial::ControlError::Denied("coordination clock transition requires authority evidence"));
    }
    crate::refcheck::validate_refs(authority_refs, "coordination clock transition authority ref")
}

/// The next clock of a basis transition, with the shell's proof that it admitted that clock: a
/// [`CoordinationClockPort::Admission`] only the shell that implements the port can create.
pub struct AdmittedClock<C: CoordinationClockPort> {
    pub clock: C,
    pub admission: C::Admission,
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// Commits a clock basis transition to `next`, which the shell has already admitted, so neither
/// the clock nor the `read_shared` reading is chosen outside it. Every check runs first; then
/// `read_shared` takes the single reading that both bases are translated through, each lease is
/// re-anchored with its remaining TTL, fencing state is preserved, and the transition commits
/// through the control registry before the clock is installed.
pub fn commit_clock_transition<C: CoordinationClockPort>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    next: AdmittedClock<C>,
    authority_refs: &[String],
    read_shared: impl FnOnce(
        &C,
        &crate::committed::ControlState,
        &C,
    ) -> core::result::Result<crate::chronology::SharedClockReading, C::Error>,
    screen: &dyn CommandScreen,
) -> core::result::Result<ControlClockTransition, crate::machine::RuntimeError<C::Error>> {
    let AdmittedClock { clock, admission: _ } = next;
    admit_transition(&runtime.state, clock.time_basis_ref(), authority_refs)?;
    let reading = read_shared(runtime.clock(), &runtime.state, &clock).map_err(crate::machine::RuntimeError::Clock)?;
    let (from, to) = crate::chronology::clock_transition_samples(&runtime.state, clock.time_basis_ref(), reading)?;
    let after_state = crate::chronology::rebase_control_time(&runtime.state, &from, &to)?;
    let before_snapshot = crate::capture::snapshot_from_state(&runtime.state)?;
    let after_snapshot = crate::capture::snapshot_from_state(&after_state)?;
    let value = control_clock_transition_value(&from, &to, ClockTransitionStateRefs {
        before_state_ref: &before_snapshot.state_ref,
        after_state_ref: &after_snapshot.state_ref,
    })?;
    let transition_ref = crate::values::canonical_hash(&value);
    let proposal = propose_clock_transition(
        runtime,
        ClockProposalRefs {
            transition_ref: &transition_ref,
            before_state_ref: &before_snapshot.state_ref,
        },
        authority_refs,
        screen,
    )?;
    if proposal.decision != "pass" {
        let diagnostics = proposal.registry_receipt.diagnostics.join("; ");
        return Err(invalid!("control-plane commit denied for coordination clock transition: {diagnostics}").into());
    }
    runtime.advance_sequence()?;
    runtime.state = after_state;
    runtime.install_transition_clock(clock);
    let mut evidence_values = vec![
        proposal.envelope.value.clone(),
        proposal.commit_receipt.value.clone(),
        proposal.registry_receipt.value.clone(),
    ];
    evidence_values.extend(proposal.log_entry.iter().map(|entry| entry.value.clone()));
    evidence_values.push(value.clone());
    evidence_values.push(after_snapshot.value.clone());
    debug_assert_eq!(proposal.decision, "pass");
    debug_assert_eq!(runtime.state.time_ticks, to.ticks);
    Ok(ControlClockTransition {
        transition_ref,
        from,
        to,
        before_state_ref: before_snapshot.state_ref,
        after_state_ref: after_snapshot.state_ref,
        raft_commit_ref: proposal.commit_receipt.receipt_ref,
        value,
        evidence_values,
    })
}

struct ClockProposalRefs<'a> {
    transition_ref: &'a str,
    before_state_ref: &'a str,
}

struct ClockTransitionStateRefs<'a> {
    before_state_ref: &'a str,
    after_state_ref: &'a str,
}

fn propose_clock_transition<C>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    refs: ClockProposalRefs<'_>,
    authority_refs: &[String],
    screen: &dyn CommandScreen,
) -> crate::denial::Result<crate::roster::ControlRegistryProposal> {
    let command = crate::roster::control_registry_command_value(&crate::roster::ControlRegistryCommandInput {
        operation: "set-coordination-state".to_owned(),
        namespace: COORDINATION_CLOCK_NAMESPACE.to_owned(),
        name: COORDINATION_CLOCK_REGISTRY_NAME.to_owned(),
        target_ref: Some(refs.transition_ref.to_owned()),
    })?;
    let envelope = crate::roster::raft_command_envelope_value(&crate::roster::RaftCommandEnvelopeInput {
        group_ref: runtime.raft.manifest.manifest_ref.clone(),
        client_session: COORDINATION_CLOCK_SESSION.to_owned(),
        sequence: runtime.next_sequence,
        command,
        authority_refs: authority_refs.to_vec(),
        policy_refs: runtime.manifest.policy_refs.clone(),
        resource_refs: runtime.manifest.resource_refs.clone(),
        evidence_refs: vec![refs.before_state_ref.to_owned(), refs.transition_ref.to_owned()],
    })?;
    Ok(crate::roster::propose_control_registry_command(&mut runtime.raft, &envelope, screen)?)
}

fn control_clock_transition_value(
    from: &crate::chronology::ControlTimeSample,
    to: &crate::chronology::ControlTimeSample,
    states: ClockTransitionStateRefs<'_>,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    crate::refcheck::validate_ref(
        &from.time_basis_ref,
        crate::refcheck::FieldLabel("coordination clock transition from basis ref"),
    )?;
    crate::refcheck::validate_ref(
        &to.time_basis_ref,
        crate::refcheck::FieldLabel("coordination clock transition to basis ref"),
    )?;
    crate::refcheck::validate_ref(
        states.before_state_ref,
        crate::refcheck::FieldLabel("coordination clock transition before state ref"),
    )?;
    crate::refcheck::validate_ref(
        states.after_state_ref,
        crate::refcheck::FieldLabel("coordination clock transition after state ref"),
    )?;
    debug_assert!(!from.time_basis_ref.is_empty());
    debug_assert!(!to.time_basis_ref.is_empty());
    Ok(molten_preserves_core::build::record("coordination-clock-transition-v1", vec![
        molten_preserves_core::build::string(COORDINATION_CLOCK_TRANSITION_SCHEMA),
        molten_preserves_core::build::record("from", vec![
            molten_preserves_core::build::string(&from.time_basis_ref),
            molten_preserves_core::build::u64_value(from.ticks),
        ]),
        molten_preserves_core::build::record("to", vec![
            molten_preserves_core::build::string(&to.time_basis_ref),
            molten_preserves_core::build::u64_value(to.ticks),
        ]),
        molten_preserves_core::build::record("before-state", vec![molten_preserves_core::build::string(
            states.before_state_ref,
        )]),
        molten_preserves_core::build::record("after-state", vec![molten_preserves_core::build::string(
            states.after_state_ref,
        )]),
        crate::values::checks_value(&[
            ("leases-reanchored-remaining-ttl", "pass"),
            ("fencing-state-preserved", "pass"),
        ]),
    ]))
}
