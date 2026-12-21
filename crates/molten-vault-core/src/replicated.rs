//! Deterministic replicated state machine for `aspen-vault` over Raft with `2-of-4` threshold
//! custody, offline break-glass recovery receipts, and principal/grant revocation enforcement.
//!
//! Pure `#![no_std]` + `alloc`: zero filesystem I/O, zero networking, zero ambient clocks, and
//! zero plaintext retention inside replicated state or canonical snapshots.

/// Canonical schema tag for serialized [`VaultSnapshot`] records.
pub const VAULT_STATE_SNAPSHOT_SCHEMA: &str = "aspen.vault-state-machine-snapshot.v1";
/// Canonical schema tag for [`OfflineBreakGlassReceipt`] records.
pub const OFFLINE_BREAK_GLASS_SCHEMA: &str = "aspen.vault-offline-break-glass.v1";
/// Default threshold `k` for `2-of-4` custodian quorum policy.
pub const DEFAULT_CUSTODY_THRESHOLD: u8 = 2;
/// Default custodian count `n` for `2-of-4` custodian quorum policy.
pub const DEFAULT_CUSTODY_COUNT: usize = 4;
/// Maximum number of custodians permitted in a [`ThresholdCustodyPolicy`].
pub const MAX_CUSTODIANS: usize = 64;
/// Maximum number of retained [`OfflineBreakGlassReceipt`] records.
pub const MAX_BREAK_GLASS_RECEIPTS: usize = 256;
/// Maximum number of revoked principals or grants tracked in replicated state.
pub const MAX_REVOKED_PRINCIPALS: usize = 4_096;

const SNAPSHOT_DIGEST_DOMAIN: &[u8] = b"aspen.vault.state-machine-digest.v1\0";
const BREAK_GLASS_ID_DOMAIN: &[u8] = b"aspen.vault.offline-break-glass-id.v1\0";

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
            crate::identity::validate_slug("custodian", &custodian)?;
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
        custodians: [&str; DEFAULT_CUSTODY_COUNT],
    ) -> core::result::Result<Self, crate::identity::SecretError> {
        let list = custodians.into_iter().map(alloc::string::String::from).collect();
        Self::new(DEFAULT_CUSTODY_THRESHOLD, list)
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
            threshold: DEFAULT_CUSTODY_THRESHOLD,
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
        if self.custodians.len() > MAX_CUSTODIANS {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "threshold custody policy supports at most {MAX_CUSTODIANS} custodians"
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
            crate::identity::validate_slug("custodian", custodian)?;
        }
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
        crate::identity::validate_slug("custodian_id", &self.custodian_id)?;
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
        validate_commitment_hex(&self.commitment_blake3, "commitment_blake3")?;
        crate::identity::validate_actor(&self.registered_by)?;
        Ok(())
    }
}

/// One custodian's non-secret attestation included in an [`OfflineBreakGlassReceipt`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreakGlassCustodianAttestation {
    pub custodian_id: alloc::string::String,
    pub share_index: u8,
    pub commitment_blake3: alloc::string::String,
}

/// Explicit quorum-bypass offline recovery receipt requiring dual (or `>= threshold`) distinct
/// custodian shares, recording an audit journal entry, and mandating post-recovery KEK rotation.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfflineBreakGlassReceipt {
    pub schema: alloc::string::String,
    pub receipt_id: alloc::string::String,
    pub custodian_shares: alloc::vec::Vec<BreakGlassCustodianAttestation>,
    pub actor: alloc::string::String,
    pub reason: alloc::string::String,
    pub recovered_kek_commitment_blake3: alloc::string::String,
    pub recovered_ms: u64,
    pub mandatory_kek_rotation_required: bool,
}

impl OfflineBreakGlassReceipt {
    /// Validate this break-glass receipt against `policy` fail-closed.
    ///
    /// Rejects fewer than `policy.threshold` shares, unknown custodians, duplicate custodians,
    /// duplicate Shamir share indices, mismatched commitments, or cleared rotation requirement.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on any validation or quorum failure.
    pub fn validate(&self, policy: &ThresholdCustodyPolicy) -> core::result::Result<(), crate::identity::SecretError> {
        policy.validate()?;
        if self.schema != OFFLINE_BREAK_GLASS_SCHEMA {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "unsupported break-glass schema `{}` (expected `{OFFLINE_BREAK_GLASS_SCHEMA}`)",
                self.schema
            )));
        }
        crate::identity::validate_slug("receipt_id", &self.receipt_id)?;
        crate::identity::validate_actor(&self.actor)?;
        crate::identity::validate_reason(&self.reason)?;
        validate_commitment_hex(&self.recovered_kek_commitment_blake3, "recovered_kek_commitment_blake3")?;
        if !self.mandatory_kek_rotation_required {
            return Err(crate::identity::SecretError::validation(
                "offline break-glass receipt must set mandatory_kek_rotation_required = true",
            ));
        }

        let required = usize::from(policy.threshold);
        if self.custodian_shares.len() < required {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "offline break-glass requires at least {required} distinct custodian shares, got {}",
                self.custodian_shares.len()
            )));
        }

        let mut seen_custodians = alloc::collections::BTreeSet::new();
        let mut seen_indices = alloc::collections::BTreeSet::new();
        for att in &self.custodian_shares {
            crate::identity::validate_slug("custodian_id", &att.custodian_id)?;
            if !policy.custodians.contains(&att.custodian_id) {
                return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                    "custodian `{}` is not enrolled in threshold custody policy",
                    att.custodian_id
                )));
            }
            if !seen_custodians.insert(att.custodian_id.as_str()) {
                return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                    "duplicate custodian `{}` in offline break-glass receipt",
                    att.custodian_id
                )));
            }
            if att.share_index == 0 {
                return Err(crate::identity::SecretError::validation("break-glass share_index must be in 1..=255"));
            }
            if !seen_indices.insert(att.share_index) {
                return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                    "duplicate Shamir share index {} in offline break-glass receipt",
                    att.share_index
                )));
            }
            validate_commitment_hex(&att.commitment_blake3, "custodian commitment_blake3")?;
            if !crate::identity::encoding::ct_eq_str(&att.commitment_blake3, &self.recovered_kek_commitment_blake3) {
                return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                    "custodian share commitment does not match recovered KEK commitment",
                )));
            }
        }
        Ok(())
    }
}

/// Cryptographically reconstruct the Cluster KEK from custodian-attributed Shamir shares and build
/// a verified [`OfflineBreakGlassReceipt`] with `mandatory_kek_rotation_required = true`.
///
/// Fails closed if fewer than `policy.threshold` distinct enrolled custodians participate, if any
/// custodian or share index is duplicated, or if Shamir reconstruction/commitment verification
/// fails.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] on policy, custodian, or cryptographic verification
/// failure.
pub fn verify_and_build_break_glass_receipt(
    policy: &ThresholdCustodyPolicy,
    custodian_shares: &[(&str, &crate::threshold::KekShare)],
    actor: &str,
    reason: &str,
    now_ms: u64,
) -> core::result::Result<(crate::policy::ClusterKek, OfflineBreakGlassReceipt), crate::identity::SecretError> {
    policy.validate()?;
    crate::identity::validate_actor(actor)?;
    crate::identity::validate_reason(reason)?;

    let required = usize::from(policy.threshold);
    if custodian_shares.len() < required {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "offline break-glass requires at least {required} custodian shares, got {}",
            custodian_shares.len()
        )));
    }

    let mut seen_custodians = alloc::collections::BTreeSet::new();
    let mut raw_shares = alloc::vec::Vec::with_capacity(custodian_shares.len());
    let mut attestations = alloc::vec::Vec::with_capacity(custodian_shares.len());

    for &(custodian_id, share) in custodian_shares {
        crate::identity::validate_slug("custodian_id", custodian_id)?;
        if !policy.custodians.contains(custodian_id) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "custodian `{custodian_id}` is not enrolled in threshold custody policy"
            )));
        }
        if !seen_custodians.insert(custodian_id) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "duplicate custodian `{custodian_id}` in break-glass quorum"
            )));
        }
        if share.threshold_k != policy.threshold {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "share threshold_k ({}) does not match custody policy threshold ({})",
                share.threshold_k,
                policy.threshold
            )));
        }
        raw_shares.push(share.clone());
        attestations.push(BreakGlassCustodianAttestation {
            custodian_id: alloc::string::String::from(custodian_id),
            share_index: share.index,
            commitment_blake3: share.commitment_hex(),
        });
    }

    let kek = crate::threshold::combine_cluster_kek(&raw_shares)
        .map_err(|err| crate::identity::SecretError::Crypto(alloc::format!("break-glass KEK unseal failed: {err}")))?;
    drop(raw_shares);

    let recovered_commitment =
        crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(kek.as_bytes()));
    let receipt_id = compute_break_glass_receipt_id(&attestations, actor, reason, &recovered_commitment, now_ms);
    let receipt = OfflineBreakGlassReceipt {
        schema: alloc::string::String::from(OFFLINE_BREAK_GLASS_SCHEMA),
        receipt_id,
        custodian_shares: attestations,
        actor: alloc::string::String::from(actor),
        reason: alloc::string::String::from(reason),
        recovered_kek_commitment_blake3: recovered_commitment,
        recovered_ms: now_ms,
        mandatory_kek_rotation_required: true,
    };
    receipt.validate(policy)?;
    Ok((kek, receipt))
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

/// Deterministic Raft-replicated log command applied to [`VaultStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum VaultLogCommand {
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        grant_id: Option<alloc::string::String>,
        actor: alloc::string::String,
        reason: alloc::string::String,
        now_ms: u64,
    },
    /// Record an offline quorum-bypass break-glass recovery receipt and flag mandatory KEK
    /// rotation.
    RecordBreakGlass { receipt: OfflineBreakGlassReceipt },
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

/// Structured result emitted when a committed [`VaultLogCommand`] is applied to
/// [`VaultStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub enum VaultApplyOutcome {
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

/// Fail-closed authorization request for [`VaultStateMachine::authorize_reveal`].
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

/// Canonical, integrity-checked snapshot of [`VaultStateMachine`] for Raft log compaction and
/// follower catch-up.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultSnapshot {
    pub schema: alloc::string::String,
    pub state_digest_blake3: alloc::string::String,
    pub state: VaultStateMachine,
}

/// Deterministic, Raft-replicated state machine for `aspen-vault`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultStateMachine {
    last_applied_index: u64,
    last_applied_term: u64,
    kek_epoch: u64,
    kek_commitment_blake3: Option<alloc::string::String>,
    mandatory_kek_rotation_required: bool,
    custody_policy: ThresholdCustodyPolicy,
    custodian_shares: alloc::collections::BTreeMap<alloc::string::String, RegisteredCustodianShare>,
    revoked_principals: alloc::collections::BTreeMap<alloc::string::String, PrincipalRevocation>,
    revoked_grants: alloc::collections::BTreeMap<alloc::string::String, PrincipalRevocation>,
    break_glass_receipts: alloc::vec::Vec<OfflineBreakGlassReceipt>,
    catalog: crate::ledger::SecretCatalog,
}

impl Default for VaultStateMachine {
    fn default() -> Self {
        Self::with_default_policy()
    }
}

impl VaultStateMachine {
    /// Construct a fresh [`VaultStateMachine`] with an explicit validated
    /// [`ThresholdCustodyPolicy`].
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `custody_policy` fails validation.
    pub fn new(custody_policy: ThresholdCustodyPolicy) -> core::result::Result<Self, crate::identity::SecretError> {
        custody_policy.validate()?;
        Ok(Self {
            last_applied_index: 0,
            last_applied_term: 0,
            kek_epoch: 1,
            kek_commitment_blake3: None,
            mandatory_kek_rotation_required: false,
            custody_policy,
            custodian_shares: alloc::collections::BTreeMap::new(),
            revoked_principals: alloc::collections::BTreeMap::new(),
            revoked_grants: alloc::collections::BTreeMap::new(),
            break_glass_receipts: alloc::vec::Vec::new(),
            catalog: crate::ledger::SecretCatalog::new(),
        })
    }

    /// Construct a fresh [`VaultStateMachine`] with the default `2-of-4` threshold custody policy.
    #[must_use]
    pub fn with_default_policy() -> Self {
        Self {
            last_applied_index: 0,
            last_applied_term: 0,
            kek_epoch: 1,
            kek_commitment_blake3: None,
            mandatory_kek_rotation_required: false,
            custody_policy: ThresholdCustodyPolicy::default_two_of_four(),
            custodian_shares: alloc::collections::BTreeMap::new(),
            revoked_principals: alloc::collections::BTreeMap::new(),
            revoked_grants: alloc::collections::BTreeMap::new(),
            break_glass_receipts: alloc::vec::Vec::new(),
            catalog: crate::ledger::SecretCatalog::new(),
        }
    }

    /// Wrap an existing validated [`crate::ledger::SecretCatalog`] into a fresh state machine
    /// (for upgrading single-node stores to replicated Raft state).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if the catalog or policy is invalid.
    pub fn from_catalog(
        catalog: crate::ledger::SecretCatalog,
        custody_policy: ThresholdCustodyPolicy,
    ) -> core::result::Result<Self, crate::identity::SecretError> {
        catalog.validate()?;
        custody_policy.validate()?;
        Ok(Self {
            last_applied_index: 0,
            last_applied_term: 0,
            kek_epoch: 1,
            kek_commitment_blake3: None,
            mandatory_kek_rotation_required: false,
            custody_policy,
            custodian_shares: alloc::collections::BTreeMap::new(),
            revoked_principals: alloc::collections::BTreeMap::new(),
            revoked_grants: alloc::collections::BTreeMap::new(),
            break_glass_receipts: alloc::vec::Vec::new(),
            catalog,
        })
    }

    /// Last Raft log index deterministically applied to this state machine.
    #[must_use]
    pub const fn last_applied_index(&self) -> u64 {
        self.last_applied_index
    }

    /// Last Raft term deterministically applied to this state machine.
    #[must_use]
    pub const fn last_applied_term(&self) -> u64 {
        self.last_applied_term
    }

    /// Current monotonic KEK epoch.
    #[must_use]
    pub const fn kek_epoch(&self) -> u64 {
        self.kek_epoch
    }

    /// Active KEK BLAKE3 commitment hex, if committed.
    #[must_use]
    pub fn kek_commitment_blake3(&self) -> Option<&str> {
        self.kek_commitment_blake3.as_deref()
    }

    /// True if an offline break-glass recovery occurred and a fresh KEK rotation has not yet been
    /// committed.
    #[must_use]
    pub const fn mandatory_kek_rotation_required(&self) -> bool {
        self.mandatory_kek_rotation_required
    }

    /// Active threshold custody policy (`2-of-4` default).
    #[must_use]
    pub const fn custody_policy(&self) -> &ThresholdCustodyPolicy {
        &self.custody_policy
    }

    /// Registered custodian share commitments in deterministic custodian order.
    #[must_use]
    pub const fn custodian_shares(
        &self,
    ) -> &alloc::collections::BTreeMap<alloc::string::String, RegisteredCustodianShare> {
        &self.custodian_shares
    }

    /// Recorded offline break-glass receipts in chronological order.
    #[must_use]
    pub fn break_glass_receipts(&self) -> &[OfflineBreakGlassReceipt] {
        &self.break_glass_receipts
    }

    /// Borrow the underlying encrypted secret catalog.
    #[must_use]
    pub const fn catalog(&self) -> &crate::ledger::SecretCatalog {
        &self.catalog
    }

    /// Mutably borrow the underlying encrypted secret catalog (for local shell compatibility).
    pub const fn catalog_mut(&mut self) -> &mut crate::ledger::SecretCatalog {
        &mut self.catalog
    }

    /// True if `principal` is currently revoked.
    #[must_use]
    pub fn is_principal_revoked(&self, principal: &str) -> bool {
        self.revoked_principals.contains_key(principal) || self.catalog.is_machine_revoked(principal)
    }

    /// True if `grant_id` is currently revoked.
    #[must_use]
    pub fn is_grant_revoked(&self, grant_id: &str) -> bool {
        self.revoked_grants.contains_key(grant_id)
    }

    /// Total number of revoked principals.
    #[must_use]
    pub fn revoked_principal_count(&self) -> u64 {
        self.revoked_principals.len() as u64
    }

    /// Total number of revoked grants.
    #[must_use]
    pub fn revoked_grant_count(&self) -> u64 {
        self.revoked_grants.len() as u64
    }

    /// Deterministically apply one Raft-committed command at `(log_index, term)`.
    ///
    /// Enforces strict monotonic `(term, log_index)` fencing and transactional state mutation: if
    /// command validation or application fails, `self` is left completely unchanged.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on stale term/index, invalid command fields,
    /// policy violation, or capacity overflow.
    pub fn apply_committed(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: VaultLogCommand,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        if log_index == 0 {
            return Err(crate::identity::SecretError::validation("Raft log_index must be >= 1"));
        }
        if term == 0 {
            return Err(crate::identity::SecretError::validation("Raft term must be >= 1"));
        }
        if term < self.last_applied_term {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "stale Raft term {term} < last_applied_term {}",
                self.last_applied_term
            )));
        }
        if log_index <= self.last_applied_index {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "stale or duplicate Raft log_index {log_index} <= last_applied_index {}",
                self.last_applied_index
            )));
        }

        let mut candidate = self.clone();
        let outcome = candidate.apply_command_inner(log_index, term, cmd)?;
        candidate.last_applied_index = log_index;
        candidate.last_applied_term = term;
        *self = candidate;
        Ok(outcome)
    }

    /// Fail-closed authorization check for revealing a secret to `(principal, machine, unit)`.
    ///
    /// Checks freshness (`min_log_index`, `expected_kek_epoch`), principal revocation, machine
    /// revocation, grant/token revocation, and underlying catalog ACL + capability verification.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on stale state, revoked principal/grant, invalid
    /// capability token, missing secret, or ACL denial.
    pub fn authorize_reveal(
        &mut self,
        input: &RevealAuthorizationInput<'_>,
    ) -> core::result::Result<crate::ledger::AuthorizedFetch, crate::identity::SecretError> {
        input.id.validate()?;
        validate_principal_label(input.principal)?;
        crate::identity::validate_slug("machine", input.machine)?;
        crate::identity::validate_unit_name(input.unit)?;

        if let Some(min_index) = input.min_log_index
            && self.last_applied_index < min_index
        {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "stale_vault_state_index",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "vault replica is stale (last_applied_index={} < required={min_index})",
                self.last_applied_index
            )));
        }

        if let Some(expected_epoch) = input.expected_kek_epoch
            && self.kek_epoch != expected_epoch
        {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "stale_kek_epoch",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "vault KEK epoch {} does not match required epoch {expected_epoch}",
                self.kek_epoch
            )));
        }

        if self.catalog.is_machine_revoked(input.machine) {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "machine_revoked",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::MachineRevoked(alloc::format!(
                "machine `{}` is revoked",
                input.machine
            )));
        }

        if self.is_principal_revoked(input.principal) {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "principal_revoked",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "principal `{}` is revoked",
                input.principal
            )));
        }

        if self.is_principal_revoked(input.machine) {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "machine_revoked",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::MachineRevoked(alloc::format!(
                "machine `{}` is revoked",
                input.machine
            )));
        }

        if let Some(grant_id) = input.grant_id {
            validate_principal_label(grant_id)?;
            if self.is_grant_revoked(grant_id) {
                self.catalog.record_external_fetch_denial(
                    Some(input.id.clone()),
                    input.machine,
                    Some(input.unit),
                    "grant_revoked",
                    input.now_ms,
                );
                return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                    "grant `{grant_id}` is revoked"
                )));
            }
        }

        // Verify capability token grant revocation BEFORE mutating catalog audit state so a
        // revoked capability attempt never leaves a spurious `Allowed` audit event.
        if let (Some(token), Some(key)) = (input.capability_token, input.capability_key)
            && let Ok(verified) = crate::tokens::verify_capability_token(&crate::tokens::VerifyCapabilityInput {
                key,
                token,
                expected_id: input.id,
                expected_machine: input.machine,
                expected_unit: input.unit,
                now_ms: input.now_ms,
            })
            && self.is_grant_revoked(&verified.claims.token_id)
        {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "capability_grant_revoked",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "capability grant `{}` is revoked",
                verified.claims.token_id
            )));
        }

        self.catalog.authorize_fetch_with_capability(&crate::ledger::FetchAuthorizationInput {
            id: input.id,
            machine: input.machine,
            unit: input.unit,
            capability_token: input.capability_token,
            capability_key: input.capability_key,
            now_ms: input.now_ms,
        })
    }

    /// Create a canonical integrity-protected [`VaultSnapshot`] of this state machine.
    #[must_use]
    pub fn snapshot(&self) -> VaultSnapshot {
        VaultSnapshot {
            schema: alloc::string::String::from(VAULT_STATE_SNAPSHOT_SCHEMA),
            state_digest_blake3: self.canonical_digest_hex(),
            state: self.clone(),
        }
    }

    /// Verify and restore a [`VaultStateMachine`] from a [`VaultSnapshot`], failing closed on any
    /// schema mismatch, invariant violation, or digest tampering.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on any validation or integrity failure.
    pub fn restore(snapshot: VaultSnapshot) -> core::result::Result<Self, crate::identity::SecretError> {
        if snapshot.schema != VAULT_STATE_SNAPSHOT_SCHEMA {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "unsupported vault snapshot schema `{}` (expected `{VAULT_STATE_SNAPSHOT_SCHEMA}`)",
                snapshot.schema
            )));
        }
        validate_commitment_hex(&snapshot.state_digest_blake3, "state_digest_blake3")?;
        snapshot.state.validate()?;
        let computed = snapshot.state.canonical_digest_hex();
        if !crate::identity::encoding::ct_eq_str(&computed, &snapshot.state_digest_blake3) {
            return Err(crate::identity::SecretError::crypto(
                "vault snapshot digest mismatch (tampered or corrupted snapshot)",
            ));
        }
        Ok(snapshot.state)
    }

    /// Validate every field and bound of this state machine.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on any invariant violation.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.kek_epoch == 0 {
            return Err(crate::identity::SecretError::validation("kek_epoch must be >= 1"));
        }
        if let Some(commit) = &self.kek_commitment_blake3 {
            validate_commitment_hex(commit, "kek_commitment_blake3")?;
        }
        self.custody_policy.validate()?;
        if self.revoked_principals.len() > MAX_REVOKED_PRINCIPALS {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "revoked_principals exceeds {MAX_REVOKED_PRINCIPALS}"
            )));
        }
        if self.revoked_grants.len() > MAX_REVOKED_PRINCIPALS {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "revoked_grants exceeds {MAX_REVOKED_PRINCIPALS}"
            )));
        }
        if self.break_glass_receipts.len() > MAX_BREAK_GLASS_RECEIPTS {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "break_glass_receipts exceeds {MAX_BREAK_GLASS_RECEIPTS}"
            )));
        }
        for (key, share) in &self.custodian_shares {
            if key != &share.custodian_id {
                return Err(crate::identity::SecretError::validation(
                    "custodian_shares map key does not match custodian_id",
                ));
            }
            share.validate(&self.custody_policy)?;
        }
        for (key, rev) in &self.revoked_principals {
            validate_principal_label(key)?;
            if key != &rev.principal {
                return Err(crate::identity::SecretError::validation(
                    "revoked_principals map key does not match principal",
                ));
            }
            crate::identity::validate_actor(&rev.actor)?;
            crate::identity::validate_reason(&rev.reason)?;
        }
        for (key, rev) in &self.revoked_grants {
            validate_principal_label(key)?;
            if rev.grant_id.as_deref() != Some(key.as_str()) {
                return Err(crate::identity::SecretError::validation("revoked_grants map key does not match grant_id"));
            }
            crate::identity::validate_actor(&rev.actor)?;
            crate::identity::validate_reason(&rev.reason)?;
        }
        for receipt in &self.break_glass_receipts {
            receipt.validate(&self.custody_policy)?;
        }
        self.catalog.validate()?;
        Ok(())
    }

    /// Compute a canonical, deterministic 64-character lowercase hex BLAKE3 digest over the entire
    /// replicated state machine. Two replicas applying the same Raft log produce identical digests.
    #[must_use]
    pub fn canonical_digest_hex(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(SNAPSHOT_DIGEST_DOMAIN);
        hash_u64(&mut hasher, self.last_applied_index);
        hash_u64(&mut hasher, self.last_applied_term);
        hash_u64(&mut hasher, self.kek_epoch);
        hash_opt_str(&mut hasher, self.kek_commitment_blake3.as_deref());
        hasher.update(&[u8::from(self.mandatory_kek_rotation_required)]);
        hasher.update(&[self.custody_policy.threshold]);
        hash_u64(&mut hasher, self.custody_policy.custodians.len() as u64);
        for custodian in &self.custody_policy.custodians {
            hash_str(&mut hasher, custodian);
        }
        self.hash_custodian_shares(&mut hasher);
        self.hash_revocations(&mut hasher);
        self.hash_break_glass_receipts(&mut hasher);
        self.hash_catalog(&mut hasher);
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }

    fn apply_command_inner(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: VaultLogCommand,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        match cmd {
            VaultLogCommand::PutSecret {
                id,
                envelope,
                acl,
                actor,
                now_ms,
            } => {
                let note = self.catalog.put_or_rotate(crate::ledger::PutSecretInput {
                    id,
                    envelope,
                    acl,
                    actor: &actor,
                    now_ms,
                })?;
                Ok(VaultApplyOutcome::SecretPut(note))
            }
            VaultLogCommand::RotateKek {
                new_kek_epoch,
                new_kek_commitment_blake3,
                actor,
                reason,
                now_ms,
            } => self.apply_rotate_kek(new_kek_epoch, new_kek_commitment_blake3, actor, reason, now_ms),
            VaultLogCommand::RevokePrincipal {
                principal,
                grant_id,
                actor,
                reason,
                now_ms,
            } => self.apply_revoke_principal(RevokePrincipalParams {
                log_index,
                term,
                principal,
                grant_id,
                actor,
                reason,
                now_ms,
            }),
            VaultLogCommand::RecordBreakGlass { receipt } => self.apply_record_break_glass(receipt),
            VaultLogCommand::RegisterCustodianShare {
                custodian_id,
                share_index,
                kek_epoch,
                commitment_blake3,
                actor,
                now_ms,
            } => self.apply_register_custodian_share(
                custodian_id,
                share_index,
                kek_epoch,
                commitment_blake3,
                actor,
                now_ms,
            ),
        }
    }

    fn apply_rotate_kek(
        &mut self,
        new_kek_epoch: u64,
        new_kek_commitment_blake3: alloc::string::String,
        actor: alloc::string::String,
        reason: alloc::string::String,
        now_ms: u64,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        crate::identity::validate_actor(&actor)?;
        crate::identity::validate_reason(&reason)?;
        validate_commitment_hex(&new_kek_commitment_blake3, "new_kek_commitment_blake3")?;
        if new_kek_epoch <= self.kek_epoch {
            return Err(crate::identity::SecretError::VersionMismatch {
                expected: self.kek_epoch.saturating_add(1),
                provided: new_kek_epoch,
            });
        }
        if let Some(current) = &self.kek_commitment_blake3
            && crate::identity::encoding::ct_eq_str(current, &new_kek_commitment_blake3)
        {
            return Err(crate::identity::SecretError::validation(
                "RotateKek requires a new KEK commitment distinct from the active commitment",
            ));
        }
        if self.mandatory_kek_rotation_required
            && let Some(last_bg) = self.break_glass_receipts.last()
            && crate::identity::encoding::ct_eq_str(
                &last_bg.recovered_kek_commitment_blake3,
                &new_kek_commitment_blake3,
            )
        {
            return Err(crate::identity::SecretError::validation(
                "post-break-glass RotateKek must replace the recovered KEK with a fresh KEK commitment",
            ));
        }

        let cleared_break_glass_flag = self.mandatory_kek_rotation_required;
        self.kek_epoch = new_kek_epoch;
        self.kek_commitment_blake3 = Some(new_kek_commitment_blake3.clone());
        self.mandatory_kek_rotation_required = false;
        self.catalog.bump_rv();
        self.catalog.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::RotateKek,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: Some(new_kek_epoch),
            machine: None,
            unit: None,
            actor: Some(actor),
        });
        Ok(VaultApplyOutcome::KekRotated {
            kek_epoch: new_kek_epoch,
            kek_commitment_blake3: new_kek_commitment_blake3,
            cleared_break_glass_flag,
        })
    }

    fn apply_revoke_principal(
        &mut self,
        params: RevokePrincipalParams,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        let RevokePrincipalParams {
            log_index,
            term,
            principal,
            grant_id,
            actor,
            reason,
            now_ms,
        } = params;
        validate_principal_label(&principal)?;
        crate::identity::validate_actor(&actor)?;
        crate::identity::validate_reason(&reason)?;
        if let Some(ref gid) = grant_id {
            validate_principal_label(gid)?;
        }

        let record = PrincipalRevocation {
            principal: principal.clone(),
            grant_id: grant_id.clone(),
            actor: actor.clone(),
            reason: reason.clone(),
            revoked_ms: now_ms,
            revoked_at_index: log_index,
            revoked_at_term: term,
        };
        if let Some(gid) = grant_id {
            if !self.revoked_grants.contains_key(&gid) && self.revoked_grants.len() >= MAX_REVOKED_PRINCIPALS {
                return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                    "revoked_grants reached maximum capacity of {MAX_REVOKED_PRINCIPALS}"
                )));
            }
            self.revoked_grants.insert(gid, record.clone());
        } else {
            if !self.revoked_principals.contains_key(&principal)
                && self.revoked_principals.len() >= MAX_REVOKED_PRINCIPALS
            {
                return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                    "revoked_principals reached maximum capacity of {MAX_REVOKED_PRINCIPALS}"
                )));
            }
            self.revoked_principals.insert(principal.clone(), record.clone());
        }
        self.catalog.bump_rv();
        self.catalog.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::RevokePrincipal,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: None,
            machine: Some(principal),
            unit: None,
            actor: Some(actor),
        });
        Ok(VaultApplyOutcome::PrincipalRevoked(record))
    }

    fn apply_record_break_glass(
        &mut self,
        receipt: OfflineBreakGlassReceipt,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        receipt.validate(&self.custody_policy)?;
        if self.break_glass_receipts.iter().any(|existing| existing.receipt_id == receipt.receipt_id) {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "duplicate offline break-glass receipt `{}`",
                receipt.receipt_id
            )));
        }
        if self.break_glass_receipts.len() >= MAX_BREAK_GLASS_RECEIPTS {
            let _evicted = self.break_glass_receipts.remove(0);
        }
        let receipt_id = receipt.receipt_id.clone();
        let actor = receipt.actor.clone();
        let recovered_ms = receipt.recovered_ms;
        self.mandatory_kek_rotation_required = true;
        self.break_glass_receipts.push(receipt);
        self.catalog.bump_rv();
        self.catalog.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: recovered_ms,
            action: crate::journal::SecretAuditAction::OfflineBreakGlass,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: Some(self.kek_epoch),
            machine: None,
            unit: None,
            actor: Some(actor),
        });
        Ok(VaultApplyOutcome::BreakGlassRecorded {
            receipt_id,
            mandatory_kek_rotation_required: true,
        })
    }

    fn apply_register_custodian_share(
        &mut self,
        custodian_id: alloc::string::String,
        share_index: u8,
        kek_epoch: u64,
        commitment_blake3: alloc::string::String,
        actor: alloc::string::String,
        now_ms: u64,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        let entry = RegisteredCustodianShare {
            custodian_id: custodian_id.clone(),
            share_index,
            kek_epoch,
            commitment_blake3,
            registered_by: actor.clone(),
            registered_ms: now_ms,
        };
        entry.validate(&self.custody_policy)?;
        for (other_custodian, existing) in &self.custodian_shares {
            if other_custodian != &custodian_id
                && existing.kek_epoch == kek_epoch
                && existing.share_index == share_index
            {
                return Err(crate::identity::SecretError::validation(alloc::format!(
                    "share_index {share_index} for KEK epoch {kek_epoch} is already registered to `{other_custodian}`"
                )));
            }
        }
        self.custodian_shares.insert(custodian_id, entry.clone());
        self.catalog.bump_rv();
        self.catalog.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::RegisterCustodianShare,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: Some(kek_epoch),
            machine: None,
            unit: None,
            actor: Some(actor),
        });
        Ok(VaultApplyOutcome::CustodianShareRegistered(entry))
    }

    fn hash_custodian_shares(&self, hasher: &mut blake3::Hasher) {
        hash_u64(hasher, self.custodian_shares.len() as u64);
        for (custodian, share) in &self.custodian_shares {
            hash_str(hasher, custodian);
            hasher.update(&[share.share_index]);
            hash_u64(hasher, share.kek_epoch);
            hash_str(hasher, &share.commitment_blake3);
            hash_str(hasher, &share.registered_by);
            hash_u64(hasher, share.registered_ms);
        }
    }

    fn hash_revocations(&self, hasher: &mut blake3::Hasher) {
        hash_u64(hasher, self.revoked_principals.len() as u64);
        for (key, rev) in &self.revoked_principals {
            hash_str(hasher, key);
            hash_opt_str(hasher, rev.grant_id.as_deref());
            hash_str(hasher, &rev.actor);
            hash_str(hasher, &rev.reason);
            hash_u64(hasher, rev.revoked_ms);
            hash_u64(hasher, rev.revoked_at_index);
            hash_u64(hasher, rev.revoked_at_term);
        }
        hash_u64(hasher, self.revoked_grants.len() as u64);
        for (key, rev) in &self.revoked_grants {
            hash_str(hasher, key);
            hash_str(hasher, &rev.principal);
            hash_str(hasher, &rev.actor);
            hash_str(hasher, &rev.reason);
            hash_u64(hasher, rev.revoked_ms);
            hash_u64(hasher, rev.revoked_at_index);
            hash_u64(hasher, rev.revoked_at_term);
        }
    }

    fn hash_break_glass_receipts(&self, hasher: &mut blake3::Hasher) {
        hash_u64(hasher, self.break_glass_receipts.len() as u64);
        for receipt in &self.break_glass_receipts {
            hash_str(hasher, &receipt.schema);
            hash_str(hasher, &receipt.receipt_id);
            hash_u64(hasher, receipt.custodian_shares.len() as u64);
            for share in &receipt.custodian_shares {
                hash_str(hasher, &share.custodian_id);
                hasher.update(&[share.share_index]);
                hash_str(hasher, &share.commitment_blake3);
            }
            hash_str(hasher, &receipt.actor);
            hash_str(hasher, &receipt.reason);
            hash_str(hasher, &receipt.recovered_kek_commitment_blake3);
            hash_u64(hasher, receipt.recovered_ms);
            hasher.update(&[u8::from(receipt.mandatory_kek_rotation_required)]);
        }
    }

    fn hash_catalog(&self, hasher: &mut blake3::Hasher) {
        hash_u64(hasher, self.catalog.rv());
        hash_u64(hasher, self.catalog.next_audit_seq());
        hash_u64(hasher, self.catalog.entries_map().len() as u64);
        for (key, record) in self.catalog.entries_map() {
            hash_str(hasher, key);
            hash_u64(hasher, record.created_ms);
            hash_u64(hasher, record.envelope.version);
            hash_u64(hasher, record.envelope.created_ms);
            hash_str(hasher, &record.envelope.algorithm);
            hash_bytes(hasher, &record.envelope.nonce);
            hash_bytes(hasher, &record.envelope.dek_nonce);
            hash_bytes(hasher, &record.envelope.wrapped_dek);
            hash_bytes(hasher, &record.envelope.ciphertext);
            hash_str(hasher, &record.envelope.ciphertext_blake3);
            hash_str(hasher, &record.envelope.aad_blake3);
            hash_str(hasher, &record.updated_by);
            hash_u64(hasher, record.updated_ms);
            hash_u64(hasher, record.acl.max_lease_secs);
            hasher.update(&[u8::from(record.acl.allow_offline_cache)]);
            hash_u64(hasher, record.acl.allowed_machines.len() as u64);
            for machine in &record.acl.allowed_machines {
                hash_str(hasher, machine);
            }
            hash_u64(hasher, record.acl.allowed_units.len() as u64);
            for unit in &record.acl.allowed_units {
                hash_str(hasher, unit);
            }
        }
        hash_u64(hasher, self.catalog.revoked_machines_map().len() as u64);
        for (machine, rev) in self.catalog.revoked_machines_map() {
            hash_str(hasher, machine);
            hash_str(hasher, &rev.actor);
            hash_str(hasher, &rev.reason);
            hash_u64(hasher, rev.revoked_ms);
        }
        hash_u64(hasher, self.catalog.audit_queue().len() as u64);
        for event in self.catalog.audit_queue() {
            hash_u64(hasher, event.seq);
            hash_u64(hasher, event.timestamp_ms);
            hasher.update(&[audit_action_tag(event.action)]);
            match &event.outcome {
                crate::journal::SecretAuditOutcome::Allowed => {
                    hasher.update(&[1]);
                }
                crate::journal::SecretAuditOutcome::Denied { reason } => {
                    hasher.update(&[0]);
                    hash_str(hasher, reason);
                }
            }
            let secret_canonical = event.secret_id.as_ref().map(crate::identity::SecretId::canonical_string);
            hash_opt_str(hasher, secret_canonical.as_deref());
            hash_opt_u64(hasher, event.version);
            hash_opt_str(hasher, event.machine.as_deref());
            hash_opt_str(hasher, event.unit.as_deref());
            hash_opt_str(hasher, event.actor.as_deref());
        }
    }
}

struct RevokePrincipalParams {
    log_index: u64,
    term: u64,
    principal: alloc::string::String,
    grant_id: Option<alloc::string::String>,
    actor: alloc::string::String,
    reason: alloc::string::String,
    now_ms: u64,
}

const fn audit_action_tag(action: crate::journal::SecretAuditAction) -> u8 {
    match action {
        crate::journal::SecretAuditAction::Put => 1,
        crate::journal::SecretAuditAction::Rotate => 2,
        crate::journal::SecretAuditAction::Fetch => 3,
        crate::journal::SecretAuditAction::RevokeMachine => 4,
        crate::journal::SecretAuditAction::RestoreMachine => 5,
        crate::journal::SecretAuditAction::UkiAttestationDenied => 6,
        crate::journal::SecretAuditAction::RotateKek => 7,
        crate::journal::SecretAuditAction::RevokePrincipal => 8,
        crate::journal::SecretAuditAction::OfflineBreakGlass => 9,
        crate::journal::SecretAuditAction::RegisterCustodianShare => 10,
    }
}

fn hash_bytes(hasher: &mut blake3::Hasher, value: &[u8]) {
    hash_u64(hasher, value.len() as u64);
    hasher.update(value);
}

fn hash_opt_u64(hasher: &mut blake3::Hasher, value: Option<u64>) {
    match value {
        Some(n) => {
            hasher.update(&[1]);
            hash_u64(hasher, n);
        }
        None => {
            hasher.update(&[0]);
        }
    }
}

fn validate_commitment_hex(hex: &str, label: &str) -> core::result::Result<(), crate::identity::SecretError> {
    let _decoded = crate::identity::encoding::decode_lower_hex_32(hex, label)?;
    Ok(())
}

fn validate_principal_label(value: &str) -> core::result::Result<(), crate::identity::SecretError> {
    if value.is_empty() || (value.len() as u64) > crate::identity::MAX_SLUG_BYTES {
        return Err(crate::identity::SecretError::validation(alloc::format!(
            "principal must be 1..={} ASCII bytes",
            crate::identity::MAX_SLUG_BYTES
        )));
    }
    if value.starts_with('.') || value.contains("..") {
        return Err(crate::identity::SecretError::validation("principal must not start with `.` or contain `..`"));
    }
    if !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'@')) {
        return Err(crate::identity::SecretError::validation("principal contains forbidden characters"));
    }
    Ok(())
}

fn compute_break_glass_receipt_id(
    attestations: &[BreakGlassCustodianAttestation],
    actor: &str,
    reason: &str,
    recovered_commitment: &str,
    now_ms: u64,
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BREAK_GLASS_ID_DOMAIN);
    hash_u64(&mut hasher, now_ms);
    hash_str(&mut hasher, actor);
    hash_str(&mut hasher, reason);
    hash_str(&mut hasher, recovered_commitment);
    for att in attestations {
        hash_str(&mut hasher, &att.custodian_id);
        hasher.update(&[att.share_index]);
    }
    let hex = hasher.finalize().to_hex();
    let short = hex.as_str().get(..24).unwrap_or(hex.as_str());
    alloc::format!("bg-{short}")
}

fn hash_u64(hasher: &mut blake3::Hasher, value: u64) {
    hasher.update(&value.to_le_bytes());
}

fn hash_str(hasher: &mut blake3::Hasher, value: &str) {
    hash_u64(hasher, value.len() as u64);
    hasher.update(value.as_bytes());
}

fn hash_opt_str(hasher: &mut blake3::Hasher, value: Option<&str>) {
    match value {
        Some(text) => {
            hasher.update(&[1]);
            hash_str(hasher, text);
        }
        None => {
            hasher.update(&[0]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_kek(seed: u8) -> crate::policy::ClusterKek {
        crate::policy::ClusterKek::from_bytes([seed; 32])
    }

    fn test_acl() -> crate::policy::SecretAcl {
        let mut machines = alloc::collections::BTreeSet::new();
        machines.insert(alloc::string::String::from("aspen1"));
        let mut units = alloc::collections::BTreeSet::new();
        units.insert(alloc::string::String::from("aspen-node.service"));
        crate::policy::SecretAcl {
            allowed_machines: machines,
            allowed_units: units,
            max_lease_secs: 3_600,
            allow_offline_cache: false,
        }
    }

    fn test_envelope(id: &crate::identity::SecretId, version: u64, seed: u8) -> crate::policy::EnvelopeCiphertext {
        crate::crypto::seal_secret(crate::crypto::SealRequest {
            kek: &test_kek(0x42),
            id,
            version,
            plaintext: b"super-secret-value",
            now_ms: 1_700_000_000_000,
            entropy: crate::crypto::EnvelopeEntropy {
                dek: [seed; 32],
                nonce: [seed.wrapping_add(1); 12],
                dek_nonce: [seed.wrapping_add(2); 12],
            },
        })
        .expect("seal envelope")
    }

    #[test]
    fn two_replicas_converge_identically_and_snapshot_restores_fail_closed() {
        let policy = ThresholdCustodyPolicy::two_of_four(["alice", "bob", "carol", "dave"]).expect("2-of-4 policy");
        let mut replica_a = VaultStateMachine::new(policy.clone()).expect("replica a");
        let mut replica_b = VaultStateMachine::new(policy).expect("replica b");

        let id = crate::identity::SecretId::parse("shared/postgres/password").expect("secret id");
        let env = test_envelope(&id, 1, 0x11);
        let commit_hex = crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(
            test_kek(0x42).as_bytes(),
        ));

        let commands = alloc::vec![
            (1, 1, VaultLogCommand::RegisterCustodianShare {
                custodian_id: alloc::string::String::from("alice"),
                share_index: 1,
                kek_epoch: 1,
                commitment_blake3: commit_hex.clone(),
                actor: alloc::string::String::from("ops"),
                now_ms: 1_000,
            }),
            (2, 1, VaultLogCommand::PutSecret {
                id: id.clone(),
                envelope: env,
                acl: test_acl(),
                actor: alloc::string::String::from("ops"),
                now_ms: 2_000,
            }),
            (3, 2, VaultLogCommand::RevokePrincipal {
                principal: alloc::string::String::from("uid:1001"),
                grant_id: None,
                actor: alloc::string::String::from("ops"),
                reason: alloc::string::String::from("decommissioned"),
                now_ms: 3_000,
            }),
        ];

        for (idx, term, cmd) in commands {
            let out_a = replica_a.apply_committed(idx, term, cmd.clone()).expect("apply a");
            let out_b = replica_b.apply_committed(idx, term, cmd).expect("apply b");
            assert_eq!(out_a, out_b);
        }

        assert_eq!(replica_a, replica_b);
        assert_eq!(replica_a.canonical_digest_hex(), replica_b.canonical_digest_hex());
        assert_eq!(replica_a.last_applied_index(), 3);
        assert_eq!(replica_a.last_applied_term(), 2);

        // Stale term and duplicate log index fail closed without mutating state.
        let before = replica_a.clone();
        assert!(
            replica_a
                .apply_committed(4, 1, VaultLogCommand::RevokePrincipal {
                    principal: alloc::string::String::from("uid:2000"),
                    grant_id: None,
                    actor: alloc::string::String::from("ops"),
                    reason: alloc::string::String::from("stale term"),
                    now_ms: 4_000,
                })
                .is_err()
        );
        assert!(
            replica_a
                .apply_committed(3, 2, VaultLogCommand::RevokePrincipal {
                    principal: alloc::string::String::from("uid:2000"),
                    grant_id: None,
                    actor: alloc::string::String::from("ops"),
                    reason: alloc::string::String::from("dup index"),
                    now_ms: 4_000,
                })
                .is_err()
        );
        assert_eq!(replica_a, before);

        // Snapshot roundtrip succeeds; tampered digest fails closed.
        let snap = replica_a.snapshot();
        let restored = VaultStateMachine::restore(snap.clone()).expect("restore valid snapshot");
        assert_eq!(restored, replica_a);

        let mut tampered = snap;
        tampered.state_digest_blake3 =
            alloc::string::String::from("0000000000000000000000000000000000000000000000000000000000000000");
        assert!(VaultStateMachine::restore(tampered).is_err());
    }

    #[test]
    fn authorize_reveal_rejects_revoked_principal_revoked_grant_and_stale_state() {
        let mut sm = VaultStateMachine::with_default_policy();
        let id = crate::identity::SecretId::parse("shared/api/token").expect("id");
        let kek = test_kek(0x42);
        let cap_key = crate::tokens::CapabilityAuthorityKey::derive_from_kek(&kek);

        sm.apply_committed(1, 1, VaultLogCommand::PutSecret {
            id: id.clone(),
            envelope: test_envelope(&id, 1, 0x22),
            acl: test_acl(),
            actor: alloc::string::String::from("ops"),
            now_ms: 1_000,
        })
        .expect("put secret");

        let token = crate::tokens::issue_capability_token(&cap_key, &crate::tokens::CapabilityClaims {
            token_id: alloc::string::String::from("grant-01"),
            machine: alloc::string::String::from("aspen1"),
            unit: alloc::string::String::from("aspen-node.service"),
            secret_id: id.clone(),
            expires_ms: 99_000,
        })
        .expect("issue token");

        // Fresh reveal succeeds.
        assert!(
            sm.authorize_reveal(&RevealAuthorizationInput {
                id: &id,
                principal: "uid:1000",
                machine: "aspen1",
                unit: "aspen-node.service",
                grant_id: Some("grant-01"),
                capability_token: Some(&token),
                capability_key: Some(&cap_key),
                min_log_index: Some(1),
                expected_kek_epoch: Some(1),
                now_ms: 5_000,
            })
            .is_ok()
        );

        // Stale replica index fails closed.
        assert!(
            sm.authorize_reveal(&RevealAuthorizationInput {
                id: &id,
                principal: "uid:1000",
                machine: "aspen1",
                unit: "aspen-node.service",
                grant_id: None,
                capability_token: None,
                capability_key: None,
                min_log_index: Some(5),
                expected_kek_epoch: Some(1),
                now_ms: 5_000,
            })
            .is_err()
        );

        // Stale KEK epoch fails closed.
        assert!(
            sm.authorize_reveal(&RevealAuthorizationInput {
                id: &id,
                principal: "uid:1000",
                machine: "aspen1",
                unit: "aspen-node.service",
                grant_id: None,
                capability_token: None,
                capability_key: None,
                min_log_index: Some(1),
                expected_kek_epoch: Some(2),
                now_ms: 5_000,
            })
            .is_err()
        );

        // Revoke grant -> reveal with that capability token fails closed AND emits zero spurious
        // `Allowed` audit events.
        sm.apply_committed(2, 1, VaultLogCommand::RevokePrincipal {
            principal: alloc::string::String::from("uid:1000"),
            grant_id: Some(alloc::string::String::from("grant-01")),
            actor: alloc::string::String::from("security"),
            reason: alloc::string::String::from("grant leaked"),
            now_ms: 6_000,
        })
        .expect("revoke grant");

        let audit_len_before_revoked_cap = sm.catalog().audit_len();
        assert!(
            sm.authorize_reveal(&RevealAuthorizationInput {
                id: &id,
                principal: "uid:1000",
                machine: "aspen1",
                unit: "aspen-node.service",
                grant_id: None,
                capability_token: Some(&token),
                capability_key: Some(&cap_key),
                min_log_index: Some(2),
                expected_kek_epoch: Some(1),
                now_ms: 7_000,
            })
            .is_err()
        );
        let all_events = sm.catalog().audit_log(crate::policy::MAX_AUDIT_EVENTS);
        let new_events = &all_events[audit_len_before_revoked_cap as usize..];
        assert_eq!(new_events.len(), 1);
        assert!(matches!(
            new_events[0].outcome,
            crate::journal::SecretAuditOutcome::Denied { ref reason } if reason == "capability_grant_revoked"
        ));
        assert!(!new_events.iter().any(|ev| ev.outcome == crate::journal::SecretAuditOutcome::Allowed));

        // Mutating a Denied audit outcome to Allowed inside a VaultSnapshot must fail restore()
        // with digest mismatch!
        let mut tampered_audit_snap = sm.snapshot();
        let mut encoded_snap = serde_json::to_value(&tampered_audit_snap).expect("snap json");
        let audit_arr = encoded_snap["state"]["catalog"]["audit"].as_array_mut().expect("audit array");
        let last_event = audit_arr.last_mut().expect("last audit event");
        assert_eq!(last_event["outcome"]["status"], "denied");
        last_event["outcome"] = serde_json::json!({ "status": "allowed" });
        tampered_audit_snap = serde_json::from_value(encoded_snap).expect("tampered snap");
        assert!(VaultStateMachine::restore(tampered_audit_snap).is_err());

        // Revoke principal -> all reveals for principal fail closed.
        sm.apply_committed(3, 1, VaultLogCommand::RevokePrincipal {
            principal: alloc::string::String::from("uid:1000"),
            grant_id: None,
            actor: alloc::string::String::from("security"),
            reason: alloc::string::String::from("host compromised"),
            now_ms: 8_000,
        })
        .expect("revoke principal");

        assert!(
            sm.authorize_reveal(&RevealAuthorizationInput {
                id: &id,
                principal: "uid:1000",
                machine: "aspen1",
                unit: "aspen-node.service",
                grant_id: None,
                capability_token: None,
                capability_key: None,
                min_log_index: Some(3),
                expected_kek_epoch: Some(1),
                now_ms: 9_000,
            })
            .is_err()
        );
    }

    #[test]
    fn threshold_custody_rejects_invalid_and_duplicate_custodians_and_flags_kek_rotation_after_break_glass() {
        // Reject threshold < 2, threshold > n, duplicate custodian.
        assert!(
            ThresholdCustodyPolicy::new(1, alloc::vec![
                alloc::string::String::from("a"),
                alloc::string::String::from("b"),
            ])
            .is_err()
        );
        assert!(
            ThresholdCustodyPolicy::new(3, alloc::vec![
                alloc::string::String::from("a"),
                alloc::string::String::from("b"),
            ])
            .is_err()
        );
        assert!(ThresholdCustodyPolicy::two_of_four(["alice", "bob", "alice", "dave"]).is_err());

        let policy = ThresholdCustodyPolicy::two_of_four(["alice", "bob", "carol", "dave"]).expect("policy");
        let kek = test_kek(0x77);
        let entropy = [0x99_u8; 32];
        let shares = crate::threshold::split_kek(kek.as_bytes(), 2, 4, &entropy).expect("split 2-of-4");

        // Fewer than threshold (< 2) fails closed.
        assert!(
            verify_and_build_break_glass_receipt(&policy, &[("alice", &shares[0])], "ops", "outage", 10_000).is_err()
        );

        // Duplicate custodian fails closed.
        assert!(
            verify_and_build_break_glass_receipt(
                &policy,
                &[("alice", &shares[0]), ("alice", &shares[1])],
                "ops",
                "outage",
                10_000,
            )
            .is_err()
        );

        // Duplicate share index fails closed.
        assert!(
            verify_and_build_break_glass_receipt(
                &policy,
                &[("alice", &shares[0]), ("bob", &shares[0])],
                "ops",
                "outage",
                10_000,
            )
            .is_err()
        );

        // Valid 2-of-4 break-glass succeeds and flags mandatory KEK rotation.
        let (recovered, receipt) = verify_and_build_break_glass_receipt(
            &policy,
            &[("alice", &shares[0]), ("carol", &shares[2])],
            "ops",
            "quorum loss disaster recovery",
            10_000,
        )
        .expect("break-glass recovery");
        assert_eq!(recovered.as_bytes(), kek.as_bytes());
        assert!(receipt.mandatory_kek_rotation_required);

        let mut sm = VaultStateMachine::new(policy).expect("state machine");
        sm.apply_committed(1, 1, VaultLogCommand::RecordBreakGlass { receipt }).expect("record break-glass");
        assert!(sm.mandatory_kek_rotation_required());

        // Rotating to the SAME recovered KEK commitment is rejected!
        let same_commit =
            crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(kek.as_bytes()));
        assert!(
            sm.apply_committed(2, 1, VaultLogCommand::RotateKek {
                new_kek_epoch: 2,
                new_kek_commitment_blake3: same_commit,
                actor: alloc::string::String::from("ops"),
                reason: alloc::string::String::from("re-use old kek"),
                now_ms: 11_000,
            },)
                .is_err()
        );
        assert!(sm.mandatory_kek_rotation_required());

        // Rotating to a FRESH KEK clears the mandatory rotation flag.
        let fresh_commit = crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(
            test_kek(0x88).as_bytes(),
        ));
        let outcome = sm
            .apply_committed(2, 1, VaultLogCommand::RotateKek {
                new_kek_epoch: 2,
                new_kek_commitment_blake3: fresh_commit,
                actor: alloc::string::String::from("ops"),
                reason: alloc::string::String::from("post-break-glass fresh KEK rotation"),
                now_ms: 12_000,
            })
            .expect("fresh kek rotation");
        assert!(matches!(outcome, VaultApplyOutcome::KekRotated {
            kek_epoch: 2,
            cleared_break_glass_flag: true,
            ..
        }));
        assert!(!sm.mandatory_kek_rotation_required());
        assert_eq!(sm.kek_epoch(), 2);
    }
}
