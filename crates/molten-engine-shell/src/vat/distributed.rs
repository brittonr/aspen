use super::*;

struct DistRefs {
    far: VatObjectRef,
    replacement: VatObjectRef,
    far_ref: String,
    replacement_ref: String,
    session_ref: String,
    pending_call_ref: String,
    stale_call_ref: String,
}

#[octet::sealed_enum]
enum DistCase {
    Live,
    Disconnected,
    Handoff,
    StaleUse,
    PendingOpen,
}

fn dist_refs() -> Result<DistRefs> {
    let far =
        VatObjectRef::new(self::types::REMOTE_VAT_ID, self::types::FAR_OBJECT_ID, VatReferenceKind::Far, Vec::new());
    let replacement =
        VatObjectRef::new(self::types::REMOTE_VAT_ID, "object:remote:handoff", VatReferenceKind::Far, Vec::new());
    Ok(DistRefs {
        far_ref: far.object_ref()?,
        replacement_ref: replacement.object_ref()?,
        session_ref: self::types::canonical_hash(&self::types::record("vat-session-descriptor-v1", vec![
            self::types::string("session:primary"),
        ]))?,
        pending_call_ref: self::types::canonical_hash(&self::types::record("vat-pending-call-v1", vec![
            self::types::string("call:primary"),
        ]))?,
        stale_call_ref: self::types::canonical_hash(&self::types::record("vat-pending-call-v1", vec![
            self::types::string("call:stale"),
        ]))?,
        far,
        replacement,
    })
}

fn dist_state(refs: &DistRefs, case: DistCase) -> crate::RuntimeDistributedRefLifetimeState {
    let mut state = crate::RuntimeDistributedRefLifetimeState {
        far_ref: refs.far_ref.clone(),
        session_ref: refs.session_ref.clone(),
        replacement_ref: None,
        is_session_live: false,
        is_handoff_admitted: false,
        pending_call_refs: Vec::new(),
        failed_pending_call_refs: Vec::new(),
        attempted_use_refs: Vec::new(),
    };
    match case {
        DistCase::Live => {
            state.is_session_live = true;
            state.attempted_use_refs.push(refs.far_ref.clone());
        }
        DistCase::Disconnected => {
            state.pending_call_refs.push(refs.pending_call_ref.clone());
            state.failed_pending_call_refs.push(refs.pending_call_ref.clone());
        }
        DistCase::Handoff => {
            state.replacement_ref = Some(refs.replacement_ref.clone());
            state.is_handoff_admitted = true;
            state.attempted_use_refs.push(refs.replacement_ref.clone());
        }
        DistCase::StaleUse => state.attempted_use_refs.push(refs.far_ref.clone()),
        DistCase::PendingOpen => state.pending_call_refs.push(refs.stale_call_ref.clone()),
    }
    state
}

fn dist_receipts(refs: &DistRefs) -> Vec<crate::RuntimePredicateReceipt> {
    [
        DistCase::Live,
        DistCase::Disconnected,
        DistCase::Handoff,
        DistCase::StaleUse,
        DistCase::PendingOpen,
    ]
    .into_iter()
    .map(|case| crate::evaluate_distributed_ref_lifetime(&dist_state(refs, case)).receipt)
    .collect()
}

pub fn run_vat_distributed_ref_fixture() -> Result<VatDistributedRefFixture> {
    let refs = dist_refs()?;
    let receipts = dist_receipts(&refs);
    let diagnostics = fixture_diagnostics(&receipts);
    let value = self::types::record("vat-distributed-ref-fixture-v1", vec![
        self::types::string(self::types::RUNTIME_VAT_DISTRIBUTED_REF_FIXTURE_SCHEMA),
        self::types::string(self::types::LOCAL_VAT_ID),
        self::types::sequence(vec![refs.far.value(), refs.replacement.value()]),
        self::types::sequence(receipt_values(&receipts)?),
        self::types::sequence(diagnostics.iter().map(self::types::string).collect()),
    ]);
    let fixture_ref = self::types::canonical_hash(&value)?;
    Ok(VatDistributedRefFixture {
        value,
        fixture_ref,
        receipts,
        diagnostics,
    })
}

pub fn run_vat_rights_fixture() -> Result<VatRightsFixture> {
    let root =
        VatObjectRef::new(self::types::LOCAL_VAT_ID, self::types::ROOT_OBJECT_ID, VatReferenceKind::Near, Vec::new());
    let root_ref = root.object_ref()?;
    let helper =
        VatObjectRef::new(self::types::LOCAL_VAT_ID, self::types::HELPER_OBJECT_ID, VatReferenceKind::Near, vec![
            root_ref.clone(),
        ]);
    let helper_ref = helper.object_ref()?;
    let brand_ref =
        self::types::canonical_hash(&self::types::record("vat-rights-brand-v1", vec![self::types::string(
            "private-cooperator",
        )]))?;
    let wrong_brand_ref =
        self::types::canonical_hash(&self::types::record("vat-rights-brand-v1", vec![self::types::string(
            "unrelated-cooperator",
        )]))?;
    let sealed_value = self::types::record("vat-sealed-value-v1", vec![
        self::types::record("brand-ref", vec![self::types::string(&brand_ref)]),
        self::types::record("sealed-authority-ref", vec![self::types::string(&root_ref)]),
    ]);
    let sealed_value_ref = self::types::canonical_hash(&sealed_value)?;

    let unsealed = crate::evaluate_rights_amplification(&crate::RuntimeRightsAmplificationState {
        holder_object_ref: helper_ref.clone(),
        sealed_value_ref: sealed_value_ref.clone(),
        sealer_brand_ref: brand_ref.clone(),
        unsealer_brand_ref: brand_ref.clone(),
        sealed_authority_refs: vec![root_ref.clone()],
        recovered_authority_refs: vec![root_ref.clone()],
    });
    let wrong_unsealer = crate::evaluate_rights_amplification(&crate::RuntimeRightsAmplificationState {
        holder_object_ref: helper_ref.clone(),
        sealed_value_ref: sealed_value_ref.clone(),
        sealer_brand_ref: brand_ref.clone(),
        unsealer_brand_ref: wrong_brand_ref,
        sealed_authority_refs: vec![root_ref.clone()],
        recovered_authority_refs: vec![root_ref.clone()],
    });
    let over_recovery_ref = self::types::canonical_hash(&self::types::string("unsealed-extra-authority"))?;
    let over_recovery = crate::evaluate_rights_amplification(&crate::RuntimeRightsAmplificationState {
        holder_object_ref: helper_ref,
        sealed_value_ref: sealed_value_ref.clone(),
        sealer_brand_ref: brand_ref.clone(),
        unsealer_brand_ref: brand_ref,
        sealed_authority_refs: vec![root_ref.clone()],
        recovered_authority_refs: sorted_refs(vec![root_ref, over_recovery_ref]),
    });

    let receipts = vec![unsealed.receipt, wrong_unsealer.receipt, over_recovery.receipt];
    let diagnostics = fixture_diagnostics(&receipts);
    let value = self::types::record("vat-rights-fixture-v1", vec![
        self::types::string(self::types::RUNTIME_VAT_RIGHTS_FIXTURE_SCHEMA),
        self::types::string(self::types::LOCAL_VAT_ID),
        sealed_value,
        self::types::sequence([root, helper].iter().map(VatObjectRef::value).collect()),
        self::types::sequence(receipt_values(&receipts)?),
        self::types::sequence(diagnostics.iter().map(self::types::string).collect()),
    ]);
    let fixture_ref = self::types::canonical_hash(&value)?;
    Ok(VatRightsFixture {
        value,
        fixture_ref,
        receipts,
        diagnostics,
    })
}

pub fn run_vat_ambient_authority_fixture() -> Result<VatAmbientAuthorityFixture> {
    let spawned = VatObjectRef::new(
        self::types::LOCAL_VAT_ID,
        self::types::SPAWNED_OBJECT_ID,
        VatReferenceKind::Near,
        Vec::new(),
    );
    let spawned_ref = spawned.object_ref()?;
    let authority_kinds = [
        crate::RuntimeObjectAuthorityKind::Filesystem,
        crate::RuntimeObjectAuthorityKind::Network,
        crate::RuntimeObjectAuthorityKind::Clock,
        crate::RuntimeObjectAuthorityKind::Process,
        crate::RuntimeObjectAuthorityKind::Dataspace,
        crate::RuntimeObjectAuthorityKind::Store,
        crate::RuntimeObjectAuthorityKind::Blob,
        crate::RuntimeObjectAuthorityKind::Consensus,
        crate::RuntimeObjectAuthorityKind::Choreography,
        crate::RuntimeObjectAuthorityKind::HostResource,
    ];
    let mut authority_refs = Vec::with_capacity(authority_kinds.len());
    let mut receipts = Vec::with_capacity(authority_kinds.len().saturating_add(1));
    for authority_kind in authority_kinds {
        let authority_ref = authority_descriptor_ref(authority_kind)?;
        let denied = crate::evaluate_object_authority(&crate::RuntimeObjectAuthorityState {
            object_ref: spawned_ref.clone(),
            requested_authority_ref: authority_ref.clone(),
            requested_authority_kind: authority_kind,
            endowed_authority_refs: Vec::new(),
            admitted_authority_refs: Vec::new(),
        });
        authority_refs.push(authority_ref);
        receipts.push(denied.receipt);
    }

    let clock_ref = authority_descriptor_ref(crate::RuntimeObjectAuthorityKind::Clock)?;
    let clock_pass = crate::evaluate_object_authority(&crate::RuntimeObjectAuthorityState {
        object_ref: spawned_ref,
        requested_authority_ref: clock_ref.clone(),
        requested_authority_kind: crate::RuntimeObjectAuthorityKind::Clock,
        endowed_authority_refs: vec![clock_ref.clone()],
        admitted_authority_refs: vec![clock_ref],
    });
    receipts.push(clock_pass.receipt);

    let diagnostics = fixture_diagnostics(&receipts);
    let value = self::types::record("vat-ambient-authority-fixture-v1", vec![
        self::types::string(self::types::RUNTIME_VAT_AMBIENT_AUTHORITY_FIXTURE_SCHEMA),
        self::types::string(self::types::LOCAL_VAT_ID),
        spawned.value(),
        self::types::sequence(authority_refs.iter().map(self::types::string).collect()),
        self::types::sequence(receipt_values(&receipts)?),
        self::types::sequence(diagnostics.iter().map(self::types::string).collect()),
    ]);
    let fixture_ref = self::types::canonical_hash(&value)?;
    Ok(VatAmbientAuthorityFixture {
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
    let recipe = timetravel::vat_upgrade_recipe_value(timetravel::VatUpgradeRecipe {
        source_schema: "schema:v1",
        target_schema: "schema:v2",
        transformer: "schema-rename",
        evidence_ref: &old_object_ref,
    })?;
    let recipe_ref = self::types::canonical_hash(&recipe)?;
    let pass_receipt = timetravel::vat_restore_receipt_value(self::replay::VatRestoreReceiptInput {
        decision: "pass",
        snapshot_ref: &old_object_ref,
        recipe_ref: Some(&recipe_ref),
        restored_object_ref: Some(&upgraded_object_ref),
        diagnostics: Vec::new(),
    });
    let deny_diagnostics = vec!["missing-compatible-upgrade-recipe".to_string()];
    let deny_receipt = timetravel::vat_restore_receipt_value(self::replay::VatRestoreReceiptInput {
        decision: "deny",
        snapshot_ref: &old_object_ref,
        recipe_ref: None,
        restored_object_ref: None,
        diagnostics: deny_diagnostics.clone(),
    });
    let receipts = vec![pass_receipt, deny_receipt];
    let diagnostics = timetravel::restore_diagnostics(&receipts)?;
    let value = self::types::record("vat-restore-fixture-v1", vec![
        self::types::string("molten.runtime.vat-restore-fixture.v1"),
        old_object,
        upgraded_object,
        recipe,
        self::types::sequence(receipts.clone()),
        self::types::sequence(diagnostics.iter().map(self::types::string).collect()),
    ]);
    let fixture_ref = self::types::canonical_hash(&value)?;
    Ok(VatRestoreFixture {
        value,
        fixture_ref,
        receipts,
        diagnostics,
    })
}
