//! Enable resolves only to `Denied` or `DryRun`; disable, the rollback, is always permitted.

type Admission = super::Admission;
type Selection = super::Selection;

type Rollback = molten_fastpath_core::acceleration::ledger::RollbackEvidence;
type Posture = molten_fastpath_core::acceleration::blueprint::EnablementPosture;
type Denial = super::super::AccelerationDenial;
type Status = crate::fabric_consistency::ExecutionStatus;

#[derive(Debug, Default)]
struct RecordingEffects {
    rollbacks: Vec<Rollback>,
}

impl super::super::FastPathOperatorEffects for RecordingEffects {
    fn disable(&mut self, rollback: &Rollback) -> crate::failures::Result<String> {
        self.rollbacks.push(rollback.clone());
        Ok(super::test_ref(&format!("rollback-{}", self.rollbacks.len())))
    }
}

fn posture(enablement: Posture) -> super::super::AccelerationPosture {
    super::super::AccelerationPosture {
        enablement,
        rollback_posture_ref: "disable-acceleration-v1".to_owned(),
    }
}

type Mode = super::super::PreflightMode;

fn enable(
    selection: Selection,
    admission: Admission,
    is_active: bool,
    mode: Mode,
) -> super::super::AccelerationPreflight {
    let status = super::status(selection, admission, is_active);
    super::super::plan_enable_acceleration(&status, mode).expect("enable preflight")
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn enable_denies_live_and_production_selections() {
    let mut effects = RecordingEffects::default();
    for (selection, denial) in [
        (Selection::Live, Denial::LiveSelection),
        (Selection::Production, Denial::ProductionSelection),
    ] {
        for (admission, is_active, mode) in [
            (Admission::Denied, false, Mode::DryRun),
            (Admission::Denied, false, Mode::Apply),
            (Admission::Admitted, true, Mode::DryRun),
            (Admission::Admitted, true, Mode::Apply),
        ] {
            let preflight = enable(selection, admission, is_active, mode);
            assert_eq!(preflight.denial, Some(denial));
            let execution = super::super::execute_acceleration_action(&preflight, &mut effects).expect("denied enable");
            assert_eq!(execution.status, Status::Denied);
            assert_eq!(execution.action, crate::fabric_consistency::Action::EnableAcceleration);
            assert_eq!(execution.effect_ref, None);
        }
    }
    assert!(effects.rollbacks.is_empty());
}

// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn enable_dry_runs_only_for_an_admitted_active_loopback_harness() {
    let mut effects = RecordingEffects::default();
    let preflight = enable(Selection::ExperimentalLoopbackHarness, Admission::Admitted, true, Mode::DryRun);
    assert_eq!(preflight.denial, None);
    let execution = super::super::execute_acceleration_action(&preflight, &mut effects).expect("enable dry run");
    assert_eq!(execution.status, Status::DryRun);
    assert_eq!(execution.effect_ref, None);
    assert_eq!(execution.plan_ref, preflight.preflight_ref);
    crate::codec::validate_content_ref(&execution.execution_ref).expect("execution ref");

    for (selection, admission, is_active, mode, denial) in [
        (
            Selection::ExperimentalLoopbackHarness,
            Admission::Admitted,
            true,
            Mode::Apply,
            Denial::ApplyWithheld,
        ),
        (
            Selection::DeterministicSimulation,
            Admission::Admitted,
            true,
            Mode::DryRun,
            Denial::SelectionNotLiveHarness,
        ),
        (Selection::PureModel, Admission::Admitted, true, Mode::DryRun, Denial::SelectionNotLiveHarness),
        (
            Selection::ExperimentalLoopbackHarness,
            Admission::BaseOnly,
            false,
            Mode::DryRun,
            Denial::NotAdmitted,
        ),
        (
            Selection::ExperimentalLoopbackHarness,
            Admission::FallbackToBase,
            false,
            Mode::DryRun,
            Denial::NotAdmitted,
        ),
        (
            Selection::ExperimentalLoopbackHarness,
            Admission::Admitted,
            false,
            Mode::DryRun,
            Denial::ServiceInactive,
        ),
    ] {
        let preflight = enable(selection, admission, is_active, mode);
        assert_eq!(preflight.denial, Some(denial));
        let execution = super::super::execute_acceleration_action(&preflight, &mut effects).expect("denied enable");
        assert_eq!(execution.status, Status::Denied);
    }
    assert!(effects.rollbacks.is_empty());
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn disable_is_permitted_from_every_posture() {
    let mut effects = RecordingEffects::default();
    for enablement in [Posture::Enabled, Posture::Disabled] {
        let dry_run = super::super::plan_disable_acceleration(&posture(enablement), Mode::DryRun, "operator-rollback")
            .expect("disable dry run preflight");
        assert_eq!(dry_run.denial, None);
        let previewed = super::super::execute_acceleration_action(&dry_run, &mut effects).expect("disable dry run");
        assert_eq!((previewed.status, previewed.effect_ref), (Status::DryRun, None));

        let preflight = super::super::plan_disable_acceleration(&posture(enablement), Mode::Apply, "operator-rollback")
            .expect("disable preflight");
        let applied = super::super::execute_acceleration_action(&preflight, &mut effects).expect("disable");
        assert_eq!(applied.status, Status::Applied);
        assert_eq!(applied.action, crate::fabric_consistency::Action::DisableAcceleration);
        assert_eq!(applied.effect_ref, Some(super::test_ref(&format!("rollback-{}", effects.rollbacks.len()))));
        let rollback = effects.rollbacks.last().expect("recorded rollback");
        assert_eq!((rollback.from, rollback.to), (enablement, Posture::Disabled));
        assert_eq!(rollback.reason_ref, "operator-rollback");
    }
    assert_eq!(effects.rollbacks.len(), 2);

    super::super::plan_disable_acceleration(&posture(Posture::Enabled), Mode::Apply, " ").expect_err("empty reason");
    let mut unnamed = posture(Posture::Enabled);
    unnamed.rollback_posture_ref.clear();
    super::super::plan_disable_acceleration(&unnamed, Mode::Apply, "operator-rollback").expect_err("empty posture");
}

// r[verify molten.consensus.fast_path_acceleration.nonclaims]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn enable_and_disable_refuse_substituted_receipts_and_tampered_preflights() {
    let mut effects = RecordingEffects::default();
    let mut status = super::status(Selection::ExperimentalLoopbackHarness, Admission::Admitted, true);
    status.production_admission_ref = super::test_ref("substituted-receipt");
    super::super::plan_enable_acceleration(&status, Mode::DryRun).expect_err("substituted status receipt");

    let mut rebound = enable(Selection::ExperimentalLoopbackHarness, Admission::Admitted, true, Mode::DryRun);
    rebound.subject = super::super::AccelerationSubject::Enable {
        evidence_ref: super::test_ref("ledger"),
        production_admission_ref: super::test_ref("substituted-receipt"),
    };
    rebound.preflight_ref =
        super::super::toggle::preflight_ref(rebound.dry_run, rebound.denial, &rebound.subject).expect("rebound ref");
    let error = super::super::execute_acceleration_action(&rebound, &mut effects).expect_err("substituted receipt");
    assert!(error.to_string().contains("production denial"));

    let mut cleared = enable(Selection::Production, Admission::Denied, false, Mode::DryRun);
    cleared.denial = None;
    let error = super::super::execute_acceleration_action(&cleared, &mut effects).expect_err("cleared denial");
    assert!(error.to_string().contains("identity mismatch"));

    let mut flipped =
        super::super::plan_disable_acceleration(&posture(Posture::Enabled), Mode::DryRun, "operator-rollback")
            .expect("disable preflight");
    flipped.dry_run = false;
    super::super::execute_acceleration_action(&flipped, &mut effects).expect_err("flipped dry run");
    assert!(effects.rollbacks.is_empty());
}
