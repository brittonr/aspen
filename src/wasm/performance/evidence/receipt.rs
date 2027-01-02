pub const PERFORMANCE_RECEIPT_SCHEMA: &str = "molten.wasm-component-performance-receipt.v1";
const MAX_PERFORMANCE_RECEIPT_REFS: usize = 128;
const MAX_RECEIPT_VALIDATION_BLOCKERS: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptInput {
    pub run: super::super::model::BenchmarkRun,
    pub comparison_peer_run: Option<super::super::model::BenchmarkRun>,
    pub comparison: Option<super::super::model::BenchmarkComparison>,
    pub optimization_profile_ref: String,
    pub mantle_evidence_refs: Vec<String>,
    pub valence_evidence_refs: Vec<String>,
    pub conformance_receipt_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub input: ReceiptInput,
    pub evidence_role: super::super::model::EvidenceRole,
    pub non_claims: Vec<String>,
    pub receipt_ref: String,
}

pub fn build_receipt(mut input: ReceiptInput) -> super::super::model::Result<Receipt> {
    normalize_input(&mut input);
    validate_receipt_input(&input)?;
    let mut receipt = Receipt {
        input,
        evidence_role: super::super::model::EvidenceRole::RecordedOnly,
        non_claims: super::super::profile::PERFORMANCE_NON_CLAIMS.iter().map(|value| (*value).to_string()).collect(),
        receipt_ref: String::new(),
    };
    receipt.receipt_ref = crate::codec::canonical_hash(&receipt_value(&receipt))
        .map_err(|error| super::super::model::Denial::new(format!("performance receipt hashing failed: {error}")))?;
    Ok(receipt)
}

pub fn validate_receipt(receipt: &Receipt) -> super::super::model::Result<()> {
    validate_receipt_input(&receipt.input)?;
    if receipt.evidence_role != super::super::model::EvidenceRole::RecordedOnly {
        return Err(super::super::model::Denial::new("performance receipt evidence role is not recorded-only"));
    }
    let expected_non_claims = super::super::profile::PERFORMANCE_NON_CLAIMS
        .iter()
        .map(|value| (*value).to_string())
        .collect::<Vec<_>>();
    if receipt.non_claims != expected_non_claims {
        return Err(super::super::model::Denial::new("performance receipt changes required non-claims"));
    }
    let expected = crate::codec::canonical_hash(&receipt_value(receipt))
        .map_err(|error| super::super::model::Denial::new(format!("performance receipt hashing failed: {error}")))?;
    if receipt.receipt_ref != expected {
        return Err(super::super::model::Denial::new("performance receipt identity is stale or tampered"));
    }
    Ok(())
}

pub fn validate_receipt_against(receipt: &Receipt, expected_input: &ReceiptInput) -> super::super::model::Result<()> {
    validate_receipt(receipt)?;
    let expected = build_receipt(expected_input.clone())?;
    if receipt != &expected {
        return Err(super::super::model::Denial::new(
            "performance receipt differs from the independently derived run or comparison",
        ));
    }
    Ok(())
}

pub fn receipt_value(receipt: &Receipt) -> preserves::IOValue {
    let run = &receipt.input.run;
    let phases = phase_values(run);
    debug_assert_eq!(phases.len(), run.phases.len());
    debug_assert!(!run.run_ref.is_empty());
    crate::codec::record("wasm-component-performance-receipt-v1", vec![
        crate::codec::record("schema", vec![crate::codec::string(PERFORMANCE_RECEIPT_SCHEMA)]),
        crate::codec::record("evidence-role", vec![crate::codec::string(receipt.evidence_role.as_str())]),
        crate::codec::record("suite-ref", vec![crate::codec::string(&run.suite_ref)]),
        crate::codec::record("run-ref", vec![crate::codec::string(&run.run_ref)]),
        crate::codec::record("benchmark-ref", vec![crate::codec::string(&run.benchmark_ref)]),
        crate::codec::record("consumer", vec![crate::codec::string(run.consumer.as_str())]),
        crate::codec::record("source-component-ref", vec![crate::codec::string(&run.source_component_ref)]),
        crate::codec::record("component-ref", vec![crate::codec::string(&run.component_ref)]),
        crate::codec::record("component-profile-ref", vec![crate::codec::string(&run.component_profile_ref)]),
        crate::codec::record("performance-profile-ref", vec![crate::codec::string(&run.performance_profile_ref)]),
        crate::codec::record("engine-cohort-ref", vec![crate::codec::string(&run.engine_cohort_ref)]),
        crate::codec::record("engine-artifact-ref", vec![crate::codec::string(&run.engine_artifact_ref)]),
        crate::codec::record("runner-artifact-ref", vec![crate::codec::string(&run.runner_artifact_ref)]),
        crate::codec::record("runtime-configuration-ref", vec![crate::codec::string(&run.runtime_configuration_ref)]),
        crate::codec::record("target", vec![crate::codec::string(&run.target)]),
        crate::codec::record("host-class-ref", vec![crate::codec::string(&run.host_class_ref)]),
        crate::codec::record("measurement", vec![crate::codec::string(&run.measurement)]),
        crate::codec::record("resource-envelope-ref", vec![crate::codec::string(&run.resource_envelope_ref)]),
        crate::codec::record("recorded-effect-refs", vec![super::encoding::strings(&run.recorded_effect_refs)]),
        crate::codec::record("phases", vec![crate::codec::sequence(phases)]),
        crate::codec::record("comparison-peer-run", vec![super::encoding::optional_run(
            receipt.input.comparison_peer_run.as_ref(),
        )]),
        crate::codec::record("comparison-peer-run-ref", vec![super::encoding::optional_ref(
            receipt.input.comparison_peer_run.as_ref().map(|run| run.run_ref.as_str()),
        )]),
        crate::codec::record("comparison-ref", vec![super::encoding::optional_ref(
            receipt.input.comparison.as_ref().map(|comparison| comparison.comparison_ref.as_str()),
        )]),
        crate::codec::record("optimization-profile-ref", vec![crate::codec::string(
            &receipt.input.optimization_profile_ref,
        )]),
        crate::codec::record("mantle-evidence-refs", vec![super::encoding::strings(
            &receipt.input.mantle_evidence_refs,
        )]),
        crate::codec::record("valence-evidence-refs", vec![super::encoding::strings(
            &receipt.input.valence_evidence_refs,
        )]),
        crate::codec::record("conformance-receipt-refs", vec![super::encoding::strings(
            &receipt.input.conformance_receipt_refs,
        )]),
        crate::codec::record("non-claims", vec![super::encoding::strings(&receipt.non_claims)]),
    ])
}

fn phase_values(run: &super::super::model::BenchmarkRun) -> Vec<preserves::IOValue> {
    run.phases
        .iter()
        .map(|phase| {
            let samples = phase
                .samples
                .iter()
                .map(|sample| {
                    crate::codec::record("sample", vec![
                        crate::codec::u64_value(u64::from(sample.process)),
                        crate::codec::u64_value(u64::from(sample.iteration)),
                        crate::codec::u64_value(sample.count),
                    ])
                })
                .collect();
            crate::codec::record("phase", vec![
                crate::codec::string(phase.phase.as_str()),
                crate::codec::string(&phase.event),
                crate::codec::sequence(samples),
            ])
        })
        .collect()
}

pub fn receipt_summary(receipt: &Receipt) -> String {
    let comparison = receipt.input.comparison.as_ref().map_or("recorded-run", |_| "recorded-comparison");
    format!(
        "Wasm component performance {comparison} suite={} run={} receipt={} role=recorded-only (non-normative)",
        receipt.input.run.suite_ref, receipt.input.run.run_ref, receipt.receipt_ref
    )
}

fn validate_receipt_input(input: &ReceiptInput) -> super::super::model::Result<()> {
    super::super::comparison::validate_benchmark_run(&input.run)?;
    debug_assert!(!input.run.run_ref.is_empty());
    if let Some(peer) = &input.comparison_peer_run {
        super::super::comparison::validate_benchmark_run(peer)?;
    }
    let profile = super::super::profile::supported()?;
    let expected_profile_ref = super::super::profile::r#ref(&profile);
    let mut blockers = Vec::with_capacity(MAX_RECEIPT_VALIDATION_BLOCKERS);
    if input.run.performance_profile_ref != expected_profile_ref
        || input
            .comparison_peer_run
            .as_ref()
            .is_some_and(|peer| peer.performance_profile_ref != expected_profile_ref)
    {
        blockers.push("performance receipt run uses an unsupported performance profile".to_string());
    }
    if !super::super::model::valid_content_ref(&input.optimization_profile_ref) {
        blockers.push("performance receipt optimization profile ref is malformed".to_string());
    }
    for (label, refs) in [
        ("Mantle", &input.mantle_evidence_refs),
        ("Valence", &input.valence_evidence_refs),
        ("conformance", &input.conformance_receipt_refs),
    ] {
        if refs.len() > MAX_PERFORMANCE_RECEIPT_REFS || !super::super::model::valid_ref_collection(refs) {
            blockers.push(format!("performance receipt {label} refs are missing, malformed, duplicate, or over bound"));
        }
    }
    match (&input.comparison, &input.comparison_peer_run) {
        (Some(comparison), Some(peer)) => {
            if comparison.comparison_ref != super::super::comparison::benchmark_ref(comparison) {
                blockers.push("performance comparison identity does not match its canonical fields".to_string());
            }
            let runs = if comparison.baseline_run_ref == input.run.run_ref
                && comparison.candidate_run_ref == peer.run_ref
            {
                Some((&input.run, peer))
            } else if comparison.baseline_run_ref == peer.run_ref && comparison.candidate_run_ref == input.run.run_ref {
                Some((peer, &input.run))
            } else {
                None
            };
            match runs {
                Some((baseline, candidate)) => {
                    match super::super::comparison::compare_benchmark_runs(&profile, baseline, candidate)? {
                        super::super::model::ComparisonDecision::Comparable(expected) if &expected == comparison => {}
                        super::super::model::ComparisonDecision::Comparable(_) => blockers
                            .push("performance comparison differs from independently recomputed samples".to_string()),
                        super::super::model::ComparisonDecision::Incompatible { .. } => {
                            blockers.push("performance comparison links runs that are not comparable".to_string())
                        }
                    }
                }
                None => blockers
                    .push("performance comparison does not bind the recorded run and its exact peer run".to_string()),
            }
        }
        (Some(_), None) => blockers.push("performance comparison omits its exact peer run".to_string()),
        (None, Some(_)) => blockers.push("performance receipt includes a peer run without a comparison".to_string()),
        (None, None) => {}
    }
    if blockers.is_empty() {
        debug_assert!(blockers.is_empty());
        Ok(())
    } else {
        Err(super::super::model::Denial::from_blockers(blockers))
    }
}

fn normalize_input(input: &mut ReceiptInput) {
    input.mantle_evidence_refs = super::super::model::sorted_unique(&input.mantle_evidence_refs);
    input.valence_evidence_refs = super::super::model::sorted_unique(&input.valence_evidence_refs);
    input.conformance_receipt_refs = super::super::model::sorted_unique(&input.conformance_receipt_refs);
}
