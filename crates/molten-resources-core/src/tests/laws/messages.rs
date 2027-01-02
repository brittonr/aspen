//! Refusal text: the shell keeps these strings as the `Failure` message, so they must stay
//! byte-identical to the text the root module produced before extraction.

use super::*;

#[test]
fn content_ref_refusals_nest_the_ref_failure_text() {
    let named = FieldError::ContentRef {
        field: "scope ref",
        reference: "not-a-ref".to_string(),
        issue: molten_preserves_core::identity::RefError::MissingPrefix,
    };
    assert_eq!(
        named.to_string(),
        "expected canonical content ref for scope ref, got not-a-ref: invalid harness artifact: content ref must \
         start with blake3:, got not-a-ref"
    );
    let bare = FieldError::BareContentRef {
        reference: "blake3:AB".to_string(),
        issue: molten_preserves_core::identity::RefError::DigestLength,
    };
    assert_eq!(bare.to_string(), "content ref must be blake3:<64 lowercase hex chars>, got blake3:AB");
}

#[test]
fn identifier_refusals_echo_the_identifier_and_values_do_not() {
    let long_name = "a".repeat(513);
    assert_eq!(
        validate_scoped_name(&long_name).expect_err("too long").to_string(),
        format!("scoped name exceeds maximum length 512: {long_name}")
    );
    let value = FieldError::TooLong {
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
fn count_and_generation_refusals_keep_their_text() {
    let mut input = clear_gate();
    input.pin_refs = vec![ref_for("pin"); 257];
    assert_eq!(
        evaluate_deletion_gate(&input).expect_err("pin bound").to_string(),
        "deletion gate pin refs count 257 exceeds maximum 256"
    );
    let bound = CountError::ExceedsBound {
        label: "mailbox slots",
        count: 4097,
        maximum: 4096,
    };
    assert_eq!(bound.to_string(), "mailbox slots count 4097 exceeds bound 4096");
    assert_eq!(Denial::ZeroGeneration.to_string(), "resource generation must be at least 1");
    let ahead = Denial::ObservedGenerationAhead {
        observed: 3,
        current: 2,
    };
    assert_eq!(ahead.to_string(), "observed generation 3 exceeds current generation 2");
    assert_eq!(CountError::NonPositiveLimit { label: "queue depth" }.to_string(), "queue depth must be positive");
}

#[test]
fn watch_refusals_keep_their_text() {
    let gap = validate_watch_events(&[
        watch_event(WatchEventSpec {
            generation: 1,
            prior: 0,
            next: 1,
            body: "a",
        }),
        watch_event(WatchEventSpec {
            generation: 2,
            prior: 3,
            next: 4,
            body: "b",
        }),
    ])
    .expect_err("gap");
    assert_eq!(gap.to_string(), "cursor gap between event 1 -> 4: expected prior 1 but got 3");
    let stalled = validate_watch_events(&[watch_event(WatchEventSpec {
        generation: 1,
        prior: 2,
        next: 2,
        body: "a",
    })])
    .expect_err("stalled");
    assert_eq!(stalled.to_string(), "watch event 0 has non-advancing cursor: 2 -> 2");
    let zero = validate_watch_events(&[watch_event(WatchEventSpec {
        generation: 0,
        prior: 0,
        next: 1,
        body: "a",
    })])
    .expect_err("zero generation");
    assert_eq!(zero.to_string(), "watch event 0 has zero generation");
    let stale = validate_cursor_freshness(RevisionCursor::new(4), RevisionCursor::new(9)).expect_err("stale");
    assert_eq!(stale.to_string(), "stale cursor 4 before retained window start 9, must relist");
}

#[test]
fn decode_refusals_keep_their_text() {
    assert_eq!(
        DecodeError::RecordShape {
            label: "resource-grant-v1"
        }
        .to_string(),
        "expected <resource-grant-v1 ...>"
    );
    let schema = DecodeError::SchemaMismatch {
        field: "resource grant schema",
        expected: "molten.resources.grant.v1",
        actual: "other".to_string(),
    };
    assert_eq!(schema.to_string(), "expected resource grant schema molten.resources.grant.v1, got other");
    let range = DecodeError::U64OutOfRange {
        field: "amount",
        value: "-1".to_string(),
    };
    assert_eq!(range.to_string(), "u64 out of range for amount: The value -1 is out of range");
    assert_eq!(
        DecodeError::MissingPassingCheck {
            name: "bounded-resource"
        }
        .to_string(),
        "resource evidence missing passing bounded-resource check"
    );
}

#[test]
fn selector_and_placement_refusals_keep_their_text() {
    assert_eq!(Denial::CrossScopeSelector.to_string(), "cross-scope selector denied: missing cross-scope authority");
    let label = Denial::UnauthorizedLabelSelector {
        key: "tier".to_string(),
    };
    assert_eq!(label.to_string(), "unauthorized label selector: tier");
    assert_eq!(Denial::RequestExceedsLimit { resource: "cpu" }.to_string(), "cpu request exceeds limit");
    assert_eq!(
        FieldError::Empty {
            field: "backoff profile"
        }
        .to_string(),
        "backoff profile must not be empty"
    );
    assert_eq!(
        FieldError::UnsupportedKind {
            kind: "gpu".to_string()
        }
        .to_string(),
        "unsupported resource kind gpu"
    );
}
