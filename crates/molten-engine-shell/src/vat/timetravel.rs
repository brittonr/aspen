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
    let receipts = time_travel_receipts(&snapshot_ref, TimeTravelEvidence {
        turn_trace_ref,
        replay_ref,
    });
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
    debug_assert_eq!(receipts.len(), 2);
    debug_assert!(!fixture_ref.is_empty());
    Ok(VatDebugFixture {
        value,
        fixture_ref,
        receipts,
        diagnostics,
    })
}

pub fn run_vat_restore_fixture() -> Result<VatRestoreFixture> {
    let old_object = versioned_object_value(VersionedObject {
        object_id: "object:legacy",
        schema_version: "schema:v1",
        state: "legacy-state",
    });
    let old_object_ref = self::types::canonical_hash(&old_object)?;
    let upgraded_object = versioned_object_value(VersionedObject {
        object_id: "object:legacy",
        schema_version: "schema:v2",
        state: "legacy-state",
    });
    let upgraded_object_ref = self::types::canonical_hash(&upgraded_object)?;
    let recipe = vat_upgrade_recipe_value(VatUpgradeRecipe {
        source_schema: "schema:v1",
        target_schema: "schema:v2",
        transformer: "schema-rename",
        evidence_ref: &old_object_ref,
    })?;
    let recipe_ref = self::types::canonical_hash(&recipe)?;
    let pass_receipt = vat_restore_receipt_value(self::replay::VatRestoreReceiptInput {
        decision: "pass",
        snapshot_ref: &old_object_ref,
        recipe_ref: Some(&recipe_ref),
        restored_object_ref: Some(&upgraded_object_ref),
        diagnostics: Vec::new(),
    });
    let deny_diagnostics = vec!["missing-compatible-upgrade-recipe".to_string()];
    let deny_receipt = vat_restore_receipt_value(self::replay::VatRestoreReceiptInput {
        decision: "deny",
        snapshot_ref: &old_object_ref,
        recipe_ref: None,
        restored_object_ref: None,
        diagnostics: deny_diagnostics.clone(),
    });
    let receipts = vec![pass_receipt, deny_receipt];
    let diagnostics = restore_diagnostics(&receipts)?;
    let value = self::types::record("vat-restore-fixture-v1", vec![
        self::types::string("molten.runtime.vat-restore-fixture.v1"),
        old_object,
        upgraded_object,
        recipe,
        self::types::sequence(receipts.clone()),
        self::types::sequence(diagnostics.iter().map(self::types::string).collect()),
    ]);
    let fixture_ref = self::types::canonical_hash(&value)?;
    debug_assert_eq!(receipts.len(), 2);
    debug_assert!(!fixture_ref.is_empty());
    Ok(VatRestoreFixture {
        value,
        fixture_ref,
        receipts,
        diagnostics,
    })
}

struct TimeTravelEvidence {
    turn_trace_ref: String,
    replay_ref: String,
}

fn time_travel_receipts(snapshot_ref: &str, evidence: TimeTravelEvidence) -> Vec<IoValue> {
    vec![
        replay::vat_debug_receipt_value(replay::VatDebugReceiptInput {
            kind: "vat-time-travel-debug-receipt-v1",
            schema: types::RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA,
            decision: "pass",
            subject_ref: snapshot_ref,
            evidence_refs: sorted_refs(vec![evidence.turn_trace_ref.clone(), evidence.replay_ref]),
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
            evidence_refs: vec![evidence.turn_trace_ref],
            diagnostics: vec![
                "debug-authority-missing".to_string(),
                "redacted-events-not-readable".to_string(),
            ],
        }),
    ]
}

pub(super) struct VatUpgradeRecipe<'a> {
    pub(super) source_schema: &'a str,
    pub(super) target_schema: &'a str,
    pub(super) transformer: &'a str,
    pub(super) evidence_ref: &'a str,
}

pub(super) fn vat_upgrade_recipe_value(recipe: VatUpgradeRecipe<'_>) -> Result<IoValue> {
    Ok(types::record("vat-object-upgrade-recipe-v1", vec![
        types::string(types::RUNTIME_VAT_OBJECT_UPGRADE_RECIPE_SCHEMA),
        types::string(recipe.source_schema),
        types::string(recipe.target_schema),
        types::string(recipe.transformer),
        types::record("evidence-ref", vec![types::string(recipe.evidence_ref)]),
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

pub(super) struct Objects {
    pub(super) root_ref: String,
    pub(super) helper_ref: String,
}

pub(super) struct Inputs {
    pub(super) initial_state_ref: String,
    pub(super) input_ref: String,
}

pub(super) struct Effects {
    pub(super) effect_request_ref: String,
    pub(super) effect_response_ref: String,
    pub(super) random_request_ref: String,
    pub(super) random_response_ref: String,
}

pub(super) struct Tail {
    pub(super) policy_decision_ref: String,
    pub(super) final_state_hash: String,
    pub(super) trace_ref: String,
}

pub(super) fn objects() -> Result<Objects> {
    let root = VatObjectRef::new(types::LOCAL_VAT_ID, types::ROOT_OBJECT_ID, VatReferenceKind::Near, Vec::new());
    let root_ref = root.object_ref()?;
    let helper =
        VatObjectRef::new(types::LOCAL_VAT_ID, types::HELPER_OBJECT_ID, VatReferenceKind::Near, vec![root_ref.clone()]);
    let helper_ref = helper.object_ref()?;
    Ok(Objects { root_ref, helper_ref })
}

pub(super) fn inputs(run_input: &RunInput, objects: &Objects) -> Result<Inputs> {
    let initial_state = types::record("vat-replay-initial-state-v1", vec![
        types::string(run_input.seed),
        types::sequence([objects.root_ref.clone(), objects.helper_ref.clone()].iter().map(types::string).collect()),
    ]);
    let initial_state_ref = types::canonical_hash(&initial_state)?;
    let input = types::record("vat-replay-input-v1", vec![
        types::string(run_input.input_message),
        types::record("sender-ref", vec![types::string(&objects.root_ref)]),
        types::record("target-ref", vec![types::string(&objects.helper_ref)]),
    ]);
    let input_ref = types::canonical_hash(&input)?;
    Ok(Inputs {
        initial_state_ref,
        input_ref,
    })
}
