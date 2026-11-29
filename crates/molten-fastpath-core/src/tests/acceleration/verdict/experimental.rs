//! Operator decision D1 (2026-11-29): the experimental loopback harness selection exists only
//! under `test-fixtures`, admits only on the loopback experimental environment, and is absent from
//! every build without that feature, where every live-capable selection still denies.

type Decision = crate::acceleration::compose::AccelerationDecision;
type Mode = crate::envelope::SelectionMode;

const THREE: usize = crate::tests::support::THREE_NODES;
const LOOPBACK: &str = crate::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT;

/// A descriptor selected under `mode` and its matching group, both in `environment`.
fn selected(
    mode: Mode,
    environment: &str,
) -> (
    crate::acceleration::blueprint::AccelerationDescriptor,
    crate::acceleration::compose::GroupObservation,
) {
    let mut descriptor = super::super::fixtures::descriptor(THREE);
    descriptor.environment.selection = mode;
    descriptor.environment.environment_ref = environment.to_owned();
    descriptor.evidence.simulation_ref = Some("blake3:acceleration-simulation".to_owned());
    let mut group = super::super::fixtures::group(THREE);
    group.environment_ref = environment.to_owned();
    (descriptor, group)
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[cfg(feature = "test-fixtures")]
#[test]
fn the_harness_selection_admits_only_on_loopback() {
    let (loopback, group) = selected(Mode::ExperimentalLoopbackHarness, LOOPBACK);
    let admitted = super::super::fixtures::admit(&loopback, &group);
    let Decision::Admitted(composite) = &admitted else {
        panic!("the loopback harness selection must admit: {admitted:?}");
    };
    assert_eq!(composite.selection, Mode::ExperimentalLoopbackHarness);
    assert!(admitted.emits_fast_path_traffic());

    let (elsewhere, group) = selected(Mode::ExperimentalLoopbackHarness, super::synthetic::ENVIRONMENT);
    assert_eq!(
        super::super::fixtures::admit(&elsewhere, &group),
        Decision::Denied(vec![crate::acceleration::compose::CompatibilityIssue::ExperimentalHarnessOffLoopback])
    );
}

/// The model profile stays model-only: it denies the harness selection like any live selection.
// r[verify molten.consensus.fast_path_model.profile]
#[cfg(feature = "test-fixtures")]
#[test]
fn the_model_profile_denies_the_harness_selection() {
    let mut profile = crate::tests::support::profile(THREE);
    profile.selection = Mode::ExperimentalLoopbackHarness;
    let issues = crate::envelope::validate_profile(&profile).issues;
    assert!(issues.contains(&crate::envelope::ProfileIssue::LiveSelectionDenied), "{issues:?}");
}

/// The match below has no wildcard, so this test compiles only while the four production-build
/// selections are the only ones; each live-capable one still denies on the loopback environment.
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[cfg(not(feature = "test-fixtures"))]
#[test]
fn no_harness_selection_exists_without_test_fixtures() {
    let is_live_capable = |mode: Mode| match mode {
        Mode::PureModel | Mode::DeterministicSimulation => false,
        Mode::Live | Mode::Production => true,
    };
    let modes = [
        Mode::PureModel,
        Mode::DeterministicSimulation,
        Mode::Live,
        Mode::Production,
    ];
    for mode in modes.into_iter().filter(|mode| is_live_capable(*mode)) {
        let (descriptor, group) = selected(mode, LOOPBACK);
        let decision = super::super::fixtures::admit(&descriptor, &group);
        assert!(matches!(decision, Decision::Denied(_)), "{decision:?}");
    }
}
