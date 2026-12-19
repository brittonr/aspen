//! Fail-closed proof-gated `WorldPromotion` engine for advancing
//! `fleet/hosts/<host>/desired-gen` and `fleet/hosts/<host>/blessed-gen`.

use ed25519_dalek::SigningKey;
use serde::Deserialize;
use serde::Serialize;

use crate::delta::WitnessQuorumPolicy;
use crate::delta::verify_witness_quorum;
use crate::digest::DigestRef;
use crate::digest::WitnessSignature;
use crate::digest::domain_hasher;
use crate::digest::finish_digest;
use crate::digest::hash_str;
use crate::error::FleetWorldError;
use crate::namespace::FleetRecord;
use crate::namespace::HostGenerationRecord;
use crate::namespace::validate_host_name;
use crate::world::FleetWorldHead;
use crate::world::FleetWorldState;

/// Domain separation tag for canonical `FleetPromotionProofBundle` digests.
pub const FLEET_PROMOTION_BUNDLE_DOMAIN: &str = "onixresearch.molten.fleet-world.promotion-bundle.v1";
/// Domain separation tag for Ed25519 witness signatures over promotion proof bundles.
pub const FLEET_PROMOTION_SIG_DOMAIN: &str = "onixresearch.molten.fleet-world.promotion-sig.v1";
/// Domain separation tag for canonical `FleetPromotionReceipt` digests.
pub const FLEET_PROMOTION_RECEIPT_DOMAIN: &str = "onixresearch.molten.fleet-world.promotion-receipt.v1";

/// Bitmask requiring all 11 QEMU verification gates (Gates 1..=11, bits 0..11 all set).
pub const QEMU_ALL_11_GATES_MASK: u16 = 0x07FF;

/// Verified QEMU Gate 1–11 receipt attesting full boot, storage, crypto, and network readiness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QemuGateReceipt {
    pub receipt_digest: DigestRef,
    pub gates_passed_mask: u16,
}

impl QemuGateReceipt {
    /// Construct a verified Gate 1–11 receipt (fails closed if any gate bit 1..=11 is unset).
    pub fn verified_all_11(receipt_digest: DigestRef) -> Result<Self, FleetWorldError> {
        let receipt = Self {
            receipt_digest,
            gates_passed_mask: QEMU_ALL_11_GATES_MASK,
        };
        receipt.validate()?;
        Ok(receipt)
    }

    /// Fail-closed validation requiring non-zero BLAKE3 digest and all 11 gates passing.
    pub fn validate(&self) -> Result<(), FleetWorldError> {
        DigestRef::parse_nonzero("qemu_gate_receipt.receipt_digest", self.receipt_digest.as_str()).map_err(|err| {
            FleetWorldError::PromotionDenied {
                code: "invalid-qemu-gate-digest",
                detail: err.to_string(),
            }
        })?;
        if (self.gates_passed_mask & QEMU_ALL_11_GATES_MASK) != QEMU_ALL_11_GATES_MASK {
            let missing: Vec<u8> = (0_u16..11)
                .filter(|bit| (self.gates_passed_mask & (1_u16 << bit)) == 0)
                .map(|bit| (bit + 1) as u8)
                .collect();
            return Err(FleetWorldError::PromotionDenied {
                code: "incomplete-qemu-gates",
                detail: format!("QEMU Gates 1..=11 incomplete; missing gates: {missing:?}"),
            });
        }
        Ok(())
    }
}

/// Proof bundle required by the fail-closed `WorldPromotion` gate before advancing
/// `fleet/hosts/<host>/desired-gen`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetPromotionProofBundle {
    pub target_host: String,
    pub candidate_generation_id: String,
    pub candidate_generation_seq: u64,
    pub candidate_generation_digest: DigestRef,
    pub expected_current_epoch: u64,
    pub target_epoch: u64,
    pub systemd_dag_cycle_free_proof: Option<DigestRef>,
    pub config_preflight_proof: Option<DigestRef>,
    pub qemu_gate_receipt: Option<QemuGateReceipt>,
    pub bundle_digest: DigestRef,
    pub witness_signatures: Vec<WitnessSignature>,
}

/// Inputs for constructing a canonical [`FleetPromotionProofBundle`].
#[derive(Debug, Clone)]
pub struct PromotionProofBundleInput {
    pub target_host: String,
    pub candidate_generation_id: String,
    pub candidate_generation_seq: u64,
    pub candidate_generation_digest: DigestRef,
    pub expected_current_epoch: u64,
    pub target_epoch: u64,
    pub systemd_dag_cycle_free_proof: DigestRef,
    pub config_preflight_proof: DigestRef,
    pub qemu_gate_receipt: QemuGateReceipt,
}

impl FleetPromotionProofBundle {
    /// Build a canonical, content-addressed [`FleetPromotionProofBundle`] with its verified
    /// `bundle_digest`.
    pub fn build(input: PromotionProofBundleInput) -> Result<Self, FleetWorldError> {
        let mut bundle = Self {
            target_host: input.target_host,
            candidate_generation_id: input.candidate_generation_id,
            candidate_generation_seq: input.candidate_generation_seq,
            candidate_generation_digest: input.candidate_generation_digest,
            expected_current_epoch: input.expected_current_epoch,
            target_epoch: input.target_epoch,
            systemd_dag_cycle_free_proof: Some(input.systemd_dag_cycle_free_proof),
            config_preflight_proof: Some(input.config_preflight_proof),
            qemu_gate_receipt: Some(input.qemu_gate_receipt),
            bundle_digest: DigestRef::parse(
                "bundle_digest",
                "blake3:0000000000000000000000000000000000000000000000000000000000000000",
            )?,
            witness_signatures: Vec::new(),
        };
        bundle.bundle_digest = bundle.compute_canonical_digest()?;
        bundle.verify_proofs_self()?;
        Ok(bundle)
    }

    /// Attach a strict Ed25519 witness signature over `self.bundle_digest`.
    pub fn sign_witness(
        &mut self,
        signer_id: impl Into<String>,
        signing_key: &SigningKey,
    ) -> Result<(), FleetWorldError> {
        let sig = WitnessSignature::sign(FLEET_PROMOTION_SIG_DOMAIN, signer_id, signing_key, &self.bundle_digest)?;
        self.witness_signatures.push(sig);
        Ok(())
    }

    /// Compute the deterministic canonical BLAKE3 digest committing all bundle fields.
    pub fn compute_canonical_digest(&self) -> Result<DigestRef, FleetWorldError> {
        let mut hasher = domain_hasher(FLEET_PROMOTION_BUNDLE_DOMAIN)?;
        hash_str(&mut hasher, b"target-host", &self.target_host)?;
        hash_str(&mut hasher, b"candidate-gen-id", &self.candidate_generation_id)?;
        hasher.update_tagged_u64_le(b"candidate-gen-seq", self.candidate_generation_seq);
        hash_str(&mut hasher, b"candidate-gen-digest", self.candidate_generation_digest.as_str())?;
        hasher.update_tagged_u64_le(b"expected-current-epoch", self.expected_current_epoch);
        hasher.update_tagged_u64_le(b"target-epoch", self.target_epoch);
        match &self.systemd_dag_cycle_free_proof {
            Some(digest) => hash_str(&mut hasher, b"systemd-dag-proof", digest.as_str())?,
            None => hash_str(&mut hasher, b"systemd-dag-proof", "missing")?,
        }
        match &self.config_preflight_proof {
            Some(digest) => hash_str(&mut hasher, b"config-preflight-proof", digest.as_str())?,
            None => hash_str(&mut hasher, b"config-preflight-proof", "missing")?,
        }
        match &self.qemu_gate_receipt {
            Some(receipt) => {
                hash_str(&mut hasher, b"qemu-gate-digest", receipt.receipt_digest.as_str())?;
                hasher.update_tagged_u64_le(b"qemu-gates-mask", u64::from(receipt.gates_passed_mask));
            }
            None => {
                hash_str(&mut hasher, b"qemu-gate-digest", "missing")?;
                hasher.update_tagged_u64_le(b"qemu-gates-mask", 0);
            }
        }
        Ok(finish_digest(hasher))
    }

    /// Fail-closed verification of every required proof digest, QEMU Gate 1–11 mask, and
    /// `bundle_digest`.
    pub fn verify_proofs_self(&self) -> Result<(), FleetWorldError> {
        validate_host_name(&self.target_host).map_err(|err| FleetWorldError::PromotionDenied {
            code: "invalid-target-host",
            detail: err.to_string(),
        })?;
        if self.candidate_generation_id.is_empty()
            || self.candidate_generation_id.len() > 96
            || !self
                .candidate_generation_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
        {
            return Err(FleetWorldError::PromotionDenied {
                code: "invalid-generation-id",
                detail: format!("invalid candidate_generation_id `{}`", self.candidate_generation_id),
            });
        }
        if self.candidate_generation_seq == 0 {
            return Err(FleetWorldError::PromotionDenied {
                code: "invalid-generation-seq",
                detail: "candidate_generation_seq must be >= 1".to_string(),
            });
        }
        DigestRef::parse_nonzero("candidate_generation_digest", self.candidate_generation_digest.as_str()).map_err(
            |err| FleetWorldError::PromotionDenied {
                code: "invalid-generation-digest",
                detail: err.to_string(),
            },
        )?;

        let Some(systemd_proof) = &self.systemd_dag_cycle_free_proof else {
            return Err(FleetWorldError::PromotionDenied {
                code: "missing-systemd-dag-proof",
                detail: "systemd DAG cycle-free proof digest is required".to_string(),
            });
        };
        DigestRef::parse_nonzero("systemd_dag_cycle_free_proof", systemd_proof.as_str()).map_err(|err| {
            FleetWorldError::PromotionDenied {
                code: "invalid-systemd-dag-proof",
                detail: err.to_string(),
            }
        })?;

        let Some(preflight_proof) = &self.config_preflight_proof else {
            return Err(FleetWorldError::PromotionDenied {
                code: "missing-config-preflight-proof",
                detail: "config preflight proof digest is required".to_string(),
            });
        };
        DigestRef::parse_nonzero("config_preflight_proof", preflight_proof.as_str()).map_err(|err| {
            FleetWorldError::PromotionDenied {
                code: "invalid-config-preflight-proof",
                detail: err.to_string(),
            }
        })?;

        let Some(qemu_receipt) = &self.qemu_gate_receipt else {
            return Err(FleetWorldError::PromotionDenied {
                code: "missing-qemu-gate-receipt",
                detail: "QEMU Gate 1-11 receipt is required".to_string(),
            });
        };
        qemu_receipt.validate()?;

        let expected_digest = self.compute_canonical_digest()?;
        if expected_digest != self.bundle_digest {
            return Err(FleetWorldError::PromotionDenied {
                code: "bundle-digest-mismatch",
                detail: format!(
                    "promotion proof bundle tampered: expected `{expected_digest}`, got `{}`",
                    self.bundle_digest
                ),
            });
        }
        Ok(())
    }
}

/// Receipt emitted whenever a proof-gated `WorldPromotion` succeeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetPromotionReceipt {
    pub target_host: String,
    pub promoted_generation_id: String,
    pub promoted_generation_seq: u64,
    pub promoted_generation_digest: DigestRef,
    pub proof_bundle_digest: DigestRef,
    pub prior_world_head: DigestRef,
    pub next_world_head: DigestRef,
    pub epoch: u64,
    pub receipt_digest: DigestRef,
}

/// Result of a verified `promote_host_desired_gen` transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetPromotionOutcome {
    pub next_state: FleetWorldState,
    pub receipt: FleetPromotionReceipt,
}

/// Fail-closed proof-gated promotion of `fleet/hosts/<request_host>/desired-gen`.
///
/// Rejects:
/// - Missing or zero systemd DAG cycle-free proof, config preflight proof, or QEMU Gate 1–11
///   receipt.
/// - Incomplete QEMU Gate 1–11 bitmask.
/// - Tampered `bundle_digest`.
/// - Target host mismatch (`request_host != proof.target_host`) or unregistered peer host.
/// - Epoch downgrade, replay, or stale `expected_current_epoch != state.head().epoch`.
/// - Host generation sequence downgrade or replay (`candidate_generation_seq <=
///   current_desired.generation_seq`).
/// - Missing or invalid Ed25519 witness quorum when `witness_policy` is supplied.
pub fn promote_host_desired_gen(
    state: &FleetWorldState,
    request_host: &str,
    proof: &FleetPromotionProofBundle,
    witness_policy: Option<&WitnessQuorumPolicy>,
) -> Result<FleetPromotionOutcome, FleetWorldError> {
    proof.verify_proofs_self()?;

    if request_host != proof.target_host {
        return Err(FleetWorldError::PromotionDenied {
            code: "target-host-mismatch",
            detail: format!("requested host `{request_host}` does not match proof target_host `{}`", proof.target_host),
        });
    }
    if state.peer(request_host).is_none() {
        return Err(FleetWorldError::PromotionDenied {
            code: "unknown-target-host",
            detail: format!("host `{request_host}` is not registered in fleet/peers/{request_host}"),
        });
    }

    let current_epoch = state.head().epoch;
    if proof.expected_current_epoch != current_epoch {
        return Err(FleetWorldError::PromotionDenied {
            code: "stale-expected-epoch",
            detail: format!(
                "proof expected_current_epoch ({}) != current world epoch ({current_epoch})",
                proof.expected_current_epoch
            ),
        });
    }
    if proof.target_epoch <= current_epoch {
        return Err(FleetWorldError::PromotionDenied {
            code: "epoch-downgrade-or-replay",
            detail: format!(
                "proof target_epoch ({}) must strictly exceed current world epoch ({current_epoch})",
                proof.target_epoch
            ),
        });
    }

    if let Some(current_desired) = state.desired_gen(request_host)
        && proof.candidate_generation_seq <= current_desired.generation_seq
    {
        return Err(FleetWorldError::PromotionDenied {
            code: "generation-downgrade-or-replay",
            detail: format!(
                "candidate_generation_seq ({}) must strictly exceed current desired_gen seq ({})",
                proof.candidate_generation_seq, current_desired.generation_seq
            ),
        });
    }

    if let Some(policy) = witness_policy {
        verify_witness_quorum(FLEET_PROMOTION_SIG_DOMAIN, &proof.bundle_digest, &proof.witness_signatures, policy)?;
    }

    let record = HostGenerationRecord {
        host: request_host.to_string(),
        generation_id: proof.candidate_generation_id.clone(),
        generation_seq: proof.candidate_generation_seq,
        generation_digest: proof.candidate_generation_digest.clone(),
        proof_bundle_digest: proof.bundle_digest.clone(),
        updated_epoch: proof.target_epoch,
    };

    let next_state = state.apply_mutation_batch(proof.target_epoch, &[FleetRecord::HostDesiredGen(record)], &[])?;
    let receipt = build_promotion_receipt(
        request_host,
        &proof.candidate_generation_id,
        proof.candidate_generation_seq,
        &proof.candidate_generation_digest,
        &proof.bundle_digest,
        state.head(),
        next_state.head(),
    )?;

    Ok(FleetPromotionOutcome { next_state, receipt })
}

/// Fail-closed promotion of `fleet/hosts/<host>/blessed-gen` once a host has booted and verified
/// its admitted `desired-gen` with a non-zero `boot_proof_digest`.
pub fn bless_host_generation(
    state: &FleetWorldState,
    host: &str,
    generation_id: &str,
    generation_digest: &DigestRef,
    boot_proof_digest: &DigestRef,
    target_epoch: u64,
) -> Result<FleetWorldState, FleetWorldError> {
    validate_host_name(host)?;
    DigestRef::parse_nonzero("boot_proof_digest", boot_proof_digest.as_str()).map_err(|err| {
        FleetWorldError::PromotionDenied {
            code: "invalid-boot-proof-digest",
            detail: err.to_string(),
        }
    })?;
    if target_epoch <= state.head().epoch {
        return Err(FleetWorldError::PromotionDenied {
            code: "epoch-downgrade-or-replay",
            detail: format!(
                "bless target_epoch ({target_epoch}) must strictly exceed current epoch ({})",
                state.head().epoch
            ),
        });
    }
    let Some(desired) = state.desired_gen(host) else {
        return Err(FleetWorldError::PromotionDenied {
            code: "missing-desired-gen",
            detail: format!("cannot bless host `{host}` with no admitted desired-gen"),
        });
    };
    if desired.generation_id != generation_id || &desired.generation_digest != generation_digest {
        return Err(FleetWorldError::PromotionDenied {
            code: "blessed-desired-mismatch",
            detail: format!(
                "host `{host}` bless candidate (`{generation_id}`, `{generation_digest}`) does not match desired-gen (`{}`, `{}`)",
                desired.generation_id, desired.generation_digest
            ),
        });
    }
    if let Some(current_blessed) = state.blessed_gen(host)
        && desired.generation_seq <= current_blessed.generation_seq
    {
        return Err(FleetWorldError::PromotionDenied {
            code: "blessed-generation-replay",
            detail: format!(
                "host `{host}` generation_seq {} is already blessed (current={})",
                desired.generation_seq, current_blessed.generation_seq
            ),
        });
    }

    let blessed = HostGenerationRecord {
        host: host.to_string(),
        generation_id: desired.generation_id.clone(),
        generation_seq: desired.generation_seq,
        generation_digest: desired.generation_digest.clone(),
        proof_bundle_digest: boot_proof_digest.clone(),
        updated_epoch: target_epoch,
    };
    state.apply_mutation_batch(target_epoch, &[FleetRecord::HostBlessedGen(blessed)], &[])
}

fn build_promotion_receipt(
    target_host: &str,
    generation_id: &str,
    generation_seq: u64,
    generation_digest: &DigestRef,
    proof_bundle_digest: &DigestRef,
    prior_head: &FleetWorldHead,
    next_head: &FleetWorldHead,
) -> Result<FleetPromotionReceipt, FleetWorldError> {
    let mut hasher = domain_hasher(FLEET_PROMOTION_RECEIPT_DOMAIN)?;
    hash_str(&mut hasher, b"target-host", target_host)?;
    hash_str(&mut hasher, b"generation-id", generation_id)?;
    hasher.update_tagged_u64_le(b"generation-seq", generation_seq);
    hash_str(&mut hasher, b"generation-digest", generation_digest.as_str())?;
    hash_str(&mut hasher, b"proof-bundle-digest", proof_bundle_digest.as_str())?;
    hash_str(&mut hasher, b"prior-world-head", prior_head.world_head_digest.as_str())?;
    hash_str(&mut hasher, b"next-world-head", next_head.world_head_digest.as_str())?;
    hasher.update_tagged_u64_le(b"epoch", next_head.epoch);
    let receipt_digest = finish_digest(hasher);

    Ok(FleetPromotionReceipt {
        target_host: target_host.to_string(),
        promoted_generation_id: generation_id.to_string(),
        promoted_generation_seq: generation_seq,
        promoted_generation_digest: generation_digest.clone(),
        proof_bundle_digest: proof_bundle_digest.clone(),
        prior_world_head: prior_head.world_head_digest.clone(),
        next_world_head: next_head.world_head_digest.clone(),
        epoch: next_head.epoch,
        receipt_digest,
    })
}
