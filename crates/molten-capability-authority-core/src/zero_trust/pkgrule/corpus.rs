//! Rust-vs-`.npkg v3` decision-gate parity probe corpus and evaluator.

use super::*;

/// Canonical decision-gate parity probe evaluated identically by the pure Rust `#![no_std]` core
/// and a lowered `.npkg v3` kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DecisionGateProbe {
    EphemeralLease {
        ttl_secs: u64,
        is_standing: bool,
        has_verified_attestation: bool,
    },
    RolloutPromote {
        has_clean_soak: bool,
        has_verified_break_glass_drill: bool,
    },
    ProtectedRescueExemption {
        unit_name: &'static str,
        is_verified_immutable_nix_store_digest: bool,
    },
}

/// Deterministic decision outcome checked for exact Rust-vs-`.npkg v3` parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionGateOutcome {
    Admit,
    Deny,
    ProtectedRescueExempt,
}

/// Port representing a lowered `.npkg v3` decision-gate evaluator for parity verification.
pub trait LoweredDecisionGatePort {
    fn evaluate_probe(&self, probe: DecisionGateProbe) -> DecisionGateOutcome;
}

/// Pure Rust `#![no_std]` reference evaluator for [`DecisionGateProbe`].
#[must_use]
pub fn evaluate_rust_decision_gate_probe(probe: DecisionGateProbe) -> DecisionGateOutcome {
    match probe {
        DecisionGateProbe::EphemeralLease {
            ttl_secs,
            is_standing,
            has_verified_attestation,
        } => {
            if !is_standing
                && has_verified_attestation
                && (1..=crate::zero_trust::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS).contains(&ttl_secs)
            {
                DecisionGateOutcome::Admit
            } else {
                DecisionGateOutcome::Deny
            }
        }
        DecisionGateProbe::RolloutPromote {
            has_clean_soak,
            has_verified_break_glass_drill,
        } => {
            if has_clean_soak && has_verified_break_glass_drill {
                DecisionGateOutcome::Admit
            } else {
                DecisionGateOutcome::Deny
            }
        }
        DecisionGateProbe::ProtectedRescueExemption {
            unit_name,
            is_verified_immutable_nix_store_digest,
        } => {
            let is_rescue_match = is_verified_immutable_nix_store_digest
                && crate::zero_trust::containment_witness::PROTECTED_RESCUE_ALLOWLIST.iter().any(|entry| {
                    match entry.unit_match {
                        crate::zero_trust::containment_witness::ProtectedRescueUnitMatch::Exact(exact) => {
                            unit_name == exact
                        }
                        crate::zero_trust::containment_witness::ProtectedRescueUnitMatch::Prefix(prefix) => {
                            unit_name.starts_with(prefix)
                        }
                    }
                });
            if is_rescue_match {
                DecisionGateOutcome::ProtectedRescueExempt
            } else {
                DecisionGateOutcome::Deny
            }
        }
    }
}

/// Canonical corpus of positive & negative parity probes across all lowered security gates.
pub const CANONICAL_DECISION_PARITY_PROBES: [(&str, DecisionGateProbe); 8] = [
    ("lease-valid-600s", DecisionGateProbe::EphemeralLease {
        ttl_secs: 600,
        is_standing: false,
        has_verified_attestation: true,
    }),
    ("lease-over-ttl-901s", DecisionGateProbe::EphemeralLease {
        ttl_secs: 901,
        is_standing: false,
        has_verified_attestation: true,
    }),
    ("lease-standing-credential", DecisionGateProbe::EphemeralLease {
        ttl_secs: 300,
        is_standing: true,
        has_verified_attestation: true,
    }),
    ("lease-missing-attestation", DecisionGateProbe::EphemeralLease {
        ttl_secs: 300,
        is_standing: false,
        has_verified_attestation: false,
    }),
    ("rollout-complete-prerequisites", DecisionGateProbe::RolloutPromote {
        has_clean_soak: true,
        has_verified_break_glass_drill: true,
    }),
    ("rollout-missing-break-glass-drill", DecisionGateProbe::RolloutPromote {
        has_clean_soak: true,
        has_verified_break_glass_drill: false,
    }),
    ("rescue-exempt-verified-onixos-rescue-iroh", DecisionGateProbe::ProtectedRescueExemption {
        unit_name: "onixos-rescue-iroh.service",
        is_verified_immutable_nix_store_digest: true,
    }),
    ("rescue-deny-unverified-or-non-rescue-unit", DecisionGateProbe::ProtectedRescueExemption {
        unit_name: "demo-worker.service",
        is_verified_immutable_nix_store_digest: true,
    }),
];

/// Verifies deterministic input/output parity between the pure Rust `#![no_std]` decision gates
/// and a lowered `.npkg v3` bundle evaluator across [`CANONICAL_DECISION_PARITY_PROBES`].
// r[impl molten.authority.npkg_v3_decision_gate_lowering]
pub fn verify_rust_vs_npkg_decision_parity(
    _admitted_bundle: &AdmittedDecisionGateBundle,
    lowered_evaluator: &dyn LoweredDecisionGatePort,
) -> core::result::Result<(), NpkgGateError> {
    for (probe_id, probe) in CANONICAL_DECISION_PARITY_PROBES {
        let expected = evaluate_rust_decision_gate_probe(probe);
        let actual = lowered_evaluator.evaluate_probe(probe);
        if expected != actual {
            return Err(NpkgGateError::DecisionParityDivergence {
                probe_id,
                expected,
                actual,
            });
        }
    }
    Ok(())
}
