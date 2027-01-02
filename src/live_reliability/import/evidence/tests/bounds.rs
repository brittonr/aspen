//! Import bounds follow register profile admission: every admitted profile can import, and only
//! values beyond the admission caps deny as `Bounds`.

const MAX_ENDPOINTS: usize = molten_reliability_model_core::profile::MAX_ENDPOINTS;
const MAX_EVIDENCE_BYTES: u64 = molten_reliability_model_core::profile::MAX_EVIDENCE_BYTES;
const MAX_EVIDENCE_EVENTS: u32 = molten_reliability_model_core::profile::MAX_EVIDENCE_EVENTS;
const MAX_RECOVERY_TIMEOUT_MS: u64 = molten_reliability_model_core::profile::MAX_RECOVERY_TIMEOUT_MS;

const CATCH_UP: &str = include_str!("../../../../../config/live-reliability/catch-up.ncl");
const CONTRACTS: &str = include_str!("../../../../../config/live-reliability/contracts.ncl");

fn issue(expected: &super::super::Expected, evidence: &super::super::Observed) -> Option<super::super::Issue> {
    super::super::import(expected, evidence).err()
}

fn widened<T: TryInto<usize>>(cap: T) -> usize {
    cap.try_into().unwrap_or_else(|_| panic!("admission cap fits usize"))
}

// r[verify molten.testing.live_reliability_import_bounds]
#[test]
fn catch_up_workload_imports_as_bounded_valid() {
    for line in [
        "operations = 3072,",
        "timeout_ms = 60000,",
        "max_events = 8192,",
        "max_bytes = 16777216,",
    ] {
        assert!(CATCH_UP.contains(line), "catch-up.ncl no longer states {line}");
    }
    let (expected, evidence) = super::support::fixture_for(super::support::catch_up_profile());
    assert_eq!(
        (expected.max_events, expected.max_witness_bytes, expected.max_recovery_ms),
        (8192, 16_777_216, 60_000)
    );
    let receipt = super::super::import(&expected, &evidence).expect("catch-up bounds import");
    assert_eq!(receipt.status, "bounded-valid");
}

// r[verify molten.testing.live_reliability_import_bounds]
#[test]
fn profile_at_every_admission_cap_imports() {
    let mut register = super::support::catch_up_profile();
    register.operations = 6;
    register.control_operations = 1;
    register.evidence.max_uncertain = 1;
    register.evidence.max_events = MAX_EVIDENCE_EVENTS;
    register.evidence.max_bytes = MAX_EVIDENCE_BYTES;
    register.recovery.timeout_ms = MAX_RECOVERY_TIMEOUT_MS;
    let (expected, evidence) = super::support::fixture_for(register);
    assert_eq!(super::super::import(&expected, &evidence).expect("capped profile imports").status, "bounded-valid");
}

// r[verify molten.testing.live_reliability_import_bounds]
#[test]
fn values_beyond_admission_caps_are_denied() {
    let (expected, evidence) = super::support::fixture();
    for (events, bytes, recovery) in [
        (widened(MAX_EVIDENCE_EVENTS) + 1, 1_048_576, 1_000),
        (32, widened(MAX_EVIDENCE_BYTES) + 1, 1_000),
        (32, 1_048_576, MAX_RECOVERY_TIMEOUT_MS + 1),
        (0, 1_048_576, 1_000),
    ] {
        let mut beyond = expected.clone();
        (beyond.max_events, beyond.max_witness_bytes, beyond.max_recovery_ms) = (events, bytes, recovery);
        assert_eq!(issue(&beyond, &evidence), Some(super::super::Issue::Bounds), "{events} {bytes} {recovery}");
    }
    let mut crowded = expected.clone();
    crowded.endpoints = (0..=MAX_ENDPOINTS).map(|index| format!("endpoint-{index}")).collect();
    assert_eq!(issue(&crowded, &evidence), Some(super::super::Issue::Bounds));
}

// r[verify molten.testing.live_reliability_import_bounds]
#[test]
fn per_run_bound_above_the_admitted_profile_denies_identity() {
    let (expected, evidence) = super::support::fixture();
    for (events, bytes, recovery) in [(33, 1_048_576, 1_000), (32, 1_048_577, 1_000), (32, 1_048_576, 1_001)] {
        let mut above = expected.clone();
        (above.max_events, above.max_witness_bytes, above.max_recovery_ms) = (events, bytes, recovery);
        assert_eq!(issue(&above, &evidence), Some(super::super::Issue::Identity), "{events} {bytes} {recovery}");
    }
}

/// Selects a distinct reference checker whose retained report is `report`.
fn with_reference(
    expected: &mut super::super::Expected,
    evidence: &mut super::super::Observed,
    report: serde_json::Value,
) {
    evidence.reference_report = Some(report.clone());
    evidence
        .identities
        .insert("reference-checker".into(), super::support::reference("reference checker"));
    expected.identities = evidence.identities.clone();
    let mut checked = super::support::checked(evidence);
    checked.report_ref = super::super::document_ref(&report).expect("reference report ref");
    checked.report = report;
    checked.checker_ref = evidence.identities["reference-checker"].clone();
    checked.executable_blake3 = super::support::reference("reference checker image");
    expected.reference_checked = Some(checked);
}

/// The catch-up run with a reference checker, both reports carrying one witness step per operation.
fn witnessed_catch_up() -> (super::super::Expected, super::super::Observed) {
    let (mut expected, mut evidence) = super::support::fixture_for(super::support::catch_up_profile());
    let steps: Vec<_> = expected
        .plan
        .operations
        .iter()
        .map(|operation| {
            serde_json::json!({"attempt_id":crate::live_reliability::history::attempt_id(operation, 0),
                "took_effect":true,"state_before":"null","state_after":"null"})
        })
        .collect();
    assert_eq!(steps.len(), 3072);
    evidence.report["witness"] = serde_json::Value::Array(steps);
    expected.checked = super::support::checked(&evidence);
    let mut reference = evidence.report.clone();
    reference["reference_status"] = serde_json::json!("agreement");
    with_reference(&mut expected, &mut evidence, reference);
    (expected, evidence)
}

// r[verify molten.testing.live_reliability_import_bounds]
#[test]
fn reference_report_stays_within_the_witness_bound() {
    let (mut expected, mut evidence) = super::support::fixture();
    let mut reference = evidence.report.clone();
    reference["reference_status"] = serde_json::json!("not_run_by_the_reference_checker");
    with_reference(&mut expected, &mut evidence, reference.clone());
    let reference_bytes = serde_json::to_vec(&reference).expect("reference bytes").len();
    expected.max_witness_bytes = reference_bytes;
    assert_eq!(super::super::import(&expected, &evidence).expect("reference at the bound").status, "bounded-valid");
    expected.max_witness_bytes = reference_bytes - 1;
    assert_eq!(issue(&expected, &evidence), Some(super::super::Issue::Witness));
}

// r[verify molten.testing.live_reliability_import_bounds]
#[test]
fn catch_up_with_two_full_witness_reports_imports() {
    let (expected, evidence) = witnessed_catch_up();
    let observed = serde_json::to_value(&evidence).expect("observed value");
    assert!(crate::live_reliability::checker::canonical_value(&observed).is_err());
    let receipt = super::super::import(&expected, &evidence).expect("witnessed catch-up imports");
    assert_eq!(receipt.status, "bounded-valid");
}

// r[verify molten.testing.live_reliability_import_bounds]
#[test]
fn input_limits_hold_the_pretty_witnessed_catch_up_observation() {
    let (_, evidence) = witnessed_catch_up();
    let compact = serde_json::to_vec(&evidence).expect("compact observed").len() as u64;
    let pretty = serde_json::to_vec_pretty(&evidence).expect("pretty observed").len() as u64;
    assert!(pretty <= 2 * compact, "pretty layout {pretty} exceeds twice {compact}");
    assert!(pretty <= super::super::max_input_bytes(16_777_216));
    for document in [&evidence.history, &evidence.report] {
        let pretty = serde_json::to_vec_pretty(document).expect("pretty document").len() as u64;
        let compact = serde_json::to_vec(document).expect("compact document").len() as u64;
        assert!(pretty <= 2 * compact, "pretty document {pretty} exceeds twice {compact}");
        assert!(pretty <= super::super::max_document_bytes(16_777_216));
    }
    assert_eq!(super::super::max_input_bytes(u64::MAX), super::super::max_input_bytes(MAX_EVIDENCE_BYTES));
}

// r[verify molten.testing.live_reliability_import_bounds]
#[test]
fn checker_byte_cap_is_the_profile_byte_cap() {
    let mut checker = crate::live_reliability::checker::Admitted {
        executable: "/nix/store/semantic-history-contract/bin/semantic-history-contract".into(),
        executable_blake3: super::support::reference("checker image"),
        checker_ref: super::support::reference("checker"),
        timeout_ms: 20_000,
        max_bytes: 16_777_216,
    };
    assert!(checker.is_admissible());
    checker.max_bytes = widened(MAX_EVIDENCE_BYTES);
    assert!(checker.is_admissible());
    checker.max_bytes = widened(MAX_EVIDENCE_BYTES) + 1;
    assert!(!checker.is_admissible());
    checker.max_bytes = 0;
    assert!(!checker.is_admissible());
}

// r[verify molten.testing.live_reliability_import_bounds]
#[test]
fn nickel_profile_contract_states_the_rust_admission_caps() {
    let start = CONTRACTS.find("let RegisterProfile").expect("RegisterProfile contract");
    let span_bytes = CONTRACTS[start..].find(")] in").expect("end of the RegisterProfile contract");
    let register_profile = &CONTRACTS[start..start + span_bytes];
    for line in [
        format!("max_events | Bounded {MAX_EVIDENCE_EVENTS},"),
        format!("max_bytes | Bounded {MAX_EVIDENCE_BYTES},"),
        format!("timeout_ms | Bounded {MAX_RECOVERY_TIMEOUT_MS},"),
        format!("std.array.length profile.endpoints <= {MAX_ENDPOINTS}"),
    ] {
        assert_eq!(register_profile.matches(&line).count(), 1, "RegisterProfile differs from the Rust cap: {line}");
    }
}
