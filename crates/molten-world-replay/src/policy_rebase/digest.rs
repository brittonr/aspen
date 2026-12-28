use std::collections::BTreeSet;

use super::BLAKE3_HEX_LEN;
use super::MAX_POLICY_REBASE_TEXT_BYTES;
use super::POLICY_REBASE_PLAN_DOMAIN_V1;
use super::VAT_CAPABILITY_SURFACE_DOMAIN_V1;
use super::error::PolicyRebaseError;
use super::surface::VatCapabilitySliceEntry;
use super::surface::VatRebaseDecision;

/// Returns `true` iff `value` is an exact 64-character lowercase hexadecimal BLAKE3 digest.
#[must_use]
pub fn is_canonical_blake3_hex(value: &str) -> bool {
    value.len() == BLAKE3_HEX_LEN && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(super) fn validate_blake3_hex(field: &'static str, value: &str) -> Result<(), PolicyRebaseError> {
    if is_canonical_blake3_hex(value) {
        Ok(())
    } else {
        Err(PolicyRebaseError::InvalidDigest {
            field,
            value: value.to_string(),
        })
    }
}

pub(super) fn is_bounded_ascii_text(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_POLICY_REBASE_TEXT_BYTES
        && value.is_ascii()
        && value.trim() == value
        && !value.bytes().any(|byte| byte.is_ascii_control())
}

pub(super) fn validate_vat_id(vat_id: &str) -> Result<(), PolicyRebaseError> {
    if is_bounded_ascii_text(vat_id) {
        Ok(())
    } else {
        Err(PolicyRebaseError::InvalidVatId {
            vat_id: vat_id.to_string(),
        })
    }
}

fn update_part(hasher: &mut blake3::Hasher, value: &[u8]) {
    let length = u64::try_from(value.len()).unwrap_or(u64::MAX);
    hasher.update(&length.to_le_bytes());
    hasher.update(value);
}

fn update_field(hasher: &mut blake3::Hasher, label: &str, value: &[u8]) {
    update_part(hasher, label.as_bytes());
    update_part(hasher, value);
}

pub(super) fn compute_surface_digest(vat_id: &str, entries: &BTreeSet<&VatCapabilitySliceEntry>) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(VAT_CAPABILITY_SURFACE_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "vat_id", vat_id.as_bytes());
    let count = u64::try_from(entries.len()).unwrap_or(u64::MAX);
    update_field(&mut hasher, "entry_count", &count.to_le_bytes());
    for entry in entries {
        update_field(&mut hasher, "capability_action", entry.capability_action.as_bytes());
        update_field(&mut hasher, "resource_scope", entry.resource_scope.as_bytes());
        update_field(&mut hasher, "policy_rule_digest", entry.policy_rule_digest.as_bytes());
        update_field(&mut hasher, "revocation_epoch_digest", entry.revocation_epoch_digest.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

pub(super) fn compute_plan_digest(
    old_policy_tree_hash: &str,
    new_policy_tree_hash: &str,
    decisions: &[VatRebaseDecision],
    early_cutoff_count: usize,
    replay_required_count: usize,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(POLICY_REBASE_PLAN_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "old_policy_tree_hash", old_policy_tree_hash.as_bytes());
    update_field(&mut hasher, "new_policy_tree_hash", new_policy_tree_hash.as_bytes());
    update_field(
        &mut hasher,
        "early_cutoff_count",
        &u64::try_from(early_cutoff_count).unwrap_or(u64::MAX).to_le_bytes(),
    );
    update_field(
        &mut hasher,
        "replay_required_count",
        &u64::try_from(replay_required_count).unwrap_or(u64::MAX).to_le_bytes(),
    );
    update_field(&mut hasher, "decision_count", &u64::try_from(decisions.len()).unwrap_or(u64::MAX).to_le_bytes());
    for decision in decisions {
        match decision {
            VatRebaseDecision::SkipEarlyCutoff {
                vat_id,
                surface_digest,
                reused_final_state_hash,
            } => {
                update_field(&mut hasher, "kind", b"skip_early_cutoff");
                update_field(&mut hasher, "vat_id", vat_id.as_bytes());
                update_field(&mut hasher, "surface_digest", surface_digest.as_bytes());
                update_field(&mut hasher, "reused_final_state_hash", reused_final_state_hash.as_bytes());
            }
            VatRebaseDecision::ReplayRequired {
                vat_id,
                old_surface_digest,
                new_surface_digest,
                reason,
            } => {
                update_field(&mut hasher, "kind", b"replay_required");
                update_field(&mut hasher, "vat_id", vat_id.as_bytes());
                match old_surface_digest {
                    Some(old) => {
                        update_field(&mut hasher, "has_old_surface", &[1]);
                        update_field(&mut hasher, "old_surface_digest", old.as_bytes());
                    }
                    None => {
                        update_field(&mut hasher, "has_old_surface", &[0]);
                    }
                }
                update_field(&mut hasher, "new_surface_digest", new_surface_digest.as_bytes());
                update_field(&mut hasher, "reason", reason.as_str().as_bytes());
            }
        }
    }
    hasher.finalize().to_hex().to_string()
}
