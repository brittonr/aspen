use super::*;

pub fn run_vat_time_travel_fixture() -> Result<VatDebugFixture> {
    let root =
        VatObjectRef::new(self::types::LOCAL_VAT_ID, self::types::ROOT_OBJECT_ID, VatReferenceKind::Near, Vec::new());
    let helper =
        VatObjectRef::new(self::types::LOCAL_VAT_ID, self::types::HELPER_OBJECT_ID, VatReferenceKind::Near, vec![
            root.object_ref()?,
        ]);
    let root_ref = root.object_ref()?;
    let helper_ref = helper.object_ref()?;
    let turn_trace = self::types::record("vat-turn-trace-v1", vec![
        self::types::string(self::types::LOCAL_VAT_ID),
        self::types::string("turn:0001"),
        self::types::sequence([root_ref.clone(), helper_ref.clone()].iter().map(self::types::string).collect()),
        self::types::sequence(
            ["message:deliver", "assertion:add", "turn:commit"].iter().map(self::types::string).collect(),
        ),
    ]);
    let turn_trace_ref = self::types::canonical_hash(&turn_trace)?;
    let snapshot = self::types::record("vat-debug-snapshot-v1", vec![
        self::types::string(self::types::LOCAL_VAT_ID),
        self::types::string("turn:0001"),
        self::types::record("trace-ref", vec![self::types::string(&turn_trace_ref)]),
        self::types::sequence([root_ref.clone(), helper_ref.clone()].iter().map(self::types::string).collect()),
    ]);
    let snapshot_ref = self::types::canonical_hash(&snapshot)?;
    let replay = self::types::record("vat-replay-hook-v1", vec![
        self::types::record("snapshot-ref", vec![self::types::string(&snapshot_ref)]),
        self::types::record("trace-ref", vec![self::types::string(&turn_trace_ref)]),
        self::types::string("deterministic-replay"),
    ]);
    let replay_ref = types::canonical_hash(&replay)?;
    let receipts = time_travel_receipts(&snapshot_ref, turn_trace_ref, replay_ref);
    let diagnostics = debug_diagnostics(&receipts)?;
    let value = types::record("vat-time-travel-fixture-v1", vec![
        types::string(types::RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA),
        turn_trace,
        snapshot,
        replay,
        types::sequence([root, helper].iter().map(VatObjectRef::value).collect()),
        types::sequence(receipts.clone()),
        types::sequence(diagnostics.iter().map(types::string).collect()),
    ]);
    let fixture_ref = types::canonical_hash(&value)?;
    Ok(VatDebugFixture {
        value,
        fixture_ref,
        receipts,
        diagnostics,
    })
}

fn time_travel_receipts(snapshot_ref: &str, turn_trace_ref: String, replay_ref: String) -> Vec<IoValue> {
    vec![
        replay::vat_debug_receipt_value(replay::VatDebugReceiptInput {
            kind: "vat-time-travel-debug-receipt-v1",
            schema: types::RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA,
            decision: "pass",
            subject_ref: snapshot_ref,
            evidence_refs: sorted_refs(vec![turn_trace_ref.clone(), replay_ref]),
            diagnostics: vec![
                "reconstructs-prior-turn".to_string(),
                "correlates-trace-snapshot-replay".to_string(),
            ],
        }),
        replay::vat_debug_receipt_value(replay::VatDebugReceiptInput {
            kind: "vat-time-travel-debug-receipt-v1",
            schema: types::RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA,
            decision: "deny",
            subject_ref: snapshot_ref,
            evidence_refs: vec![turn_trace_ref],
            diagnostics: vec![
                "debug-authority-missing".to_string(),
                "redacted-events-not-readable".to_string(),
            ],
        }),
    ]
}

pub(super) fn vat_upgrade_recipe_value(
    source_schema: &'static str,
    target_schema: &'static str,
    transformer: &'static str,
    evidence_ref: &str,
) -> Result<IoValue> {
    Ok(types::record("vat-object-upgrade-recipe-v1", vec![
        types::string(types::RUNTIME_VAT_OBJECT_UPGRADE_RECIPE_SCHEMA),
        types::string(source_schema),
        types::string(target_schema),
        types::string(transformer),
        types::record("evidence-ref", vec![types::string(evidence_ref)]),
    ]))
}

pub(super) fn vat_restore_receipt_value(input: replay::VatRestoreReceiptInput<'_>) -> IoValue {
    types::record("vat-restore-receipt-v1", vec![
        types::string(types::RUNTIME_VAT_RESTORE_RECEIPT_SCHEMA),
        types::string(input.decision),
        types::record("snapshot-ref", vec![types::string(input.snapshot_ref)]),
        optional_ref_value("recipe-ref", input.recipe_ref),
        optional_ref_value("restored-object-ref", input.restored_object_ref),
        types::sequence(input.diagnostics.iter().map(types::string).collect()),
    ])
}

fn optional_ref_value(label: &'static str, value: Option<&str>) -> IoValue {
    match value {
        Some(reference) => types::record(label, vec![types::string(reference)]),
        None => types::record(label, Vec::new()),
    }
}

pub(super) fn restore_diagnostics(receipts: &[IoValue]) -> Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(receipts.len());
    for receipt in receipts {
        let receipt_ref = types::canonical_hash(receipt)?;
        diagnostics.push(format!("restore-receipt:{receipt_ref}"));
    }
    Ok(diagnostics)
}
