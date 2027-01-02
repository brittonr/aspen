pub(crate) fn explain(args: super::command::ops::Explain) -> molten::failures::Result<()> {
    let super::command::ops::Explain {
        root,
        object_ref,
        object_kind,
        retention_class,
        action,
        subsystem,
        out,
    } = args;
    let explain = molten::custody::explain_candidate(molten::custody::CandidateExplainInput {
        root: &root,
        object_ref: &object_ref,
        object_kind: object_kind.as_deref(),
        retention_class: retention_class.as_deref(),
        action: action.as_deref(),
        subsystem: subsystem.as_deref(),
    })?;
    debug_assert!(!explain.explain_ref.is_empty(), "explain_ref must be non-empty");
    debug_assert_eq!(explain.object_ref, object_ref, "explain must match requested object_ref");
    let is_written_to_file = super::io::write_optional_preserves(out.as_ref(), &explain.value)?;
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "retention explain ref={} object={} pins={} admissions={} clearances={} plans={} applies={} executes={} audits={} receipts={} tombstones={} diagnostics={}",
            explain.explain_ref,
            explain.object_ref,
            explain.pin_refs.len(),
            explain.admission_refs.len(),
            explain.remote_clearance_refs.len(),
            explain.gc_plan_refs.len(),
            explain.gc_apply_refs.len(),
            explain.gc_execution_refs.len(),
            explain.gc_audit_refs.len(),
            explain.retention_receipt_refs.len(),
            explain.tombstone_refs.len(),
            explain.diagnostics.len()
        ),
    );
    Ok(())
}

pub(crate) fn bundle_export(args: super::command::ops::BundleExport) -> molten::failures::Result<()> {
    let super::command::ops::BundleExport {
        root,
        explain,
        out,
        profile,
    } = args;
    let explain_value = crate::app::shared::io::read_preserves_file(&explain)?;
    let profile = molten::custody::CandidateBundleExportProfile::parse(&profile)?;
    let bundle = molten::custody::export_candidate_bundle(molten::custody::CandidateBundleExportInput {
        root: &root,
        explain_value: &explain_value,
        out: &out,
        profile,
    })?;
    debug_assert!(!bundle.bundle_ref.is_empty(), "bundle_ref must be non-empty");
    debug_assert!(!bundle.explain_ref.is_empty(), "bundle explain_ref must be non-empty");
    eprintln!(
        "retention bundle ref={} explain={} profile={} artifacts={} diagnostics={} out={}",
        bundle.bundle_ref,
        bundle.explain_ref,
        profile.as_str(),
        bundle.artifact_refs.len(),
        bundle.diagnostics.len(),
        out.display()
    );
    Ok(())
}

pub(crate) fn bundle_verify(args: super::command::ops::BundleVerify) -> molten::failures::Result<()> {
    let super::command::ops::BundleVerify { bundle, receipt_out } = args;
    let verify =
        molten::custody::verify_candidate_bundle(molten::custody::CandidateBundleVerifyInput { bundle_dir: &bundle })?;
    let text = molten::codec::to_text(&molten::codec::iovalue_from_packed(&verify.value)?)?;
    debug_assert!(!verify.verify_ref.is_empty(), "bundle verify_ref must be non-empty");
    debug_assert!(!verify.decision.is_empty(), "bundle verify decision must be non-empty");
    if let Some(path) = receipt_out {
        crate::app::shared::io::write_file(&path, &text)?;
        eprintln!("retention bundle verify receipt {} written to {}", verify.verify_ref, path.display());
    } else {
        println!("{text}");
    }
    eprintln!(
        "retention bundle verify ref={} decision={} bundle={} files={} diagnostics={}",
        verify.verify_ref,
        verify.decision,
        verify.bundle_ref,
        verify.file_refs.len(),
        verify.diagnostics.len()
    );
    Ok(())
}

pub(crate) fn gc_plan(args: super::command::ops::GcPlan) -> molten::failures::Result<()> {
    let super::command::ops::GcPlan {
        root,
        subsystem,
        object_ref,
        object_kind,
        retention_class,
        action,
        retention,
        out,
    } = args;
    let evidence = retention.into_retention_evidence();
    let plan = molten::custody::store_gc_plan(molten::custody::GcPlanInput {
        root: &root,
        subsystem: &subsystem,
        object_ref: &object_ref,
        object_kind: &object_kind,
        retention_class: &retention_class,
        action: &action,
        evidence: &evidence,
    })?;
    debug_assert!(!plan.plan_ref.is_empty(), "gc plan_ref must be non-empty");
    debug_assert!(!plan.decision.is_empty(), "gc plan decision must be non-empty");
    let is_written_to_file = super::io::write_optional_preserves(out.as_ref(), &plan.value)?;
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "retention gc plan ref={} decision={} subsystem={} action={} object={} gates={} diagnostics={}",
            plan.plan_ref,
            plan.decision,
            plan.subsystem,
            plan.action,
            plan.object_ref,
            plan.gates.len(),
            plan.diagnostics.len()
        ),
    );
    Ok(())
}

pub(crate) fn gc_apply_plan(args: super::command::ops::GcApplyPlan) -> molten::failures::Result<()> {
    let super::command::ops::GcApplyPlan {
        root,
        plan_ref,
        receipt_out,
    } = args;
    let apply = molten::custody::apply_gc_plan(molten::custody::GcApplyFromPlanInput {
        root: &root,
        plan_ref: &plan_ref,
    })?;
    debug_assert!(!apply.apply_ref.is_empty(), "gc apply_ref must be non-empty");
    debug_assert!(!apply.decision.is_empty(), "gc apply decision must be non-empty");
    let is_written_to_file = super::io::write_optional_preserves(receipt_out.as_ref(), &apply.value)?;
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "retention gc apply ref={} decision={} plan={} recomputed={} receipt={} tombstone={} diagnostics={}",
            apply.apply_ref,
            apply.decision,
            apply.plan_ref,
            apply.recomputed_plan_ref,
            apply.retention_receipt_ref.as_deref().unwrap_or("none"),
            apply.tombstone_ref.as_deref().unwrap_or("none"),
            apply.diagnostics.len()
        ),
    );
    Ok(())
}

pub(crate) fn gc_audit(args: super::command::ops::GcAudit) -> molten::failures::Result<()> {
    let super::command::ops::GcAudit {
        root,
        execution_ref,
        out,
    } = args;
    let audit = molten::custody::audit_gc_execution(molten::custody::GcAuditInput {
        root: &root,
        execution_ref: &execution_ref,
    })?;
    debug_assert!(!audit.audit_ref.is_empty(), "gc audit_ref must be non-empty");
    debug_assert!(!audit.decision.is_empty(), "gc audit decision must be non-empty");
    let is_written_to_file = super::io::write_optional_preserves(out.as_ref(), &audit.value)?;
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "retention gc audit ref={} decision={} plan={} apply={} execution={} receipt={} tombstone={} diagnostics={}",
            audit.audit_ref,
            audit.decision,
            audit.plan_ref.as_deref().unwrap_or("none"),
            audit.apply_ref.as_deref().unwrap_or("none"),
            audit.execution_ref,
            audit.retention_receipt_ref.as_deref().unwrap_or("none"),
            audit.tombstone_ref.as_deref().unwrap_or("none"),
            audit.diagnostics.len()
        ),
    );
    Ok(())
}

pub(crate) fn check(args: super::command::ops::Check) -> molten::failures::Result<()> {
    let super::command::ops::Check {
        root,
        object_ref,
        object_kind,
        retention_class,
        action,
        requester_ref,
        is_reference_index_complete,
        retained_refs,
        remote_refs,
        policy_refs,
        evidence_refs,
        has_delete_authority,
        has_remote_gc_clearance,
        receipt_out,
    } = args;
    let evaluation = molten::custody::evaluate(molten::custody::EvaluationInput {
        root: &root,
        object_ref: &object_ref,
        object_kind: &object_kind,
        retention_class: &retention_class,
        action: &action,
        requester_ref: &requester_ref,
        is_reference_index_complete,
        retained_refs: &retained_refs,
        remote_refs: &remote_refs,
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
        has_delete_authority,
        has_remote_gc_clearance,
    })?;
    debug_assert!(!evaluation.receipt.decision.is_empty(), "retention check decision must be non-empty");
    debug_assert!(!evaluation.receipt.receipt_ref.is_empty(), "retention check receipt_ref must be non-empty");
    let is_written_to_file = super::io::write_optional_preserves(receipt_out.as_ref(), &evaluation.receipt.value)?;
    let tombstone_ref =
        evaluation.tombstone.as_ref().map(|tombstone| tombstone.tombstone_ref.as_str()).unwrap_or("none");
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "retention decision={} action={} object={} receipt={} tombstone={}",
            evaluation.receipt.decision,
            evaluation.receipt.action,
            evaluation.receipt.object_ref,
            evaluation.receipt.receipt_ref,
            tombstone_ref
        ),
    );
    Ok(())
}

pub(crate) fn run_fixture(args: super::command::ops::RunFixture) -> molten::failures::Result<()> {
    let super::command::ops::RunFixture { out } = args;
    let artifacts = molten::custody::run_fixture(&out)?;
    println!("retention fixture artifacts={} out={}", artifacts.len(), out.display());
    Ok(())
}

pub(crate) fn show(args: super::command::ops::Show) -> molten::failures::Result<()> {
    let super::command::ops::Show { artifact } = args;
    let value = crate::app::shared::io::read_preserves_file(&artifact)?;
    println!("{}", molten::custody::summary(&value)?);
    Ok(())
}
