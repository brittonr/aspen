use super::super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShutdownAdmissionInput<'a> {
    pub request: &'a ControlRequest,
    pub startup_receipt_ref: &'a str,
    pub adapter_receipts: &'a [NodeAdapterReceiptRef],
    pub has_active_lock: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShutdownPlan {
    pub startup_receipt_ref: String,
    pub adapter_receipts: Vec<NodeAdapterReceiptRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShutdownAdmission {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub plan: Option<ShutdownPlan>,
}

pub(in super::super) const MAX_SHUTDOWN_ADMISSION_ADAPTERS: usize = MAX_NODE_ADAPTERS;

const _: () = assert!(MAX_SHUTDOWN_ADMISSION_ADAPTERS >= REQUIRED_RUNTIME_ADAPTERS.len());

// r[impl molten.audit_f01.admission]
pub fn admit_node_shutdown(input: &ShutdownAdmissionInput<'_>) -> Result<ShutdownAdmission> {
    let mut diagnostics = Vec::new();
    push_request_findings(input, &mut diagnostics)?;
    push_adapter_findings(input, &mut diagnostics)?;
    if diagnostics.is_empty() {
        debug_assert!(diagnostics.is_empty());
        return Ok(ShutdownAdmission {
            decision: "pass".to_string(),
            diagnostics,
            plan: Some(ShutdownPlan {
                startup_receipt_ref: input.startup_receipt_ref.to_string(),
                adapter_receipts: input.adapter_receipts.iter().rev().cloned().collect(),
            }),
        });
    }
    debug_assert!(!diagnostics.is_empty());
    Ok(ShutdownAdmission {
        decision: "deny".to_string(),
        diagnostics,
        plan: None,
    })
}

pub(in super::super) fn push_request_findings(
    input: &ShutdownAdmissionInput<'_>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    if input.request.operation != "shutdown" {
        push_diagnostic(
            diagnostics,
            format!("node shutdown admission requires shutdown operation, got {}", input.request.operation),
        )?;
    }
    if input.request.authority_refs.is_empty() {
        push_diagnostic(diagnostics, "node control authority refs missing".to_string())?;
    }
    if input.request.policy_refs.is_empty() {
        push_diagnostic(diagnostics, "node control policy refs missing".to_string())?;
    }
    if input.request.resource_refs.is_empty() {
        push_diagnostic(diagnostics, "node control resource refs missing".to_string())?;
    }
    if input.has_active_lock {
        debug_assert!(input.has_active_lock);
        return Ok(());
    }
    debug_assert!(!input.has_active_lock);
    push_diagnostic(diagnostics, "node shutdown admission requires an active node lock".to_string())
}

pub(in super::super) fn push_adapter_findings(
    input: &ShutdownAdmissionInput<'_>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    ensure_count_at_most(
        crate::bounded::CountBound {
            count: input.adapter_receipts.len(),
            maximum: MAX_SHUTDOWN_ADMISSION_ADAPTERS,
        },
        "node shutdown admission adapters",
    )?;
    debug_assert!(input.adapter_receipts.len() <= MAX_SHUTDOWN_ADMISSION_ADAPTERS);
    if input.adapter_receipts.is_empty() {
        push_diagnostic(diagnostics, "node shutdown admission requires startup adapter evidence".to_string())?;
    }
    if let Err(error) =
        validate_ref(input.startup_receipt_ref, crate::codec::FieldLabel("node shutdown admission startup receipt ref"))
    {
        push_diagnostic(diagnostics, format!("node shutdown admission startup receipt ref invalid: {error}"))?;
    }
    for adapter in input.adapter_receipts {
        push_adapter_finding(diagnostics, adapter)?;
    }
    debug_assert!(input.adapter_receipts.len() <= MAX_NODE_ADAPTERS);
    Ok(())
}

pub(in super::super) fn push_adapter_finding(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    adapter: &NodeAdapterReceiptRef,
) -> Result<()> {
    if let Err(error) = validate_adapter_name(&adapter.name) {
        push_diagnostic(
            diagnostics,
            format!("node shutdown admission adapter {} binding invalid: {error}", adapter.name),
        )?;
    }
    if let Err(error) =
        validate_ref(&adapter.receipt_ref, crate::codec::FieldLabel("node shutdown admission adapter receipt ref"))
    {
        push_diagnostic(
            diagnostics,
            format!("node shutdown admission adapter {} receipt ref invalid: {error}", adapter.name),
        )?;
    }
    Ok(())
}

pub(in super::super) fn push_diagnostic(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    diagnostic: String,
) -> Result<()> {
    push_bounded(diagnostics, diagnostic, MAX_NODE_DIAGNOSTICS, "node shutdown admission diagnostics")
}
