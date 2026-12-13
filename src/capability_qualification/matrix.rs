//! Test-only readback of the checked-in `tests/evidence-matrix.ncl` rows, so
//! tests can require that each row's refs are exactly what its named test or
//! producer actually computes. The pure parser lives in
//! `molten_service_hardening_shell::evidence_matrix`.

pub(crate) use molten_service_hardening_shell::evidence_matrix::Entry;
pub(crate) use molten_service_hardening_shell::evidence_matrix::entries;
pub(crate) use molten_service_hardening_shell::evidence_matrix::entry;

/// The checked-in row of one native producer scenario.
pub(crate) fn scenario_entry(scenario: super::Scenario) -> Entry {
    entry(&format!("--scenario {} ", scenario.id()))
}

/// Run one fixed scenario once through the actual runtime path and require
/// that it passes, reads back, and reproduces exactly the runtime-artifact ref
/// checked into its matrix row. The row was computed by earlier independent
/// executions, so equality is also the cross-process determinism check.
pub(crate) fn assert_scenario_bound(scenario: super::Scenario) -> preserves::IOValue {
    let programs = super::Programs::test_harness();
    let (artifact, decision) = super::runtime_artifact(scenario, &programs).expect("actual runtime execution");
    assert_eq!(
        decision,
        "pass",
        "{} artifact: {}",
        scenario.id(),
        crate::codec::to_text(&artifact).unwrap_or_default()
    );
    if !scenario.is_harness() {
        super::products::verify_observation(scenario, &artifact).expect("product observation readback");
    }
    let actual = crate::codec::canonical_hash(&artifact).expect("runtime artifact ref");
    assert_eq!(
        scenario_entry(scenario).receipt_ref,
        actual,
        "{} runtime artifact differs from its checked-in evidence-matrix row",
        scenario.id()
    );
    artifact
}
