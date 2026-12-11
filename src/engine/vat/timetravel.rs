use super::*;

pub fn run_vat_time_travel_fixture() -> Result<VatDebugFixture> {
    let root = VatObjectRef::new(LOCAL_VAT_ID, ROOT_OBJECT_ID, VatReferenceKind::Near, Vec::new());
    let helper = VatObjectRef::new(LOCAL_VAT_ID, HELPER_OBJECT_ID, VatReferenceKind::Near, vec![root.object_ref()?]);
    let root_ref = root.object_ref()?;
    let helper_ref = helper.object_ref()?;
    let turn_trace = record("vat-turn-trace-v1", vec![
        string(LOCAL_VAT_ID),
        string("turn:0001"),
        sequence([root_ref.clone(), helper_ref.clone()].iter().map(string).collect()),
        sequence(["message:deliver", "assertion:add", "turn:commit"].iter().map(string).collect()),
    ]);
    let turn_trace_ref = canonical_hash(&turn_trace)?;
    let snapshot = record("vat-debug-snapshot-v1", vec![
        string(LOCAL_VAT_ID),
        string("turn:0001"),
        record("trace-ref", vec![string(&turn_trace_ref)]),
        sequence([root_ref.clone(), helper_ref.clone()].iter().map(string).collect()),
    ]);
    let snapshot_ref = canonical_hash(&snapshot)?;
    let replay = record("vat-replay-hook-v1", vec![
        record("snapshot-ref", vec![string(&snapshot_ref)]),
        record("trace-ref", vec![string(&turn_trace_ref)]),
        string("deterministic-replay"),
    ]);
    let replay_ref = canonical_hash(&replay)?;
    let receipts = vec![
        vat_debug_receipt_value(VatDebugReceiptInput {
            kind: "vat-time-travel-debug-receipt-v1",
            schema: RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA,
            decision: "pass",
            subject_ref: &snapshot_ref,
            evidence_refs: sorted_refs(vec![turn_trace_ref.clone(), replay_ref]),
            diagnostics: vec![
                "reconstructs-prior-turn".to_string(),
                "correlates-trace-snapshot-replay".to_string(),
            ],
        }),
        vat_debug_receipt_value(VatDebugReceiptInput {
            kind: "vat-time-travel-debug-receipt-v1",
            schema: RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA,
            decision: "deny",
            subject_ref: &snapshot_ref,
            evidence_refs: vec![turn_trace_ref],
            diagnostics: vec![
                "debug-authority-missing".to_string(),
                "redacted-events-not-readable".to_string(),
            ],
        }),
    ];
    let diagnostics = debug_diagnostics(&receipts)?;
    let value = record("vat-time-travel-fixture-v1", vec![
        string(RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA),
        turn_trace,
        snapshot,
        replay,
        sequence([root, helper].iter().map(VatObjectRef::value).collect()),
        sequence(receipts.clone()),
        sequence(diagnostics.iter().map(string).collect()),
    ]);
    let fixture_ref = canonical_hash(&value)?;
    Ok(VatDebugFixture {
        value,
        fixture_ref,
        receipts,
        diagnostics,
    })
}
