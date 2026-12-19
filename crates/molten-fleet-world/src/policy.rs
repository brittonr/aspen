//! Deterministic fleet policy admission evaluator with structured denial diagnostics.
//!
//! Enforces:
//! - Maximum 6 simultaneous open claims per holder (Kiln operational invariant).
//! - Odd Raft voter quorum >= 3.
//! - Direct RFC1918-only LAN peers (explicitly rejecting Tailscale CGNAT `100.64.0.0/10`) with
//!   valid 64-hex Ed25519 Kiln & Mantle EndpointIds.
//! - Fail-closed Vault scope and registered-peer enforcement with zero plaintext catalog roots.

use core::net::Ipv4Addr;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use serde::Deserialize;
use serde::Serialize;

use crate::digest::DigestRef;
use crate::digest::EndpointIdHex;
use crate::digest::domain_hasher;
use crate::digest::finish_digest;
use crate::digest::hash_str;
use crate::digest::is_rfc1918_lan_host;
use crate::digest::is_tailscale_cgnat;
use crate::error::FleetWorldError;
use crate::namespace::FleetClaimRecord;
use crate::namespace::unit_scopes_overlap;
use crate::namespace::validate_host_name;
use crate::world::FleetWorldState;

/// Default Kiln operational cap on simultaneous active claims per holder.
pub const DEFAULT_MAX_OPEN_CLAIMS_PER_HOLDER: usize = 6;
/// Minimum odd voter quorum required for fault-tolerant consensus.
pub const DEFAULT_MIN_VOTER_QUORUM: usize = 3;
/// Domain separation tag for canonical fleet policy digests.
pub const FLEET_POLICY_DOMAIN: &str = "onixresearch.molten.fleet-world.policy.v1";

/// Deterministic fleet admission policy configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetPolicyConfig {
    pub max_open_claims_per_holder: usize,
    pub min_voter_quorum: usize,
    pub require_odd_voter_count: bool,
    pub require_rfc1918_lan_only: bool,
    pub require_vault_catalog_root: bool,
    pub allowed_vault_scopes: BTreeSet<String>,
}

impl Default for FleetPolicyConfig {
    fn default() -> Self {
        Self {
            max_open_claims_per_holder: DEFAULT_MAX_OPEN_CLAIMS_PER_HOLDER,
            min_voter_quorum: DEFAULT_MIN_VOTER_QUORUM,
            require_odd_voter_count: true,
            require_rfc1918_lan_only: true,
            require_vault_catalog_root: false,
            allowed_vault_scopes: BTreeSet::new(),
        }
    }
}

impl FleetPolicyConfig {
    /// Create a standard fleet policy with explicit allowed Vault scopes.
    pub fn with_vault_scopes(scopes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            allowed_vault_scopes: scopes.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Compute the deterministic canonical BLAKE3 digest of this policy configuration.
    pub fn policy_digest(&self) -> Result<DigestRef, FleetWorldError> {
        let mut hasher = domain_hasher(FLEET_POLICY_DOMAIN)?;
        hasher.update_tagged_u64_le(b"max-open-claims", self.max_open_claims_per_holder as u64);
        hasher.update_tagged_u64_le(b"min-voter-quorum", self.min_voter_quorum as u64);
        hasher.update_tagged_u64_le(b"require-odd-voters", u64::from(self.require_odd_voter_count));
        hasher.update_tagged_u64_le(b"require-rfc1918", u64::from(self.require_rfc1918_lan_only));
        hasher.update_tagged_u64_le(b"require-vault-catalog-root", u64::from(self.require_vault_catalog_root));
        hasher.update_tagged_u64_le(b"vault-scope-count", self.allowed_vault_scopes.len() as u64);
        for scope in &self.allowed_vault_scopes {
            hash_str(&mut hasher, b"vault-scope", scope)?;
        }
        Ok(finish_digest(hasher))
    }
}

/// Specific policy invariant violated by an admission denial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PolicyRule {
    InvalidPolicyConfig,
    MaxOpenClaimsPerHolder,
    ClaimInvalidOrExpired,
    ClaimFencingTokenStale,
    ClaimUnitScopeOverlap,
    VoterQuorumMinimum,
    VoterQuorumOddCount,
    TailscaleCgnatForbidden,
    Rfc1918LanOnly,
    InvalidPeerEndpointId,
    VaultScopeDenied,
    VaultMachineUnregistered,
    VaultCatalogRootMissing,
}

/// Structured, deterministic denial diagnostic emitted by the fleet admission evaluator.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyDenial {
    pub rule: PolicyRule,
    pub code: String,
    pub subject: String,
    pub detail: String,
}

impl PolicyDenial {
    pub fn new(
        rule: PolicyRule,
        code: impl Into<String>,
        subject: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            rule,
            code: code.into(),
            subject: subject.into(),
            detail: detail.into(),
        }
    }
}

/// Deterministic admission decision report with all structured denials sorted canonically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyAdmissionReport {
    pub admitted: bool,
    pub evaluated_epoch: u64,
    pub policy_digest: DigestRef,
    pub denials: Vec<PolicyDenial>,
}

impl PolicyAdmissionReport {
    fn from_denials(
        evaluated_epoch: u64,
        policy: &FleetPolicyConfig,
        mut denials: Vec<PolicyDenial>,
    ) -> Result<Self, FleetWorldError> {
        denials.sort();
        denials.dedup();
        Ok(Self {
            admitted: denials.is_empty(),
            evaluated_epoch,
            policy_digest: policy.policy_digest()?,
            denials,
        })
    }
}

/// Validate policy configuration itself fail-closed (for example, `min_voter_quorum >= 3` and odd).
fn check_policy_config(policy: &FleetPolicyConfig, denials: &mut Vec<PolicyDenial>) {
    if policy.max_open_claims_per_holder == 0 {
        denials.push(PolicyDenial::new(
            PolicyRule::InvalidPolicyConfig,
            "policy-zero-claim-cap",
            "policy.max_open_claims_per_holder",
            "max_open_claims_per_holder must be >= 1",
        ));
    }
    if policy.min_voter_quorum < DEFAULT_MIN_VOTER_QUORUM {
        denials.push(PolicyDenial::new(
            PolicyRule::InvalidPolicyConfig,
            "policy-quorum-below-three",
            "policy.min_voter_quorum",
            format!("min_voter_quorum ({}) must be >= {DEFAULT_MIN_VOTER_QUORUM}", policy.min_voter_quorum),
        ));
    }
    if policy.require_odd_voter_count && policy.min_voter_quorum.is_multiple_of(2) {
        denials.push(PolicyDenial::new(
            PolicyRule::InvalidPolicyConfig,
            "policy-quorum-not-odd",
            "policy.min_voter_quorum",
            format!("min_voter_quorum ({}) must be odd", policy.min_voter_quorum),
        ));
    }
}

/// Evaluate whether a candidate claim may be admitted at `current_epoch` under `policy`.
///
/// Enforces max 6 active claims per holder, valid lease expiry, strictly monotonic fencing token,
/// and disjoint unit scopes across distinct holders.
pub fn evaluate_claim_admission(
    state: &FleetWorldState,
    candidate: &FleetClaimRecord,
    current_epoch: u64,
    policy: &FleetPolicyConfig,
) -> Result<PolicyAdmissionReport, FleetWorldError> {
    let mut denials = Vec::new();
    check_policy_config(policy, &mut denials);

    if let Err(err) = candidate.validate(&candidate.claim_id) {
        denials.push(PolicyDenial::new(
            PolicyRule::ClaimInvalidOrExpired,
            "claim-invalid-fields",
            &candidate.claim_id,
            err.to_string(),
        ));
    }
    if !candidate.is_active_at(current_epoch) {
        denials.push(PolicyDenial::new(
            PolicyRule::ClaimInvalidOrExpired,
            "claim-already-expired",
            &candidate.claim_id,
            format!("lease_expiry_epoch ({}) <= current_epoch ({current_epoch})", candidate.lease_expiry_epoch),
        ));
    }

    if let Some(existing) = state.claim(&candidate.claim_id) {
        if candidate.fencing_token <= existing.fencing_token {
            denials.push(PolicyDenial::new(
                PolicyRule::ClaimFencingTokenStale,
                "claim-stale-fencing-token",
                &candidate.claim_id,
                format!("fencing_token {} must exceed existing {}", candidate.fencing_token, existing.fencing_token),
            ));
        }
        if existing.is_active_at(current_epoch) && existing.holder != candidate.holder {
            denials.push(PolicyDenial::new(
                PolicyRule::ClaimUnitScopeOverlap,
                "claim-active-holder-conflict",
                &candidate.claim_id,
                format!("claim is actively held by `{}`, cannot be taken by `{}`", existing.holder, candidate.holder),
            ));
        }
    }

    let mut active_for_holder = 0_usize;
    for active in state.active_claims(current_epoch) {
        if active.claim_id == candidate.claim_id {
            continue;
        }
        if active.holder == candidate.holder {
            active_for_holder = active_for_holder.saturating_add(1);
        } else {
            for existing_scope in &active.unit_scopes {
                for candidate_scope in &candidate.unit_scopes {
                    if unit_scopes_overlap(existing_scope, candidate_scope) {
                        denials.push(PolicyDenial::new(
                            PolicyRule::ClaimUnitScopeOverlap,
                            "claim-unit-scope-overlap",
                            &candidate.claim_id,
                            format!(
                                "unit scope `{candidate_scope}` overlaps active `{existing_scope}` in claim `{}` held by `{}`",
                                active.claim_id, active.holder
                            ),
                        ));
                    }
                }
            }
        }
    }

    if active_for_holder >= policy.max_open_claims_per_holder {
        denials.push(PolicyDenial::new(
            PolicyRule::MaxOpenClaimsPerHolder,
            "claim-holder-cap-exceeded",
            &candidate.holder,
            format!(
                "holder `{}` already holds {active_for_holder} active claims (max={})",
                candidate.holder, policy.max_open_claims_per_holder
            ),
        ));
    }

    PolicyAdmissionReport::from_denials(current_epoch, policy, denials)
}

/// Evaluate a candidate direct-LAN peer registration (`host`, `lan_ipv4`, `kiln_endpoint_id`,
/// `mantle_endpoint_id`) against RFC1918-only LAN and Ed25519 key admission policy.
pub fn evaluate_peer_admission(
    host: &str,
    lan_ipv4: &str,
    kiln_endpoint_id: &str,
    mantle_endpoint_id: &str,
    evaluated_epoch: u64,
    policy: &FleetPolicyConfig,
) -> Result<PolicyAdmissionReport, FleetWorldError> {
    let mut denials = Vec::new();
    check_policy_config(policy, &mut denials);

    if let Err(err) = validate_host_name(host) {
        denials.push(PolicyDenial::new(
            PolicyRule::InvalidPeerEndpointId,
            "peer-invalid-host-name",
            host,
            err.to_string(),
        ));
    }

    match lan_ipv4.parse::<Ipv4Addr>() {
        Ok(addr) => {
            if is_tailscale_cgnat(addr) {
                denials.push(PolicyDenial::new(
                    PolicyRule::TailscaleCgnatForbidden,
                    "peer-tailscale-cgnat-forbidden",
                    host,
                    format!("LAN IP `{addr}` is inside Tailscale CGNAT 100.64.0.0/10"),
                ));
            } else if policy.require_rfc1918_lan_only && !is_rfc1918_lan_host(addr) {
                denials.push(PolicyDenial::new(
                    PolicyRule::Rfc1918LanOnly,
                    "peer-non-rfc1918-ipv4",
                    host,
                    format!("LAN IP `{addr}` is not an RFC1918 private host address"),
                ));
            }
        }
        Err(_) => {
            denials.push(PolicyDenial::new(
                PolicyRule::Rfc1918LanOnly,
                "peer-malformed-ipv4",
                host,
                format!("LAN IP `{lan_ipv4}` is not a valid IPv4 address"),
            ));
        }
    }

    if let Err(err) = EndpointIdHex::parse("kiln_endpoint_id", kiln_endpoint_id) {
        denials.push(PolicyDenial::new(
            PolicyRule::InvalidPeerEndpointId,
            "peer-invalid-kiln-endpoint-id",
            host,
            err.to_string(),
        ));
    }
    if let Err(err) = EndpointIdHex::parse("mantle_endpoint_id", mantle_endpoint_id) {
        denials.push(PolicyDenial::new(
            PolicyRule::InvalidPeerEndpointId,
            "peer-invalid-mantle-endpoint-id",
            host,
            err.to_string(),
        ));
    }

    PolicyAdmissionReport::from_denials(evaluated_epoch, policy, denials)
}

/// Evaluate fleet Raft voter quorum (`voter_count >= 3` and odd).
pub fn evaluate_voter_quorum(
    state: &FleetWorldState,
    policy: &FleetPolicyConfig,
) -> Result<PolicyAdmissionReport, FleetWorldError> {
    let mut denials = Vec::new();
    check_policy_config(policy, &mut denials);
    check_voter_quorum(state, policy, &mut denials);
    PolicyAdmissionReport::from_denials(state.head().epoch, policy, denials)
}

/// Evaluate whether `machine_host` may access `requested_scope` in the replicated Aspen Vault.
pub fn evaluate_vault_scope_admission(
    state: &FleetWorldState,
    machine_host: &str,
    requested_scope: &str,
    policy: &FleetPolicyConfig,
) -> Result<PolicyAdmissionReport, FleetWorldError> {
    let mut denials = Vec::new();
    check_policy_config(policy, &mut denials);

    if state.peer(machine_host).is_none() {
        denials.push(PolicyDenial::new(
            PolicyRule::VaultMachineUnregistered,
            "vault-machine-unregistered",
            machine_host,
            format!("machine `{machine_host}` is not a registered fleet peer"),
        ));
    }
    if state.vault_catalog_root().is_none() {
        denials.push(PolicyDenial::new(
            PolicyRule::VaultCatalogRootMissing,
            "vault-catalog-root-missing",
            "fleet/vault/catalog-root",
            "replicated encrypted Vault catalog root is not published in world state",
        ));
    }
    if policy.allowed_vault_scopes.is_empty() {
        denials.push(PolicyDenial::new(
            PolicyRule::VaultScopeDenied,
            "vault-scope-allowlist-empty",
            requested_scope,
            "policy allowed_vault_scopes is empty (fail-closed)",
        ));
    } else if !policy.allowed_vault_scopes.contains(requested_scope) {
        denials.push(PolicyDenial::new(
            PolicyRule::VaultScopeDenied,
            "vault-scope-not-allowed",
            requested_scope,
            format!("scope `{requested_scope}` is not permitted by fleet vault policy"),
        ));
    }

    PolicyAdmissionReport::from_denials(state.head().epoch, policy, denials)
}

/// Run a full deterministic admission audit across the entire [`FleetWorldState`] at
/// `current_epoch`.
pub fn evaluate_world_policy(
    state: &FleetWorldState,
    current_epoch: u64,
    policy: &FleetPolicyConfig,
) -> Result<PolicyAdmissionReport, FleetWorldError> {
    let mut denials = Vec::new();
    check_policy_config(policy, &mut denials);
    check_voter_quorum(state, policy, &mut denials);

    for (host, peer) in state.peers() {
        match peer.lan_ipv4.as_addr() {
            Ok(addr) => {
                if is_tailscale_cgnat(addr) {
                    denials.push(PolicyDenial::new(
                        PolicyRule::TailscaleCgnatForbidden,
                        "peer-tailscale-cgnat-forbidden",
                        &host,
                        format!("peer `{host}` uses Tailscale CGNAT `{addr}`"),
                    ));
                } else if policy.require_rfc1918_lan_only && !is_rfc1918_lan_host(addr) {
                    denials.push(PolicyDenial::new(
                        PolicyRule::Rfc1918LanOnly,
                        "peer-non-rfc1918-ipv4",
                        &host,
                        format!("peer `{host}` uses non-RFC1918 address `{addr}`"),
                    ));
                }
            }
            Err(_) => {
                denials.push(PolicyDenial::new(
                    PolicyRule::Rfc1918LanOnly,
                    "peer-malformed-ipv4",
                    &host,
                    format!("peer `{host}` has invalid LAN IP `{}`", peer.lan_ipv4),
                ));
            }
        }
        if let Err(err) = peer.kiln_endpoint_id.to_verifying_key() {
            denials.push(PolicyDenial::new(
                PolicyRule::InvalidPeerEndpointId,
                "peer-invalid-kiln-endpoint-id",
                &host,
                err.to_string(),
            ));
        }
        if let Err(err) = peer.mantle_endpoint_id.to_verifying_key() {
            denials.push(PolicyDenial::new(
                PolicyRule::InvalidPeerEndpointId,
                "peer-invalid-mantle-endpoint-id",
                &host,
                err.to_string(),
            ));
        }
    }

    // Check active per-holder claim caps and cross-holder hierarchical unit-scope exclusivity.
    let mut per_holder_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut seen_active_scopes: Vec<(&str, &str, &str)> = Vec::new();
    for claim in state.active_claims(current_epoch) {
        let count = per_holder_counts.entry(claim.holder.as_str()).or_insert(0);
        *count = count.saturating_add(1);
        for scope in &claim.unit_scopes {
            for (other_scope, other_holder, other_claim) in &seen_active_scopes {
                if *other_holder != claim.holder.as_str() && unit_scopes_overlap(scope, other_scope) {
                    denials.push(PolicyDenial::new(
                        PolicyRule::ClaimUnitScopeOverlap,
                        "claim-unit-scope-overlap",
                        &claim.claim_id,
                        format!(
                            "unit scope `{scope}` overlaps active `{other_scope}` in claim `{other_claim}` held by `{other_holder}`"
                        ),
                    ));
                }
            }
            seen_active_scopes.push((scope.as_str(), claim.holder.as_str(), claim.claim_id.as_str()));
        }
    }
    for (holder, count) in per_holder_counts {
        if count > policy.max_open_claims_per_holder {
            denials.push(PolicyDenial::new(
                PolicyRule::MaxOpenClaimsPerHolder,
                "claim-holder-cap-exceeded",
                holder,
                format!("holder `{holder}` holds {count} active claims (max={})", policy.max_open_claims_per_holder),
            ));
        }
    }

    if policy.require_vault_catalog_root && state.vault_catalog_root().is_none() {
        denials.push(PolicyDenial::new(
            PolicyRule::VaultCatalogRootMissing,
            "vault-catalog-root-missing",
            "fleet/vault/catalog-root",
            "policy requires published encrypted Vault catalog root",
        ));
    }

    PolicyAdmissionReport::from_denials(current_epoch, policy, denials)
}

fn check_voter_quorum(state: &FleetWorldState, policy: &FleetPolicyConfig, denials: &mut Vec<PolicyDenial>) {
    let voter_count = state.peers().values().filter(|peer| peer.raft_voter).count();
    if voter_count < policy.min_voter_quorum {
        denials.push(PolicyDenial::new(
            PolicyRule::VoterQuorumMinimum,
            "voter-quorum-below-minimum",
            "fleet/peers",
            format!("active Raft voter count ({voter_count}) is below minimum quorum ({})", policy.min_voter_quorum),
        ));
    }
    if policy.require_odd_voter_count && voter_count.is_multiple_of(2) {
        denials.push(PolicyDenial::new(
            PolicyRule::VoterQuorumOddCount,
            "voter-quorum-even-count",
            "fleet/peers",
            format!("active Raft voter count ({voter_count}) must be odd to prevent split-brain ties"),
        ));
    }
}
