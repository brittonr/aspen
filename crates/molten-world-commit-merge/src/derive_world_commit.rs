//! Witnessed functional world commits binding `mantle-vcs` code/policy derivations to
//! `FreshAdmission` world promotion.
//!
//! Pure functional core: binds a validated [`crate::world_commit::CanonicalWorldCommit`] to a
//! content-addressed `mantle.vcs.commit-derivation.v1` code/policy derivation and an independently
//! rechecked `FreshAdmission` witness (Basalt/UCAN live branch authority), emitting a canonical
//! Preserves promotion record with deterministic BLAKE3 `promotion_digest`.

use molten_core::world_commit::WorldCommitRef;
use molten_node_host::error::Failure;
use molten_node_host::error::Result;
use preserves::IOValue;

use crate::world_commit::CanonicalWorldCommit;

/// Schema identifier for witnessed Derive-the-World functional commits.
pub const DERIVE_WORLD_COMMIT_SCHEMA_V1: &str = "molten.derive-world-commit.v1";

/// Canonical Preserves record label for witnessed Derive-the-World functional commits.
pub const DERIVE_WORLD_COMMIT_RECORD: &str = "molten-derive-world-commit-v1";

/// Expected Mantle VCS derivation schema bound to world commits.
pub const MANTLE_DERIVATION_SCHEMA_V1: &str = "mantle.vcs.commit-derivation.v1";

/// Required hardware-rooted UKI + GF(256) threshold status line before promotion.
pub const REQUIRED_UKI_THRESHOLD_STATUS_LINE: &str = "UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED";

const DERIVE_WORLD_COMMIT_DOMAIN_V1: &str = "molten.derive-world-commit.v1";
const MANTLE_DERIVATION_DOMAIN_V1: &str = "mantle.vcs.commit-derivation.v1";
const BLAKE3_HEX_LEN: usize = 64;
const MAX_BRANCH_ID_BYTES: usize = 256;

/// Code and policy derivation from `mantle-vcs` bound into a promoted Aspen world commit.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    ) -> Result<Self> {
        let mut derivation = Self {
            schema_version: MANTLE_DERIVATION_SCHEMA_V1.to_string(),
            code_tree_hash: code_tree_hash.into(),
            policy_tree_hash: policy_tree_hash.into(),
            recipe_digest: recipe_digest.into(),
            tool_closure_digest: tool_closure_digest.into(),
            uki_threshold_status: uki_threshold_status.into(),
            derivation_id: String::new(),
        };
        validate_hex_64("code_tree_hash", &derivation.code_tree_hash)?;
        validate_hex_64("policy_tree_hash", &derivation.policy_tree_hash)?;
        validate_hex_64("recipe_digest", &derivation.recipe_digest)?;
        validate_hex_64("tool_closure_digest", &derivation.tool_closure_digest)?;
        derivation.derivation_id = compute_derivation_id(&derivation);
        derivation.validate()?;
        Ok(derivation)
    }

    /// Validate schema, digests, hardware-rooted UKI status, and canonical `derivation_id`.
    ///
    /// # Errors
    /// Fails closed on any schema drift, unattested UKI status, malformed digest, or tampering.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != MANTLE_DERIVATION_SCHEMA_V1 {
            return Err(Failure::invalid_harness(format!(
                "unsupported mantle derivation schema `{}`",
                self.schema_version
            )));
        }
        if self.uki_threshold_status != REQUIRED_UKI_THRESHOLD_STATUS_LINE {
            return Err(Failure::invalid_harness(format!(
                "world promotion requires `{REQUIRED_UKI_THRESHOLD_STATUS_LINE}`, got `{}`",
                self.uki_threshold_status
            )));
        }
        validate_hex_64("code_tree_hash", &self.code_tree_hash)?;
        validate_hex_64("policy_tree_hash", &self.policy_tree_hash)?;
        validate_hex_64("recipe_digest", &self.recipe_digest)?;
        validate_hex_64("tool_closure_digest", &self.tool_closure_digest)?;
        validate_hex_64("derivation_id", &self.derivation_id)?;
        let expected = compute_derivation_id(self);
        if self.derivation_id != expected {
            return Err(Failure::invalid_harness(format!(
                "mantle derivation_id mismatch: expected {expected}, got {}",
                self.derivation_id
            )));
        }
        Ok(())
    }
}

/// Independently rechecked `FreshAdmission` witness (Basalt/UCAN live branch authority).
///
/// A provider response is never trusted as branch authority: [`Self::rechecked_independently`]
/// MUST be `true` and all policy/authority/authentication content references MUST validate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshAdmissionWitness {
    pub branch_id: String,
    pub witness_policy_ref: String,
    pub authority_ref: String,
    pub authentication_ref: String,
    pub observed_head_commit: Option<WorldCommitRef>,
    pub rechecked_independently: bool,
    pub witnessed_at_tick: u64,
}

impl FreshAdmissionWitness {
    /// Validate all fields and enforce independent live branch recheck.
    ///
    /// # Errors
    /// Fails closed if `rechecked_independently` is `false`, `branch_id` is invalid, or any
    /// witness/authority content ref is malformed.
    pub fn validate(&self) -> Result<()> {
        validate_branch_id(&self.branch_id)?;
        if !self.rechecked_independently {
            return Err(Failure::invalid_harness(
                "FreshAdmission witness denied: provider response is never trusted without independent recheck",
            ));
        }
        molten_preserves_shell::require_content_ref_field(&self.witness_policy_ref, "witness_policy_ref")?;
        molten_preserves_shell::require_content_ref_field(&self.authority_ref, "authority_ref")?;
        molten_preserves_shell::require_content_ref_field(&self.authentication_ref, "authentication_ref")?;
        if self.witnessed_at_tick == 0 {
            return Err(Failure::invalid_harness("FreshAdmission witness requires witnessed_at_tick > 0"));
        }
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
        commit: &CanonicalWorldCommit,
        derivation: &MantleCodePolicyDerivation,
    ) -> Result<FreshAdmissionWitness>;
}

/// Input bundle for building a [`WitnessedFunctionalWorldCommit`].
pub struct WitnessedWorldPromotionInput<'a> {
    pub commit: &'a CanonicalWorldCommit,
    pub derivation: &'a MantleCodePolicyDerivation,
    pub witness: &'a FreshAdmissionWitness,
    pub prolly_cutoff_digest: &'a str,
    pub cell_migration_digest: Option<&'a str>,
}

/// Canonical witnessed functional world commit linking Silicon/Mantle derivations, Prolly early
/// cutoff, optional floating Cell migration proof, and `FreshAdmission` branch authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WitnessedFunctionalWorldCommit {
    pub schema: String,
    pub commit_ref: WorldCommitRef,
    pub parent_commits: Vec<WorldCommitRef>,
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
    pub value: IOValue,
    pub bytes: Vec<u8>,
}

/// Bind a [`CanonicalWorldCommit`] to a [`MantleCodePolicyDerivation`] and verified
/// [`FreshAdmissionWitness`], checking causal parent continuity and emitting canonical Preserves.
///
/// # Errors
/// Fails closed if derivation, witness, causal parent continuity, or cutoff/migration digests are
/// invalid.
// r[impl aspen.w9.witnessed_world_commits]
pub fn build_witnessed_functional_world_commit(
    input: &WitnessedWorldPromotionInput<'_>,
) -> Result<WitnessedFunctionalWorldCommit> {
    input.derivation.validate()?;
    input.witness.validate()?;
    validate_hex_64("prolly_cutoff_digest", input.prolly_cutoff_digest)?;
    if let Some(cell_digest) = input.cell_migration_digest {
        validate_hex_64("cell_migration_digest", cell_digest)?;
    }

    // Enforce causal continuity when an observed branch head exists.
    if let Some(observed_head) = &input.witness.observed_head_commit
        && !input.commit.core.parents.contains(observed_head)
    {
        return Err(Failure::invalid_harness(format!(
            "world commit {} does not descend from observed branch head {observed_head}",
            input.commit.commit_ref
        )));
    }

    let parent_commits = input.commit.core.parents.clone();
    let promotion_digest = compute_promotion_digest(
        input.commit.commit_ref.as_str(),
        &parent_commits,
        input.derivation,
        input.witness,
        input.prolly_cutoff_digest,
        input.cell_migration_digest,
    );

    let value = encode_witnessed_commit_value(
        input.commit.commit_ref.as_str(),
        &parent_commits,
        input.derivation,
        input.witness,
        input.prolly_cutoff_digest,
        input.cell_migration_digest,
        &promotion_digest,
    );
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let record_ref = molten_preserves_shell::content_ref_from_bytes(&bytes);

    Ok(WitnessedFunctionalWorldCommit {
        schema: DERIVE_WORLD_COMMIT_SCHEMA_V1.to_string(),
        commit_ref: input.commit.commit_ref.clone(),
        parent_commits,
        derivation_id: input.derivation.derivation_id.clone(),
        code_tree_hash: input.derivation.code_tree_hash.clone(),
        policy_tree_hash: input.derivation.policy_tree_hash.clone(),
        branch_id: input.witness.branch_id.clone(),
        witness_policy_ref: input.witness.witness_policy_ref.clone(),
        authority_ref: input.witness.authority_ref.clone(),
        authentication_ref: input.witness.authentication_ref.clone(),
        prolly_cutoff_digest: input.prolly_cutoff_digest.to_string(),
        cell_migration_digest: input.cell_migration_digest.map(ToOwned::to_owned),
        witnessed_at_tick: input.witness.witnessed_at_tick,
        promotion_digest,
        record_ref,
        value,
        bytes,
    })
}

/// Promote a [`CanonicalWorldCommit`] by invoking an independent [`FreshAdmissionPort`] callback
/// and sealing the resulting [`WitnessedFunctionalWorldCommit`].
///
/// # Errors
/// Fails closed if the witness callback denies admission or binding invariants fail.
pub fn promote_with_fresh_admission<W: FreshAdmissionPort>(
    witness_port: &mut W,
    commit: &CanonicalWorldCommit,
    derivation: &MantleCodePolicyDerivation,
    prolly_cutoff_digest: &str,
    cell_migration_digest: Option<&str>,
) -> Result<WitnessedFunctionalWorldCommit> {
    derivation.validate()?;
    let witness = witness_port.recheck_fresh_admission(commit, derivation)?;
    build_witnessed_functional_world_commit(&WitnessedWorldPromotionInput {
        commit,
        derivation,
        witness: &witness,
        prolly_cutoff_digest,
        cell_migration_digest,
    })
}

/// Verify a [`WitnessedFunctionalWorldCommit`] against its target [`CanonicalWorldCommit`].
///
/// # Errors
/// Fails closed on schema drift, commit mismatch, canonical byte drift, or tampered digest.
pub fn verify_witnessed_functional_world_commit(
    promoted: &WitnessedFunctionalWorldCommit,
    expected_commit: &CanonicalWorldCommit,
) -> Result<()> {
    if promoted.schema != DERIVE_WORLD_COMMIT_SCHEMA_V1 {
        return Err(Failure::invalid_harness("unsupported witnessed functional world commit schema"));
    }
    if promoted.commit_ref != expected_commit.commit_ref {
        return Err(Failure::invalid_harness("witnessed promotion commit_ref does not match target world commit"));
    }
    if promoted.parent_commits != expected_commit.core.parents {
        return Err(Failure::invalid_harness("witnessed promotion parent_commits disagree with target world commit"));
    }
    validate_hex_64("derivation_id", &promoted.derivation_id)?;
    validate_hex_64("code_tree_hash", &promoted.code_tree_hash)?;
    validate_hex_64("policy_tree_hash", &promoted.policy_tree_hash)?;
    validate_hex_64("prolly_cutoff_digest", &promoted.prolly_cutoff_digest)?;
    validate_hex_64("promotion_digest", &promoted.promotion_digest)?;
    if let Some(cell_digest) = &promoted.cell_migration_digest {
        validate_hex_64("cell_migration_digest", cell_digest)?;
    }

    let canonical_bytes = molten_preserves_shell::canonical_bytes(&promoted.value)?;
    if canonical_bytes != promoted.bytes {
        return Err(Failure::invalid_harness("witnessed promotion canonical Preserves bytes mismatch"));
    }
    let recomputed_ref = molten_preserves_shell::content_ref_from_bytes(&canonical_bytes);
    if recomputed_ref != promoted.record_ref {
        return Err(Failure::invalid_harness("witnessed promotion record_ref mismatch"));
    }
    Ok(())
}

fn encode_witnessed_commit_value(
    commit_ref: &str,
    parents: &[WorldCommitRef],
    derivation: &MantleCodePolicyDerivation,
    witness: &FreshAdmissionWitness,
    prolly_cutoff_digest: &str,
    cell_migration_digest: Option<&str>,
    promotion_digest: &str,
) -> IOValue {
    molten_preserves_shell::record(DERIVE_WORLD_COMMIT_RECORD, vec![
        molten_preserves_shell::string(DERIVE_WORLD_COMMIT_SCHEMA_V1),
        molten_preserves_shell::record("commit-ref", vec![molten_preserves_shell::string(commit_ref)]),
        molten_preserves_shell::record("parents", vec![molten_preserves_shell::sequence(
            parents
                .iter()
                .map(|parent| molten_preserves_shell::string(parent.as_str()))
                .collect(),
        )]),
        molten_preserves_shell::record("derivation", vec![
            molten_preserves_shell::string(&derivation.derivation_id),
            molten_preserves_shell::string(&derivation.code_tree_hash),
            molten_preserves_shell::string(&derivation.policy_tree_hash),
            molten_preserves_shell::string(&derivation.uki_threshold_status),
        ]),
        molten_preserves_shell::record("fresh-admission", vec![
            molten_preserves_shell::string(&witness.branch_id),
            molten_preserves_shell::string(&witness.witness_policy_ref),
            molten_preserves_shell::string(&witness.authority_ref),
            molten_preserves_shell::string(&witness.authentication_ref),
            molten_preserves_shell::u64_value(witness.witnessed_at_tick),
        ]),
        molten_preserves_shell::record("prolly-cutoff-digest", vec![molten_preserves_shell::string(
            prolly_cutoff_digest,
        )]),
        molten_preserves_shell::record("cell-migration-digest", vec![
            molten_preserves_shell::optional_string_value(cell_migration_digest),
        ]),
        molten_preserves_shell::record("promotion-digest", vec![molten_preserves_shell::string(
            promotion_digest,
        )]),
    ])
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

fn compute_promotion_digest(
    commit_ref: &str,
    parents: &[WorldCommitRef],
    derivation: &MantleCodePolicyDerivation,
    witness: &FreshAdmissionWitness,
    prolly_cutoff_digest: &str,
    cell_migration_digest: Option<&str>,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(DERIVE_WORLD_COMMIT_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "schema", DERIVE_WORLD_COMMIT_SCHEMA_V1.as_bytes());
    update_field(&mut hasher, "commit_ref", commit_ref.as_bytes());
    let parent_count = u64::try_from(parents.len()).unwrap_or(u64::MAX);
    update_field(&mut hasher, "parent_count", &parent_count.to_le_bytes());
    for parent in parents {
        update_field(&mut hasher, "parent", parent.as_str().as_bytes());
    }
    update_field(&mut hasher, "derivation_id", derivation.derivation_id.as_bytes());
    update_field(&mut hasher, "code_tree_hash", derivation.code_tree_hash.as_bytes());
    update_field(&mut hasher, "policy_tree_hash", derivation.policy_tree_hash.as_bytes());
    update_field(&mut hasher, "branch_id", witness.branch_id.as_bytes());
    update_field(&mut hasher, "witness_policy_ref", witness.witness_policy_ref.as_bytes());
    update_field(&mut hasher, "authority_ref", witness.authority_ref.as_bytes());
    update_field(&mut hasher, "authentication_ref", witness.authentication_ref.as_bytes());
    update_field(&mut hasher, "witnessed_at_tick", &witness.witnessed_at_tick.to_le_bytes());
    update_field(&mut hasher, "prolly_cutoff_digest", prolly_cutoff_digest.as_bytes());
    match cell_migration_digest {
        Some(digest) => {
            update_field(&mut hasher, "has_cell_migration", &[1]);
            update_field(&mut hasher, "cell_migration_digest", digest.as_bytes());
        }
        None => update_field(&mut hasher, "has_cell_migration", &[0]),
    }
    hasher.finalize().to_hex().to_string()
}

fn update_field(hasher: &mut blake3::Hasher, label: &str, value: &[u8]) {
    let label_len = u64::try_from(label.len()).unwrap_or(u64::MAX);
    hasher.update(&label_len.to_le_bytes());
    hasher.update(label.as_bytes());
    let val_len = u64::try_from(value.len()).unwrap_or(u64::MAX);
    hasher.update(&val_len.to_le_bytes());
    hasher.update(value);
}

fn validate_hex_64(field: &str, value: &str) -> Result<()> {
    let valid = value.len() == BLAKE3_HEX_LEN
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if valid {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "{field} must be a 64-char lowercase hex BLAKE3 digest"
        )))
    }
}

fn validate_branch_id(branch_id: &str) -> Result<()> {
    if branch_id.is_empty()
        || branch_id.len() > MAX_BRANCH_ID_BYTES
        || !branch_id.is_ascii()
        || branch_id.trim() != branch_id
        || branch_id.bytes().any(|b| b.is_ascii_control())
    {
        return Err(Failure::invalid_harness("FreshAdmission branch_id must be bounded non-empty ASCII"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use molten_core::world_commit::CaptureRequest;
    use molten_core::world_commit::ObservationStability;
    use molten_core::world_commit::RevisionFence;
    use molten_core::world_commit::RootObservation;
    use molten_core::world_commit::SnapshotProfile;
    use molten_core::world_commit::SnapshotProfileKind;
    use molten_core::world_commit::SnapshotProfileRef;
    use molten_core::world_commit::WorldCommitBounds;
    use molten_core::world_commit::WorldCommitVersion;
    use molten_core::world_commit::WorldRootRef;
    use molten_core::world_commit::plan_capture;

    use super::*;
    use crate::world_commit::canonical_world_commit;

    fn hex_hash(label: &str) -> String {
        blake3::hash(label.as_bytes()).to_hex().to_string()
    }

    fn content_ref(label: &str) -> String {
        format!("blake3:{}", hex_hash(label))
    }

    fn make_commit(label: &str, parents: Vec<WorldCommitRef>) -> CanonicalWorldCommit {
        let profile = SnapshotProfile {
            kind: SnapshotProfileKind::Logical,
            profile_ref: SnapshotProfileRef::new(content_ref("wave9-profile")).expect("profile ref"),
            cohort_ref: None,
        };
        let observations = profile
            .kind
            .required_roots()
            .iter()
            .map(|kind| {
                let value = molten_preserves_shell::record("world-root-fixture-v1", vec![
                    molten_preserves_shell::string(kind.as_str()),
                    molten_preserves_shell::string(format!("{label}-{}", kind.as_str())),
                ]);
                let bytes = molten_preserves_shell::canonical_bytes(&value).expect("bytes");
                RootObservation {
                    root: WorldRootRef::parse(*kind, molten_preserves_shell::content_ref_from_bytes(&bytes))
                        .expect("typed root"),
                    source_kind: *kind,
                    schema_validated: true,
                    stability: ObservationStability::Mutable(
                        RevisionFence::new(*kind, format!("{}-source", kind.as_str()), 1).expect("fence"),
                    ),
                    durable: false,
                    inventory_complete: true,
                }
            })
            .collect();
        let bounds = WorldCommitBounds {
            max_parents: molten_core::world_commit::MAX_WORLD_COMMIT_PARENTS,
            max_roots: molten_core::world_commit::MAX_WORLD_COMMIT_ROOTS,
            max_revision_fences: molten_core::world_commit::MAX_WORLD_COMMIT_REVISION_FENCES,
            max_closure_objects: molten_core::world_commit::MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
        };
        let request = CaptureRequest {
            version: WorldCommitVersion::V1,
            profile,
            parents,
            observations,
            bounds: bounds.clone(),
        };
        let plan = plan_capture(&request).expect("plan capture");
        canonical_world_commit(&plan.core, &bounds).expect("canonical world commit")
    }

    struct LiveTestWitness {
        observed_head: Option<WorldCommitRef>,
        rechecked: bool,
    }

    impl FreshAdmissionPort for LiveTestWitness {
        fn recheck_fresh_admission(
            &mut self,
            _commit: &CanonicalWorldCommit,
            _derivation: &MantleCodePolicyDerivation,
        ) -> Result<FreshAdmissionWitness> {
            Ok(FreshAdmissionWitness {
                branch_id: "prod/aspen-world-main".to_string(),
                witness_policy_ref: content_ref("basalt-witness-policy-v1"),
                authority_ref: content_ref("ucan-live-branch-authority-v1"),
                authentication_ref: content_ref("ed25519-quorum-auth-v1"),
                observed_head_commit: self.observed_head.clone(),
                rechecked_independently: self.rechecked,
                witnessed_at_tick: 42,
            })
        }
    }

    // r[verify aspen.w9.witnessed_world_commits]
    #[test]
    fn witnessed_functional_world_commit_binds_mantle_derivation_and_fresh_admission() {
        let parent_commit = make_commit("gen-1", Vec::new());
        let next_commit = make_commit("gen-2", vec![parent_commit.commit_ref.clone()]);

        let derivation = MantleCodePolicyDerivation::seal(
            hex_hash("mantle-code-tree-v2"),
            hex_hash("basalt-policy-tree-v2"),
            hex_hash("hermetic-recipe-v2"),
            hex_hash("tool-closure-v2"),
            REQUIRED_UKI_THRESHOLD_STATUS_LINE,
        )
        .expect("valid derivation");

        let mut witness = LiveTestWitness {
            observed_head: Some(parent_commit.commit_ref),
            rechecked: true,
        };

        let promoted = promote_with_fresh_admission(
            &mut witness,
            &next_commit,
            &derivation,
            &hex_hash("prolly-cutoff-receipt-v2"),
            Some(&hex_hash("cell-migration-rollback-proof-v2")),
        )
        .expect("witnessed world promotion must succeed");

        assert_eq!(promoted.commit_ref, next_commit.commit_ref);
        assert_eq!(promoted.derivation_id, derivation.derivation_id);
        assert_eq!(promoted.branch_id, "prod/aspen-world-main");
        verify_witnessed_functional_world_commit(&promoted, &next_commit).expect("verify promotion");
    }

    // r[verify aspen.w9.witnessed_world_commits]
    #[test]
    fn unattested_uki_unverified_witness_and_missing_causal_parent_fail_closed() {
        // 1. Unattested UKI status fails closed.
        let unattested = MantleCodePolicyDerivation::seal(
            hex_hash("code"),
            hex_hash("policy"),
            hex_hash("recipe"),
            hex_hash("tool"),
            "UKI_THRESHOLD_STATUS=UNAPPROVED_UKI_REJECTED",
        );
        assert!(unattested.is_err());

        let derivation = MantleCodePolicyDerivation::seal(
            hex_hash("code"),
            hex_hash("policy"),
            hex_hash("recipe"),
            hex_hash("tool"),
            REQUIRED_UKI_THRESHOLD_STATUS_LINE,
        )
        .expect("derivation");

        let parent_commit = make_commit("gen-1", Vec::new());
        let unanchored_commit = make_commit("gen-2-unanchored", Vec::new());

        // 2. Witness without independent recheck fails closed.
        let mut unverified_witness = LiveTestWitness {
            observed_head: None,
            rechecked: false,
        };
        assert!(
            promote_with_fresh_admission(
                &mut unverified_witness,
                &unanchored_commit,
                &derivation,
                &hex_hash("prolly"),
                None,
            )
            .is_err()
        );

        // 3. Observed branch head missing from commit parents fails closed.
        let mut head_witness = LiveTestWitness {
            observed_head: Some(parent_commit.commit_ref),
            rechecked: true,
        };
        assert!(
            promote_with_fresh_admission(
                &mut head_witness,
                &unanchored_commit,
                &derivation,
                &hex_hash("prolly"),
                None,
            )
            .is_err()
        );
    }
}
