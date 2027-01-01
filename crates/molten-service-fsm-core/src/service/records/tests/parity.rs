//! Byte parity with the `molten` shell before extraction, against the captures in
//! `parity/goldens.rs`.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod goldens;

use molten_preserves_core::build::*;

use self::goldens::*;
use super::super::*;
use super::cases::*;

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_unit_record_keeps_the_shell_ref_and_reports_it_from_its_readers() {
    let values = parity_values();
    assert_eq!(values.len(), GOLDENS.len());
    for (name, value) in &values {
        let expected = golden(name);
        assert_eq!(canonical_hash(value), expected, "{name} ref");
        assert_eq!(parsed_ref(value), expected, "{name} classified ref");
        assert_eq!(typed_ref(value), expected, "{name} typed ref");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn summaries_keep_the_shell_text() {
    let values = parity_values();
    let summary = |name: &str, redaction: SummaryRedaction| {
        let (_, value) = values.iter().find(|(candidate, _)| candidate == name).expect("parity value");
        unit_summary_text(value, redaction).expect("summary")
    };
    assert_eq!(
        summary("manifest", SummaryRedaction::Clear),
        format!(
            "service manifest id=svc:web target=blake3:ff2f93d50d44841205d987fb24ba10d956ecb35998a4931f7bef74e6319cce0a \
             deps=1 ref={}",
            golden("manifest")
        )
    );
    assert_eq!(
        summary("restart-decision-deny", SummaryRedaction::Clear),
        format!("service restart decision=deny service=svc:web attempt=3/2 ref={}", golden("restart-decision-deny"))
    );
    assert_eq!(
        summary("cleanup-deny", SummaryRedaction::Clear),
        format!("service cleanup decision=deny service=svc:web retractions=0 ref={}", golden("cleanup-deny"))
    );
    assert_eq!(
        summary("lifecycle-secret", SummaryRedaction::Redacted),
        format!(
            "service lifecycle operation=fail decision=diagnostic service=svc:web ref={} redacted=true",
            golden("lifecycle-secret")
        )
    );
}
