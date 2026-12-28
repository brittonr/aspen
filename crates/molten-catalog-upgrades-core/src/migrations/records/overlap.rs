//! The compatibility window a plan declares: explicit, distinct old and new refs under policy.

use alloc::collections::*;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeCompatibilityWindow {
    pub old_refs: Vec<String>,
    pub new_refs: Vec<String>,
    pub expires_at: Option<u64>,
    pub policy_refs: Vec<String>,
}

pub(crate) fn validate_compatibility(compatibility: &UpgradeCompatibilityWindow) -> Result<()> {
    codec::require_non_empty_refs(&compatibility.old_refs, "compatibility old refs")?;
    codec::require_non_empty_refs(&compatibility.new_refs, "compatibility new refs")?;
    codec::require_non_empty_refs(&compatibility.policy_refs, "compatibility policy refs")?;
    let old: BTreeSet<_> = compatibility.old_refs.iter().collect();
    if compatibility.new_refs.iter().any(|new_ref| old.contains(new_ref)) {
        return Err(KernelError::invalid_harness("compatibility window old/new refs must be explicit and distinct"));
    }
    Ok(())
}

/// `<compatibility-window <old [...]> <new [...]> <expires-at <none>|<some n>> <policy [...]>>`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn compatibility_window_value(compatibility: &UpgradeCompatibilityWindow) -> Result<PackedValue> {
    validate_compatibility(compatibility)?;
    Ok(record("compatibility-window", vec![
        record("old", vec![refs_sequence(&compatibility.old_refs)]),
        record("new", vec![refs_sequence(&compatibility.new_refs)]),
        record("expires-at", vec![codec::optional_u64_value(compatibility.expires_at)]),
        record("policy", vec![refs_sequence(&compatibility.policy_refs)]),
    ]))
}

pub(crate) fn parse_compatibility_window(value: &PackedValue) -> Result<UpgradeCompatibilityWindow> {
    let fields = codec::simple_record_fields(value, "compatibility-window", 4)?;
    Ok(UpgradeCompatibilityWindow {
        old_refs: codec::record_ref_sequence(&fields[0], "old")?,
        new_refs: codec::record_ref_sequence(&fields[1], "new")?,
        expires_at: codec::record_optional_u64(&fields[2], "expires-at")?,
        policy_refs: codec::record_ref_sequence(&fields[3], "policy")?,
    })
}
