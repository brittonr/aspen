//! The synthetic production cohort the verdict tests mutate. Test-only: no real environment,
//! receipt, benchmark, or operator approval is represented here.

type Issue = crate::acceleration::verdict::ProductionIssue;
type Class = crate::acceleration::verdict::ProductionEvidenceClass;
type Decision = crate::acceleration::verdict::ProductionDecision;
type Admission = crate::acceleration::warrant::BaseProductionAdmission;
pub(super) type Mutation = fn(&mut Cohort);

pub(super) const ENVIRONMENT: &str = "synthetic-production-environment";
pub(super) const DESCRIPTOR_REF: &str = "blake3:synthetic-acceleration-descriptor";
pub(super) const APPROVED_AT: u64 = 1_000_000;
pub(super) const DAY: u64 = 24 * 60 * 60;
pub(super) const OTHER: &str = "blake3:another";
const FAILURE_MODEL: &str = "blake3:synthetic-crash-stop-failure-model";
const THRESHOLDS: &str = "blake3:synthetic-accepted-thresholds";

/// One synthetic production cohort; `rebind` re-reviews its refs after a mutation, so each case
/// isolates the reason it plants.
pub(super) struct Cohort {
    pub(super) descriptor: crate::acceleration::blueprint::AccelerationDescriptor,
    pub(super) descriptor_ref: alloc::string::String,
    pub(super) base: Admission,
    pub(super) evidence: Option<crate::acceleration::verdict::ProductionEvidence>,
    pub(super) benchmark: Option<crate::acceleration::verdict::BenchmarkDecision>,
    pub(super) approval: Option<crate::acceleration::verdict::OperatorApprovalReceipt>,
    pub(super) rollback_ref: alloc::string::String,
    pub(super) evaluated_at: Option<u64>,
}

pub(super) fn receipt() -> crate::acceleration::warrant::BaseProductionReceipt {
    crate::acceleration::warrant::BaseProductionReceipt {
        decision_ref: "blake3:synthetic-base-decision".to_owned(),
        base: super::super::fixtures::base_identity(),
        environment_ref: ENVIRONMENT.to_owned(),
    }
}

fn evidence(
    declared: crate::acceleration::blueprint::EvidenceRefs,
) -> crate::acceleration::verdict::ProductionEvidence {
    let refs = crate::acceleration::verdict::required_production_evidence()
        .iter()
        .map(|class| (*class, alloc::format!("blake3:synthetic-{class:?}")))
        .chain([
            (Class::HazardModel, declared.model_run_ref),
            (Class::Simulation, declared.simulation_ref.unwrap_or_default()),
            (Class::ConflictDomain, declared.conflict_fixtures_ref),
        ])
        .collect();
    crate::acceleration::verdict::ProductionEvidence {
        environment_ref: ENVIRONMENT.to_owned(),
        failure_model_ref: FAILURE_MODEL.to_owned(),
        refs,
    }
}

fn benchmark() -> crate::acceleration::verdict::BenchmarkDecision {
    crate::acceleration::verdict::BenchmarkDecision {
        verdict_ref: "blake3:synthetic-benchmark-verdict".to_owned(),
        descriptor_ref: DESCRIPTOR_REF.to_owned(),
        environment_ref: ENVIRONMENT.to_owned(),
        thresholds_ref: THRESHOLDS.to_owned(),
        non_regression: crate::acceleration::verdict::ThresholdOutcome::Met,
        benefit: crate::acceleration::verdict::ThresholdOutcome::Met,
        thresholds: crate::acceleration::ledger::ThresholdStatus::Accepted,
        environment: crate::acceleration::ledger::BenchmarkEnvironment::RttBound,
    }
}

fn approval() -> crate::acceleration::verdict::OperatorApprovalReceipt {
    crate::acceleration::verdict::OperatorApprovalReceipt {
        approval_ref: "blake3:synthetic-operator-approval".to_owned(),
        operator_id: "synthetic-operator".to_owned(),
        policy_ref: THRESHOLDS.to_owned(),
        descriptor_ref: DESCRIPTOR_REF.to_owned(),
        environment: ENVIRONMENT.to_owned(),
        failure_model_ref: FAILURE_MODEL.to_owned(),
        evidence_refs: alloc::vec::Vec::new(),
        approved_at: APPROVED_AT,
        expires_at: APPROVED_AT + 30 * DAY,
    }
}

impl Cohort {
    pub(super) fn bound() -> Self {
        let mut descriptor = super::super::fixtures::descriptor(crate::tests::support::THREE_NODES);
        descriptor.environment.environment_ref = ENVIRONMENT.to_owned();
        descriptor.environment.selection = crate::envelope::SelectionMode::Production;
        descriptor.evidence.simulation_ref = Some("blake3:acceleration-simulation".to_owned());
        let mut cohort = Self {
            evidence: Some(evidence(descriptor.evidence.clone())),
            rollback_ref: descriptor.rollback_posture_ref.clone(),
            descriptor,
            descriptor_ref: DESCRIPTOR_REF.to_owned(),
            base: Admission::Receipted(receipt()),
            benchmark: Some(benchmark()),
            approval: Some(approval()),
            evaluated_at: Some(APPROVED_AT + DAY),
        };
        cohort.rebind();
        cohort
    }

    /// The approval reviews exactly the refs presented now.
    pub(super) fn rebind(&mut self) {
        let evidence = self.evidence.iter().flat_map(|evidence| evidence.refs.values().cloned());
        let verdict = self.benchmark.iter().map(|verdict| verdict.verdict_ref.clone());
        let base = match &self.base {
            Admission::Receipted(receipt) => Some(receipt.decision_ref.clone()),
            Admission::Denied(_) => None,
        };
        let reviewed: alloc::collections::BTreeSet<_> =
            evidence.chain(verdict).chain(base).chain([self.rollback_ref.clone()]).collect();
        if let Some(approval) = self.approval.as_mut() {
            approval.evidence_refs = reviewed.into_iter().collect();
        }
    }

    pub(super) fn decide(&self) -> Decision {
        let input = crate::acceleration::verdict::ProductionInput {
            request: crate::acceleration::verdict::ProductionRequest {
                descriptor: &self.descriptor,
                descriptor_ref: &self.descriptor_ref,
                evaluated_at: self.evaluated_at,
            },
            base_receipt: &self.base,
            evidence: self.evidence.as_ref(),
            benchmark_verdict: self.benchmark.as_ref(),
            approval: self.approval.as_ref(),
            rollback_ref: &self.rollback_ref,
        };
        crate::acceleration::verdict::decide_production(&input)
    }

    pub(super) fn approval(&mut self) -> &mut crate::acceleration::verdict::OperatorApprovalReceipt {
        self.approval.as_mut().expect("bound cohort carries an approval")
    }

    pub(super) fn evidence(&mut self) -> &mut crate::acceleration::verdict::ProductionEvidence {
        self.evidence.as_mut().expect("bound cohort carries evidence")
    }

    pub(super) fn benchmark(&mut self) -> &mut crate::acceleration::verdict::BenchmarkDecision {
        self.benchmark.as_mut().expect("bound cohort carries a benchmark verdict")
    }
}

/// Each mutation, rebound, denies with exactly its own reasons.
pub(super) fn assert_denials(cases: &[(Mutation, &[Issue])]) {
    for (mutate, expected) in cases {
        let mut cohort = Cohort::bound();
        mutate(&mut cohort);
        cohort.rebind();
        assert_eq!(cohort.decide(), Decision::Denied(expected.to_vec()));
    }
}

/// Moves every input of the cohort to `environment`, so only the environment itself can deny.
pub(super) fn relocate(cohort: &mut Cohort, environment: &str) {
    cohort.descriptor.environment.environment_ref = environment.to_owned();
    cohort.evidence().environment_ref = environment.to_owned();
    cohort.benchmark().environment_ref = environment.to_owned();
    cohort.approval().environment = environment.to_owned();
    cohort.base = Admission::Receipted(crate::acceleration::warrant::BaseProductionReceipt {
        environment_ref: environment.to_owned(),
        ..receipt()
    });
}
