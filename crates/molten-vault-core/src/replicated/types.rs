//! Threshold custody policy, custodian share, command, outcome, revocation, and snapshot types.

/// Threshold custody policy governing KEK shares and offline break-glass recovery.
///
/// Enforces `threshold >= 2`, `threshold <= custodians.len()`, and strictly distinct validated
/// custodian identities.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThresholdCustodyPolicy {
    pub threshold: u8,
    pub custodians: alloc::collections::BTreeSet<alloc::string::String>,
}

impl ThresholdCustodyPolicy {
    /// Construct and validate a threshold custody policy, explicitly rejecting duplicate custodian
    /// identities in `custodians`.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `threshold < 2`, `threshold >
    /// custodians.len()`, any custodian slug is invalid, or any custodian identity is duplicated.
    pub fn new(
        threshold: u8,
        custodians: alloc::vec::Vec<alloc::string::String>,
    ) -> core::result::Result<Self, crate::identity::SecretError> {
        let mut distinct = alloc::collections::BTreeSet::new();
        for custodian in custodians {
            crate::identity::validate_slug(crate::identity::FieldName("custodian"), &custodian)?;
            if !distinct.insert(custodian.clone()) {
                return Err(crate::identity::SecretError::validation(alloc::format!(
                    "duplicate custodian identity `{custodian}` in threshold custody policy"
                )));
            }
        }
        let policy = Self {
            threshold,
            custodians: distinct,
        };
        policy.validate()?;
        Ok(policy)
    }

    /// Build a canonical `2-of-4` threshold custody policy from four distinct custodian identities.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if any custodian slug is invalid or
    /// duplicated.
    pub fn two_of_four(
        custodians: [&str; super::DEFAULT_CUSTODY_COUNT],
    ) -> core::result::Result<Self, crate::identity::SecretError> {
        let list = custodians.into_iter().map(alloc::string::String::from).collect();
        Self::new(super::DEFAULT_CUSTODY_THRESHOLD, list)
    }

    /// Default `2-of-4` custodian policy with canonical slot names (`custodian-1`..`custodian-4`).
    #[must_use]
    pub fn default_two_of_four() -> Self {
        let mut custodians = alloc::collections::BTreeSet::new();
        custodians.insert(alloc::string::String::from("custodian-1"));
        custodians.insert(alloc::string::String::from("custodian-2"));
        custodians.insert(alloc::string::String::from("custodian-3"));
        custodians.insert(alloc::string::String::from("custodian-4"));
        Self {
            threshold: super::DEFAULT_CUSTODY_THRESHOLD,
            custodians,
        }
    }

    /// Validate policy invariants (`2 <= threshold <= custodians.len() <= MAX_CUSTODIANS`).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on any invariant violation.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.threshold < crate::threshold::MIN_THRESHOLD_K {
            return Err(crate::identity::SecretError::validation("threshold custody policy requires threshold >= 2"));
        }
        if self.custodians.len() > super::MAX_CUSTODIANS {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "threshold custody policy supports at most {} custodians",
                super::MAX_CUSTODIANS
            )));
        }
        if usize::from(self.threshold) > self.custodians.len() {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "threshold ({}) exceeds distinct custodian count ({})",
                self.threshold,
                self.custodians.len()
            )));
        }
        for custodian in &self.custodians {
            crate::identity::validate_slug(crate::identity::FieldName("custodian"), custodian)?;
        }
        debug_assert!(self.threshold >= crate::threshold::MIN_THRESHOLD_K);
        debug_assert!(usize::from(self.threshold) <= self.custodians.len());
        Ok(())
    }
}

/// Public commitment record for one custodian's registered threshold share (never stores raw share
/// payload bytes).
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisteredCustodianShare {
    pub custodian_id: alloc::string::String,
    pub share_index: u8,
    pub kek_epoch: u64,
    pub commitment_blake3: alloc::string::String,
    pub registered_by: alloc::string::String,
    pub registered_ms: u64,
}

impl RegisteredCustodianShare {
    /// Validate share registration metadata.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on malformed fields.
    pub fn validate(&self, policy: &ThresholdCustodyPolicy) -> core::result::Result<(), crate::identity::SecretError> {
        crate::identity::validate_slug(crate::identity::FieldName("custodian_id"), &self.custodian_id)?;
        if !policy.custodians.contains(&self.custodian_id) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "custodian `{}` is not enrolled in threshold custody policy",
                self.custodian_id
            )));
        }
        if self.share_index == 0 {
            return Err(crate::identity::SecretError::validation("share_index must be in 1..=255"));
        }
        if self.kek_epoch == 0 {
            return Err(crate::identity::SecretError::validation("kek_epoch must be >= 1"));
        }
        super::validate_commitment_hex(&self.commitment_blake3, crate::identity::FieldName("commitment_blake3"))?;
        crate::identity::validate_actor(&self.registered_by)?;
        Ok(())
    }
}

/// Revocation record for a principal or capability grant replicated through Raft.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrincipalRevocation {
    pub principal: alloc::string::String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grant_id: Option<alloc::string::String>,
    pub actor: alloc::string::String,
    pub reason: alloc::string::String,
    pub revoked_ms: u64,
    pub revoked_at_index: u64,
    pub revoked_at_term: u64,
}

/// Deterministic Raft-replicated log command applied to [`CatalogStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
#[octet::sealed_enum]
pub enum CatalogLogCommand {
    /// Insert or rotate a sealed secret envelope and ACL.
    PutSecret {
        id: crate::identity::SecretId,
        envelope: crate::policy::EnvelopeCiphertext,
        acl: crate::policy::SecretAcl,
        actor: alloc::string::String,
        now_ms: u64,
    },
    /// Advance the Cluster KEK epoch and commitment, clearing any post-break-glass mandatory
    /// rotation flag once a fresh KEK commitment is committed.
    RotateKek {
        new_kek_epoch: u64,
        new_kek_commitment_blake3: alloc::string::String,
        actor: alloc::string::String,
        reason: alloc::string::String,
        now_ms: u64,
    },
    /// Revoke a principal (machine/UID principal) and optionally a specific grant/token ID.
    RevokePrincipal {
        principal: alloc::string::String,
        #[serde(default = "absent_grant_id", skip_serializing_if = "Option::is_none")]
        grant_id: Option<alloc::string::String>,
        actor: alloc::string::String,
        reason: alloc::string::String,
        now_ms: u64,
    },
    /// Record an offline quorum-bypass break-glass recovery receipt and flag mandatory KEK
    /// rotation.
    RecordBreakGlass { receipt: super::OfflineBreakGlassReceipt },
    /// Register a custodian's public share commitment for a KEK epoch.
    RegisterCustodianShare {
        custodian_id: alloc::string::String,
        share_index: u8,
        kek_epoch: u64,
        commitment_blake3: alloc::string::String,
        actor: alloc::string::String,
        now_ms: u64,
    },
}

const fn absent_grant_id() -> Option<alloc::string::String> {
    None
}

/// Structured result emitted when a committed [`CatalogLogCommand`] is applied to
/// [`CatalogStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub enum CatalogApplyOutcome {
    SecretPut(crate::policy::RotationNotification),
    KekRotated {
        kek_epoch: u64,
        kek_commitment_blake3: alloc::string::String,
        cleared_break_glass_flag: bool,
    },
    PrincipalRevoked(PrincipalRevocation),
    BreakGlassRecorded {
        receipt_id: alloc::string::String,
        mandatory_kek_rotation_required: bool,
    },
    CustodianShareRegistered(RegisteredCustodianShare),
}

/// Fail-closed authorization request for [`CatalogStateMachine::authorize_reveal`].
pub struct RevealAuthorizationInput<'a> {
    pub id: &'a crate::identity::SecretId,
    pub principal: &'a str,
    pub machine: &'a str,
    pub unit: &'a str,
    pub grant_id: Option<&'a str>,
    pub capability_token: Option<&'a str>,
    pub capability_key: Option<&'a crate::tokens::CapabilityAuthorityKey>,
    pub min_log_index: Option<u64>,
    pub expected_kek_epoch: Option<u64>,
    pub now_ms: u64,
}

/// Canonical, integrity-checked snapshot of [`CatalogStateMachine`] for Raft log compaction and
/// follower catch-up.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogSnapshot {
    pub schema: alloc::string::String,
    pub state_digest_blake3: alloc::string::String,
    pub state: super::CatalogStateMachine,
}
