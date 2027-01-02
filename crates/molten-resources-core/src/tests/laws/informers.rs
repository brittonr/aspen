//! Dataspace watch events, cursors, selectors, and informer snapshots.

use super::*;

fn snapshot_input(final_cursor: u64) -> InformerValidationInput {
    InformerValidationInput {
        initial_list_ref: ref_for("list"),
        starting_cursor: RevisionCursor::new(0),
        watch_events: vec![watch_event(WatchEventSpec {
            generation: 1,
            prior: 0,
            next: 1,
            body: "body",
        })],
        final_cursor: RevisionCursor::new(final_cursor),
        snapshot: InformerSnapshot {
            initial_list_ref: ref_for("list"),
            starting_cursor: RevisionCursor::new(0),
            applied_watch_event_refs: vec![ref_for("body")],
            final_cursor: RevisionCursor::new(1),
            selector_refs: Vec::new(),
            observer_authority_refs: Vec::new(),
            cache_state_ref: ref_for("cache"),
        },
    }
}

fn selector(is_cross_scope: bool, label_keys: &[&str]) -> WatchSelector {
    WatchSelector {
        scope_ref: ref_for("scope"),
        resource_types: vec!["molten.test.v1".to_string()],
        label_selectors: label_keys
            .iter()
            .map(|key| LabelSelector {
                key: (*key).to_string(),
                operator: SelectorOperator::Equals,
                values: vec!["a".to_string()],
            })
            .collect(),
        field_selectors: Vec::new(),
        is_cross_scope,
    }
}

#[test]
fn ordered_watch_events_advance_cursor() {
    let refs = validate_watch_events(&[
        watch_event(WatchEventSpec {
            generation: 1,
            prior: 0,
            next: 1,
            body: "body-1",
        }),
        watch_event(WatchEventSpec {
            generation: 2,
            prior: 1,
            next: 2,
            body: "body-2",
        }),
    ])
    .expect("ordered events");
    assert_eq!(refs, [ref_for("body-1"), ref_for("body-2")]);
}

#[test]
fn empty_watch_stream_is_admitted() {
    assert_eq!(validate_watch_events(&[]), Ok(Vec::new()));
}

#[test]
fn cursor_gap_denies() {
    let result = validate_watch_events(&[
        watch_event(WatchEventSpec {
            generation: 1,
            prior: 0,
            next: 1,
            body: "body-1",
        }),
        watch_event(WatchEventSpec {
            generation: 2,
            prior: 3,
            next: 4,
            body: "body-2",
        }),
    ]);
    assert!(matches!(result, Err(ResourceError::Denied(Denial::CursorGap { .. }))));
}

#[test]
fn cursor_freshness_admits_window_start_and_denies_before_it() {
    validate_cursor_freshness(RevisionCursor::new(5), RevisionCursor::new(5)).expect("at window start");
    assert!(validate_cursor_freshness(RevisionCursor::new(4), RevisionCursor::new(5)).is_err());
}

#[test]
fn informer_snapshot_validates_consistency() {
    let result = validate_informer_snapshot(&snapshot_input(1));
    assert!(result.pass);
    assert!(result.cache_current);
}

#[test]
fn informer_snapshot_with_wrong_final_cursor_is_not_current() {
    let result = validate_informer_snapshot(&snapshot_input(2));
    assert!(!result.pass);
    assert!(!result.cache_current);
    assert_eq!(result.diagnostics, [
        "final cursor mismatch: expected RevisionCursor { cursor: 1 } after all events but got RevisionCursor { cursor: 2 }"
    ]);
}

#[test]
fn cross_scope_selector_denied_without_authority() {
    assert_eq!(
        validate_selector_authority(&selector(true, &[]), CrossScopeAuthority::Denied, &[]),
        Err(ResourceError::Denied(Denial::CrossScopeSelector))
    );
    validate_selector_authority(&selector(true, &[]), CrossScopeAuthority::Allowed, &[])
        .expect("cross-scope authority");
}

#[test]
fn label_selectors_require_label_authority() {
    let authority = ["app".to_string()];
    validate_selector_authority(&selector(false, &["app"]), CrossScopeAuthority::Denied, &authority)
        .expect("authorized label");
    assert_eq!(
        validate_selector_authority(&selector(false, &["app", "tier"]), CrossScopeAuthority::Denied, &authority),
        Err(ResourceError::Denied(Denial::UnauthorizedLabelSelector {
            key: "tier".to_string()
        }))
    );
}
