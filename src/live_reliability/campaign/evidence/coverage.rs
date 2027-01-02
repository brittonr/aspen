//! Whether the evidence bundles an operator supplies are exactly the ones a production policy
//! binds, each assembled for the policy's environment and startup source binding. The check is
//! pure; the shell re-verifies every bundle against its artifacts first, so a bundle's
//! `binding_ref` is also the binding every campaign summary in it ran on.

type Policy = molten_coordination_core::roster::ConsensusEngineProductionPolicy;

/// One re-verified bundle and the `evidence.<class>` ref its verification recomputed.
pub struct Verified<'a> {
    pub bundle: &'a super::super::bundle::Digested,
    pub evidence_ref: &'a str,
}

/// Every way the supplied bundles fail to be the policy's evidence; empty when each class the
/// policy binds has exactly one supplied bundle, whose ref the policy binds for that class and
/// which was assembled for the policy's environment and startup source binding.
// r[impl molten.fabric_consistency.production_evidence_binding]
pub fn diagnostics(policy: &Policy, bundles: &[Verified<'_>]) -> Vec<String> {
    let mut supplied = std::collections::BTreeMap::<&str, usize>::new();
    for verified in bundles {
        let count: &mut usize = supplied.entry(verified.bundle.class.as_str()).or_default();
        *count = count.saturating_add(1);
    }
    let per_bundle = bundles.iter().flat_map(|verified| bundle_diagnostics(policy, verified)).flatten();
    let per_class = policy.evidence.keys().filter_map(|class| match supplied.get(class.as_str()) {
        Some(1) => None,
        Some(count) => Some(format!("{count} bundles were supplied for evidence class {class}")),
        None => Some(format!("no bundle was supplied for evidence class {class}, which the policy binds")),
    });
    per_bundle.chain(per_class).collect()
}

/// The declaration every bundle was re-judged against must be the policy's: its ref the policy's
/// `failure_model_ref`, for the policy's environment. Otherwise the keys that authenticated the
/// evidence are not the ones the policy binds.
// r[impl molten.fabric_consistency.production_evidence_keys]
pub fn declaration_diagnostic(policy: &Policy, declaration: &super::super::bundle::Declaration) -> Option<String> {
    let is_bound =
        declaration.declaration_ref == policy.failure_model_ref && declaration.environment == policy.environment;
    (!is_bound).then(|| {
        format!(
            "environment declaration {} for {} is not the policy's failure model {} for {}",
            declaration.declaration_ref, declaration.environment, policy.failure_model_ref, policy.environment
        )
    })
}

fn bundle_diagnostics(policy: &Policy, verified: &Verified<'_>) -> [Option<String>; 3] {
    let bundle = verified.bundle;
    let class = &bundle.class;
    let bound = policy.evidence.get(class).map(String::as_str);
    debug_assert!(!class.is_empty());
    debug_assert!(!verified.evidence_ref.is_empty());
    [
        (bound != Some(verified.evidence_ref)).then(|| {
            format!(
                "bundle evidence.{class} = {} is not the ref the policy binds for {class} ({})",
                verified.evidence_ref,
                bound.unwrap_or("none")
            )
        }),
        (bundle.environment != policy.environment).then(|| {
            format!(
                "bundle evidence.{class} was assembled for environment {}, not the policy's {}",
                bundle.environment, policy.environment
            )
        }),
        (bundle.binding_ref != policy.source_binding_ref).then(|| {
            format!(
                "bundle evidence.{class} was assembled for startup source binding {}, not the policy's {}",
                bundle.binding_ref, policy.source_binding_ref
            )
        }),
    ]
}
