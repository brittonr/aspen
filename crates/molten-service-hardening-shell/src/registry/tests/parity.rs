//! Byte parity of the `IOValue` facade with the shell before extraction.
//!
//! The refs are the ones the shell's own `IOValue` builders produced before the records moved into
//! `molten-service-fsm-core`; the facade must still build, read and summarise them unchanged. The
//! goldens are the kernel's own parity table, mounted here rather than copied.

#[path = "../../../../molten-service-fsm-core/src/service/records/tests/parity/goldens.rs"]
mod goldens;

use self::goldens::*;
use super::super::*;
use super::fixtures::*;

fn parsed_ref(value: &IoValue) -> String {
    match parse_unit_record(value).expect("service record") {
        UnitRecord::Manifest(record) => record.manifest_ref,
        UnitRecord::Demand(record) => record.demand_ref,
        UnitRecord::Status(record) => record.status_ref,
        UnitRecord::Supervisor(record) => record.supervisor_ref,
        UnitRecord::Link(record) => record.link_ref,
        UnitRecord::Monitor(record) => record.monitor_ref,
        UnitRecord::RestartPolicy(record) => record.policy_ref,
        UnitRecord::RestartDecision(record) => record.decision_ref,
        UnitRecord::LifecycleReceipt(record) => record.receipt_ref,
        UnitRecord::CleanupReceipt(record) => record.receipt_ref,
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_records_keep_the_pre_extraction_refs() {
    let values = parity_values();
    assert_eq!(values.len(), GOLDENS.len());
    for (name, value) in &values {
        let expected = golden(name);
        assert_eq!(canonical_hash(value), expected, "{name} ref");
        assert_eq!(parsed_ref(value), expected, "{name} parsed ref");
        assert!(unit_summary(value).expect("summary").contains(&format!("ref={expected}")), "{name} summary");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_summary_scans_rendered_text_for_sensitive_markers() {
    let secret = bare_lifecycle(BareLifecycleSpec {
        operation: "fail",
        decision: "diagnostic",
        diagnostic: "<secret do-not-render>",
    });
    assert_eq!(
        unit_summary(&secret).expect("secret summary"),
        format!(
            "service lifecycle operation=fail decision=diagnostic service=svc:web ref={} redacted=true",
            golden("lifecycle-secret")
        )
    );
    let plain = bare_lifecycle(BareLifecycleSpec {
        operation: "start",
        decision: "deny",
        diagnostic: "missing manifest",
    });
    assert_eq!(
        unit_summary(&plain).expect("plain summary"),
        format!("service lifecycle operation=start decision=deny service=svc:web ref={}", golden("lifecycle-deny"))
    );
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_denials_keep_the_expected_failure_class_and_message() {
    let mut input = manifest_input();
    input.target_ref = "blake3:short".to_string();
    let error = unit_manifest_value(&input).expect_err("short target denied");
    assert!(matches!(error, molten_node_host::error::Failure::InvalidHarness(_)));
    assert_eq!(
        error.to_string(),
        "invalid harness artifact: expected canonical content ref for service manifest target ref, got \
         blake3:short: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:short"
    );
    let unknown = parse_unit_record(&molten_preserves_shell::string("text")).expect_err("not a record");
    assert_eq!(unknown.to_string(), "invalid harness artifact: unknown service record schema");
}
