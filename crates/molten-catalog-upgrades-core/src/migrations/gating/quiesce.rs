//! Session drain readiness: a drain passes only on a passing, terminal protocol session gate for
//! the bound protocol, with the task's refs bound to the plan. A drained gate is evidence, never
//! authority.

use molten_preserves_core::model::*;

use super::*;
use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// What a drain reads from one protocol session gate receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolDrainGateEvidence {
    pub gate_ref: String,
    pub decision: String,
    pub protocol_ref: String,
    pub session_ids: Vec<String>,
    pub terminal_state_refs: Vec<String>,
}

impl From<&molten_protocol_session_core::conversation::LifecycleGateReceipt> for ProtocolDrainGateEvidence {
    fn from(gate: &molten_protocol_session_core::conversation::LifecycleGateReceipt) -> Self {
        Self {
            gate_ref: gate.receipt_ref.clone(),
            decision: gate.decision.clone(),
            protocol_ref: gate.protocol_ref.clone(),
            session_ids: gate.session_ids.clone(),
            terminal_state_refs: gate.final_state_refs.clone(),
        }
    }
}

/// The gate evidence in the ledger artifact `evidence_ref`, or the drain diagnostic naming why it
/// is not a protocol session gate receipt.
pub fn drain_gate_evidence(
    evidence_ref: &str,
    value: &PackedValue,
) -> core::result::Result<ProtocolDrainGateEvidence, String> {
    molten_protocol_session_core::conversation::parse_lifecycle_gate_receipt(value)
        .map(|gate| ProtocolDrainGateEvidence::from(&gate))
        .map_err(|error| {
            let failure = KernelError::from(error).failure_text();
            format!("protocol drain evidence {evidence_ref} is not a protocol session gate receipt: {failure}")
        })
}

#[derive(Debug, Clone, Copy)]
pub struct UpgradeDrainReadinessInput<'a> {
    pub task_id: &'a str,
    pub subject: &'a str,
    pub from_ref: Option<&'a str>,
    pub to_ref: Option<&'a str>,
    pub affected_refs: &'a [String],
    pub compatibility_old_refs: &'a [String],
    pub compatibility_new_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub gate_evidence: &'a [ProtocolDrainGateEvidence],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeDrainReadinessDecision {
    pub decision: &'static str,
    pub diagnostics: Vec<String>,
    pub checks: Vec<UpgradeCheckPair>,
    pub terminal_state_refs: Vec<String>,
}

/// What the gates of one drain established.
#[derive(Default)]
struct GateFindings {
    has_gate: bool,
    has_decision_pass: bool,
    has_terminal_state: bool,
    has_protocol_match: bool,
    terminal_state_refs: Vec<String>,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn evaluate_upgrade_drain_readiness(
    input: &UpgradeDrainReadinessInput<'_>,
) -> Result<UpgradeDrainReadinessDecision> {
    tethers::validate_drain_input(input)?;
    let mut diagnostics = Vec::new();
    if input.evidence_refs.is_empty() {
        diagnostics.push(
            "drain-sessions task requires a protocol-session-gate-receipt-v1 precondition or postcondition ref"
                .to_string(),
        );
    }
    let expected_refs = tethers::expected_protocol_refs(input)?;
    let (has_affected_binding, affected_diagnostics) = tethers::affected_ref_binding(input);
    diagnostics.extend(affected_diagnostics);
    let (has_compatibility_binding, compatibility_diagnostics) = tethers::compatibility_ref_binding(input);
    diagnostics.extend(compatibility_diagnostics);
    let (findings, gate_diagnostics) = inspect_gates(input.gate_evidence, &expected_refs)?;
    diagnostics.extend(gate_diagnostics);
    if !input.evidence_refs.is_empty() && !findings.has_gate {
        diagnostics.push("drain-sessions task did not bind any readable protocol session gate receipts".to_string());
    }
    let diagnostics = tethers::bounded_drain_diagnostics(diagnostics)?;
    let is_ready = diagnostics.is_empty()
        && !findings.terminal_state_refs.is_empty()
        && has_affected_binding
        && has_compatibility_binding;
    debug_assert!(!is_ready || diagnostics.is_empty());
    debug_assert!(!is_ready || !findings.terminal_state_refs.is_empty());
    Ok(UpgradeDrainReadinessDecision {
        decision: if is_ready { "pass" } else { "deny" },
        diagnostics,
        checks: vec![
            ("protocol-session-gate-bound", pass_fail(findings.has_gate)),
            ("protocol-session-gate-pass", pass_fail(findings.has_decision_pass)),
            ("protocol-terminal-state", pass_fail(findings.has_terminal_state)),
            ("protocol-ref-bound", pass_fail(findings.has_protocol_match)),
            ("protocol-affected-ref-bound", pass_fail(has_affected_binding)),
            ("protocol-compatibility-ref-bound", pass_fail(has_compatibility_binding)),
            ("protocol-session-drain", pass_fail(is_ready)),
            ("protocol-drain-is-not-authority", "pass"),
        ],
        terminal_state_refs: findings.terminal_state_refs,
    })
}

/// Diagnoses every gate that denied, binds no terminal state, or is for another protocol; collects
/// the terminal state refs of the gates that drained.
fn inspect_gates(gates: &[ProtocolDrainGateEvidence], expected_refs: &[String]) -> Result<(GateFindings, Vec<String>)> {
    let mut findings = GateFindings::default();
    let mut diagnostics = Vec::with_capacity(gates.len().saturating_mul(3));
    for gate in gates {
        let is_decision_pass = gate.decision == "pass";
        let is_terminal = !gate.session_ids.is_empty() && !gate.terminal_state_refs.is_empty();
        let is_protocol_match = expected_refs.iter().any(|expected| expected == &gate.protocol_ref);
        findings.has_gate = true;
        findings.has_decision_pass |= is_decision_pass;
        findings.has_terminal_state |= is_terminal;
        findings.has_protocol_match |= is_protocol_match;
        let gate_diagnostics = [
            (
                is_decision_pass,
                format!("protocol drain gate {} denied with decision {}", gate.gate_ref, gate.decision),
            ),
            (is_terminal, format!("protocol drain gate {} does not bind terminal session state", gate.gate_ref)),
            (
                is_protocol_match,
                format!(
                    "protocol drain gate {} is for {}, expected one of {}",
                    gate.gate_ref,
                    gate.protocol_ref,
                    expected_refs.join(",")
                ),
            ),
        ];
        diagnostics.extend(gate_diagnostics.into_iter().filter(|(holds, _)| !holds).map(|(_, diagnostic)| diagnostic));
        if is_decision_pass && is_terminal && is_protocol_match {
            for terminal_state_ref in &gate.terminal_state_refs {
                let label = "upgrade protocol drain terminal state refs";
                codec::push(&mut findings.terminal_state_refs, terminal_state_ref.clone(), MAX_UPGRADE_REFS, label)?;
            }
        }
    }
    debug_assert_eq!(findings.has_gate, !gates.is_empty());
    debug_assert!(u64::try_from(findings.terminal_state_refs.len()).is_ok_and(|count| count <= MAX_UPGRADE_REFS));
    Ok((findings, diagnostics))
}

/// The drain task outcome: the readiness decision over the readable gates, denied whenever the
/// shell could not read one (`unread_diagnostics`) or no drained gate bound terminal state.
pub fn drain_outcome<V>(
    plan: &UpgradePlan<V>,
    task: &UpgradeTask,
    evidence_refs: &[String],
    gate_evidence: &[ProtocolDrainGateEvidence],
    mut unread_diagnostics: Vec<String>,
) -> Result<TaskOutcome> {
    let readiness = evaluate_upgrade_drain_readiness(&UpgradeDrainReadinessInput {
        task_id: &task.task_id,
        subject: &task.subject,
        from_ref: task.from_ref.as_deref(),
        to_ref: task.to_ref.as_deref(),
        affected_refs: &plan.affected_refs,
        compatibility_old_refs: &plan.compatibility.old_refs,
        compatibility_new_refs: &plan.compatibility.new_refs,
        evidence_refs,
        gate_evidence,
    })?;
    unread_diagnostics.extend(readiness.diagnostics);
    let unread_diagnostics = tethers::bounded_drain_diagnostics(unread_diagnostics)?;
    let is_drained = unread_diagnostics.is_empty() && !readiness.terminal_state_refs.is_empty();
    debug_assert!(u64::try_from(unread_diagnostics.len()).is_ok_and(|count| count <= MAX_UPGRADE_DIAGNOSTICS));
    debug_assert!(!is_drained || unread_diagnostics.is_empty());
    Ok(TaskOutcome {
        decision: if is_drained { readiness.decision } else { "deny" },
        diagnostics: unread_diagnostics,
        checks: readiness.checks,
    })
}
