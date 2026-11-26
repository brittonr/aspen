//! Refusal text: the shell keeps these strings as the `Failure` message, so they must stay
//! byte-identical to the text the root module produced before extraction.

use molten_preserves_core::identity::RefError;

use super::support::watch_event;
use crate::error::ResourceError;
use crate::records::validate_scoped_name;
use crate::watch::RevisionCursor;
use crate::watch::validate_cursor_freshness;
use crate::watch::validate_watch_events;

#[test]
fn content_ref_refusal_names_field_reference_and_issue() {
    let error = ResourceError::ContentRef {
        field: "scope ref",
        reference: "not-a-ref".to_string(),
        issue: RefError::MissingPrefix,
    };
    assert_eq!(
        error.to_string(),
        "expected canonical content ref for scope ref, got not-a-ref: content ref must start with blake3:"
    );
}

#[test]
fn identifier_refusals_echo_the_identifier_and_values_do_not() {
    let long_name = "a".repeat(513);
    assert_eq!(
        validate_scoped_name(&long_name).expect_err("too long").to_string(),
        format!("scoped name exceeds maximum length 512: {long_name}")
    );
    let value = ResourceError::TooLong {
        subject: "label value",
        maximum: 1024,
        value: None,
    };
    assert_eq!(value.to_string(), "label value exceeds maximum length 1024");
    assert_eq!(
        validate_scoped_name("Bad").expect_err("uppercase").to_string(),
        "scoped name contains invalid characters: Bad"
    );
}

#[test]
fn bound_and_generation_refusals_keep_their_text() {
    let bound = ResourceError::CountExceeds {
        subject: "deletion gate pin refs",
        count: 257,
        maximum: 256,
    };
    assert_eq!(bound.to_string(), "deletion gate pin refs count 257 exceeds maximum 256");
    assert_eq!(ResourceError::ZeroGeneration.to_string(), "resource generation must be at least 1");
    let ahead = ResourceError::ObservedGenerationAhead {
        observed: 3,
        current: 2,
    };
    assert_eq!(ahead.to_string(), "observed generation 3 exceeds current generation 2");
    assert_eq!(
        ResourceError::DeletionFactTooLarge { maximum: 4096 }.to_string(),
        "deletion gate fact exceeds maximum 4096 bytes"
    );
}

#[test]
fn watch_refusals_keep_their_text() {
    let gap = validate_watch_events(&[watch_event(1, 0, 1, "a"), watch_event(2, 3, 4, "b")]).expect_err("gap");
    assert_eq!(gap.to_string(), "cursor gap between event 1 -> 4: expected prior 1 but got 3");
    let stalled = validate_watch_events(&[watch_event(1, 2, 2, "a")]).expect_err("stalled");
    assert_eq!(stalled.to_string(), "watch event 0 has non-advancing cursor: 2 -> 2");
    let zero = validate_watch_events(&[watch_event(0, 0, 1, "a")]).expect_err("zero generation");
    assert_eq!(zero.to_string(), "watch event 0 has zero generation");
    let stale = validate_cursor_freshness(RevisionCursor::new(4), RevisionCursor::new(9)).expect_err("stale");
    assert_eq!(stale.to_string(), "stale cursor 4 before retained window start 9, must relist");
}

#[test]
fn selector_and_placement_refusals_keep_their_text() {
    assert_eq!(
        ResourceError::CrossScopeSelector.to_string(),
        "cross-scope selector denied: missing cross-scope authority"
    );
    let label = ResourceError::UnauthorizedLabelSelector {
        key: "tier".to_string(),
    };
    assert_eq!(label.to_string(), "unauthorized label selector: tier");
    let cpu = ResourceError::RequestExceedsLimit { resource: "cpu" };
    assert_eq!(cpu.to_string(), "cpu request exceeds limit");
    assert_eq!(
        ResourceError::Empty {
            field: "backoff profile"
        }
        .to_string(),
        "backoff profile must not be empty"
    );
}
