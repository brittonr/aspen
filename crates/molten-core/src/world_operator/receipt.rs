use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const PLAN_AND_SHELL_BLOCKER_CAPACITY: usize = 2;

// r[impl molten.world_operator.receipt]
pub fn build_ops_workflow_voucher(
    plan: &OpsWorkflowBlueprint,
    links: Vec<OpsVoucherLink>,
    shell_blocker: Option<OpsWorkflowBlocker>,
) -> Result<OpsWorkflowVoucher, Vec<OpsWorkflowIssue>> {
    let mut issues = validate_links(plan, &links);
    let first_blocker = select_first_blocker(plan, &links, shell_blocker);
    validate_blocker_boundary(plan, &links, first_blocker.as_ref(), &mut issues);
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    let completion = classify_completion(plan, &links, first_blocker.as_ref());
    let mut receipt = OpsWorkflowVoucher {
        schema: WORLD_WORKFLOW_RECEIPT_SCHEMA,
        receipt_ref: String::new(),
        plan_ref: plan.plan_ref.clone(),
        links,
        completion,
        first_blocker,
        non_claims: workflow_non_claims(),
    };
    receipt.receipt_ref = identify_ops_workflow_receipt(&receipt).map_err(|issue| vec![issue])?;
    debug_assert!(issues.is_empty());
    debug_assert!(!receipt.receipt_ref.is_empty());
    Ok(receipt)
}

pub fn summarize_ops_workflow(
    plan: &OpsWorkflowBlueprint,
    receipt: &OpsWorkflowVoucher,
) -> Result<OpsWorkflowSummary, OpsWorkflowIssue> {
    let mut summary = OpsWorkflowSummary {
        schema: WORLD_WORKFLOW_SUMMARY_SCHEMA,
        summary_ref: String::new(),
        plan_ref: plan.plan_ref.clone(),
        completion: receipt.completion,
        operation_count: plan.operations.len(),
        linked_receipt_count: receipt.links.len(),
        first_blocker: receipt.first_blocker.clone(),
        non_claims: workflow_non_claims(),
    };
    summary.summary_ref = identify_ops_workflow_summary(&summary)?;
    Ok(summary)
}

// r[impl molten.world_operator.diagnostics]
pub fn render_ops_workflow_summary(summary: &OpsWorkflowSummary) -> Result<String, OpsWorkflowIssue> {
    let gate = summary
        .first_blocker
        .as_ref()
        .map_or_else(|| "none".to_string(), |gate| format!("{}:{}", gate.operation_id, gate.code.as_str()));
    let rendered = format!(
        "plan_ref={} summary_ref={} completion={} operations={} links={} first_blocker={} authority_granted=false release_eligible=false deletion_authorized=false",
        summary.plan_ref,
        summary.summary_ref,
        summary.completion.as_str(),
        summary.operation_count,
        summary.linked_receipt_count,
        gate,
    );
    if rendered.len() > MAX_WORLD_OPERATOR_TEXT_BYTES {
        Err(OpsWorkflowIssue::IdentityLengthExceeded)
    } else {
        debug_assert!(rendered.len() <= MAX_WORLD_OPERATOR_TEXT_BYTES);
        debug_assert!(rendered.contains("authority_granted=false"));
        Ok(rendered)
    }
}

fn validate_links(plan: &OpsWorkflowBlueprint, links: &[OpsVoucherLink]) -> Vec<OpsWorkflowIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_OPERATOR_DIAGNOSTICS);
    if links.len() > MAX_WORLD_OPERATOR_RECEIPT_LINKS {
        issues.push(OpsWorkflowIssue::ReceiptLimitExceeded);
        return issues;
    }
    let operation_positions = plan
        .operations
        .iter()
        .enumerate()
        .map(|(position, operation)| (operation.operation_id.as_str(), (position, operation.kind)))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let mut last_position = None;
    for link in links {
        validate_link(link, &operation_positions, &mut last_position, &mut issues);
    }
    issues
}

fn validate_link(
    link: &OpsVoucherLink,
    operation_positions: &alloc::collections::BTreeMap<&str, (usize, OpsOperationKind)>,
    last_position: &mut Option<usize>,
    issues: &mut Vec<OpsWorkflowIssue>,
) {
    let initial_len = issues.len();
    let Some((position, kind)) = operation_positions.get(link.operation_id.as_str()).copied() else {
        issues.push(OpsWorkflowIssue::ReceiptOperationMissing(link.operation_id.clone()));
        return;
    };
    if link.kind != kind || last_position.is_some_and(|last| position < last) {
        issues.push(OpsWorkflowIssue::ReceiptOrderMismatch);
    }
    if link.owner != kind.owner() {
        issues.push(OpsWorkflowIssue::ReceiptOwnerMismatch);
    }
    *last_position = Some(position);
    if !is_content_ref(&link.operation_id) || !is_content_ref(&link.component_ref) {
        issues.push(OpsWorkflowIssue::InvalidReference("receipt-link"));
    }
    if link.claims_authority {
        issues.push(OpsWorkflowIssue::ReceiptOverclaimsAuthority);
    }
    if link.claims_deletion_authority {
        issues.push(OpsWorkflowIssue::ReceiptOverclaimsDeletionAuthority);
    }
    if link.sensitive_material_present {
        issues.push(OpsWorkflowIssue::ReceiptContainsSensitiveMaterial);
    }
    debug_assert!(issues.len() >= initial_len);
    debug_assert_eq!(*last_position, Some(position));
}

fn select_first_blocker(
    plan: &OpsWorkflowBlueprint,
    links: &[OpsVoucherLink],
    shell_blocker: Option<OpsWorkflowBlocker>,
) -> Option<OpsWorkflowBlocker> {
    let mut blockers = Vec::with_capacity(links.len().saturating_add(PLAN_AND_SHELL_BLOCKER_CAPACITY));
    if let Some(gate) = &plan.first_blocker {
        blockers.push(gate.clone());
    }
    if let Some(gate) = shell_blocker {
        blockers.push(gate);
    }
    for link in links {
        let code = match link.state {
            OpsComponentCompletionState::Blocked => Some(OpsWorkflowBlockerCode::ComponentDenied),
            OpsComponentCompletionState::Unknown => Some(OpsWorkflowBlockerCode::ComponentOutcomeUnknown),
            OpsComponentCompletionState::Planned | OpsComponentCompletionState::Complete => None,
        };
        if let Some(code) = code {
            blockers.push(OpsWorkflowBlocker {
                operation_id: link.operation_id.clone(),
                code,
                evidence_ref: Some(link.component_ref.clone()),
            });
        }
    }
    let blocker_count = blockers.len();
    let selected = blockers.into_iter().min_by_key(|gate| blocker_position(plan, gate));
    debug_assert_eq!(selected.is_some(), blocker_count > 0);
    debug_assert!(selected.is_some() || plan.first_blocker.is_none());
    selected
}

fn blocker_position(plan: &OpsWorkflowBlueprint, gate: &OpsWorkflowBlocker) -> usize {
    plan.operations
        .iter()
        .position(|operation| operation.operation_id == gate.operation_id)
        .unwrap_or(plan.operations.len())
}

fn validate_blocker_boundary(
    plan: &OpsWorkflowBlueprint,
    links: &[OpsVoucherLink],
    first_blocker: Option<&OpsWorkflowBlocker>,
    issues: &mut Vec<OpsWorkflowIssue>,
) {
    let Some(first_blocker) = first_blocker else {
        return;
    };
    let boundary = blocker_position(plan, first_blocker);
    for link in links {
        let position = plan
            .operations
            .iter()
            .position(|operation| operation.operation_id == link.operation_id)
            .unwrap_or(plan.operations.len());
        if position > boundary {
            issues.push(OpsWorkflowIssue::ReceiptAfterBlocker);
        }
    }
}

fn classify_completion(
    plan: &OpsWorkflowBlueprint,
    links: &[OpsVoucherLink],
    first_blocker: Option<&OpsWorkflowBlocker>,
) -> OpsWorkflowCompletionState {
    if first_blocker.is_some_and(|gate| gate.code == OpsWorkflowBlockerCode::ComponentOutcomeUnknown) {
        return OpsWorkflowCompletionState::Unknown;
    }
    if first_blocker.is_some() {
        return OpsWorkflowCompletionState::Blocked;
    }
    let completed = links
        .iter()
        .filter(|link| link.state == OpsComponentCompletionState::Complete)
        .map(|link| link.operation_id.as_str())
        .collect::<alloc::collections::BTreeSet<_>>();
    let planned = links
        .iter()
        .filter(|link| link.state == OpsComponentCompletionState::Planned)
        .map(|link| link.operation_id.as_str())
        .collect::<alloc::collections::BTreeSet<_>>();
    debug_assert!(first_blocker.is_none());
    debug_assert!(completed.len() <= links.len());
    if completed.len() == plan.operations.len() {
        OpsWorkflowCompletionState::Complete
    } else if planned.len() == plan.operations.len() || links.is_empty() {
        OpsWorkflowCompletionState::Planned
    } else {
        OpsWorkflowCompletionState::Partial
    }
}
