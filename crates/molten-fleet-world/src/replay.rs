//! Deterministic incident replay engine verifying every contiguous epoch hash chain,
//! event commitment, strict Ed25519 witness quorum, proof-gated promotion/bless transition,
//! and Prolly-Tree Merkle root.

use core::fmt;

use ed25519_dalek::SigningKey;
use serde::Deserialize;
use serde::Serialize;

use crate::delta::WitnessQuorumPolicy;
use crate::delta::verify_witness_quorum;
use crate::digest::DigestRef;
use crate::digest::WitnessSignature;
use crate::digest::domain_hasher;
use crate::digest::finish_digest;
use crate::digest::hash_bytes;
use crate::digest::hash_str;
use crate::error::FleetWorldError;
use crate::namespace::CasRootRecord;
use crate::namespace::FleetClaimRecord;
use crate::namespace::FleetPeerRecord;
use crate::namespace::VaultCatalogRootRecord;
use crate::policy::FleetPolicyConfig;
use crate::policy::PolicyDenial;
use crate::policy::evaluate_claim_admission;
use crate::promotion::FleetBlessProofBundle;
use crate::promotion::FleetPromotionProofBundle;
use crate::promotion::bless_host_generation;
use crate::promotion::promote_host_desired_gen;
use crate::world::FleetWorldState;

/// Domain separation tag for canonical witnessed fleet event digests.
pub const FLEET_EVENT_DIGEST_DOMAIN: &str = "onixresearch.molten.fleet-world.event.v1";
/// Domain separation tag for Ed25519 witness signatures over witnessed fleet events.
pub const FLEET_EVENT_SIG_DOMAIN: &str = "onixresearch.molten.fleet-world.event-sig.v1";

/// Deterministic fleet state transition payload recorded in a [`WitnessedFleetEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FleetEventPayload {
    RegisterPeer(FleetPeerRecord),
    RemovePeer {
        host: String,
    },
    PromoteDesiredGen {
        request_host: String,
        proof: FleetPromotionProofBundle,
    },
    BlessHostGen {
        proof: FleetBlessProofBundle,
    },
    AcquireClaim(FleetClaimRecord),
    ReleaseClaim {
        claim_id: String,
        fencing_token: u64,
    },
    UpdateVaultCatalogRoot(VaultCatalogRootRecord),
    UpdateCasRoot(CasRootRecord),
}

/// Content-addressed, hash-chained, Ed25519-witnessed fleet state transition event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessedFleetEvent {
    pub epoch: u64,
    pub prev_world_head: DigestRef,
    pub expected_world_head: DigestRef,
    pub expected_prolly_root: String,
    pub payload: FleetEventPayload,
    pub event_digest: DigestRef,
    pub witness_signatures: Vec<WitnessSignature>,
}

impl WitnessedFleetEvent {
    /// Compute the deterministic canonical BLAKE3 commitment over every field of this event.
    pub fn compute_event_digest(&self) -> Result<DigestRef, FleetWorldError> {
        let payload_bytes =
            serde_json::to_vec(&self.payload).map_err(|err| FleetWorldError::CodecError(err.to_string()))?;
        let mut hasher = domain_hasher(FLEET_EVENT_DIGEST_DOMAIN)?;
        hasher.update_tagged_u64_le(b"epoch", self.epoch);
        hash_str(&mut hasher, b"prev-world-head", self.prev_world_head.as_str())?;
        hash_str(&mut hasher, b"expected-world-head", self.expected_world_head.as_str())?;
        hash_str(&mut hasher, b"expected-prolly-root", &self.expected_prolly_root)?;
        hash_bytes(&mut hasher, b"payload-json", &payload_bytes)?;
        Ok(finish_digest(hasher))
    }

    /// Attach a strict Ed25519 witness signature over `self.event_digest`.
    pub fn sign_witness(
        &mut self,
        signer_id: impl Into<String>,
        signing_key: &SigningKey,
    ) -> Result<(), FleetWorldError> {
        let sig = WitnessSignature::sign(FLEET_EVENT_SIG_DOMAIN, signer_id, signing_key, &self.event_digest)?;
        self.witness_signatures.push(sig);
        Ok(())
    }
}

/// Structured error returned by [`replay_fleet_history`] on any broken hash chain,
/// non-contiguous epoch jump, tampered event, failed witness quorum, policy violation,
/// or diverged Merkle root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    InvalidGenesis(FleetWorldError),
    NonMonotonicEpoch {
        step_index: usize,
        current_epoch: u64,
        event_epoch: u64,
    },
    NonContiguousEpoch {
        step_index: usize,
        expected_epoch: u64,
        event_epoch: u64,
    },
    PrevWorldHeadMismatch {
        step_index: usize,
        epoch: u64,
        expected: DigestRef,
        observed: DigestRef,
    },
    EventDigestTampered {
        step_index: usize,
        epoch: u64,
        expected: DigestRef,
        observed: DigestRef,
    },
    WitnessVerificationFailed {
        step_index: usize,
        epoch: u64,
        detail: String,
    },
    PolicyDenied {
        step_index: usize,
        epoch: u64,
        denials: Vec<PolicyDenial>,
    },
    TransitionRejected {
        step_index: usize,
        epoch: u64,
        error: FleetWorldError,
    },
    ProllyRootDivergence {
        step_index: usize,
        epoch: u64,
        expected: String,
        replayed: String,
    },
    WorldHeadDivergence {
        step_index: usize,
        epoch: u64,
        expected: DigestRef,
        replayed: DigestRef,
    },
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGenesis(err) => write!(f, "invalid replay genesis state: {err}"),
            Self::NonMonotonicEpoch {
                step_index,
                current_epoch,
                event_epoch,
            } => write!(
                f,
                "replay step {step_index}: non-monotonic epoch (event={event_epoch} <= current={current_epoch})"
            ),
            Self::NonContiguousEpoch {
                step_index,
                expected_epoch,
                event_epoch,
            } => write!(
                f,
                "replay step {step_index}: non-contiguous epoch (event={event_epoch} != expected={expected_epoch})"
            ),
            Self::PrevWorldHeadMismatch {
                step_index,
                epoch,
                expected,
                observed,
            } => write!(
                f,
                "replay step {step_index} (epoch {epoch}): prev_world_head mismatch (expected `{expected}`, observed `{observed}`)"
            ),
            Self::EventDigestTampered {
                step_index,
                epoch,
                expected,
                observed,
            } => write!(
                f,
                "replay step {step_index} (epoch {epoch}): event digest tampered (expected `{expected}`, observed `{observed}`)"
            ),
            Self::WitnessVerificationFailed {
                step_index,
                epoch,
                detail,
            } => write!(f, "replay step {step_index} (epoch {epoch}): witness verification failed: {detail}"),
            Self::PolicyDenied {
                step_index,
                epoch,
                denials,
            } => write!(
                f,
                "replay step {step_index} (epoch {epoch}): admission policy denied transition ({} denials)",
                denials.len()
            ),
            Self::TransitionRejected {
                step_index,
                epoch,
                error,
            } => write!(f, "replay step {step_index} (epoch {epoch}): transition rejected: {error}"),
            Self::ProllyRootDivergence {
                step_index,
                epoch,
                expected,
                replayed,
            } => write!(
                f,
                "replay step {step_index} (epoch {epoch}): Prolly root divergence (expected `{expected}`, replayed `{replayed}`)"
            ),
            Self::WorldHeadDivergence {
                step_index,
                epoch,
                expected,
                replayed,
            } => write!(
                f,
                "replay step {step_index} (epoch {epoch}): WorldHead divergence (expected `{expected}`, replayed `{replayed}`)"
            ),
        }
    }
}

impl core::error::Error for ReplayError {}

/// Execute one transition on `state` and produce the canonical, Ed25519-signed
/// [`WitnessedFleetEvent`] capturing the verified `prev_world_head`, `expected_world_head`,
/// `expected_prolly_root`, and `event_digest`.
pub fn apply_and_record_event(
    state: &FleetWorldState,
    epoch: u64,
    payload: FleetEventPayload,
    policy: Option<&FleetPolicyConfig>,
    promotion_witness_policy: &WitnessQuorumPolicy,
    event_signers: &[(&str, &SigningKey)],
) -> Result<(FleetWorldState, WitnessedFleetEvent), FleetWorldError> {
    if let (Some(policy), FleetEventPayload::AcquireClaim(claim)) = (policy, &payload) {
        let report = evaluate_claim_admission(state, claim, epoch, policy)?;
        if !report.admitted {
            let detail = report
                .denials
                .iter()
                .map(|denial| format!("{}: {}", denial.code, denial.detail))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(FleetWorldError::ClaimRejected {
                code: "policy-denied",
                detail,
            });
        }
    }

    let next_state = execute_payload(state, epoch, &payload, promotion_witness_policy)?;
    let mut event = WitnessedFleetEvent {
        epoch,
        prev_world_head: state.head().world_head_digest.clone(),
        expected_world_head: next_state.head().world_head_digest.clone(),
        expected_prolly_root: next_state.head().prolly_root_ref.clone(),
        payload,
        event_digest: DigestRef::parse(
            "event_digest",
            "blake3:0000000000000000000000000000000000000000000000000000000000000000",
        )?,
        witness_signatures: Vec::new(),
    };
    event.event_digest = event.compute_event_digest()?;
    for (signer_id, signing_key) in event_signers {
        event.sign_witness(*signer_id, signing_key)?;
    }
    Ok((next_state, event))
}

/// Deterministically replay a witnessed fleet history from `genesis`, enforcing a mandatory
/// Ed25519 [`WitnessQuorumPolicy`] on every event and promotion/bless proof bundle, strict
/// contiguous `epoch == current + 1` progression, hash-chain continuity, and exact Prolly-Tree
/// Merkle root reproduction.
pub fn replay_fleet_history(
    genesis: &FleetWorldState,
    witnessed_events: &[WitnessedFleetEvent],
    witness_policy: &WitnessQuorumPolicy,
) -> Result<FleetWorldState, ReplayError> {
    replay_fleet_history_with_policy(genesis, witnessed_events, None, witness_policy, witness_policy)
}

/// Deterministically replay a witnessed fleet history with optional admission policy and mandatory
/// Ed25519 witness quorum verification for both events and promotion/bless proof bundles.
pub fn replay_fleet_history_with_policy(
    genesis: &FleetWorldState,
    witnessed_events: &[WitnessedFleetEvent],
    policy: Option<&FleetPolicyConfig>,
    event_witness_policy: &WitnessQuorumPolicy,
    promotion_witness_policy: &WitnessQuorumPolicy,
) -> Result<FleetWorldState, ReplayError> {
    genesis.head().verify_self().map_err(ReplayError::InvalidGenesis)?;
    let verified_genesis = molten_core::prolly_map::validate_snapshot(genesis.profile(), genesis.snapshot())
        .map_err(|issues| ReplayError::InvalidGenesis(FleetWorldError::Prolly(issues)))?;
    if verified_genesis.root_ref.as_str() != genesis.head().prolly_root_ref {
        return Err(ReplayError::InvalidGenesis(FleetWorldError::DeltaVerificationFailed(format!(
            "genesis Prolly root mismatch: snapshot `{}` != head `{}`",
            verified_genesis.root_ref.as_str(),
            genesis.head().prolly_root_ref
        ))));
    }
    let mut current = genesis.clone();

    for (step_index, event) in witnessed_events.iter().enumerate() {
        let current_epoch = current.head().epoch;
        if event.epoch <= current_epoch {
            return Err(ReplayError::NonMonotonicEpoch {
                step_index,
                current_epoch,
                event_epoch: event.epoch,
            });
        }
        let Some(expected_epoch) = current_epoch.checked_add(1) else {
            return Err(ReplayError::NonContiguousEpoch {
                step_index,
                expected_epoch: u64::MAX,
                event_epoch: event.epoch,
            });
        };
        if event.epoch != expected_epoch {
            return Err(ReplayError::NonContiguousEpoch {
                step_index,
                expected_epoch,
                event_epoch: event.epoch,
            });
        }
        if event.prev_world_head != current.head().world_head_digest {
            return Err(ReplayError::PrevWorldHeadMismatch {
                step_index,
                epoch: event.epoch,
                expected: current.head().world_head_digest.clone(),
                observed: event.prev_world_head.clone(),
            });
        }

        let recomputed_digest = event.compute_event_digest().map_err(|error| ReplayError::TransitionRejected {
            step_index,
            epoch: event.epoch,
            error,
        })?;
        if recomputed_digest != event.event_digest {
            return Err(ReplayError::EventDigestTampered {
                step_index,
                epoch: event.epoch,
                expected: recomputed_digest,
                observed: event.event_digest.clone(),
            });
        }

        verify_witness_quorum(
            FLEET_EVENT_SIG_DOMAIN,
            &event.event_digest,
            &event.witness_signatures,
            event_witness_policy,
        )
        .map_err(|err| ReplayError::WitnessVerificationFailed {
            step_index,
            epoch: event.epoch,
            detail: err.to_string(),
        })?;

        if let (Some(policy), FleetEventPayload::AcquireClaim(claim)) = (policy, &event.payload) {
            let report = evaluate_claim_admission(&current, claim, event.epoch, policy).map_err(|error| {
                ReplayError::TransitionRejected {
                    step_index,
                    epoch: event.epoch,
                    error,
                }
            })?;
            if !report.admitted {
                return Err(ReplayError::PolicyDenied {
                    step_index,
                    epoch: event.epoch,
                    denials: report.denials,
                });
            }
        }

        let next =
            execute_payload(&current, event.epoch, &event.payload, promotion_witness_policy).map_err(|error| {
                ReplayError::TransitionRejected {
                    step_index,
                    epoch: event.epoch,
                    error,
                }
            })?;

        if next.head().prolly_root_ref != event.expected_prolly_root {
            return Err(ReplayError::ProllyRootDivergence {
                step_index,
                epoch: event.epoch,
                expected: event.expected_prolly_root.clone(),
                replayed: next.head().prolly_root_ref.clone(),
            });
        }
        if next.head().world_head_digest != event.expected_world_head {
            return Err(ReplayError::WorldHeadDivergence {
                step_index,
                epoch: event.epoch,
                expected: event.expected_world_head.clone(),
                replayed: next.head().world_head_digest.clone(),
            });
        }

        current = next;
    }

    Ok(current)
}

fn execute_payload(
    state: &FleetWorldState,
    epoch: u64,
    payload: &FleetEventPayload,
    promotion_witness_policy: &WitnessQuorumPolicy,
) -> Result<FleetWorldState, FleetWorldError> {
    match payload {
        FleetEventPayload::RegisterPeer(peer) => state.with_peer(epoch, peer.clone()),
        FleetEventPayload::RemovePeer { host } => state.without_peer(epoch, host),
        FleetEventPayload::PromoteDesiredGen { request_host, proof } => {
            if proof.target_epoch != epoch {
                return Err(FleetWorldError::PromotionDenied {
                    code: "event-proof-epoch-mismatch",
                    detail: format!("event epoch ({epoch}) does not match proof target_epoch ({})", proof.target_epoch),
                });
            }
            let outcome = promote_host_desired_gen(state, request_host, proof, promotion_witness_policy)?;
            Ok(outcome.next_state)
        }
        FleetEventPayload::BlessHostGen { proof } => {
            if proof.target_epoch != epoch {
                return Err(FleetWorldError::PromotionDenied {
                    code: "event-bless-epoch-mismatch",
                    detail: format!(
                        "event epoch ({epoch}) does not match bless proof target_epoch ({})",
                        proof.target_epoch
                    ),
                });
            }
            bless_host_generation(state, proof, promotion_witness_policy)
        }
        FleetEventPayload::AcquireClaim(claim) => state.with_claim(epoch, claim.clone()),
        FleetEventPayload::ReleaseClaim {
            claim_id,
            fencing_token,
        } => state.without_claim(epoch, claim_id, *fencing_token),
        FleetEventPayload::UpdateVaultCatalogRoot(record) => state.with_vault_catalog_root(epoch, record.clone()),
        FleetEventPayload::UpdateCasRoot(record) => state.with_cas_root(epoch, record.clone()),
    }
}
