//! Stage this crate root beside an unmodified copy of `src/fabric_membership/shell.rs`.
//! Build with the repository's nightly Rust (`--edition=2024 --test`); no Cargo dependencies.
#![feature(register_tool)]
#![register_tool(tigerstyle)]
#![allow(dead_code)] // The whole shell must type-check, including provider observation.

mod error {
    #[derive(Debug, Clone, Copy)]
    pub struct Failure(pub &'static str);

    impl Failure {
        pub fn invalid_harness(message: &'static str) -> Self {
            Self(message)
        }
    }

    impl std::fmt::Display for Failure {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    pub type Result<T, E = Failure> = std::result::Result<T, E>;
}

#[path = "."]
mod fabric_membership {
    use crate::error::{self, Failure};
    use std::cell::Cell;

    #[path = "shell.rs"]
    pub(super) mod shell;

    // Only the signatures needed by the unused provider observation entry point.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct View;
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FailureObservationSet;
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CapacityReservation;

    pub struct SourceProfile {
        provider_kind: u8,
    }

    pub struct ProviderSnapshot {
        profile: SourceProfile,
        view: View,
        descriptors: Vec<()>,
        observed_now_ticks: u64,
        required_compatibility_ref: String,
        detector_profiles: Vec<()>,
        failure_observations: Vec<()>,
        reservations: Vec<CapacityReservation>,
    }

    pub trait MembershipPlacementProvider {
        fn snapshot(&mut self) -> error::Result<ProviderSnapshot>;
        fn provider_kind(&self) -> u8;
    }

    pub fn profile(_: &SourceProfile) -> error::Result<SourceProfile> {
        unreachable!("not a provider observation probe")
    }

    pub fn canonical_membership_view(
        _: &SourceProfile,
        _: &View,
        _: &[()],
        _: u64,
        _: &str,
    ) -> error::Result<View> {
        unreachable!("not a provider observation probe")
    }

    pub fn failure_observations(
        _: &View,
        _: &[()],
        _: &[()],
        _: u64,
    ) -> error::Result<FailureObservationSet> {
        unreachable!("not a provider observation probe")
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum AssignmentState {
        Proposed,
        Reserved,
        Assigned,
        Acknowledged,
        Active,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum AssignmentCommandKind {
        Reserve,
        Assign,
        Acknowledge,
        Activate,
        BeginDrain,
        BeginReplacement,
        Release,
        Fail,
        Quarantine,
    }

    impl AssignmentCommandKind {
        pub const fn has_role_effect(self) -> bool {
            !matches!(self, Self::Reserve | Self::Assign | Self::Acknowledge)
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RoleAssignment {
        pub state: AssignmentState,
        pub fencing_token: u64,
    }

    pub struct AssignmentCommand {
        pub kind: AssignmentCommandKind,
    }

    pub struct AssignmentAuthoritySnapshot {
        enforced_fencing_token: u64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AssignmentTransition {
        pub previous_state: AssignmentState,
        pub next: RoleAssignment,
        pub kind: AssignmentCommandKind,
    }

    #[derive(Debug, PartialEq, Eq)]
    pub enum AssignmentIssue {
        StaleFencingToken { expected: u64, actual: u64 },
        InvalidTransition { state: AssignmentState, command: AssignmentCommandKind },
    }

    pub fn validate_assignment_authority(
        current: &RoleAssignment,
        authority: &AssignmentAuthoritySnapshot,
    ) -> Vec<AssignmentIssue> {
        if current.fencing_token == authority.enforced_fencing_token {
            Vec::new()
        } else {
            vec![AssignmentIssue::StaleFencingToken {
                expected: authority.enforced_fencing_token,
                actual: current.fencing_token,
            }]
        }
    }

    pub fn apply_assignment_command(
        current: &RoleAssignment,
        command: &AssignmentCommand,
    ) -> Result<AssignmentTransition, Vec<AssignmentIssue>> {
        use AssignmentCommandKind::*;
        use AssignmentState::*;

        let next_state = match (current.state, command.kind) {
            (Proposed, Reserve) => Reserved,
            (Reserved, Assign) => Assigned,
            (Assigned, Acknowledge) => Acknowledged,
            (Acknowledged, Activate) => Active,
            (state, command) => return Err(vec![AssignmentIssue::InvalidTransition { state, command }]),
        };
        Ok(AssignmentTransition {
            previous_state: current.state,
            next: RoleAssignment { state: next_state, fencing_token: current.fencing_token },
            kind: command.kind,
        })
    }

    pub trait AssignmentPersistence {
        fn record_intent(&mut self, current: &RoleAssignment, transition: &AssignmentTransition) -> error::Result<String>;
        fn commit(
            &mut self,
            transition: &AssignmentTransition,
            intent_ref: &str,
            role_effect_ref: Option<&str>,
        ) -> error::Result<String>;
    }

    pub struct RoleEffectFailure {
        pub message: String,
        pub effect_may_have_happened: bool,
    }

    type RoleEffectResult = Result<String, RoleEffectFailure>;

    pub trait ExtensionRoleLifecyclePort {
        fn activate(&mut self, assignment: &RoleAssignment) -> RoleEffectResult;
        fn begin_drain(&mut self, assignment: &RoleAssignment) -> RoleEffectResult;
        fn begin_replacement(&mut self, assignment: &RoleAssignment) -> RoleEffectResult;
        fn release(&mut self, assignment: &RoleAssignment) -> RoleEffectResult;
        fn fail(&mut self, assignment: &RoleAssignment) -> RoleEffectResult;
        fn quarantine(&mut self, assignment: &RoleAssignment) -> RoleEffectResult;
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AssignmentEnvelope;

    pub const TOKEN: u64 = 7;
    pub const INTENT_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
    pub const EFFECT_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
    pub const COMMIT_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";

    #[derive(Debug, Clone, Copy)]
    pub enum Step {
        Intent(Result<&'static str, Failure>),
        Activate(Result<&'static str, (&'static str, bool)>),
        Commit {
            effect_ref: Option<&'static str>,
            result: Result<&'static str, Failure>,
        },
        RejectProjection(Failure),
    }

    // Persistence, lifecycle, and projection consume the same script. A call at
    // the wrong step, an extra call, or an unconsumed step fails the probe.
    thread_local! {
        static SCRIPT: Cell<&'static [Step]> = const { Cell::new(&[]) };
    }

    fn next_step(call: &str) -> Step {
        SCRIPT.with(|script| {
            let (step, rest) = script.get().split_first().unwrap_or_else(|| panic!("unexpected {call} call"));
            script.set(rest);
            *step
        })
    }

    struct ScriptedPersistence;

    impl AssignmentPersistence for ScriptedPersistence {
        fn record_intent(&mut self, current: &RoleAssignment, transition: &AssignmentTransition) -> error::Result<String> {
            let Step::Intent(result) = next_step("record_intent") else {
                panic!("record_intent called out of order");
            };
            assert_eq!(transition.previous_state, current.state);
            assert_eq!(transition.next.fencing_token, current.fencing_token);
            result.map(str::to_owned)
        }

        fn commit(
            &mut self,
            transition: &AssignmentTransition,
            intent_ref: &str,
            role_effect_ref: Option<&str>,
        ) -> error::Result<String> {
            let Step::Commit { effect_ref, result } = next_step("commit") else {
                panic!("commit called out of order");
            };
            assert_eq!(transition.next.fencing_token, TOKEN);
            assert_eq!(intent_ref, INTENT_REF);
            assert_eq!(role_effect_ref, effect_ref);
            result.map(str::to_owned)
        }
    }

    struct ScriptedLifecycle;

    impl ExtensionRoleLifecyclePort for ScriptedLifecycle {
        fn activate(&mut self, assignment: &RoleAssignment) -> RoleEffectResult {
            let Step::Activate(result) = next_step("activate") else {
                panic!("activate called out of order");
            };
            assert_eq!(assignment.state, AssignmentState::Active);
            assert_eq!(assignment.fencing_token, TOKEN);
            result.map(str::to_owned).map_err(|(message, effect_may_have_happened)| RoleEffectFailure {
                message: message.to_owned(),
                effect_may_have_happened,
            })
        }

        fn begin_drain(&mut self, _: &RoleAssignment) -> RoleEffectResult { panic!("unexpected begin_drain") }
        fn begin_replacement(&mut self, _: &RoleAssignment) -> RoleEffectResult { panic!("unexpected begin_replacement") }
        fn release(&mut self, _: &RoleAssignment) -> RoleEffectResult { panic!("unexpected release") }
        fn fail(&mut self, _: &RoleAssignment) -> RoleEffectResult { panic!("unexpected fail") }
        fn quarantine(&mut self, _: &RoleAssignment) -> RoleEffectResult { panic!("unexpected quarantine") }
    }

    pub fn assignment_transition(
        transition: &AssignmentTransition,
        intent_ref: &str,
        role_effect_ref: Option<&str>,
        persistence_ref: &str,
    ) -> error::Result<AssignmentEnvelope> {
        let Step::RejectProjection(failure) = next_step("canonical projection") else {
            panic!("canonical projection called out of order");
        };
        assert_eq!(transition.next.fencing_token, TOKEN);
        assert_eq!(intent_ref, INTENT_REF);
        assert_eq!(role_effect_ref, None);
        assert_eq!(persistence_ref, COMMIT_REF);
        Err(failure)
    }

    pub type Execution = Result<shell::AssignmentExecutionOutcome, Vec<AssignmentIssue>>;

    pub fn execute(state: AssignmentState, kind: AssignmentCommandKind, enforced_fencing_token: u64, steps: &'static [Step]) -> Execution {
        SCRIPT.with(|script| assert!(script.replace(steps).is_empty()));
        let result = shell::execute_assignment_command(
            &mut ScriptedPersistence,
            &mut ScriptedLifecycle,
            &RoleAssignment { state, fencing_token: TOKEN },
            &AssignmentCommand { kind },
            &AssignmentAuthoritySnapshot { enforced_fencing_token },
        );
        let unconsumed = SCRIPT.with(|script| script.replace(&[]));
        assert!(unconsumed.is_empty(), "unconsumed script: {unconsumed:?}");
        result
    }
}

use error::Failure;
use fabric_membership::shell::{AssignmentExecutionOutcome, AssignmentExecutionPhase, UncertainAssignmentExecution};
use fabric_membership::{
    AssignmentCommandKind, AssignmentIssue, AssignmentState, AssignmentTransition, COMMIT_REF, EFFECT_REF, Execution,
    INTENT_REF, RoleAssignment, Step, TOKEN, execute,
};
use AssignmentCommandKind::{Acknowledge, Activate, Assign, Reserve};
use AssignmentExecutionPhase::{CommitPersistence, IntentPersistence, RoleEffect};
use AssignmentState::{Acknowledged, Active, Assigned, Proposed, Reserved};

fn uncertain(
    execution: Execution,
    previous_state: AssignmentState,
    kind: AssignmentCommandKind,
    next_state: AssignmentState,
    phase: AssignmentExecutionPhase,
) -> UncertainAssignmentExecution {
    let Ok(AssignmentExecutionOutcome::Uncertain(outcome)) = execution else {
        panic!("expected uncertainty at {phase:?}, got {execution:?}");
    };
    assert_eq!(outcome.phase, phase);
    assert_eq!(outcome.transition, AssignmentTransition {
        previous_state,
        kind,
        next: RoleAssignment { state: next_state, fencing_token: TOKEN },
    });
    outcome
}

#[test]
fn stale_no_calls() {
    // Activation would be valid and effectful if this fencing token were current.
    assert_eq!(execute(Acknowledged, Activate, TOKEN + 1, &[]), Err(vec![
        AssignmentIssue::StaleFencingToken { expected: TOKEN + 1, actual: TOKEN },
    ]));
}

#[test]
fn invalid_transition_no_calls() {
    assert_eq!(execute(Assigned, Activate, TOKEN, &[]), Err(vec![
        AssignmentIssue::InvalidTransition { state: Assigned, command: Activate },
    ]));
}

#[test]
fn intent_failure_no_effect() {
    let result = execute(Acknowledged, Activate, TOKEN, &[Step::Intent(Err(Failure("intent write failed")))]);
    let outcome = uncertain(result, Acknowledged, Activate, Active, IntentPersistence);
    assert_eq!(outcome.message, "intent write failed");
    assert_eq!(outcome.intent_ref, None);
    assert_eq!(outcome.role_effect_ref, None);
    assert!(!outcome.effect_may_have_happened);
}

fn assert_activation_failure(steps: &'static [Step], message: &str, may_have_happened: bool) {
    let outcome = uncertain(execute(Acknowledged, Activate, TOKEN, steps), Acknowledged, Activate, Active, RoleEffect);
    assert_eq!(outcome.message, message);
    assert_eq!(outcome.intent_ref.as_deref(), Some(INTENT_REF));
    assert_eq!(outcome.role_effect_ref, None);
    assert_eq!(outcome.effect_may_have_happened, may_have_happened);
}

#[test]
fn definite_effect_failure() {
    assert_activation_failure(
        &[Step::Intent(Ok(INTENT_REF)), Step::Activate(Err(("activation refused", false)))],
        "activation refused",
        false,
    );
}

#[test]
fn uncertain_effect_failure() {
    assert_activation_failure(
        &[Step::Intent(Ok(INTENT_REF)), Step::Activate(Err(("activation timed out", true)))],
        "activation timed out",
        true,
    );
}

#[test]
fn effectful_commit_failure() {
    let result = execute(Acknowledged, Activate, TOKEN, &[
        Step::Intent(Ok(INTENT_REF)),
        Step::Activate(Ok(EFFECT_REF)),
        Step::Commit { effect_ref: Some(EFFECT_REF), result: Err(Failure("commit write failed")) },
    ]);
    let outcome = uncertain(result, Acknowledged, Activate, Active, CommitPersistence);
    assert_eq!(outcome.message, "commit write failed");
    assert_eq!(outcome.intent_ref.as_deref(), Some(INTENT_REF));
    assert_eq!(outcome.role_effect_ref.as_deref(), Some(EFFECT_REF));
    assert!(outcome.effect_may_have_happened);
}

#[test]
fn local_commit_failure() {
    let result = execute(Assigned, Acknowledge, TOKEN, &[
        Step::Intent(Ok(INTENT_REF)),
        Step::Commit { effect_ref: None, result: Err(Failure("commit write failed")) },
    ]);
    let outcome = uncertain(result, Assigned, Acknowledge, Acknowledged, CommitPersistence);
    assert_eq!(outcome.message, "commit write failed");
    assert_eq!(outcome.intent_ref.as_deref(), Some(INTENT_REF));
    assert_eq!(outcome.role_effect_ref, None);
    assert!(!outcome.effect_may_have_happened, "local commit error cannot imply a role effect");
}

#[test]
fn local_malformed_or_projection_failure() {
    let malformed = execute(Proposed, Reserve, TOKEN, &[
        Step::Intent(Ok(INTENT_REF)),
        Step::Commit { effect_ref: None, result: Ok("blake3:too-short") },
    ]);
    let projection = execute(Reserved, Assign, TOKEN, &[
        Step::Intent(Ok(INTENT_REF)),
        Step::Commit { effect_ref: None, result: Ok(COMMIT_REF) },
        Step::RejectProjection(Failure("fixture projection rejected")),
    ]);
    let malformed = uncertain(malformed, Proposed, Reserve, Reserved, CommitPersistence);
    let projection = uncertain(projection, Reserved, Assign, Assigned, CommitPersistence);
    assert!(malformed.message.contains("malformed") && malformed.message.contains("commit"));
    assert!(projection.message.contains("fixture projection rejected"));
    for outcome in [&malformed, &projection] {
        assert_eq!(outcome.intent_ref.as_deref(), Some(INTENT_REF));
        assert_eq!(outcome.role_effect_ref, None);
    }
    assert_eq!(
        (malformed.effect_may_have_happened, projection.effect_may_have_happened),
        (false, false),
        "neither malformed local commit evidence nor failed projection implies a role effect",
    );
}
