//! The shell binding of the base production-admission port: it denies today, and an admitted base
//! decision, synthesized here only, still leaves production acceleration denied.

use molten_fastpath_core::acceleration::warrant::BaseProductionAdmissionPort;

type ProductionDecision = molten_coordination_core::registry::ConsensusEngineProductionAdmissionDecision;
type BaseIdentity = molten_fastpath_core::acceleration::blueprint::BaseEngineIdentity;
type AccelerationDecision = molten_fastpath_core::acceleration::compose::AccelerationDecision;
type CompatibilityIssue = molten_fastpath_core::acceleration::compose::CompatibilityIssue;
type BaseProductionAdmission = molten_fastpath_core::acceleration::warrant::BaseProductionAdmission;
type BaseProductionDenial = molten_fastpath_core::acceleration::warrant::BaseProductionDenial;
type Request<'a> = molten_fastpath_core::acceleration::warrant::BaseProductionAdmissionRequest<'a>;
type SelectionMode = super::super::SelectionMode;

const REGISTERED: super::super::RegisteredBaseProduction = super::super::RegisteredBaseProduction;
const ENVIRONMENT: &str = super::fixtures::ENVIRONMENT;
const SYNTHETIC_DECISION_REF: &str = "blake3:synthetic-admitted-production-decision";

/// A test-only port over a caller-supplied decision; no production artifact holds one.
struct DecidedBy(ProductionDecision);

impl BaseProductionAdmissionPort for DecidedBy {
    fn decide(&self, request: &Request<'_>) -> BaseProductionAdmission {
        super::super::base_production_admission(&self.0, request)
    }
}

fn denial() -> ProductionDecision {
    crate::fabric_consistency::raft::production_admission_decision().expect("production decision")
}

/// The shell's denial rewritten as an admission for `environment`: the decision a committed
/// policy produces on the startup source binding it names, which nothing outside this test
/// fabricates.
fn admitted_for(environment: &str) -> ProductionDecision {
    ProductionDecision {
        receipt_ref: SYNTHETIC_DECISION_REF.to_owned(),
        decision: molten_coordination_core::registry::ENGINE_DECISION_PASS.to_owned(),
        environment: environment.to_owned(),
        policy_ref: Some("blake3:synthetic-environment-policy".to_owned()),
        source_binding_ref: Some("blake3:synthetic-startup-source-binding".to_owned()),
        diagnostics: Vec::new(),
        ..denial()
    }
}

fn request_for<'a>(base: &'a BaseIdentity) -> Request<'a> {
    Request {
        base,
        environment_ref: ENVIRONMENT,
    }
}

/// Composite admission feeds the acceleration's own production verdict no descriptor ref,
/// evidence, benchmark verdict, or operator approval, so it denies with those reasons plus `base`.
fn unadmitted_production(base: Option<CompatibilityIssue>) -> AccelerationDecision {
    let verdict = [
        molten_fastpath_core::acceleration::verdict::ProductionIssue::EmptyDescriptorRef,
        molten_fastpath_core::acceleration::verdict::ProductionIssue::EvidenceMissing,
        molten_fastpath_core::acceleration::verdict::ProductionIssue::BenchmarkVerdictMissing,
        molten_fastpath_core::acceleration::verdict::ProductionIssue::ApprovalMissing,
    ];
    AccelerationDecision::Denied(
        verdict.into_iter().map(CompatibilityIssue::AccelerationProduction).chain(base).collect(),
    )
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn the_registered_port_denies_production_acceleration_today() {
    assert_eq!(
        molten_fastpath_core::acceleration::blueprint::LIVE_RAFT_ALGORITHM_PROFILE,
        crate::fabric_consistency::raft::LIVE_RAFT_ALGORITHM_PROFILE
    );
    assert_eq!(
        molten_fastpath_core::acceleration::blueprint::LIVE_RAFT_IMPLEMENTATION_PROFILE,
        crate::fabric_consistency::raft::LIVE_RAFT_IMPLEMENTATION_PROFILE
    );
    let decision = denial();
    assert!(!decision.is_admitted());
    let base = super::fixtures::base_identity(&decision.descriptor_ref);
    assert_eq!(
        REGISTERED.decide(&request_for(&base)),
        BaseProductionAdmission::Denied(BaseProductionDenial::DecisionDenied)
    );
    let production = super::fixtures::descriptor(&decision.descriptor_ref, SelectionMode::Production);
    assert_eq!(
        super::fixtures::admit(&production, &REGISTERED),
        unadmitted_production(Some(CompatibilityIssue::BaseNotProductionAdmitted))
    );
    let simulation = super::fixtures::descriptor(&decision.descriptor_ref, SelectionMode::DeterministicSimulation);
    let simulated = super::fixtures::admit(&simulation, &REGISTERED);
    assert!(simulated.emits_fast_path_traffic(), "{simulated:?}");
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn a_decision_about_another_base_engine_is_no_receipt() {
    let mut other = super::fixtures::base_identity(&denial().descriptor_ref);
    other.implementation_profile = "another-raft-implementation".to_owned();
    for port in [DecidedBy(denial()), DecidedBy(admitted_for(ENVIRONMENT))] {
        assert_eq!(
            port.decide(&request_for(&other)),
            BaseProductionAdmission::Denied(BaseProductionDenial::DecisionReceiptUnavailable)
        );
    }
}

/// The acceleration's own production verdict (task 16 of `add-consensus-fast-path-acceleration`)
/// receives no evidence, benchmark verdict, or approval from composite admission, so a receipted
/// base is necessary but never sufficient.
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn a_synthetic_admitted_decision_still_leaves_production_acceleration_denied() {
    let admitted = admitted_for(ENVIRONMENT);
    assert!(admitted.is_admitted());
    let production = super::fixtures::descriptor(&admitted.descriptor_ref, SelectionMode::Production);
    let BaseProductionAdmission::Receipted(receipt) =
        DecidedBy(admitted.clone()).decide(&request_for(&production.base))
    else {
        panic!("an admitted decision must yield a receipt");
    };
    assert_eq!(receipt.decision_ref, SYNTHETIC_DECISION_REF);
    assert_eq!(receipt.base, production.base);
    assert_eq!(receipt.environment_ref, ENVIRONMENT);
    assert_eq!(super::fixtures::admit(&production, &DecidedBy(admitted)), unadmitted_production(None));

    let elsewhere = DecidedBy(admitted_for("another-environment"));
    let repinned = super::fixtures::descriptor("blake3:another-descriptor", SelectionMode::Production);
    for (descriptor, port) in [
        (&production, &elsewhere),
        (&repinned, &DecidedBy(admitted_for(ENVIRONMENT))),
    ] {
        assert_eq!(
            super::fixtures::admit(descriptor, port),
            unadmitted_production(Some(CompatibilityIssue::BaseProductionReceiptMismatch))
        );
    }
}
