use super::super::*;

pub(in super::super) fn gc_admissions(seed: GcSeed<'_>) -> Result<GcAdmissions> {
    let policy = store_gc_fixture(seed, crate::custody::ADMISSION_KIND_POLICY, Context("policy"), &[])?;
    let authority = store_gc_fixture(seed, crate::custody::ADMISSION_KIND_AUTHORITY, Context("authority"), &[])?;
    let support = store_gc_fixture(seed, crate::custody::ADMISSION_KIND_SUPPORTING_EVIDENCE, Context("support"), &[])?;
    let index = store_gc_fixture(seed, crate::custody::ADMISSION_KIND_REFERENCE_INDEX, Context("index"), &[])?;
    let remote_gc =
        store_gc_fixture(seed, crate::custody::ADMISSION_KIND_REMOTE_GC, Context("remote-gc"), seed.remote_refs)?;
    let clearance_evidence = vec![support.admission_ref.clone()];
    let clearance = crate::custody::store_remote_gc_clearance(seed.root, &crate::custody::RemoteGcClearanceInput {
        decision: "pass",
        requester_ref: seed.requester_ref,
        peer_ref: seed.peer_ref,
        object_ref: seed.object_ref,
        object_kind: seed.object_kind,
        retention_class: seed.class,
        action: seed.action,
        remote_ref: seed.remote_ref,
        policy_ref: &policy.admission_ref,
        authority_ref: &authority.admission_ref,
        evidence_refs: &clearance_evidence,
        retained_refs: &[],
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })?;
    let evidence = crate::custody::DestructiveEvidence {
        requester_ref: Some(seed.requester_ref.to_string()),
        policy_refs: vec![policy.admission_ref.clone()],
        authority_refs: vec![authority.admission_ref.clone()],
        evidence_refs: vec![support.admission_ref.clone()],
        retained_refs: Vec::new(),
        remote_peer_refs: vec![seed.peer_ref.to_string()],
        remote_refs: seed.remote_refs.to_vec(),
        reference_index_refs: vec![index.admission_ref.clone()],
        remote_gc_refs: vec![remote_gc.admission_ref.clone()],
        remote_clearance_refs: vec![clearance.clearance_ref.clone()],
        is_reference_index_complete: true,
    };
    debug_assert!(!policy.admission_ref.is_empty());
    debug_assert!(!clearance.clearance_ref.is_empty());
    Ok(GcAdmissions {
        policy,
        authority,
        support,
        index,
        remote_gc,
        clearance,
        evidence,
    })
}

pub(in super::super) fn gc_flow(
    input: GcWorkflowInput<'_>,
    seed: GcSeed<'_>,
    evidence: &crate::custody::DestructiveEvidence,
) -> Result<GcFlow> {
    let plan = crate::custody::store_gc_plan(crate::custody::GcPlanInput {
        root: input.root,
        subsystem: "ledger-gc",
        object_ref: seed.object_ref,
        object_kind: seed.object_kind,
        retention_class: seed.class,
        action: seed.action,
        evidence,
    })?;
    let apply = crate::custody::apply_gc_plan(crate::custody::GcApplyFromPlanInput {
        root: input.root,
        plan_ref: &plan.plan_ref,
    })?;
    let execution = crate::custody::store_gc_execution_gate(crate::custody::GcExecutionGateInput {
        root: input.root,
        subsystem: "ledger-gc",
        action: seed.action,
        object_ref: seed.object_ref,
        object_kind: seed.object_kind,
        retention_class: seed.class,
        apply_ref: Some(&apply.apply_ref),
    })?;
    let audit = crate::custody::audit_gc_execution(crate::custody::GcAuditInput {
        root: input.root,
        execution_ref: &execution.execution_ref,
    })?;
    let explain = crate::custody::explain_candidate(crate::custody::CandidateExplainInput {
        root: input.root,
        object_ref: seed.object_ref,
        object_kind: Some(seed.object_kind),
        retention_class: Some(seed.class),
        action: Some(seed.action),
        subsystem: Some("ledger-gc"),
    })?;
    let bundle = crate::custody::export_candidate_bundle(crate::custody::CandidateBundleExportInput {
        root: input.root,
        explain_value: &explain.value,
        out: input.bundle_dir,
        profile: crate::custody::CandidateBundleExportProfile::Public,
    })?;
    let profile_value = crate::codec::parse_text(
        &std::fs::read_to_string(input.bundle_dir.join("bundle-profile.preserves")).map_err(Failure::from)?,
    )?;
    let profile = crate::custody::parse_candidate_bundle_profile(&profile_value)?;
    let verify = crate::custody::verify_candidate_bundle(crate::custody::CandidateBundleVerifyInput {
        bundle_dir: input.bundle_dir,
    })?;
    debug_assert!(!plan.plan_ref.is_empty());
    debug_assert!(!verify.verify_ref.is_empty());
    Ok(GcFlow {
        plan,
        apply,
        execution,
        audit,
        explain,
        bundle,
        profile,
        verify,
    })
}

pub(in super::super) fn import_gc_values(root: &Path, admissions: &GcAdmissions, flow: &GcFlow) -> Result<Vec<String>> {
    let mut refs = Vec::new();
    for value in [
        &admissions.policy.value,
        &admissions.authority.value,
        &admissions.support.value,
        &admissions.index.value,
        &admissions.remote_gc.value,
        &admissions.clearance.value,
        &flow.plan.value,
        &flow.apply.value,
        &flow.execution.value,
        &flow.audit.value,
        &flow.explain.value,
        &flow.bundle.value,
        &flow.profile.value,
        &flow.verify.value,
    ] {
        let imported = crate::journal::import_artifact(root, &crate::codec::iovalue_from_packed(value)?)?;
        refs.push_limited_value(
            crate::codec::canonical_hash(&imported.receipt_value)?,
            MAX_OPERATOR_REFS,
            "retention dogfood ledger imports",
        )?;
    }
    debug_assert_eq!(refs.len(), 14);
    debug_assert!(refs.len() <= MAX_OPERATOR_REFS);
    Ok(refs)
}

pub(in super::super) fn gc_catalog(
    registry_root: &Path,
    ledger_root: &Path,
    object_ref: &str,
) -> Result<(crate::inventory_api::Call, String)> {
    let mcp_request = crate::inventory_api::mcp_request_value("search_retention_gc", vec![
        crate::codec::record("stage", vec![crate::codec::string("audit")]),
        crate::codec::record("object-ref", vec![crate::codec::string(object_ref)]),
        crate::codec::record("subsystem", vec![crate::codec::string("ledger-gc")]),
    ])?;
    let mcp_call = crate::inventory_api::call(registry_root, Some(ledger_root), &mcp_request)?;
    let catalog_receipt_ref = crate::codec::canonical_hash(&mcp_call.receipt_value)?;
    Ok((mcp_call, catalog_receipt_ref))
}

pub(in super::super) fn gc_bundle_diagnostics(flow: &GcFlow) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    append_dogfood_diagnostics(&mut diagnostics, "retention-bundle", &flow.bundle.diagnostics)?;
    append_dogfood_diagnostics(&mut diagnostics, "retention-bundle-profile", &flow.profile.diagnostics)?;
    append_dogfood_diagnostics(&mut diagnostics, "retention-bundle-verify", &flow.verify.diagnostics)?;
    Ok(diagnostics)
}

pub(in super::super) fn gc_artifact_refs(
    admissions: &GcAdmissions,
    flow: &GcFlow,
    response_ref: &str,
    ledger_import_refs: Vec<String>,
) -> Vec<String> {
    let mut refs = vec![
        admissions.policy.admission_ref.clone(),
        admissions.authority.admission_ref.clone(),
        admissions.support.admission_ref.clone(),
        admissions.index.admission_ref.clone(),
        admissions.remote_gc.admission_ref.clone(),
        admissions.clearance.clearance_ref.clone(),
        flow.plan.plan_ref.clone(),
        flow.apply.apply_ref.clone(),
        flow.execution.execution_ref.clone(),
        flow.audit.audit_ref.clone(),
        flow.explain.explain_ref.clone(),
        flow.bundle.bundle_ref.clone(),
        flow.profile.profile_ref.clone(),
        flow.verify.verify_ref.clone(),
        response_ref.to_string(),
    ];
    refs.extend(ledger_import_refs);
    debug_assert!(refs.len() >= 15);
    debug_assert!(!response_ref.is_empty());
    refs
}

pub(in super::super) fn finish_gc_run(input: GcFinishInput) -> GcRun {
    let GcFinishInput {
        object_ref,
        flow,
        mcp_call,
        catalog_receipt_ref,
        artifact_refs,
        bundle_diagnostics,
    } = input;
    let GcFlow {
        plan,
        apply,
        execution,
        audit,
        explain,
        bundle,
        profile,
        verify,
    } = flow;
    debug_assert!(!object_ref.is_empty());
    debug_assert!(!plan.plan_ref.is_empty());
    GcRun {
        object_ref,
        plan_ref: plan.plan_ref,
        plan_decision: plan.decision,
        plan_diagnostics: plan.diagnostics,
        apply_ref: apply.apply_ref,
        apply_decision: apply.decision,
        apply_diagnostics: apply.diagnostics,
        execution_ref: execution.execution_ref,
        execution_decision: execution.decision,
        execution_diagnostics: execution.diagnostics,
        audit_ref: audit.audit_ref,
        audit_decision: audit.decision,
        audit_diagnostics: audit.diagnostics,
        explain_ref: explain.explain_ref,
        bundle_ref: bundle.bundle_ref,
        bundle_profile_ref: profile.profile_ref,
        bundle_verify_ref: verify.verify_ref,
        bundle_verify_decision: verify.decision,
        bundle_diagnostics,
        catalog_request_ref: mcp_call.request.request_ref,
        catalog_receipt_ref,
        catalog_response_ref: mcp_call.response_ref,
        catalog_decision: mcp_call.decision,
        artifact_refs,
    }
}

pub(in super::super) fn store_retention_admission_fixture(
    input: RetentionAdmissionFixtureInput<'_>,
) -> Result<crate::custody::EvidenceAdmission> {
    let bound_refs = vec![dogfood_ref(&format!("retention-{}-bound", input.label))?];
    crate::custody::store_evidence_admission(input.root, &crate::custody::EvidenceAdmissionInput {
        kind: input.kind,
        decision: "pass",
        requester_ref: input.requester_ref,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        bound_refs: &bound_refs,
        retained_refs: &[],
        remote_refs: input.remote_refs,
        is_reference_index_complete: true,
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
}

pub(in super::super) fn append_dogfood_diagnostics(
    sink: &mut impl PushLimited<String>,
    label: &str,
    diagnostics: &[String],
) -> Result<()> {
    for diagnostic in diagnostics {
        sink.push_limited_value(
            format!("{label}:{diagnostic}"),
            MAX_OPERATOR_DIAGNOSTICS,
            "operator dogfood diagnostics",
        )?;
    }
    Ok(())
}
