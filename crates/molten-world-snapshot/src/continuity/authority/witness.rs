use super::RestoreAuthorityVerifierPort;
use super::RestoreSchemaVerifierPort;

/// Non-constructible, non-deserializable proof witness proving current restore authority
/// admission for a specific `WorldCommit` and bounded logical-time window.
///
/// ```compile_fail
/// use molten_world_snapshot::continuity::VerifiedRestoreAuthorityWitness;
///
/// fn try_de<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, serde_json::Error> {
///     serde_json::from_str(raw)
/// }
/// let _ = try_de::<VerifiedRestoreAuthorityWitness>("{}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRestoreAuthorityWitness {
    commit_ref: String,
    namespace_id: String,
    requester_ref: String,
    authority_grant_ref: String,
    granted_at_tick: u64,
    expires_at_tick: u64,
    witness_ref: String,
}

impl VerifiedRestoreAuthorityWitness {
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
/// use molten_world_snapshot::continuity::VerifiedRestoreSchemaWitness;
///
/// fn try_de<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, serde_json::Error> {
///     serde_json::from_str(raw)
/// }
/// let _ = try_de::<VerifiedRestoreSchemaWitness>("{}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRestoreSchemaWitness {
    commit_ref: String,
    profile_ref: String,
    schema_id: String,
    schema_digest_ref: String,
    witness_ref: String,
}

impl VerifiedRestoreSchemaWitness {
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

/// Validates a [`ContinuityRestoreAuthorityClaim`] through `verifier` at injected `now_tick` and
/// mints a non-constructible [`VerifiedRestoreAuthorityWitness`].
// r[impl molten.world_commit.continuity_snapshot_retention]
pub fn admit_continuity_restore_authority(
    claim: &super::ContinuityRestoreAuthorityClaim,
    verifier: &dyn RestoreAuthorityVerifierPort,
    now_tick: u64,
) -> Result<VerifiedRestoreAuthorityWitness, super::RestoreAdmissionError> {
    if !verifier.is_authority_verifier_wired() {
        return Err(super::RestoreAdmissionError::UnwiredAuthorityVerifier);
    }
    require_blake3_ref(&claim.commit_ref, "commit_ref")?;
    require_blake3_ref(&claim.requester_ref, "requester_ref")?;
    require_blake3_ref(&claim.authority_grant_ref, "authority_grant_ref")?;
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

    Ok(VerifiedRestoreAuthorityWitness {
        commit_ref: claim.commit_ref.clone(),
        namespace_id: claim.namespace_id.clone(),
        requester_ref: claim.requester_ref.clone(),
        authority_grant_ref: claim.authority_grant_ref.clone(),
        granted_at_tick: claim.granted_at_tick,
        expires_at_tick: claim.expires_at_tick,
        witness_ref,
    })
}

/// Validates a [`ContinuityRestoreSchemaClaim`] through `verifier` and mints a non-constructible
/// [`VerifiedRestoreSchemaWitness`].
// r[impl molten.world_commit.continuity_snapshot_retention]
pub fn admit_continuity_restore_schema(
    claim: &super::ContinuityRestoreSchemaClaim,
    verifier: &dyn RestoreSchemaVerifierPort,
) -> Result<VerifiedRestoreSchemaWitness, super::RestoreAdmissionError> {
    if !verifier.is_schema_verifier_wired() {
        return Err(super::RestoreAdmissionError::UnwiredSchemaVerifier);
    }
    require_blake3_ref(&claim.commit_ref, "commit_ref")?;
    require_blake3_ref(&claim.profile_ref, "profile_ref")?;
    require_blake3_ref(&claim.schema_digest_ref, "schema_digest_ref")?;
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

    Ok(VerifiedRestoreSchemaWitness {
        commit_ref: claim.commit_ref.clone(),
        profile_ref: claim.profile_ref.clone(),
        schema_id: claim.schema_id.clone(),
        schema_digest_ref: claim.schema_digest_ref.clone(),
        witness_ref,
    })
}

fn require_blake3_ref(raw: &str, field: &'static str) -> Result<(), super::RestoreAdmissionError> {
    molten_preserves_core::identity::ContentRef::parse(raw)
        .map(|_| ())
        .map_err(|_| super::RestoreAdmissionError::InvalidContentRef(field))
}
