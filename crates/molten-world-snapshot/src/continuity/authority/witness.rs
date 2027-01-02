use super::RestoreAuthorityVerifierPort;
use super::RestoreSchemaVerifierPort;

/// Non-constructible, non-deserializable proof witness proving current restore authority
/// admission for a specific `WorldCommit` and bounded logical-time window.
///
/// ```compile_fail
/// use molten_world_snapshot::continuity::VerifiedRestoreGrantProof;
///
/// fn try_de<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, serde_json::Error> {
///     serde_json::from_str(raw)
/// }
/// let _ = try_de::<VerifiedRestoreGrantProof>("{}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRestoreGrantProof {
    commit_ref: String,
    namespace_id: String,
    requester_ref: String,
    authority_grant_ref: String,
    granted_at_tick: u64,
    expires_at_tick: u64,
    witness_ref: String,
}

impl VerifiedRestoreGrantProof {
    #[must_use]
    pub fn commit_ref(&self) -> &str {
        &self.commit_ref
    }

    #[must_use]
    pub fn namespace_id(&self) -> &str {
        &self.namespace_id
    }

    #[must_use]
    pub fn requester_ref(&self) -> &str {
        &self.requester_ref
    }

    #[must_use]
    pub fn authority_grant_ref(&self) -> &str {
        &self.authority_grant_ref
    }

    #[must_use]
    pub const fn granted_at_tick(&self) -> u64 {
        self.granted_at_tick
    }

    #[must_use]
    pub const fn expires_at_tick(&self) -> u64 {
        self.expires_at_tick
    }

    #[must_use]
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }

    #[must_use]
    pub const fn is_valid_at(&self, now_tick: u64) -> bool {
        now_tick >= self.granted_at_tick && now_tick < self.expires_at_tick
    }
}

/// Non-constructible, non-deserializable proof witness proving current schema admission for a
/// specific `WorldCommit` and `SnapshotProfileRef`.
///
/// ```compile_fail
/// use molten_world_snapshot::continuity::VerifiedRestoreSchemaProof;
///
/// fn try_de<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, serde_json::Error> {
///     serde_json::from_str(raw)
/// }
/// let _ = try_de::<VerifiedRestoreSchemaProof>("{}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRestoreSchemaProof {
    commit_ref: String,
    profile_ref: String,
    schema_id: String,
    schema_digest_ref: String,
    witness_ref: String,
}

impl VerifiedRestoreSchemaProof {
    #[must_use]
    pub fn commit_ref(&self) -> &str {
        &self.commit_ref
    }

    #[must_use]
    pub fn profile_ref(&self) -> &str {
        &self.profile_ref
    }

    #[must_use]
    pub fn schema_id(&self) -> &str {
        &self.schema_id
    }

    #[must_use]
    pub fn schema_digest_ref(&self) -> &str {
        &self.schema_digest_ref
    }

    #[must_use]
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }
}

/// Validates a [`RestoreGrantClaim`] through `verifier` at injected `now_tick` and
/// mints a non-constructible [`VerifiedRestoreGrantProof`].
// r[impl molten.world_commit.continuity_snapshot_retention]
pub fn admit_restore_grant(
    claim: &super::RestoreGrantClaim,
    verifier: &dyn RestoreAuthorityVerifierPort,
    now_tick: u64,
) -> Result<VerifiedRestoreGrantProof, super::RestoreAdmissionError> {
    if !verifier.is_authority_verifier_wired() {
        return Err(super::RestoreAdmissionError::UnwiredAuthorityVerifier);
    }
    for (raw, field) in [
        (claim.commit_ref.as_str(), "commit_ref"),
        (claim.requester_ref.as_str(), "requester_ref"),
        (claim.authority_grant_ref.as_str(), "authority_grant_ref"),
    ] {
        require_blake3_ref(Blake3RefField { raw, field })?;
    }
    if claim.namespace_id.trim().is_empty() {
        return Err(super::RestoreAdmissionError::EmptyField("namespace_id"));
    }
    if claim.expires_at_tick <= claim.granted_at_tick || now_tick < claim.granted_at_tick {
        return Err(super::RestoreAdmissionError::InvalidAuthorityWindow);
    }
    if now_tick >= claim.expires_at_tick {
        return Err(super::RestoreAdmissionError::AuthorityWitnessExpired);
    }
    if claim.expires_at_tick.saturating_sub(claim.granted_at_tick) > super::MAX_RESTORE_AUTHORITY_WINDOW_TICKS {
        return Err(super::RestoreAdmissionError::AuthorityWindowExceedsCeiling);
    }

    verifier.verify_restore_authority(claim, now_tick)?;

    let preimage = format!(
        "{}\0{}\0{}\0{}\0{}\0{}",
        claim.commit_ref,
        claim.namespace_id,
        claim.requester_ref,
        claim.authority_grant_ref,
        claim.granted_at_tick,
        claim.expires_at_tick
    );
    let witness_ref = molten_preserves_core::identity::domain_ref(
        "molten.world-commit.restore-authority-witness.v1",
        preimage.as_bytes(),
    )
    .into_string();

    debug_assert!(claim.granted_at_tick <= now_tick && now_tick < claim.expires_at_tick);
    debug_assert!(!witness_ref.is_empty());
    Ok(VerifiedRestoreGrantProof {
        commit_ref: claim.commit_ref.clone(),
        namespace_id: claim.namespace_id.clone(),
        requester_ref: claim.requester_ref.clone(),
        authority_grant_ref: claim.authority_grant_ref.clone(),
        granted_at_tick: claim.granted_at_tick,
        expires_at_tick: claim.expires_at_tick,
        witness_ref,
    })
}

/// Validates a [`RestoreSchemaClaim`] through `verifier` and mints a non-constructible
/// [`VerifiedRestoreSchemaProof`].
// r[impl molten.world_commit.continuity_snapshot_retention]
pub fn admit_restore_schema(
    claim: &super::RestoreSchemaClaim,
    verifier: &dyn RestoreSchemaVerifierPort,
) -> Result<VerifiedRestoreSchemaProof, super::RestoreAdmissionError> {
    if !verifier.is_schema_verifier_wired() {
        return Err(super::RestoreAdmissionError::UnwiredSchemaVerifier);
    }
    for (raw, field) in [
        (claim.commit_ref.as_str(), "commit_ref"),
        (claim.profile_ref.as_str(), "profile_ref"),
        (claim.schema_digest_ref.as_str(), "schema_digest_ref"),
    ] {
        require_blake3_ref(Blake3RefField { raw, field })?;
    }
    if claim.schema_id.trim().is_empty() {
        return Err(super::RestoreAdmissionError::EmptyField("schema_id"));
    }

    verifier.verify_restore_schema(claim)?;

    let preimage =
        format!("{}\0{}\0{}\0{}", claim.commit_ref, claim.profile_ref, claim.schema_id, claim.schema_digest_ref);
    let witness_ref = molten_preserves_core::identity::domain_ref(
        "molten.world-commit.restore-schema-witness.v1",
        preimage.as_bytes(),
    )
    .into_string();

    debug_assert!(!claim.schema_id.trim().is_empty());
    debug_assert!(!witness_ref.is_empty());
    Ok(VerifiedRestoreSchemaProof {
        commit_ref: claim.commit_ref.clone(),
        profile_ref: claim.profile_ref.clone(),
        schema_id: claim.schema_id.clone(),
        schema_digest_ref: claim.schema_digest_ref.clone(),
        witness_ref,
    })
}

struct Blake3RefField<'a> {
    raw: &'a str,
    field: &'static str,
}

fn require_blake3_ref(input: Blake3RefField<'_>) -> Result<(), super::RestoreAdmissionError> {
    molten_preserves_core::identity::ContentRef::parse(input.raw)
        .map(|_| ())
        .map_err(|_| super::RestoreAdmissionError::InvalidContentRef(input.field))
}
