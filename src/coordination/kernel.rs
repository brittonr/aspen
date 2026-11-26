//! Boundary between the coordination shell and `molten-coordination-core`: the shell calls the
//! kernel and converts its typed refusals into the `Failure` each pre-extraction path produced.

use molten_coordination_core::error::CoordinationError;

use crate::error::Failure;

/// Every coordination refusal is an invalid-harness failure. A content-ref refusal keeps the nested
/// text the root ref check renders: `<label> must be a canonical blake3 content ref: invalid
/// harness artifact: …`.
pub(super) fn coordination_failure(error: CoordinationError) -> Failure {
    match error {
        CoordinationError::ContentRef { label, value, issue } => Failure::invalid_harness(format!(
            "{label} must be a canonical blake3 content ref: {}",
            Failure::invalid_harness(format!("{issue}, got {value}"))
        )),
        other => Failure::invalid_harness(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use molten_coordination_core::error::CoordinationError;
    use molten_coordination_core::refs::validate_ref;

    use super::coordination_failure;
    use crate::error::Failure;

    /// The message the coordination shell rendered before extraction, through the root ref check.
    fn root_ref_failure(value: &str, label: &str) -> Failure {
        let error = crate::preserves_rail::validate_content_ref(value).expect_err("malformed ref");
        Failure::invalid_harness(format!("{label} must be a canonical blake3 content ref: {error}"))
    }

    // r[verify molten.coordination.no_std_coordination_and_registry_kernel]
    #[test]
    fn kernel_ref_refusals_convert_to_the_root_ref_failure_text() {
        let label = "coordination test ref";
        let digest = "a".repeat(64);
        for value in [
            "sha256:00".to_string(),
            "blake3:00".to_string(),
            format!("blake3:{}", digest.to_uppercase()),
        ] {
            let error = validate_ref(&value, label).expect_err("malformed ref");
            assert_eq!(coordination_failure(error), root_ref_failure(&value, label), "{value}");
        }
        assert_eq!(validate_ref(&format!("blake3:{digest}"), label), Ok(()));
    }

    #[test]
    fn other_kernel_refusals_keep_their_text_as_invalid_harness_failures() {
        let error = validate_ref("", "coordination test ref").expect_err("empty ref");
        assert_eq!(coordination_failure(error), Failure::invalid_harness("coordination test ref must not be empty"));
        let denied = coordination_failure(CoordinationError::Denied("coordination lease expiry overflows clock ticks"));
        assert_eq!(denied, Failure::invalid_harness("coordination lease expiry overflows clock ticks"));
        assert_eq!(denied.class(), None);
    }
}
