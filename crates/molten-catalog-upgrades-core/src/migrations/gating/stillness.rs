//! A denial must leave the pre-cutover upgrade state untouched: its receipt binds the state
//! snapshot refs before and after and checks they agree.

use molten_preserves_core::bounded::VecSink;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy)]
pub struct UpgradeMutationBoundaryInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub before_state_ref: &'a str,
    pub after_state_ref: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeMutationBoundaryDecision {
    pub diagnostics: Vec<String>,
    pub checks: Vec<UpgradeCheckPair>,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn evaluate_upgrade_no_mutation_boundary(
    input: &UpgradeMutationBoundaryInput<'_>,
) -> Result<UpgradeMutationBoundaryDecision> {
    codec::require_non_empty(input.operation, codec::FieldLabel("upgrade no-mutation operation"))?;
    codec::validate_ref(
        input.before_state_ref,
        molten_preserves_core::view::FieldLabel("upgrade no-mutation before state ref"),
    )?;
    codec::validate_ref(
        input.after_state_ref,
        molten_preserves_core::view::FieldLabel("upgrade no-mutation after state ref"),
    )?;
    if input.decision != "pass" && input.decision != "deny" {
        return Err(KernelError::invalid_harness(format!(
            "unsupported upgrade no-mutation decision {}",
            input.decision
        )));
    }
    let is_preserved = input.before_state_ref == input.after_state_ref;
    let is_denial = input.decision == "deny";
    let mut diagnostics = Vec::new();
    if is_denial && !is_preserved {
        let diagnostic = format!(
            "upgrade {} denial mutated pre-cutover state: before {} after {}",
            input.operation, input.before_state_ref, input.after_state_ref
        );
        codec::push(&mut diagnostics, diagnostic, MAX_UPGRADE_DIAGNOSTICS, "upgrade no-mutation diagnostics")?;
    }
    let check_status = if is_denial { pass_fail(is_preserved) } else { "pass" };
    debug_assert!(!is_denial || is_preserved || !diagnostics.is_empty());
    debug_assert!(input.decision == "pass" || input.decision == "deny");
    Ok(UpgradeMutationBoundaryDecision {
        diagnostics,
        checks: vec![("no-mutation-on-deny", check_status)],
    })
}

/// Context passed to [`bind_denial_boundary`].
#[derive(Clone, Copy, Debug)]
pub struct DenialBoundaryContext<'a> {
    pub operation: &'a str,
    pub before_state_ref: &'a str,
}

/// For a denied `outcome`, binds the state snapshot refs before and after (`after_state_ref` reads
/// it only then) into `refs` and the boundary's diagnostics and check into `outcome`.
pub fn bind_denial_boundary<E>(
    ctx: DenialBoundaryContext<'_>,
    outcome: &mut TaskOutcome,
    refs: &mut impl VecSink<String>,
    after_state_ref: impl FnOnce() -> core::result::Result<String, E>,
) -> core::result::Result<(), E>
where
    E: From<KernelError>,
{
    if outcome.decision != "deny" {
        return Ok(());
    }
    let after_state_ref = after_state_ref()?;
    codec::push(refs, ctx.before_state_ref.to_string(), MAX_UPGRADE_REFS, "upgrade denial state refs")?;
    codec::push(refs, after_state_ref.clone(), MAX_UPGRADE_REFS, "upgrade denial state refs")?;
    let boundary = evaluate_upgrade_no_mutation_boundary(&UpgradeMutationBoundaryInput {
        operation: ctx.operation,
        decision: outcome.decision,
        before_state_ref: ctx.before_state_ref,
        after_state_ref: &after_state_ref,
    })?;
    for diagnostic in boundary.diagnostics {
        let label = "upgrade no-mutation diagnostics";
        codec::push(&mut outcome.diagnostics, diagnostic, MAX_UPGRADE_DIAGNOSTICS, label)?;
    }
    outcome.checks.extend(boundary.checks);
    debug_assert_eq!(outcome.decision, "deny");
    debug_assert!(!after_state_ref.is_empty());
    Ok(())
}
