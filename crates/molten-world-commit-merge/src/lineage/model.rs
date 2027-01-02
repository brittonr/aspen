//! Core data model, witness port seam, and validators for witnessed functional world commits.

const MANTLE_DERIVATION_DOMAIN_V1: &str = "mantle.vcs.commit-derivation.v1";
const BLAKE3_HEX_LEN: usize = 64;
const MAX_BRANCH_ID_BYTES: usize = 256;

/// Code and policy derivation from `mantle-vcs` bound into a promoted Aspen world commit.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct MantleCodePolicyDerivation {
    pub schema_version: String,
    pub code_tree_hash: String,
    pub policy_tree_hash: String,
    pub recipe_digest: String,
    pub tool_closure_digest: String,
    pub uki_threshold_status: String,
    pub derivation_id: String,
}

impl MantleCodePolicyDerivation {
    /// Construct and seal a deterministic `mantle-vcs` code/policy derivation.
    ///
    /// # Errors
    /// Returns [`Failure`] if any digest is malformed or `uki_threshold_status` is invalid.
    pub fn seal(
        code_tree_hash: impl Into<String>,
        policy_tree_hash: impl Into<String>,
        recipe_digest: impl Into<String>,
        tool_closure_digest: impl Into<String>,
        uki_threshold_status: impl Into<String>,
    ) -> molten_node_host::error::Result<Self> {
        let mut derivation = Self {
            schema_version: super::MANTLE_DERIVATION_SCHEMA_V1.to_string(),
            code_tree_hash: code_tree_hash.into(),
            policy_tree_hash: policy_tree_hash.into(),
            recipe_digest: recipe_digest.into(),
            tool_closure_digest: tool_closure_digest.into(),
            uki_threshold_status: uki_threshold_status.into(),
            derivation_id: String::new(),
        };
        validate_hex_64(HexField {
            field: "code_tree_hash",
            value: &derivation.code_tree_hash,
        })?;
        validate_hex_64(HexField {
            field: "policy_tree_hash",
            value: &derivation.policy_tree_hash,
        })?;
        validate_hex_64(HexField {
            field: "recipe_digest",
            value: &derivation.recipe_digest,
        })?;
        validate_hex_64(HexField {
            field: "tool_closure_digest",
            value: &derivation.tool_closure_digest,
        })?;
        derivation.derivation_id = compute_derivation_id(&derivation);
        derivation.validate()?;
        debug_assert_eq!(derivation.derivation_id.len(), 64);
        debug_assert_eq!(derivation.schema_version, super::MANTLE_DERIVATION_SCHEMA_V1);
        Ok(derivation)
    }

    /// Validate schema, digests, hardware-rooted UKI status, and canonical `derivation_id`.
    ///
    /// # Errors
    /// Fails closed on any schema drift, unattested UKI status, malformed digest, or tampering.
    pub fn validate(&self) -> molten_node_host::error::Result<()> {
        if self.schema_version != super::MANTLE_DERIVATION_SCHEMA_V1 {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "unsupported mantle derivation schema `{}`",
                self.schema_version
            )));
        }
        if self.uki_threshold_status != super::REQUIRED_UKI_THRESHOLD_STATUS_LINE {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "world promotion requires `{}`, got `{}`",
                super::REQUIRED_UKI_THRESHOLD_STATUS_LINE,
                self.uki_threshold_status
            )));
        }
        validate_hex_64(HexField {
            field: "code_tree_hash",
            value: &self.code_tree_hash,
        })?;
        validate_hex_64(HexField {
            field: "policy_tree_hash",
            value: &self.policy_tree_hash,
        })?;
        validate_hex_64(HexField {
            field: "recipe_digest",
            value: &self.recipe_digest,
        })?;
        validate_hex_64(HexField {
            field: "tool_closure_digest",
            value: &self.tool_closure_digest,
        })?;
        validate_hex_64(HexField {
            field: "derivation_id",
            value: &self.derivation_id,
        })?;
        let expected = compute_derivation_id(self);
        if self.derivation_id != expected {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "mantle derivation_id mismatch: expected {expected}, got {}",
                self.derivation_id
            )));
        }
        debug_assert_eq!(self.derivation_id, expected);
        debug_assert_eq!(self.uki_threshold_status, super::REQUIRED_UKI_THRESHOLD_STATUS_LINE);
        Ok(())
    }
}

/// Independently rechecked `FreshAdmission` witness (Basalt/UCAN live branch authority).
///
/// A provider response is never trusted as branch authority: [`Self::rechecked_independently`]
/// MUST be `true` and all policy/authority/authentication content references MUST validate.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct FreshAdmissionWitness {
    pub branch_id: String,
    pub witness_policy_ref: String,
    pub authority_ref: String,
    pub authentication_ref: String,
    pub observed_head_commit: Option<molten_core::world_commit::WorldCommitRef>,
    pub rechecked_independently: bool,
    pub witnessed_at_tick: u64,
}

impl FreshAdmissionWitness {
    /// Validate all fields and enforce independent live branch recheck.
    ///
    /// # Errors
    /// Fails closed if `rechecked_independently` is `false`, `branch_id` is invalid, or any
    /// witness/authority content ref is malformed.
    pub fn validate(&self) -> molten_node_host::error::Result<()> {
        validate_branch_id(&self.branch_id)?;
        if !self.rechecked_independently {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "FreshAdmission witness denied: provider response is never trusted without independent recheck",
            ));
        }
        molten_preserves_shell::require_content_ref_field(
            &self.witness_policy_ref,
            molten_preserves_shell::FieldLabel("witness_policy_ref"),
        )?;
        molten_preserves_shell::require_content_ref_field(
            &self.authority_ref,
            molten_preserves_shell::FieldLabel("authority_ref"),
        )?;
        molten_preserves_shell::require_content_ref_field(
            &self.authentication_ref,
            molten_preserves_shell::FieldLabel("authentication_ref"),
        )?;
        if self.witnessed_at_tick == 0 {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "FreshAdmission witness requires witnessed_at_tick > 0",
            ));
        }
        debug_assert!(self.rechecked_independently);
        debug_assert!(self.witnessed_at_tick > 0);
        Ok(())
    }
}

/// Port seam allowing callers to supply a live `FreshAdmission` Basalt/UCAN witness callback.
pub trait FreshAdmissionPort {
    /// Independently authenticate the world commit and live Basalt/UCAN branch authority.
    ///
    /// # Errors
    /// Returns [`Failure`] if live branch authority denies admission.
    fn recheck_fresh_admission(
        &mut self,
        commit: &crate::world_commit::CanonicalRevision,
        derivation: &MantleCodePolicyDerivation,
    ) -> molten_node_host::error::Result<FreshAdmissionWitness>;
}

/// Input bundle for building a [`WitnessedFunctionalRevision`].
pub struct WitnessedPromotionInput<'a> {
    pub commit: &'a crate::world_commit::CanonicalRevision,
    pub derivation: &'a MantleCodePolicyDerivation,
    pub witness: &'a FreshAdmissionWitness,
    pub prolly_cutoff_digest: &'a str,
    pub cell_migration_digest: Option<&'a str>,
}

/// Canonical witnessed functional world commit linking Silicon/Mantle derivations, Prolly early
/// cutoff, optional floating Cell migration proof, and `FreshAdmission` branch authority.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct WitnessedFunctionalRevision {
    pub schema: String,
    pub commit_ref: molten_core::world_commit::WorldCommitRef,
    pub parent_commits: Vec<molten_core::world_commit::WorldCommitRef>,
    pub derivation_id: String,
    pub code_tree_hash: String,
    pub policy_tree_hash: String,
    pub branch_id: String,
    pub witness_policy_ref: String,
    pub authority_ref: String,
    pub authentication_ref: String,
    pub prolly_cutoff_digest: String,
    pub cell_migration_digest: Option<String>,
    pub witnessed_at_tick: u64,
    pub promotion_digest: String,
    pub record_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

fn compute_derivation_id(derivation: &MantleCodePolicyDerivation) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(MANTLE_DERIVATION_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "schema_version", derivation.schema_version.as_bytes());
    update_field(&mut hasher, "code_tree_hash", derivation.code_tree_hash.as_bytes());
    update_field(&mut hasher, "policy_tree_hash", derivation.policy_tree_hash.as_bytes());
    update_field(&mut hasher, "recipe_digest", derivation.recipe_digest.as_bytes());
    update_field(&mut hasher, "tool_closure_digest", derivation.tool_closure_digest.as_bytes());
    update_field(&mut hasher, "uki_threshold_status", derivation.uki_threshold_status.as_bytes());
    hasher.finalize().to_hex().to_string()
}

pub(super) const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}

pub(super) fn update_field(hasher: &mut blake3::Hasher, label: &str, value: &[u8]) {
    let label_len = usize_to_u64(label.len());
    hasher.update(&label_len.to_le_bytes());
    hasher.update(label.as_bytes());
    let val_len = usize_to_u64(value.len());
    hasher.update(&val_len.to_le_bytes());
    hasher.update(value);
}

pub(super) struct HexField<'a> {
    pub field: &'a str,
    pub value: &'a str,
}

pub(super) fn validate_hex_64(input: HexField<'_>) -> molten_node_host::error::Result<()> {
    let is_valid = input.value.len() == BLAKE3_HEX_LEN
        && input.value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if is_valid {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!(
            "{} must be a 64-char lowercase hex BLAKE3 digest",
            input.field
        )))
    }
}

fn validate_branch_id(branch_id: &str) -> molten_node_host::error::Result<()> {
    let has_invalid_len = branch_id.is_empty() || branch_id.len() > MAX_BRANCH_ID_BYTES;
    let is_trimmed_ascii = branch_id.is_ascii() && branch_id.trim() == branch_id;
    let has_control = branch_id.bytes().any(|b| b.is_ascii_control());
    if has_invalid_len || !is_trimmed_ascii || has_control {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "FreshAdmission branch_id must be bounded non-empty ASCII",
        ));
    }
    Ok(())
}
