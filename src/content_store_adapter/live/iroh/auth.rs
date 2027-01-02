//! Pre-chunk Basalt/UCAN provider authorization gate for `/iroh-bytes/4`.
//!
//! Evaluates cryptographic UCAN token validity, issuer/holder binding, revocations,
//! and Basalt capability enforcement BEFORE reading or streaming a single Bao chunk.

// r[impl molten.content_store.durable_iroh_blobs_streaming]

use basalt::ucan::KeyResolver;

pub const BLOB_PROVIDER_CONTRACT: &str = "iroh-blobs-provider-get";
pub const BLOB_PROVIDER_ABILITY: &str = "blob/get";
pub const BLOB_PROVIDER_RESOURCE_PREFIX: &str = "molten://blob/";

const MAX_UCAN_PROOF_DEPTH: usize = 8;
const MAX_UCAN_PROOF_COUNT: usize = 16;
const MAX_UCAN_TOKEN_BYTES: usize = 65_536;

const DEFAULT_POLICY_JSON: &str = r#"{
  "backends": {},
  "contracts": {
    "iroh-blobs-provider-get": {
      "abilities": ["blob/get"],
      "description": "Read a canonical content-addressed blob over /iroh-bytes/4.",
      "id": "iroh-blobs-provider-get",
      "resource_prefixes": ["molten://blob/"]
    }
  },
  "schema_version": "ucan-nickel-contracts.policy.v1"
}"#;

/// Default Basalt policy JSON governing `/iroh-bytes/4` blob retrieval.
#[must_use]
pub const fn default_blob_policy_json() -> &'static str {
    DEFAULT_POLICY_JSON
}

/// Admitted UCAN grant bound to one remote `iroh::EndpointId`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerBlobGrant {
    pub endpoint_id: iroh::EndpointId,
    pub holder_did: String,
    pub holder_key: [u8; 32],
    pub compact_token: String,
    pub proof_tokens: Vec<String>,
}

/// Initialization input for [`BasaltBlobGate`].
#[derive(Debug, Clone)]
pub struct BasaltBlobPolicyInput {
    pub policy_json: String,
    pub trusted_issuer_did: String,
    pub trusted_issuer_key: [u8; 32],
    pub verification_time_secs: u64,
    pub grants: Vec<PeerBlobGrant>,
    pub revoked_proof_refs: Vec<Vec<u8>>,
    pub allowed_blob_refs: Option<std::collections::BTreeSet<String>>,
}

/// Cryptographic Basalt + UCAN authorization state evaluated before any chunk read/write.
#[derive(Debug, Clone)]
pub struct BasaltBlobGate {
    policy: basalt::Policy,
    trusted_issuer_did: String,
    trusted_issuer_key: [u8; 32],
    verification_time_secs: u64,
    grants: std::collections::BTreeMap<iroh::EndpointId, PeerBlobGrant>,
    revoked_proof_refs: Vec<Vec<u8>>,
    allowed_blob_refs: Option<std::collections::BTreeSet<String>>,
}

impl BasaltBlobGate {
    /// Validate policy JSON, issuer key, and holder keys fail-closed.
    pub fn new(input: BasaltBlobPolicyInput) -> crate::failures::Result<Self> {
        let policy = basalt::parse_policy_json(&input.policy_json).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("invalid Basalt blob provider policy JSON: {error}"))
        })?;
        let issuer = basalt::ucan::Ed25519PublicKey::from_bytes(input.trusted_issuer_key)
            .issuer()
            .map_err(|_| crate::failures::Failure::invalid_harness("invalid Basalt trusted issuer Ed25519 key"))?;
        if issuer.as_str() != input.trusted_issuer_did {
            return Err(crate::failures::Failure::invalid_harness(
                "Basalt trusted issuer DID does not match issuer Ed25519 key",
            ));
        }
        let mut grants = std::collections::BTreeMap::new();
        for grant in input.grants {
            let holder = basalt::ucan::Ed25519PublicKey::from_bytes(grant.holder_key)
                .issuer()
                .map_err(|_| crate::failures::Failure::invalid_harness("invalid Basalt holder Ed25519 key"))?;
            if holder.as_str() != grant.holder_did {
                return Err(crate::failures::Failure::invalid_harness(
                    "Basalt holder DID does not match holder Ed25519 key",
                ));
            }
            if grants.insert(grant.endpoint_id, grant).is_some() {
                return Err(crate::failures::Failure::invalid_harness(
                    "duplicate endpoint_id in Basalt blob gate grants",
                ));
            }
        }
        debug_assert_eq!(issuer.as_str(), input.trusted_issuer_did);
        debug_assert!(!input.trusted_issuer_did.is_empty());
        Ok(Self {
            policy,
            trusted_issuer_did: input.trusted_issuer_did,
            trusted_issuer_key: input.trusted_issuer_key,
            verification_time_secs: input.verification_time_secs,
            grants,
            revoked_proof_refs: input.revoked_proof_refs,
            allowed_blob_refs: input.allowed_blob_refs,
        })
    }

    /// Revoke a peer's admitted grant dynamically so subsequent fetches abort with permission
    /// error.
    pub fn revoke_peer(&mut self, endpoint_id: &iroh::EndpointId) -> bool {
        self.grants.remove(endpoint_id).is_some()
    }

    /// Update verification timestamp for time-bound UCAN expiration checks.
    pub fn set_verification_time_secs(&mut self, now_secs: u64) {
        self.verification_time_secs = now_secs;
    }

    /// Authorize one `/iroh-bytes/4` read request for `(endpoint_id, blob_ref)` BEFORE touching
    /// storage.
    pub fn authorize_read(
        &self,
        endpoint_id: iroh::EndpointId,
        blob_ref: &str,
    ) -> std::result::Result<(), iroh_blobs::provider::events::AbortReason> {
        let Some(grant) = self.grants.get(&endpoint_id) else {
            return Err(iroh_blobs::provider::events::AbortReason::Permission);
        };
        if let Some(allowed) = &self.allowed_blob_refs
            && !allowed.contains(blob_ref)
        {
            return Err(iroh_blobs::provider::events::AbortReason::Permission);
        }
        if crate::blocks::validate_blob_ref(blob_ref).is_err() {
            return Err(iroh_blobs::provider::events::AbortReason::Permission);
        }
        let resource = format!("{BLOB_PROVIDER_RESOURCE_PREFIX}{blob_ref}");
        let verified_cap = self.verify_ucan_grant(grant, &resource)?;
        debug_assert!(resource.starts_with(BLOB_PROVIDER_RESOURCE_PREFIX));
        debug_assert_eq!(verified_cap.ability, BLOB_PROVIDER_ABILITY);
        let enforcement = basalt::EnforcementRequest::new(BLOB_PROVIDER_CONTRACT, &resource, BLOB_PROVIDER_ABILITY)
            .with_capabilities(vec![basalt::CapabilityGrant::new(
                verified_cap.resource,
                verified_cap.ability,
            )]);
        match basalt::enforce(&self.policy, &enforcement) {
            Ok(outcome) => {
                if outcome.is_allowed() {
                    Ok(())
                } else {
                    Err(iroh_blobs::provider::events::AbortReason::Permission)
                }
            }
            Err(_) => Err(iroh_blobs::provider::events::AbortReason::Permission),
        }
    }

    fn verify_ucan_grant(
        &self,
        grant: &PeerBlobGrant,
        resource: &str,
    ) -> std::result::Result<basalt::ucan::CapabilityDocument, iroh_blobs::provider::events::AbortReason> {
        let mut proof_tokens = Vec::with_capacity(grant.proof_tokens.len());
        for raw_proof in &grant.proof_tokens {
            let parsed = basalt::ucan::CompactToken::new(raw_proof)
                .map_err(|_| iroh_blobs::provider::events::AbortReason::Permission)?;
            proof_tokens.push(parsed);
        }
        let proofs = basalt::ucan::ProofCollection::from_tokens(proof_tokens);
        let revocations = basalt::ucan::RevocationList::from_references(
            self.revoked_proof_refs
                .iter()
                .map(|bytes| basalt::ucan::ProofReference::new(bytes.clone()))
                .collect(),
        );
        let resolver = GrantKeyResolver {
            issuer_did: &self.trusted_issuer_did,
            issuer_key: self.trusted_issuer_key,
            holder_did: &grant.holder_did,
            holder_key: grant.holder_key,
        };
        let time = basalt::ucan::VerificationTime::from_unix_seconds(self.verification_time_secs);
        let limits =
            basalt::ucan::VerificationLimits::new(MAX_UCAN_PROOF_DEPTH, MAX_UCAN_PROOF_COUNT, MAX_UCAN_TOKEN_BYTES);
        let token = basalt::ucan::verify_compact_token_str_with_resolvers_and_revocations(
            &grant.compact_token,
            time,
            &resolver,
            &proofs,
            &revocations,
            limits,
        )
        .map_err(|_| iroh_blobs::provider::events::AbortReason::Permission)?;
        if token.issuer().as_str() != self.trusted_issuer_did || token.audience().as_str() != grant.holder_did {
            return Err(iroh_blobs::provider::events::AbortReason::Permission);
        }
        debug_assert_eq!(token.issuer().as_str(), self.trusted_issuer_did);
        debug_assert_eq!(token.audience().as_str(), grant.holder_did);
        match token.authorize_with_policies(resource, BLOB_PROVIDER_ABILITY, &basalt::ucan::token::DenyUnknownCaveats) {
            basalt::ucan::AuthorizationDecision::Allowed { matched_capability } => Ok(matched_capability),
            basalt::ucan::AuthorizationDecision::Denied { .. } => {
                Err(iroh_blobs::provider::events::AbortReason::Permission)
            }
        }
    }
}

struct GrantKeyResolver<'a> {
    issuer_did: &'a str,
    issuer_key: [u8; 32],
    holder_did: &'a str,
    holder_key: [u8; 32],
}

impl KeyResolver for GrantKeyResolver<'_> {
    fn resolve_key(
        &self,
        issuer: &basalt::ucan::IssuerDid,
    ) -> std::result::Result<basalt::ucan::Ed25519PublicKey, basalt::ucan::KeyResolverError> {
        if issuer.as_str() == self.issuer_did {
            return Ok(basalt::ucan::Ed25519PublicKey::from_bytes(self.issuer_key));
        }
        if issuer.as_str() == self.holder_did {
            return Ok(basalt::ucan::Ed25519PublicKey::from_bytes(self.holder_key));
        }
        Err(basalt::ucan::KeyResolverError::MissingKey {
            issuer: issuer.as_str().to_owned(),
        })
    }
}

/// Provider access gate mounted on Aspen's `/iroh-bytes/4` protocol handler.
#[derive(Debug, Clone)]
#[octet::sealed_enum]
pub enum ProviderAccessGate {
    /// Strict per-peer Basalt/UCAN cryptographic authorization gate.
    BasaltUcan(std::sync::Arc<std::sync::RwLock<BasaltBlobGate>>),
    /// Scoped publication gate admitting reads strictly for announced manifest hashes.
    ScopedManifestHashes(std::sync::Arc<std::collections::BTreeSet<iroh_blobs::Hash>>),
}

impl ProviderAccessGate {
    /// Construct a Basalt/UCAN authorization gate.
    #[must_use]
    pub fn basalt_ucan(gate: BasaltBlobGate) -> Self {
        Self::BasaltUcan(std::sync::Arc::new(std::sync::RwLock::new(gate)))
    }

    /// Construct a scoped hash gate for legacy manifest publications.
    #[must_use]
    pub fn scoped_hashes(hashes: std::collections::BTreeSet<iroh_blobs::Hash>) -> Self {
        Self::ScopedManifestHashes(std::sync::Arc::new(hashes))
    }

    /// Check whether `remote_id` is authorized to stream `hash` over `/iroh-bytes/4`.
    pub fn authorize_read(
        &self,
        remote_id: iroh::EndpointId,
        hash: iroh_blobs::Hash,
    ) -> std::result::Result<(), iroh_blobs::provider::events::AbortReason> {
        match self {
            Self::BasaltUcan(lock) => {
                let Ok(guard) = lock.read() else {
                    return Err(iroh_blobs::provider::events::AbortReason::Permission);
                };
                let blob_ref = crate::blocks::ref_from_iroh_hash(hash);
                guard.authorize_read(remote_id, &blob_ref)
            }
            Self::ScopedManifestHashes(hashes) => {
                if hashes.contains(&hash) {
                    Ok(())
                } else {
                    Err(iroh_blobs::provider::events::AbortReason::Permission)
                }
            }
        }
    }
}
