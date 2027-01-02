//! Suite and report records: building, parsing and replaying them.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) mod read;
pub(crate) mod values;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use self::read::*;
use self::values::*;
use super::engine::*;
use super::model::*;
use crate::denial::*;
use crate::roster::*;

/// The canonical suite of `input`, after validating every record and evidence ref.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn suite_value(input: &SuiteInput) -> Result<PackedValue> {
    validate_suite_input(input)?;
    Ok(record("service-runtime-suite-v1", vec![
        string(SERVICE_RUNTIME_SUITE_SCHEMA),
        record("manifests", vec![sequence(input.manifests.clone())]),
        record("demands", vec![sequence(input.demands.clone())]),
        record("statuses", vec![sequence(input.statuses.clone())]),
        evidence_value(&input.evidence),
        passing_checks(&[
            "canonical-service-runtime-suite",
            "explicit-startup-evidence",
            "no-ambient-supervisor",
            "bounded-inputs",
        ]),
    ]))
}

/// Parses and validates a suite record.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn parse_suite(value: &PackedValue) -> Result<Suite> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = simple_record(value, "service-runtime-suite-v1", 6)?;
    require_schema(&fields[0], SERVICE_RUNTIME_SUITE_SCHEMA, field("service runtime suite schema"))?;
    let checks = parse_checks(&fields[5])?;
    require_check(&checks, "canonical-service-runtime-suite", field("service runtime suite"))?;
    let manifest_values = parse_value_sequence(&fields[1], "manifests")?;
    let demand_values = parse_value_sequence(&fields[2], "demands")?;
    let status_values = parse_value_sequence(&fields[3], "statuses")?;
    let manifests = manifest_values.iter().map(parse_unit_manifest).collect::<Result<Vec<_>>>()?;
    let demands = demand_values.iter().map(parse_unit_demand).collect::<Result<Vec<_>>>()?;
    let statuses = status_values.iter().map(parse_unit_status).collect::<Result<Vec<_>>>()?;
    let evidence = parse_evidence(&fields[4])?;
    validate_runtime_evidence(&evidence)?;
    debug_assert_eq!(manifests.len(), manifest_values.len());
    debug_assert_eq!(demands.len(), demand_values.len());
    Ok(Suite {
        suite_ref: canonical_hash(value),
        manifests,
        demands,
        statuses,
        evidence,
        value: value.clone(),
    })
}

/// Parses a suite record and runs it.
// r[impl molten.sam_service_supervision.spec.demand_start]
// r[impl molten.sam_service_demand_runtime.spec.admitted_demand_start]
pub fn run_suite_value(value: &PackedValue) -> Result<Run> {
    run_suite(&parse_suite(value)?)
}

/// Reruns the suite a report embeds and denies unless the rerun reproduces the report's ref.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn replay_report(value: &PackedValue) -> Result<Replay> {
    let report = parse_report(value)?;
    let rerun = run_suite_value(&report.suite_value)?;
    let expected_report_ref = canonical_hash(value);
    if expected_report_ref != rerun.report_ref {
        return Err(denial(format!(
            "service runtime replay divergence: expected {expected_report_ref}, got {}",
            rerun.report_ref
        )));
    }
    Ok(Replay {
        expected_report_ref,
        actual_report_ref: rerun.report_ref,
        decision: "pass".to_string(),
    })
}

/// Parses a report record into the run it records.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn parse_report(value: &PackedValue) -> Result<Run> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = simple_record(value, "service-runtime-report-v1", 8)?;
    require_schema(&fields[0], SERVICE_RUNTIME_REPORT_SCHEMA, field("service runtime report schema"))?;
    let checks = parse_checks(&fields[7])?;
    require_check(&checks, "canonical-service-runtime-report", field("service runtime report"))?;
    let suite_value = record_value(&fields[1], "suite")?;
    Ok(Run {
        suite_ref: canonical_hash(&suite_value),
        suite_value,
        report_ref: canonical_hash(value),
        lifecycle_receipts: parse_value_sequence(&fields[2], "lifecycle")?,
        statuses: parse_value_sequence(&fields[3], "statuses")?,
        readiness_assertions: parse_value_sequence(&fields[4], "readiness")?,
        replay_identities: parse_value_sequence(&fields[5], "replay-identities")?,
        turn_contexts: parse_value_sequence(&fields[6], "turn-contexts")?,
        value: value.clone(),
    })
}

/// The one-line summary of a run report or a suite, or `None` for any other value. The shell's
/// `summary` falls back to its rendered service-record summary for `None`.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn runtime_summary(value: &PackedValue) -> Option<String> {
    if let Ok(report) = parse_report(value) {
        return Some(report_summary(&report));
    }
    let suite = parse_suite(value).ok()?;
    Some(format!(
        "service runtime suite ref={} manifests={} demands={} statuses={}",
        suite.suite_ref,
        suite.manifests.len(),
        suite.demands.len(),
        suite.statuses.len()
    ))
}

fn report_summary(report: &Run) -> String {
    let pass_count = report
        .lifecycle_receipts
        .iter()
        .filter_map(|receipt| parse_unit_lifecycle_receipt(receipt).ok())
        .filter(|receipt| receipt.decision == "pass")
        .count();
    format!(
        "service runtime report ref={} suite={} lifecycle={} pass={} statuses={} readiness={}",
        report.report_ref,
        report.suite_ref,
        report.lifecycle_receipts.len(),
        pass_count,
        report.statuses.len(),
        report.readiness_assertions.len()
    )
}

fn validate_suite_input(input: &SuiteInput) -> Result<()> {
    ensure_count_at_most(input.manifests.len(), "service manifests")?;
    ensure_count_at_most(input.demands.len(), "service demands")?;
    ensure_count_at_most(input.statuses.len(), "service statuses")?;
    for manifest in &input.manifests {
        parse_unit_manifest(manifest)?;
    }
    for demand in &input.demands {
        parse_unit_demand(demand)?;
    }
    for status in &input.statuses {
        parse_unit_status(status)?;
    }
    validate_runtime_evidence(&input.evidence)
}
