//! Byte parity of the `IOValue` facade with the shell before extraction.
//!
//! The refs are the ones the shell's own `IOValue` builders produced before the records moved into
//! `molten-service-fsm-core`; the facade must still build, read and summarise them unchanged.

use super::super::*;
use super::fixtures::*;

const GOLDENS: [(&str, &str); 22] = [
    ("manifest", "blake3:012b57c7739878b35b9dc20378c7dab6d9321688ae5aeb0854956b8aae309a16"),
    ("demand", "blake3:9d85b5cd068cb3b626443b4a0c8b9a4fc7d249556b8bf6c27ae607bcf33125e7"),
    ("status", "blake3:90c4e1aebedf168f1432f059120d6c4034b8c51468e04ae3b1bee4693b8be374"),
    ("supervisor", "blake3:976419ce44fcded39f00e69291757f43d0fcf22ba20292179d9c14244b1c7c46"),
    ("link", "blake3:6ad4f583e7a474e8d09a6f0b79d81600095ec61ba1cee180a11d22c4edc81e5e"),
    ("monitor", "blake3:a946c5f8c7c93883c946bc91a41428a8762bc6e1e438b3f45478e3d25ac8ec77"),
    ("restart-policy", "blake3:a68fc2f3edba849f175779538890ef582d5b8ee96c8ab8141994c7d6847eeb16"),
    ("restart-decision-pass", "blake3:757546e8f772f92889b21bc3274f2d8f9cf0ce7d8a4ef8a02154d29f4d51b164"),
    ("lifecycle-pass", "blake3:e5cb17d7efe4fa95461bc7cd32cbf98bb597458e73d10c38684ec7d19b2230a2"),
    ("cleanup-pass", "blake3:119417eb4d34ccbb061f75de38704cccbee6b4527975b419b800018fb2cb5baa"),
    ("status-demanded", "blake3:94491c21271e8f1762cb38cb65cb0c7d97acd7920176bd8c52c84e40c1dbb798"),
    ("status-waiting", "blake3:8ad9c7dc0332216bc9e488df4088fce2cccf1c6f3c4f21b0ae3984fc467063b0"),
    ("status-starting", "blake3:9645d2b7526b9092703ab55ba3a1846fb8732df410177b0a8180fb5235fb410c"),
    ("status-ready", "blake3:480337189b4c146daba2c90e8b9d28f5a5f706076d038c9726a143ea92e90691"),
    ("status-degraded", "blake3:ab9d904ce34d9a103efce5682fb9195ade3765a1d72fb36c0d8974039c8206f2"),
    ("status-failed", "blake3:25cea4b73ca9044dac31dcafd73d9efbab417aa4dc81e6c08368026234c62def"),
    ("status-stopped", "blake3:ef6ee45a2e6e07126693143b40a273d5c0abb7d2f105b01deb6d6fe78f90a95e"),
    ("restart-decision-deny", "blake3:9c5491e66fee1394b5c847af9754124ad14d1979d6b629ccc5faf5ef4b6be6e2"),
    ("lifecycle-deny", "blake3:225f8f4a98c1253bd9a3d978ec7737bd7a856a204c993d112808901b58435588"),
    ("cleanup-deny", "blake3:57efa49f949f612b72a3fe56afef00573240bf39918ad31759b4e89e364e1257"),
    ("manifest-no-deps", "blake3:b0655e65240cc4de93d0dbfd2bbcad7c8370813f532debeed7a089f972958f8e"),
    ("lifecycle-secret", "blake3:5a87ece532fbfd80cf82412289181a957ab5af5e1499003c5b599f3e38a92d5f"),
];

fn golden(name: &str) -> &'static str {
    GOLDENS
        .iter()
        .find(|(golden, _)| *golden == name)
        .map(|(_, reference)| *reference)
        .expect("golden ref")
}

fn parsed_ref(value: &IoValue) -> String {
    match parse_service_record(value).expect("service record") {
        ServiceRecord::Manifest(record) => record.manifest_ref,
        ServiceRecord::Demand(record) => record.demand_ref,
        ServiceRecord::Status(record) => record.status_ref,
        ServiceRecord::Supervisor(record) => record.supervisor_ref,
        ServiceRecord::Link(record) => record.link_ref,
        ServiceRecord::Monitor(record) => record.monitor_ref,
        ServiceRecord::RestartPolicy(record) => record.policy_ref,
        ServiceRecord::RestartDecision(record) => record.decision_ref,
        ServiceRecord::LifecycleReceipt(record) => record.receipt_ref,
        ServiceRecord::CleanupReceipt(record) => record.receipt_ref,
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
        assert!(service_summary(value).expect("summary").contains(&format!("ref={expected}")), "{name} summary");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_summary_scans_rendered_text_for_sensitive_markers() {
    let secret = bare_lifecycle("fail", "diagnostic", "<secret do-not-render>");
    assert_eq!(
        service_summary(&secret).expect("secret summary"),
        format!(
            "service lifecycle operation=fail decision=diagnostic service=svc:web ref={} redacted=true",
            golden("lifecycle-secret")
        )
    );
    let plain = bare_lifecycle("start", "deny", "missing manifest");
    assert_eq!(
        service_summary(&plain).expect("plain summary"),
        format!("service lifecycle operation=start decision=deny service=svc:web ref={}", golden("lifecycle-deny"))
    );
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_denials_keep_the_shell_failure_class_and_message() {
    let mut input = manifest_input();
    input.target_ref = "blake3:short".to_string();
    let error = service_manifest_value(&input).expect_err("short target denied");
    assert!(matches!(error, crate::error::Failure::InvalidHarness(_)));
    assert_eq!(
        error.to_string(),
        "invalid harness artifact: expected canonical content ref for service manifest target ref, got \
         blake3:short: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:short"
    );
    let unknown = parse_service_record(&crate::preserves_rail::string("text")).expect_err("not a record");
    assert_eq!(unknown.to_string(), "invalid harness artifact: unknown service record schema");
}
