use super::*;

pub fn run_vat_fixture_with_generic_receipts(
    generic_pass_value: IoValue,
    generic_deny_value: IoValue,
    generic_first_divergence: Option<IoValue>,
) -> Result<VatReplayFixture> {
    let expected = case_run(RunCase::Baseline)?;
    let actual = case_run(RunCase::Baseline)?;
    let changed_input = case_run(RunCase::Input)?;
    let changed_effect = case_run(RunCase::Effect)?;
    let changed_sequence = case_run(RunCase::Sequence)?;
    let changed_policy = case_run(RunCase::Policy)?;
    let changed_state = case_run(RunCase::State)?;
    let generic_first_divergence =
        generic_first_divergence.unwrap_or_else(|| types::record("deterministic-first-divergence-v1", Vec::new()));
    let receipts = vec![
        vat_replay_receipt_value(&expected, &actual)?,
        vat_replay_receipt_value(&expected, &changed_input)?,
        vat_replay_receipt_value(&expected, &changed_effect)?,
        vat_replay_receipt_value(&expected, &changed_sequence)?,
        vat_replay_receipt_value(&expected, &changed_policy)?,
        vat_replay_receipt_value(&expected, &changed_state)?,
    ];
    let generic_receipts = vec![generic_pass_value, generic_deny_value, generic_first_divergence];
    let mut diagnostic_receipts = receipts.clone();
    diagnostic_receipts.extend(generic_receipts.clone());
    let diagnostics = debug_diagnostics(&diagnostic_receipts)?;
    let value = types::record("vat-replay-fixture-v1", vec![
        types::string(types::RUNTIME_VAT_REPLAY_FIXTURE_SCHEMA),
        types::record("profile", vec![types::string("replay")]),
        types::record("policy", vec![types::string("no-real-external-effects")]),
        types::record("expected-run-ref", vec![types::string(&expected.run_ref)]),
        types::sequence(
            [
                actual.value,
                changed_input.value,
                changed_effect.value,
                changed_sequence.value,
                changed_policy.value,
                changed_state.value,
            ]
            .to_vec(),
        ),
        types::sequence(receipts.clone()),
        types::sequence(generic_receipts),
        types::sequence(diagnostics.iter().map(types::string).collect()),
    ]);
    let fixture_ref = types::canonical_hash(&value)?;
    debug_assert_eq!(receipts.len(), 6);
    debug_assert!(!fixture_ref.is_empty());
    Ok(VatReplayFixture {
        value,
        fixture_ref,
        receipts,
        diagnostics,
    })
}

pub fn run_vat_authority_graph_fixture() -> Result<VatDebugFixture> {
    let root = VatObjectRef::new(types::LOCAL_VAT_ID, types::ROOT_OBJECT_ID, VatReferenceKind::Near, Vec::new());
    let helper = VatObjectRef::new(types::LOCAL_VAT_ID, types::HELPER_OBJECT_ID, VatReferenceKind::Near, vec![
        root.object_ref()?,
    ]);
    let proxy = VatObjectRef::new(types::LOCAL_VAT_ID, types::PROXY_OBJECT_ID, VatReferenceKind::Proxy, vec![
        helper.object_ref()?,
    ]);
    let root_ref = root.object_ref()?;
    let helper_ref = helper.object_ref()?;
    let proxy_ref = proxy.object_ref()?;
    let graph = types::record("vat-authority-graph-v1", vec![
        types::string(types::LOCAL_VAT_ID),
        types::sequence([root_ref.clone(), helper_ref.clone(), proxy_ref.clone()].iter().map(types::string).collect()),
        types::sequence(
            [
                authority_edge_value(AuthorityEdge {
                    from_ref: &helper_ref,
                    to_ref: &root_ref,
                    edge_kind: "holds",
                }),
                authority_edge_value(AuthorityEdge {
                    from_ref: &proxy_ref,
                    to_ref: &helper_ref,
                    edge_kind: "attenuates",
                }),
            ]
            .to_vec(),
        ),
        types::sequence([proxy_ref.clone()].iter().map(types::string).collect()),
    ]);
    let graph_ref = types::canonical_hash(&graph)?;
    let receipts = authority_graph_receipts(&graph_ref, &[root_ref, helper_ref, proxy_ref]);
    let diagnostics = debug_diagnostics(&receipts)?;
    let value = types::record("vat-authority-graph-fixture-v1", vec![
        types::string(types::RUNTIME_VAT_AUTHORITY_GRAPH_FIXTURE_SCHEMA),
        graph,
        types::sequence([root, helper, proxy].iter().map(VatObjectRef::value).collect()),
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

fn authority_graph_receipts(graph_ref: &str, object_refs: &[String; 3]) -> Vec<IoValue> {
    vec![
        self::replay::vat_debug_receipt_value(self::replay::VatDebugReceiptInput {
            kind: "vat-authority-graph-inspect-receipt-v1",
            schema: types::RUNTIME_VAT_AUTHORITY_GRAPH_FIXTURE_SCHEMA,
            decision: "pass",
            subject_ref: graph_ref,
            evidence_refs: sorted_refs(object_refs.to_vec()),
            diagnostics: vec![
                "authority-graph-readable".to_string(),
                "proxy-chain-visible".to_string(),
            ],
        }),
        self::replay::vat_debug_receipt_value(self::replay::VatDebugReceiptInput {
            kind: "vat-authority-graph-inspect-receipt-v1",
            schema: types::RUNTIME_VAT_AUTHORITY_GRAPH_FIXTURE_SCHEMA,
            decision: "deny",
            subject_ref: graph_ref,
            evidence_refs: vec![object_refs[2].clone()],
            diagnostics: vec![
                "inspection-authority-missing".to_string(),
                "redacted-edge-not-disclosed".to_string(),
            ],
        }),
    ]
}

pub fn run_vat_portable_storage_fixture() -> Result<VatDebugFixture> {
    let chunk_a = types::canonical_hash(&types::record("encrypted-chunk-v1", vec![types::string("ciphertext:a")]))?;
    let chunk_b = types::canonical_hash(&types::record("encrypted-chunk-v1", vec![types::string("ciphertext:b")]))?;
    let read_cap =
        types::canonical_hash(&types::record("storage-read-capability-v1", vec![types::string("snapshot-reader")]))?;
    let write_cap =
        types::canonical_hash(&types::record("storage-write-capability-v1", vec![types::string("snapshot-writer")]))?;
    let manifest = types::record("vat-portable-storage-manifest-v1", vec![
        types::string("fixed_v1"),
        types::string("encrypted-before-storage"),
        types::string("provider-independent"),
        types::sequence([chunk_a.clone(), chunk_b.clone()].iter().map(types::string).collect()),
        types::sequence([read_cap.clone(), write_cap.clone()].iter().map(types::string).collect()),
    ]);
    let manifest_ref = types::canonical_hash(&manifest)?;
    let receipts = vec![
        self::replay::vat_debug_receipt_value(self::replay::VatDebugReceiptInput {
            kind: "vat-portable-storage-receipt-v1",
            schema: types::RUNTIME_VAT_PORTABLE_STORAGE_FIXTURE_SCHEMA,
            decision: "pass",
            subject_ref: &manifest_ref,
            evidence_refs: sorted_refs(vec![chunk_a.clone(), chunk_b.clone(), read_cap.clone(), write_cap]),
            diagnostics: vec![
                "content-addressed-chunked-encrypted".to_string(),
                "provider-independent".to_string(),
            ],
        }),
        self::replay::vat_debug_receipt_value(self::replay::VatDebugReceiptInput {
            kind: "vat-portable-storage-receipt-v1",
            schema: types::RUNTIME_VAT_PORTABLE_STORAGE_FIXTURE_SCHEMA,
            decision: "deny",
            subject_ref: &manifest_ref,
            evidence_refs: vec![chunk_a, read_cap],
            diagnostics: vec![
                "plaintext-storage-denied".to_string(),
                "provider-bound-location-denied".to_string(),
            ],
        }),
    ];
    let diagnostics = debug_diagnostics(&receipts)?;
    let value = types::record("vat-portable-storage-fixture-v1", vec![
        types::string(types::RUNTIME_VAT_PORTABLE_STORAGE_FIXTURE_SCHEMA),
        manifest,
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

pub fn vat_fixture_summary(value: &IoValue) -> Result<String> {
    let artifact_ref = types::canonical_hash(value)?;
    Ok(format!("vat artifact: {artifact_ref}"))
}

pub(super) struct VatRestoreReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) snapshot_ref: &'a str,
    pub(super) recipe_ref: Option<&'a str>,
    pub(super) restored_object_ref: Option<&'a str>,
    pub(super) diagnostics: Vec<String>,
}

pub(super) struct VatDebugReceiptInput<'a> {
    pub(super) kind: &'static str,
    pub(super) schema: &'static str,
    pub(super) decision: &'a str,
    pub(super) subject_ref: &'a str,
    pub(super) evidence_refs: Vec<String>,
    pub(super) diagnostics: Vec<String>,
}

pub(super) fn vat_debug_receipt_value(input: VatDebugReceiptInput<'_>) -> IoValue {
    types::record(input.kind, vec![
        types::string(input.schema),
        types::string(input.decision),
        types::record("subject-ref", vec![types::string(input.subject_ref)]),
        types::sequence(input.evidence_refs.iter().map(types::string).collect()),
        types::sequence(input.diagnostics.iter().map(types::string).collect()),
    ])
}

pub(super) struct RunInput {
    pub(super) seed: &'static str,
    pub(super) input_message: &'static str,
    pub(super) effect_response: &'static str,
    pub(super) random_sequence: &'static str,
    pub(super) random_response: &'static str,
    pub(super) policy_decision: &'static str,
    pub(super) state_marker: &'static str,
}

#[octet::sealed_enum]
enum RunCase {
    Baseline,
    Input,
    Effect,
    Sequence,
    Policy,
    State,
}

fn case_run(case: RunCase) -> Result<types::VatReplayRun> {
    let mut input = RunInput {
        seed: "seed:vat-replay:0001",
        input_message: "deliver:root-to-helper",
        effect_response: "clock:logical:42",
        random_sequence: "random-seq:0001",
        random_response: "random:seeded:7",
        policy_decision: "policy:allow",
        state_marker: "state:committed",
    };
    match case {
        RunCase::Baseline => {}
        RunCase::Input => input.input_message = "deliver:root-to-helper:changed",
        RunCase::Effect => input.effect_response = "clock:logical:43",
        RunCase::Sequence => input.random_sequence = "random-seq:changed",
        RunCase::Policy => input.policy_decision = "policy:deny",
        RunCase::State => input.state_marker = "state:diverged",
    }
    debug_assert!(!input.seed.is_empty());
    debug_assert!(!input.input_message.is_empty());
    vat_replay_run(input)
}
