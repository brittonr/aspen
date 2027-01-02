use super::*;

fn near_far_calls(objects: &self::types::FixtureObjects) -> Result<Vec<VatCallEvidence>> {
    let near_call = crate::evaluate_near_far_refs(&crate::RuntimeNearFarRefState {
        reference_ref: objects.helper_ref.clone(),
        reference_kind: crate::RuntimeReferenceKind::Near,
        is_live: true,
        caller_vat_id: self::types::LOCAL_VAT_ID.to_string(),
        target_vat_id: self::types::LOCAL_VAT_ID.to_string(),
        call_mode: crate::RuntimeReferenceCallMode::Synchronous,
    });
    let far_sync_denial = crate::evaluate_near_far_refs(&crate::RuntimeNearFarRefState {
        reference_ref: objects.far_ref.clone(),
        reference_kind: crate::RuntimeReferenceKind::Far,
        is_live: true,
        caller_vat_id: self::types::LOCAL_VAT_ID.to_string(),
        target_vat_id: self::types::REMOTE_VAT_ID.to_string(),
        call_mode: crate::RuntimeReferenceCallMode::Synchronous,
    });
    let far_async = crate::evaluate_near_far_refs(&crate::RuntimeNearFarRefState {
        reference_ref: objects.far_ref.clone(),
        reference_kind: crate::RuntimeReferenceKind::Far,
        is_live: true,
        caller_vat_id: self::types::LOCAL_VAT_ID.to_string(),
        target_vat_id: self::types::REMOTE_VAT_ID.to_string(),
        call_mode: crate::RuntimeReferenceCallMode::Asynchronous,
    });

    let calls = vec![
        VatCallEvidence {
            name: "near-sync-call".to_string(),
            receipt: near_call.receipt,
        },
        VatCallEvidence {
            name: "far-sync-denied".to_string(),
            receipt: far_sync_denial.receipt,
        },
        VatCallEvidence {
            name: "far-async-call".to_string(),
            receipt: far_async.receipt,
        },
    ];
    debug_assert_eq!(calls.len(), 3);
    debug_assert!(!objects.helper_ref.is_empty());
    Ok(calls)
}

fn actormap_calls(objects: &self::types::FixtureObjects) -> Result<Vec<VatCallEvidence>> {
    let committed = crate::evaluate_actormap_transaction(&crate::RuntimeActormapTransactionState {
        outcome: crate::RuntimeActormapTransactionOutcome::Committed,
        before_object_refs: sorted_refs(vec![objects.root_ref.clone(), objects.helper_ref.clone()]),
        after_object_refs: sorted_refs(vec![
            objects.root_ref.clone(),
            objects.helper_ref.clone(),
            objects.spawned_ref.clone(),
        ]),
        spawned_object_refs: vec![objects.spawned_ref.clone()],
        removed_object_refs: Vec::new(),
        visible_object_refs: sorted_refs(vec![
            objects.root_ref.clone(),
            objects.helper_ref.clone(),
            objects.spawned_ref.clone(),
        ]),
        used_object_refs: vec![objects.helper_ref.clone()],
    });
    let rollback = crate::evaluate_actormap_transaction(&crate::RuntimeActormapTransactionState {
        outcome: crate::RuntimeActormapTransactionOutcome::RolledBack,
        before_object_refs: sorted_refs(vec![objects.root_ref.clone(), objects.helper_ref.clone()]),
        after_object_refs: sorted_refs(vec![objects.root_ref.clone(), objects.helper_ref.clone()]),
        spawned_object_refs: vec![objects.spawned_ref.clone()],
        removed_object_refs: Vec::new(),
        visible_object_refs: sorted_refs(vec![objects.root_ref.clone(), objects.helper_ref.clone()]),
        used_object_refs: vec![objects.helper_ref.clone()],
    });

    let calls = vec![
        VatCallEvidence {
            name: "actormap-commit".to_string(),
            receipt: committed.receipt,
        },
        VatCallEvidence {
            name: "actormap-rollback".to_string(),
            receipt: rollback.receipt,
        },
    ];
    debug_assert_eq!(calls.len(), 2);
    debug_assert!(!objects.root_ref.is_empty());
    Ok(calls)
}

fn pipeline_call(far_ref: &str) -> Result<VatCallEvidence> {
    let pipeline = crate::evaluate_promise_pipeline(&crate::RuntimePromisePipelineState::new(
        crate::RuntimePromiseState::pending("promise:far-call"),
        self::types::PIPELINE_MAX_QUEUE,
        vec![
            crate::RuntimePromisePipelineEntry::new(1, far_ref.to_string(), "get"),
            crate::RuntimePromisePipelineEntry::new(2, far_ref.to_string(), "subscribe"),
        ],
    ));
    Ok(VatCallEvidence {
        name: "promise-pipeline".to_string(),
        receipt: pipeline.receipt,
    })
}

fn revocation_call(proxy_ref: &str) -> Result<VatCallEvidence> {
    let revoked = crate::evaluate_revocation_cleanup(&crate::RuntimeRevocationCleanupState {
        revoked_refs: vec![proxy_ref.to_string()],
        attempted_use_refs: vec![proxy_ref.to_string()],
        remaining_assertion_refs: Vec::new(),
        remaining_subscription_refs: Vec::new(),
        remaining_pending_call_refs: Vec::new(),
        remaining_child_refs: Vec::new(),
    });
    Ok(VatCallEvidence {
        name: "revocation-cleanup".to_string(),
        receipt: revoked.receipt,
    })
}

fn fixture_calls(objects: &self::types::FixtureObjects) -> Result<Vec<VatCallEvidence>> {
    let mut calls = near_far_calls(objects)?;
    calls.extend(actormap_calls(objects)?);
    calls.push(pipeline_call(&objects.far_ref)?);
    calls.push(revocation_call(&objects.proxy_ref)?);
    Ok(calls)
}

pub fn run_vat_fixture() -> Result<VatFixtureRun> {
    let objects = self::types::fixture_objects()?;
    let calls = fixture_calls(&objects)?;
    let receipts = calls.iter().map(|call| call.receipt.clone()).collect::<Vec<_>>();
    let diagnostics = fixture_diagnostics(&receipts);
    let value = self::types::record("vat-fixture-run-v1", vec![
        self::types::string(self::types::RUNTIME_VAT_FIXTURE_RUN_SCHEMA),
        self::types::string(self::types::LOCAL_VAT_ID),
        self::types::sequence(objects.object_values()),
        self::types::sequence(calls.iter().map(VatCallEvidence::value).collect()),
        self::types::sequence(receipt_values(&receipts)?),
        self::types::sequence(diagnostics.iter().map(self::types::string).collect()),
    ]);
    let run_ref = self::types::canonical_hash(&value)?;
    debug_assert_eq!(receipts.len(), calls.len());
    debug_assert!(!run_ref.is_empty());
    Ok(VatFixtureRun {
        value,
        run_ref,
        receipts,
        diagnostics,
    })
}

pub fn run_vat_snapshot_fixture() -> Result<VatSnapshotFixture> {
    let root =
        VatObjectRef::new(self::types::LOCAL_VAT_ID, self::types::ROOT_OBJECT_ID, VatReferenceKind::Near, Vec::new());
    let helper =
        VatObjectRef::new(self::types::LOCAL_VAT_ID, self::types::HELPER_OBJECT_ID, VatReferenceKind::Near, vec![
            root.object_ref()?,
        ]);
    let far =
        VatObjectRef::new(self::types::REMOTE_VAT_ID, self::types::FAR_OBJECT_ID, VatReferenceKind::Far, Vec::new());
    let root_ref = root.object_ref()?;
    let helper_ref = helper.object_ref()?;
    let far_ref = far.object_ref()?;

    let snapshot_body = self::types::record("vat-snapshot-body-v1", vec![
        self::types::string(self::types::LOCAL_VAT_ID),
        self::types::sequence([root.clone(), helper.clone()].iter().map(VatObjectRef::value).collect()),
        self::types::sequence([root_ref.clone(), helper_ref.clone()].iter().map(self::types::string).collect()),
        self::types::sequence([helper_ref.clone()].iter().map(self::types::string).collect()),
    ]);
    let snapshot_ref = self::types::canonical_hash(&snapshot_body)?;
    let pass = crate::evaluate_snapshot_authority(&crate::RuntimeSnapshotAuthorityState {
        snapshot_ref: snapshot_ref.clone(),
        admitted_authority_refs: sorted_refs(vec![root_ref.clone(), helper_ref.clone()]),
        claimed_authority_refs: vec![helper_ref.clone()],
        requested_assertion_refs: vec![helper_ref.clone()],
        readable_assertion_refs: vec![helper_ref.clone()],
        redacted_assertion_refs: Vec::new(),
    });
    let denied = crate::evaluate_snapshot_authority(&crate::RuntimeSnapshotAuthorityState {
        snapshot_ref: snapshot_ref.clone(),
        admitted_authority_refs: sorted_refs(vec![root_ref.clone(), helper_ref.clone()]),
        claimed_authority_refs: vec![far_ref.clone()],
        requested_assertion_refs: vec![far_ref],
        readable_assertion_refs: Vec::new(),
        redacted_assertion_refs: Vec::new(),
    });
    let receipts = vec![pass.receipt.clone(), denied.receipt.clone()];
    let diagnostics = fixture_diagnostics(&receipts);
    let value = self::types::record("vat-snapshot-v1", vec![
        self::types::string(self::types::RUNTIME_VAT_SNAPSHOT_SCHEMA),
        self::types::record("snapshot-ref", vec![self::types::string(&snapshot_ref)]),
        snapshot_body,
        self::types::sequence([root, helper, far].iter().map(VatObjectRef::value).collect()),
        self::types::sequence(receipt_values(&receipts)?),
        self::types::sequence(diagnostics.iter().map(self::types::string).collect()),
    ]);
    let fixture_ref = self::types::canonical_hash(&value)?;
    debug_assert_eq!(receipts.len(), 2);
    debug_assert!(!fixture_ref.is_empty());
    Ok(VatSnapshotFixture {
        value,
        snapshot_ref,
        fixture_ref,
        receipts,
        diagnostics,
    })
}

pub fn run_vat_promise_fixture() -> Result<VatPromiseFixture> {
    let receipts = build_vat_promise_receipts()?;
    let diagnostics = fixture_diagnostics(&receipts);
    let value = self::types::record("vat-promise-fixture-v1", vec![
        self::types::string(self::types::RUNTIME_VAT_PROMISE_FIXTURE_SCHEMA),
        self::types::string(self::types::LOCAL_VAT_ID),
        self::types::sequence(receipt_values(&receipts)?),
        self::types::sequence(diagnostics.iter().map(self::types::string).collect()),
    ]);
    let fixture_ref = self::types::canonical_hash(&value)?;
    Ok(VatPromiseFixture {
        value,
        fixture_ref,
        receipts,
        diagnostics,
    })
}

/// The receipt for settling the pending promise `promise_id` into `terminal`.
fn settle_pending(promise_id: &str, terminal: &crate::RuntimePromiseState) -> crate::RuntimePredicateReceipt {
    crate::evaluate_promise_state_transition(&crate::RuntimePromiseState::pending(promise_id), terminal).receipt
}

fn build_vat_promise_receipts() -> Result<Vec<crate::RuntimePredicateReceipt>> {
    let result_ref = self::types::canonical_hash(&self::types::string("far-call-result"))?;
    let cause_ref = self::types::canonical_hash(&self::types::string("target-turn-aborted"))?;
    let pending = crate::RuntimePromiseState::pending("promise:far-call");
    let resolved = crate::RuntimePromiseState::resolved("promise:far-call", result_ref.clone());
    let broken = crate::RuntimePromiseState::broken("promise:failed-call", "target turn aborted", vec![cause_ref]);
    let cancelled = crate::RuntimePromiseState::cancelled("promise:cancelled-call", "caller revoked interest");
    let timed_out = crate::RuntimePromiseState::timed_out("promise:timeout-call", "logical timeout elapsed");
    let changed_terminal = crate::RuntimePromiseState::broken("promise:far-call", "late failure", Vec::new());

    let pipeline_cleanup = crate::evaluate_promise_pipeline(&crate::RuntimePromisePipelineState::new(
        broken.clone(),
        self::types::PIPELINE_MAX_QUEUE,
        vec![crate::RuntimePromisePipelineEntry::new(
            1,
            self::types::canonical_hash(&self::types::string("stale-target"))?,
            "after-break",
        )],
    ))
    .receipt;
    let dependent_call_ref =
        self::types::canonical_hash(&self::types::record("vat-dependent-call-v1", vec![self::types::string(
            "use-promise-value",
        )]))?;
    let resolved_use = crate::evaluate_promise_use(&crate::RuntimePromiseUseState {
        source: resolved.clone(),
        use_kind: crate::RuntimePromiseUseKind::ResolvedValue,
        dependent_call_ref: dependent_call_ref.clone(),
        admitted_resolution_ref: Some(result_ref),
        admitted_pipeline_ref: None,
    })
    .receipt;
    let unresolved_use_denial = crate::evaluate_promise_use(&crate::RuntimePromiseUseState {
        source: pending.clone(),
        use_kind: crate::RuntimePromiseUseKind::ResolvedValue,
        dependent_call_ref,
        admitted_resolution_ref: None,
        admitted_pipeline_ref: None,
    })
    .receipt;

    let receipts = vec![
        crate::evaluate_promise_state_transition(&pending, &resolved).receipt,
        settle_pending("promise:failed-call", &broken),
        settle_pending("promise:cancelled-call", &cancelled),
        settle_pending("promise:timeout-call", &timed_out),
        crate::evaluate_promise_state_transition(&resolved, &changed_terminal).receipt,
        pipeline_cleanup,
        resolved_use,
        unresolved_use_denial,
    ];
    debug_assert_eq!(receipts.len(), 8);
    debug_assert_ne!(resolved, changed_terminal);
    Ok(receipts)
}
