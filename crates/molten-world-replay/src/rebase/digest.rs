/// Returns `true` iff `value` is an exact 64-character lowercase hexadecimal BLAKE3 digest.
#[must_use]
pub fn is_canonical_blake3_hex(value: &str) -> bool {
    value.len() == super::BLAKE3_HEX_LEN
        && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(super) struct HexField<'a> {
    pub(super) field: &'static str,
    pub(super) value: &'a str,
}

pub(super) struct PlanHashInput<'a> {
    pub(super) old_policy_tree_hash: &'a str,
    pub(super) new_policy_tree_hash: &'a str,
    pub(super) decisions: &'a [super::surface::VatRecutDecision],
    pub(super) early_cutoff_count: usize,
    pub(super) replay_required_count: usize,
}

pub(super) fn validate_blake3_hex(named: HexField<'_>) -> Result<(), super::error::RuleRecutFailure> {
    if is_canonical_blake3_hex(named.value) {
        Ok(())
    } else {
        Err(super::error::RuleRecutFailure::InvalidDigest {
            field: named.field,
            value: named.value.to_string(),
        })
    }
}

pub(super) fn is_bounded_ascii_text(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= super::MAX_POLICY_REBASE_TEXT_BYTES
        && value.is_ascii()
        && value.trim() == value
        && !value.bytes().any(|byte| byte.is_ascii_control())
}

pub(super) fn validate_vat_id(vat_id: &str) -> Result<(), super::error::RuleRecutFailure> {
    if is_bounded_ascii_text(vat_id) {
        Ok(())
    } else {
        Err(super::error::RuleRecutFailure::InvalidVatId {
            vat_id: vat_id.to_string(),
        })
    }
}

fn update_part(
    hasher: &mut blake3::Hasher,
    field: &'static str,
    value: &[u8],
) -> Result<(), super::error::RuleRecutFailure> {
    let length_bytes =
        u64::try_from(value.len()).map_err(|_| super::error::RuleRecutFailure::LengthOverflow { field })?;
    hasher.update(&length_bytes.to_le_bytes());
    hasher.update(value);
    Ok(())
}

fn update_field(
    hasher: &mut blake3::Hasher,
    label: &'static str,
    value: &[u8],
) -> Result<(), super::error::RuleRecutFailure> {
    update_part(hasher, label, label.as_bytes())?;
    update_part(hasher, label, value)
}

pub(super) fn compute_surface_hash(
    vat_id: &str,
    entries: &std::collections::BTreeSet<&super::surface::VatCapabilitySliceEntry>,
) -> Result<String, super::error::RuleRecutFailure> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(super::VAT_CAPABILITY_SURFACE_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "vat_id", vat_id.as_bytes())?;
    let count = u64::try_from(entries.len())
        .map_err(|_| super::error::RuleRecutFailure::LengthOverflow { field: "entry_count" })?;
    update_field(&mut hasher, "entry_count", &count.to_le_bytes())?;
    for entry in entries {
        update_field(&mut hasher, "capability_action", entry.capability_action.as_bytes())?;
        update_field(&mut hasher, "resource_scope", entry.resource_scope.as_bytes())?;
        update_field(&mut hasher, "policy_rule_digest", entry.policy_rule_digest.as_bytes())?;
        update_field(&mut hasher, "revocation_epoch_digest", entry.revocation_epoch_digest.as_bytes())?;
    }
    let digest = hasher.finalize().to_hex().to_string();
    debug_assert_eq!(digest.len(), super::BLAKE3_HEX_LEN);
    debug_assert!(digest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    Ok(digest)
}

pub(super) fn compute_plan_hash(input: PlanHashInput<'_>) -> Result<String, super::error::RuleRecutFailure> {
    let PlanHashInput {
        old_policy_tree_hash,
        new_policy_tree_hash,
        decisions,
        early_cutoff_count,
        replay_required_count,
    } = input;
    let mut hasher = blake3::Hasher::new();
    hasher.update(super::POLICY_REBASE_PLAN_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "old_policy_tree_hash", old_policy_tree_hash.as_bytes())?;
    update_field(&mut hasher, "new_policy_tree_hash", new_policy_tree_hash.as_bytes())?;
    let early_cutoff_u64 =
        u64::try_from(early_cutoff_count).map_err(|_| super::error::RuleRecutFailure::LengthOverflow {
            field: "early_cutoff_count",
        })?;
    update_field(&mut hasher, "early_cutoff_count", &early_cutoff_u64.to_le_bytes())?;
    let replay_required_u64 =
        u64::try_from(replay_required_count).map_err(|_| super::error::RuleRecutFailure::LengthOverflow {
            field: "replay_required_count",
        })?;
    update_field(&mut hasher, "replay_required_count", &replay_required_u64.to_le_bytes())?;
    let decision_count_u64 =
        u64::try_from(decisions.len()).map_err(|_| super::error::RuleRecutFailure::LengthOverflow {
            field: "decision_count",
        })?;
    update_field(&mut hasher, "decision_count", &decision_count_u64.to_le_bytes())?;
    for decision in decisions {
        match decision {
            super::surface::VatRecutDecision::SkipEarlyCutoff {
                vat_id,
                surface_digest,
                reused_final_state_hash,
            } => {
                update_field(&mut hasher, "kind", b"skip_early_cutoff")?;
                update_field(&mut hasher, "vat_id", vat_id.as_bytes())?;
                update_field(&mut hasher, "surface_digest", surface_digest.as_bytes())?;
                update_field(&mut hasher, "reused_final_state_hash", reused_final_state_hash.as_bytes())?;
            }
            super::surface::VatRecutDecision::ReplayRequired {
                vat_id,
                old_surface_digest,
                new_surface_digest,
                reason,
            } => {
                update_field(&mut hasher, "kind", b"replay_required")?;
                update_field(&mut hasher, "vat_id", vat_id.as_bytes())?;
                match old_surface_digest {
                    Some(old) => {
                        update_field(&mut hasher, "has_old_surface", &[1])?;
                        update_field(&mut hasher, "old_surface_digest", old.as_bytes())?;
                    }
                    None => {
                        update_field(&mut hasher, "has_old_surface", &[0])?;
                    }
                }
                update_field(&mut hasher, "new_surface_digest", new_surface_digest.as_bytes())?;
                update_field(&mut hasher, "reason", reason.as_str().as_bytes())?;
            }
        }
    }
    let digest = hasher.finalize().to_hex().to_string();
    debug_assert_eq!(digest.len(), super::BLAKE3_HEX_LEN);
    debug_assert!(digest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    Ok(digest)
}
