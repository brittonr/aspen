//! The dependency impact set: every artifact whose text names an impacted ref, to a fixed point.

use alloc::collections::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub fn validate_impact_seeds(seed_refs: &[String]) -> Result<()> {
    Ok(codec::REFS.validate_refs(seed_refs, "impact seed ref")?)
}

/// The seeds plus every artifact, given as `(artifact ref, rendered text)`, whose text contains an
/// impacted ref, repeated until no artifact joins; sorted.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn impacted_refs(seed_refs: &[String], artifacts: &[(String, String)]) -> Vec<String> {
    let mut impacted: BTreeSet<String> = seed_refs.iter().cloned().collect();
    let mut has_changed_impact = true;
    while has_changed_impact {
        has_changed_impact = false;
        let seeds: Vec<String> = impacted.iter().cloned().collect();
        for (artifact_ref, text) in artifacts {
            let is_new = !impacted.contains(artifact_ref) && seeds.iter().any(|seed| text.contains(seed.as_str()));
            if is_new {
                impacted.insert(artifact_ref.clone());
                has_changed_impact = true;
            }
        }
    }
    impacted.into_iter().collect()
}
