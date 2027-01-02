use super::*;

/// A creation-only store that reports a scripted CAS outcome and records what it was offered.
pub(super) struct ScriptedStore {
    outcome: TipMutationOutcome,
    pub(super) offered_receipt: Option<CanonicalTipTransitionReceipt>,
    pub(super) reconciliation_receipt: Option<CanonicalTipTransitionReceipt>,
}

impl ScriptedStore {
    pub(super) const fn new(outcome: TipMutationOutcome) -> Self {
        Self {
            outcome,
            offered_receipt: None,
            reconciliation_receipt: None,
        }
    }
}

impl WorldHeadStatePort for ScriptedStore {
    fn read_head(
        &self,
        _branch_id: &molten_core::world_head::TipBranchId,
    ) -> std::result::Result<Option<molten_core::world_head::TipState>, TipPortError> {
        Ok(None)
    }

    fn apply_transition<F>(
        &mut self,
        _plan: &molten_core::world_head::TipTransitionPlan,
        receipt: &CanonicalTipTransitionReceipt,
        recheck: F,
    ) -> std::result::Result<TipMutationOutcome, TipPortError>
    where
        F: FnOnce(Option<&molten_core::world_head::TipState>) -> std::result::Result<TipFreshAdmission, TipPortError>,
    {
        let fresh = recheck(None)?;
        assert!(fresh.authentication_passed);
        assert!(fresh.authority.admitted);
        self.offered_receipt = Some(receipt.clone());
        Ok(self.outcome)
    }
}

impl WorldHeadReconciliationPort for ScriptedStore {
    fn record_uncertain_transition(
        &mut self,
        _plan: &molten_core::world_head::TipTransitionPlan,
        receipt: &CanonicalTipTransitionReceipt,
    ) -> std::result::Result<(), TipPortError> {
        self.reconciliation_receipt = Some(receipt.clone());
        Ok(())
    }
}

pub(super) fn receipt_decision(receipt: &CanonicalTipTransitionReceipt) -> String {
    let fields = molten_preserves_shell::simple_record_fields(
        &receipt.value,
        WORLD_HEAD_TRANSITION_RECEIPT_RECORD,
        TRANSITION_RECEIPT_FIELD_COUNT,
    )
    .expect("transition receipt fields");
    molten_preserves_shell::record_string_field(
        &fields[RECEIPT_DECISION_FIELD_INDEX],
        molten_preserves_shell::RecordField {
            record: "decision",
            field: "decision",
        },
    )
    .expect("receipt decision")
}

#[test]
fn checked_schema_artifacts_match_tip_boundary_specs() {
    // r[verify molten.world_heads.authentication]
    for (source, spec) in WORLD_HEAD_SCHEMA_ARTIFACTS.iter().zip(WORLD_HEAD_BOUNDARY_SCHEMAS) {
        let value = molten_preserves_shell::parse_text(source).expect("schema artifact");
        let fields = molten_preserves_shell::simple_record_fields(
            &value,
            "preserves-boundary-schema-artifact-v1",
            WORLD_HEAD_SCHEMA_FIELD_COUNT,
        )
        .expect("schema fields");
        assert_eq!(
            molten_preserves_shell::record_string_field(&fields[0], molten_preserves_shell::RecordField {
                record: "family",
                field: "family",
            })
            .unwrap(),
            spec.family
        );
        assert_eq!(
            molten_preserves_shell::record_string_field(&fields[1], molten_preserves_shell::RecordField {
                record: "version",
                field: "version",
            })
            .unwrap(),
            spec.version
        );
        assert_eq!(
            molten_preserves_shell::record_string_field(
                &fields[RECORD_LABEL_FIELD_INDEX],
                molten_preserves_shell::RecordField {
                    record: "record-label",
                    field: "record label",
                },
            )
            .unwrap(),
            spec.record_label
        );
        assert_eq!(
            molten_preserves_shell::record_string_field(
                &fields[SCHEMA_ID_FIELD_INDEX],
                molten_preserves_shell::RecordField {
                    record: "schema-id",
                    field: "schema id",
                },
            )
            .unwrap(),
            spec.schema_id
        );
    }
}

#[test]
fn invalid_bounds_denial_receipt_carries_closed_kebab_case_codes() {
    // r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary state root");
    let root =
        molten_node_host::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone temporary root"));
    root.create_layout().expect("node state layout");
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage).expect("storage namespace");
    let secrets = root.secrets().expect("secrets namespace");
    let mut signer = signing_adapter(&secrets);
    let mut store = LocalTipLedger::open(&storage).expect("world-head store");
    let mut request = signed_request(&mut signer, create_claim());
    request.bounds.max_signers = 0;
    let mut authority = TestAuthority::new(true);

    let denied = apply_tip_transition(&mut store, &mut authority, &request).expect("bounds denial result");

    assert_eq!(denied.status, TipExecutionStatus::Denied);
    assert!(
        denied
            .issues
            .contains(&molten_core::world_head::TipError::InvalidBounds(molten_core::world_head::TipBound::MaxSigners))
    );
    let text = molten_preserves_shell::to_text(&denied.receipt.value).expect("receipt text");
    assert!(text.contains("\"invalid-bounds:max-signers\""), "{text}");
    assert!(text.contains("\"invalid-bounds:signature-threshold\""), "{text}");
    assert!(!text.contains("max_signers"), "{text}");
    assert!(!text.contains("InvalidBounds"), "{text}");
}
