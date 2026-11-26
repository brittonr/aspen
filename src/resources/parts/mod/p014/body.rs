
// ---------------------------------------------------------------------------
// Preserves encoding helpers
// ---------------------------------------------------------------------------

pub fn watch_event_to_value(event: &WatchEvent) -> IoValue {
    record("watch-event-v1", vec![
        string(&event.resource_ref),
        string(&event.resource_type),
        string(&event.scope_ref),
        u64_value(event.generation),
        string(event.kind.as_str()),
        u64_value(event.prior_cursor.cursor),
        u64_value(event.next_cursor.cursor),
        refs_sequence(&event.admission_receipt_refs),
        refs_sequence(&event.selector_refs),
        refs_sequence(&event.observer_authority_refs),
        string(&event.event_body_ref),
        refs_sequence(&event.evidence_refs),
    ])
}
