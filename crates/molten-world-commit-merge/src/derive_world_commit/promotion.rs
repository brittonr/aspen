//! Witnessed world commit construction, `FreshAdmission` promotion, verification, and encoding.

use molten_core::world_commit::WorldCommitRef;
use molten_node_host::error::Failure;
use molten_node_host::error::Result;
use preserves::IOValue;

use super::DERIVE_WORLD_COMMIT_RECORD;
use super::DERIVE_WORLD_COMMIT_SCHEMA_V1;
use super::FreshAdmissionPort;
use super::FreshAdmissionWitness;
use super::MantleCodePolicyDerivation;
use super::WitnessedFunctionalWorldCommit;
use super::WitnessedWorldPromotionInput;
use super::model::update_field;
use super::model::validate_hex_64;
use crate::world_commit::CanonicalWorldCommit;

const DERIVE_WORLD_COMMIT_DOMAIN_V1: &str = "molten.derive-world-commit.v1";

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
            parents.iter().map(|parent| molten_preserves_shell::string(parent.as_str())).collect(),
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
        molten_preserves_shell::record("cell-migration-digest", vec![molten_preserves_shell::optional_string_value(
            cell_migration_digest,
        )]),
        molten_preserves_shell::record("promotion-digest", vec![molten_preserves_shell::string(promotion_digest)]),
    ])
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
