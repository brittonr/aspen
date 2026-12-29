//! Host-side two-phase `Audit -> Enforce` Zero-Trust rollout controller (`molten-node-host`).
//!
//! Coordinates revocation of legacy unauthenticated loopback HTTP, standing credentials, and
//! classical-only / unproved-`.unpkg` mesh handshakes ONLY after verifying BOTH:
//! 1. A bounded `Audit` clean-soak receipt (zero unmigrated critical callers, or an explicit
//!    verified `2-of-4` threshold waiver witness), AND
//! 2. A fresh verified offline Break-Glass Local Recovery drill witness bound to the exact target
//!    generation ([`VerifiedBreakGlassDrillWitness`]).
//!
//! Controlled rollback from `Enforce` to `Audit` remains permitted via verified `2-of-4`
//! threshold approval or authenticated Break-Glass Local Recovery.
// r[impl molten.authority.two_phase_audit_to_enforce_rollout]
// r[impl molten.authority.threshold_root_and_break_glass_recovery]

use std::collections::BTreeSet;

use molten_core::fabric_transport::LocalListenerBindingKind;
use molten_core::fabric_transport::LocalPeerCredIssue;
use molten_core::fabric_transport::LocalTransportEnforcementMode;
use molten_core::fabric_transport::validate_local_listener_binding;
use molten_core::protocol_oracle::domain_ref;
use molten_core::protocol_oracle::is_content_ref;

use super::break_glass_host::VerifiedBreakGlassDrillWitness;

/// Minimum bounded soak window (in logical ticks) required before `Audit -> Enforce` promotion.
pub const MIN_AUDIT_SOAK_WINDOW_TICKS: u64 = 60;
/// Maximum shadow-audit findings retained in memory per host controller.
pub const MAX_SHADOW_AUDIT_FINDINGS: usize = 1_024;

const ROLLOUT_RECEIPT_DOMAIN: &str = "molten.host.zero-trust-rollout-receipt.v1";
const SOAK_WITNESS_DOMAIN: &str = "molten.host.zero-trust-soak-witness.v1";
const THRESHOLD_WITNESS_DOMAIN: &str = "molten.host.zero-trust-threshold-witness.v1";

/// Legacy traffic class observed during `Audit` shadow mode and disabled in `Enforce` mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LegacySurfaceClass {
    LoopbackHttpListener,
    StandingCredential,
    ClassicalOrUnpkgHandshake,
}

impl LegacySurfaceClass {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LoopbackHttpListener => "loopback-http-listener",
            Self::StandingCredential => "standing-credential",
            Self::ClassicalOrUnpkgHandshake => "classical-or-unpkg-handshake",
        }
    }
}

/// Four independent root-authority custody domains for `2-of-4` FROST/Shamir waivers & rollbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThresholdCustodyDomain {
    IphoneSecureEnclaveFaceId,
    MacProAppleSiliconSecureEnclave,
    PhysicalFido2YubiKey,
    OfflineMetalPaperRecoveryShard,
    AndroidPixelFoldStrongBoxSecondary,
}

impl ThresholdCustodyDomain {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IphoneSecureEnclaveFaceId => "iphone-secure-enclave-faceid",
            Self::MacProAppleSiliconSecureEnclave => "macpro-apple-silicon-secure-enclave",
            Self::PhysicalFido2YubiKey => "physical-fido2-yubikey",
            Self::OfflineMetalPaperRecoveryShard => "offline-metal-paper-recovery-shard",
            Self::AndroidPixelFoldStrongBoxSecondary => "android-strongbox-secondary",
        }
    }
}

/// Shadow-audit observation recorded when a legacy caller exercises a deprecated surface during
/// `Audit` mode (never blocks live traffic during `Audit`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowAuditFinding {
    pub surface: LegacySurfaceClass,
    pub caller_id: String,
    pub is_critical_caller: bool,
    pub observed_at_tick: u64,
    pub finding_ref: String,
}

/// Input describing a bounded `Audit` soak window evaluated prior to `Enforce` promotion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAuditSoakReceiptInput {
    pub node_id: String,
    pub target_generation: u64,
    pub soak_started_tick: u64,
    pub soak_completed_tick: u64,
    pub unmigrated_critical_callers: u64,
    pub soak_evidence_ref: String,
}

/// Non-constructible witness proving a `2-of-4` threshold quorum approved a rollout waiver or
/// emergency rollback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedThresholdApprovalWitness {
    domains: Vec<ThresholdCustodyDomain>,
    target_generation: u64,
    commitment_ref: String,
    approval_digest_ref: String,
}

impl VerifiedThresholdApprovalWitness {
    /// Verify at least `2` distinct custody domains and a canonical `blake3:` commitment ref.
    ///
    /// # Errors
    /// Returns [`RolloutControllerError`] fail-closed on `<2` distinct domains, invalid
    /// generation, or malformed commitment ref.
    pub fn verify(
        domains: &[ThresholdCustodyDomain],
        target_generation: u64,
        commitment_ref: &str,
    ) -> Result<Self, RolloutControllerError> {
        if target_generation == 0 {
            return Err(RolloutControllerError::InvalidTargetGeneration);
        }
        if !is_content_ref(commitment_ref) {
            return Err(RolloutControllerError::InvalidEvidenceRef("threshold_commitment_ref"));
        }
        let unique: BTreeSet<ThresholdCustodyDomain> = domains.iter().copied().collect();
        if unique.len() < 2 {
            return Err(RolloutControllerError::InsufficientThresholdQuorum {
                distinct_domains: unique.len(),
                required: 2,
            });
        }
        let sorted: Vec<ThresholdCustodyDomain> = unique.into_iter().collect();
        let joined: String = sorted.iter().map(|d| d.as_str()).collect::<Vec<_>>().join(",");
        let payload = format!("{target_generation}\0{commitment_ref}\0{joined}");
        let approval_digest_ref = domain_ref(THRESHOLD_WITNESS_DOMAIN, payload.as_bytes());
        Ok(Self {
            domains: sorted,
            target_generation,
            commitment_ref: commitment_ref.to_owned(),
            approval_digest_ref,
        })
    }

    #[must_use]
    pub fn domains(&self) -> &[ThresholdCustodyDomain] {
        &self.domains
    }

    #[must_use]
    pub fn approval_digest_ref(&self) -> &str {
        &self.approval_digest_ref
    }

    #[must_use]
    pub fn commitment_ref(&self) -> &str {
        &self.commitment_ref
    }
}

/// Non-constructible witness proving the bounded `Audit` soak requirement was satisfied (either
/// zero unmigrated critical callers, or an explicit verified `2-of-4` threshold waiver).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedAuditSoakWitness {
    node_id: String,
    target_generation: u64,
    soak_duration_ticks: u64,
    unmigrated_critical_callers: u64,
    waiver_digest_ref: Option<String>,
    soak_witness_ref: String,
}

impl VerifiedAuditSoakWitness {
    /// Validate a bounded soak receipt (optionally accompanied by a verified `2-of-4` threshold
    /// waiver if any unmigrated critical callers remain).
    ///
    /// # Errors
    /// Returns exact [`RolloutControllerError`] variants fail-closed on insufficient soak window,
    /// remaining unmigrated critical callers without waiver, or generation/node mismatch.
    // r[impl molten.authority.two_phase_audit_to_enforce_rollout]
    pub fn verify(
        input: &HostAuditSoakReceiptInput,
        waiver: Option<&VerifiedThresholdApprovalWitness>,
    ) -> Result<Self, RolloutControllerError> {
        if input.node_id.trim().is_empty() {
            return Err(RolloutControllerError::EmptyNodeId);
        }
        if input.target_generation == 0 {
            return Err(RolloutControllerError::InvalidTargetGeneration);
        }
        if !is_content_ref(&input.soak_evidence_ref) {
            return Err(RolloutControllerError::InvalidEvidenceRef("soak_evidence_ref"));
        }
        let duration = input.soak_completed_tick.saturating_sub(input.soak_started_tick);
        if input.soak_completed_tick < input.soak_started_tick || duration < MIN_AUDIT_SOAK_WINDOW_TICKS {
            return Err(RolloutControllerError::InsufficientSoakWindow {
                observed_ticks: duration,
                required_ticks: MIN_AUDIT_SOAK_WINDOW_TICKS,
            });
        }
        let waiver_digest_ref = if input.unmigrated_critical_callers > 0 {
            let Some(verified_waiver) = waiver else {
                return Err(RolloutControllerError::UnmigratedCriticalCallersRemaining {
                    count: input.unmigrated_critical_callers,
                });
            };
            if verified_waiver.target_generation != input.target_generation {
                return Err(RolloutControllerError::WaiverGenerationMismatch {
                    expected: input.target_generation,
                    actual: verified_waiver.target_generation,
                });
            }
            Some(verified_waiver.approval_digest_ref.clone())
        } else {
            waiver.map(|w| w.approval_digest_ref.clone())
        };

        let payload = format!(
            "{}\0{}\0{}\0{}\0{}",
            input.node_id,
            input.target_generation,
            duration,
            input.unmigrated_critical_callers,
            input.soak_evidence_ref
        );
        let soak_witness_ref = domain_ref(SOAK_WITNESS_DOMAIN, payload.as_bytes());
        Ok(Self {
            node_id: input.node_id.clone(),
            target_generation: input.target_generation,
            soak_duration_ticks: duration,
            unmigrated_critical_callers: input.unmigrated_critical_callers,
            waiver_digest_ref,
            soak_witness_ref,
        })
    }

    #[must_use]
    pub fn soak_witness_ref(&self) -> &str {
        &self.soak_witness_ref
    }

    #[must_use]
    pub const fn soak_duration_ticks(&self) -> u64 {
        self.soak_duration_ticks
    }

    #[must_use]
    pub const fn unmigrated_critical_callers(&self) -> u64 {
        self.unmigrated_critical_callers
    }

    #[must_use]
    pub fn waiver_digest_ref(&self) -> Option<&str> {
        self.waiver_digest_ref.as_deref()
    }
}

/// Authorization accepted for controlled emergency rollback from `Enforce` back to `Audit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RollbackAuthorization<'a> {
    ThresholdQuorum(&'a VerifiedThresholdApprovalWitness),
    BreakGlassRecovery(&'a VerifiedBreakGlassDrillWitness),
}

/// Canonical receipt emitted upon `Audit -> Enforce` promotion or controlled `Enforce -> Audit`
/// rollback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRolloutTransitionReceipt {
    pub node_id: String,
    pub target_generation: u64,
    pub previous_mode: LocalTransportEnforcementMode,
    pub active_mode: LocalTransportEnforcementMode,
    pub soak_witness_ref: Option<String>,
    pub break_glass_witness_ref: Option<String>,
    pub rollback_authorization_ref: Option<String>,
    pub legacy_loopback_http_disabled: bool,
    pub standing_credentials_disabled: bool,
    pub classical_and_unpkg_disabled: bool,
    pub receipt_ref: String,
}

/// Typed fail-closed errors for [`HostZeroTrustRolloutController`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RolloutControllerError {
    EmptyNodeId,
    InvalidTargetGeneration,
    InvalidEvidenceRef(&'static str),
    InsufficientThresholdQuorum { distinct_domains: usize, required: usize },
    InsufficientSoakWindow { observed_ticks: u64, required_ticks: u64 },
    UnmigratedCriticalCallersRemaining { count: u64 },
    WaiverGenerationMismatch { expected: u64, actual: u64 },
    MissingCleanSoakReceipt,
    MissingBreakGlassDrillReceipt,
    SoakGenerationMismatch { expected: u64, actual: u64 },
    SoakNodeMismatch { expected: String, actual: String },
    BreakGlassGenerationMismatch { expected: u64, actual: u64 },
    BreakGlassNodeMismatch { expected: String, actual: String },
    AlreadyInEnforceMode,
    NotInEnforceMode,
    MissingRollbackAuthorization,
    LegacySurfaceForbiddenInEnforce(LegacySurfaceClass),
    LocalListenerDenied(LocalPeerCredIssue),
}

impl core::fmt::Display for RolloutControllerError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptyNodeId => f.write_str("rollout node_id must not be empty"),
            Self::InvalidTargetGeneration => f.write_str("rollout target_generation must be positive"),
            Self::InvalidEvidenceRef(field) => write!(f, "rollout field `{field}` must be a canonical blake3 ref"),
            Self::InsufficientThresholdQuorum {
                distinct_domains,
                required,
            } => write!(f, "2-of-4 threshold quorum requires >= {required} distinct domains (got {distinct_domains})"),
            Self::InsufficientSoakWindow {
                observed_ticks,
                required_ticks,
            } => write!(f, "audit soak duration {observed_ticks} ticks is below minimum {required_ticks} ticks"),
            Self::UnmigratedCriticalCallersRemaining { count } => {
                write!(f, "{count} unmigrated critical callers remain without a verified 2-of-4 threshold waiver")
            }
            Self::WaiverGenerationMismatch { expected, actual } => {
                write!(f, "waiver generation {actual} does not match expected generation {expected}")
            }
            Self::MissingCleanSoakReceipt => {
                f.write_str("Audit -> Enforce promotion requires a verified clean-soak receipt")
            }
            Self::MissingBreakGlassDrillReceipt => {
                f.write_str("Audit -> Enforce promotion requires a verified offline Break-Glass drill receipt")
            }
            Self::SoakGenerationMismatch { expected, actual } => {
                write!(f, "soak receipt generation {actual} does not match active generation {expected}")
            }
            Self::SoakNodeMismatch { expected, actual } => {
                write!(f, "soak receipt node `{actual}` does not match host `{expected}`")
            }
            Self::BreakGlassGenerationMismatch { expected, actual } => {
                write!(f, "break-glass drill generation {actual} does not match active generation {expected}")
            }
            Self::BreakGlassNodeMismatch { expected, actual } => {
                write!(f, "break-glass drill node `{actual}` does not match host `{expected}`")
            }
            Self::AlreadyInEnforceMode => f.write_str("host rollout controller is already in Enforce mode"),
            Self::NotInEnforceMode => f.write_str("cannot rollback: host rollout controller is not in Enforce mode"),
            Self::MissingRollbackAuthorization => {
                f.write_str("Enforce -> Audit rollback requires verified 2-of-4 threshold or break-glass authorization")
            }
            Self::LegacySurfaceForbiddenInEnforce(surface) => {
                write!(f, "legacy surface `{}` is disabled in Enforce mode", surface.as_str())
            }
            Self::LocalListenerDenied(issue) => {
                write!(f, "local listener binding denied by rollout mode: {}", issue.code())
            }
        }
    }
}

impl core::error::Error for RolloutControllerError {}

/// Host-side two-phase `Audit -> Enforce` rollout controller.
///
/// Always starts in [`LocalTransportEnforcementMode::Audit`]; direct construction in `Enforce`
/// mode is structurally impossible without presenting verified soak + offline break-glass drill
/// witnesses.
// r[impl molten.authority.two_phase_audit_to_enforce_rollout]
#[derive(Debug, Clone)]
pub struct HostZeroTrustRolloutController {
    node_id: String,
    active_generation: u64,
    mode: LocalTransportEnforcementMode,
    shadow_findings: Vec<ShadowAuditFinding>,
    last_transition: Option<HostRolloutTransitionReceipt>,
}

impl HostZeroTrustRolloutController {
    /// Initialize a new host rollout controller starting strictly in `Audit` mode.
    ///
    /// # Errors
    /// Returns [`RolloutControllerError`] if `node_id` is empty or `active_generation == 0`.
    pub fn new_in_audit(node_id: impl Into<String>, active_generation: u64) -> Result<Self, RolloutControllerError> {
        let node_id = node_id.into();
        if node_id.trim().is_empty() {
            return Err(RolloutControllerError::EmptyNodeId);
        }
        if active_generation == 0 {
            return Err(RolloutControllerError::InvalidTargetGeneration);
        }
        Ok(Self {
            node_id,
            active_generation,
            mode: LocalTransportEnforcementMode::Audit,
            shadow_findings: Vec::new(),
            last_transition: None,
        })
    }

    #[must_use]
    pub const fn mode(&self) -> LocalTransportEnforcementMode {
        self.mode
    }

    #[must_use]
    pub const fn active_generation(&self) -> u64 {
        self.active_generation
    }

    #[must_use]
    pub fn shadow_findings(&self) -> &[ShadowAuditFinding] {
        &self.shadow_findings
    }

    #[must_use]
    pub const fn last_transition(&self) -> Option<&HostRolloutTransitionReceipt> {
        self.last_transition.as_ref()
    }

    /// Evaluate whether a legacy surface (loopback HTTP, standing credential, classical/`.unpkg`
    /// handshake) is permitted under the active rollout phase.
    ///
    /// In `Audit` mode, records a shadow-audit finding and returns `Ok(Some(finding))` without
    /// breaking live traffic. In `Enforce` mode, denies fail-closed with
    /// [`RolloutControllerError::LegacySurfaceForbiddenInEnforce`].
    // r[impl molten.authority.two_phase_audit_to_enforce_rollout]
    pub fn evaluate_legacy_surface(
        &mut self,
        surface: LegacySurfaceClass,
        caller_id: &str,
        is_critical_caller: bool,
        now_tick: u64,
    ) -> Result<ShadowAuditFinding, RolloutControllerError> {
        if self.mode == LocalTransportEnforcementMode::Enforce {
            return Err(RolloutControllerError::LegacySurfaceForbiddenInEnforce(surface));
        }
        let payload = format!("{}\0{}\0{}\0{now_tick}", self.node_id, surface.as_str(), caller_id);
        let finding = ShadowAuditFinding {
            surface,
            caller_id: caller_id.to_owned(),
            is_critical_caller,
            observed_at_tick: now_tick,
            finding_ref: domain_ref("molten.host.zero-trust-shadow-audit.v1", payload.as_bytes()),
        };
        if self.shadow_findings.len() < MAX_SHADOW_AUDIT_FINDINGS {
            self.shadow_findings.push(finding.clone());
        }
        Ok(finding)
    }

    /// Check whether a local listener binding (`AfUnixPeerCred` vs `LoopbackHttpLegacy`) is
    /// permitted under the controller's active enforcement phase.
    ///
    /// # Errors
    /// Returns [`RolloutControllerError::LocalListenerDenied`] when loopback HTTP is attempted in
    /// `Enforce` mode.
    pub fn check_local_listener_binding(
        &self,
        binding_kind: LocalListenerBindingKind,
    ) -> Result<(), RolloutControllerError> {
        validate_local_listener_binding(binding_kind, self.mode).map_err(RolloutControllerError::LocalListenerDenied)
    }

    /// Promote the host from `Audit` to `Enforce`, disabling legacy loopback HTTP, standing
    /// credentials, and classical/`.unpkg` handshakes ONLY when BOTH a verified clean-soak witness
    /// AND a verified offline Break-Glass Local Recovery drill witness for `(node_id,
    /// active_generation)` are presented.
    ///
    /// # Errors
    /// Returns exact [`RolloutControllerError`] variants fail-closed while leaving the host in
    /// `Audit` mode.
    // r[impl molten.authority.two_phase_audit_to_enforce_rollout]
    pub fn promote_to_enforce(
        &mut self,
        soak: Option<&VerifiedAuditSoakWitness>,
        break_glass_drill: Option<&VerifiedBreakGlassDrillWitness>,
    ) -> Result<HostRolloutTransitionReceipt, RolloutControllerError> {
        if self.mode == LocalTransportEnforcementMode::Enforce {
            return Err(RolloutControllerError::AlreadyInEnforceMode);
        }
        let soak = soak.ok_or(RolloutControllerError::MissingCleanSoakReceipt)?;
        if soak.node_id != self.node_id {
            return Err(RolloutControllerError::SoakNodeMismatch {
                expected: self.node_id.clone(),
                actual: soak.node_id.clone(),
            });
        }
        if soak.target_generation != self.active_generation {
            return Err(RolloutControllerError::SoakGenerationMismatch {
                expected: self.active_generation,
                actual: soak.target_generation,
            });
        }
        let drill = break_glass_drill.ok_or(RolloutControllerError::MissingBreakGlassDrillReceipt)?;
        if drill.node_id() != self.node_id {
            return Err(RolloutControllerError::BreakGlassNodeMismatch {
                expected: self.node_id.clone(),
                actual: drill.node_id().to_owned(),
            });
        }
        if drill.target_generation() != self.active_generation {
            return Err(RolloutControllerError::BreakGlassGenerationMismatch {
                expected: self.active_generation,
                actual: drill.target_generation(),
            });
        }

        let previous_mode = self.mode;
        self.mode = LocalTransportEnforcementMode::Enforce;
        let payload = format!(
            "{}\0{}\0promote\0{}\0{}",
            self.node_id,
            self.active_generation,
            soak.soak_witness_ref(),
            drill.witness_digest_ref()
        );
        let receipt = HostRolloutTransitionReceipt {
            node_id: self.node_id.clone(),
            target_generation: self.active_generation,
            previous_mode,
            active_mode: self.mode,
            soak_witness_ref: Some(soak.soak_witness_ref().to_owned()),
            break_glass_witness_ref: Some(drill.witness_digest_ref().to_owned()),
            rollback_authorization_ref: None,
            legacy_loopback_http_disabled: true,
            standing_credentials_disabled: true,
            classical_and_unpkg_disabled: true,
            receipt_ref: domain_ref(ROLLOUT_RECEIPT_DOMAIN, payload.as_bytes()),
        };
        self.last_transition = Some(receipt.clone());
        Ok(receipt)
    }

    /// Execute controlled emergency rollback from `Enforce` back to `Audit`, authorized strictly
    /// by a verified `2-of-4` threshold quorum witness OR an authenticated Break-Glass Local
    /// Recovery witness for the active generation.
    ///
    /// # Errors
    /// Returns [`RolloutControllerError`] fail-closed without mutating mode if not in `Enforce`,
    /// authorization is missing, or generation/node mismatches.
    // r[impl molten.authority.two_phase_audit_to_enforce_rollout]
    pub fn rollback_to_audit(
        &mut self,
        authorization: Option<RollbackAuthorization<'_>>,
    ) -> Result<HostRolloutTransitionReceipt, RolloutControllerError> {
        if self.mode != LocalTransportEnforcementMode::Enforce {
            return Err(RolloutControllerError::NotInEnforceMode);
        }
        let auth = authorization.ok_or(RolloutControllerError::MissingRollbackAuthorization)?;
        let auth_ref = match auth {
            RollbackAuthorization::ThresholdQuorum(witness) => {
                if witness.target_generation != self.active_generation {
                    return Err(RolloutControllerError::WaiverGenerationMismatch {
                        expected: self.active_generation,
                        actual: witness.target_generation,
                    });
                }
                witness.approval_digest_ref.clone()
            }
            RollbackAuthorization::BreakGlassRecovery(drill) => {
                if drill.node_id() != self.node_id {
                    return Err(RolloutControllerError::BreakGlassNodeMismatch {
                        expected: self.node_id.clone(),
                        actual: drill.node_id().to_owned(),
                    });
                }
                if drill.target_generation() != self.active_generation {
                    return Err(RolloutControllerError::BreakGlassGenerationMismatch {
                        expected: self.active_generation,
                        actual: drill.target_generation(),
                    });
                }
                drill.witness_digest_ref().to_owned()
            }
        };

        let previous_mode = self.mode;
        self.mode = LocalTransportEnforcementMode::Audit;
        let payload = format!("{}\0{}\0rollback\0{auth_ref}", self.node_id, self.active_generation);
        let receipt = HostRolloutTransitionReceipt {
            node_id: self.node_id.clone(),
            target_generation: self.active_generation,
            previous_mode,
            active_mode: self.mode,
            soak_witness_ref: None,
            break_glass_witness_ref: None,
            rollback_authorization_ref: Some(auth_ref),
            legacy_loopback_http_disabled: false,
            standing_credentials_disabled: false,
            classical_and_unpkg_disabled: false,
            receipt_ref: domain_ref(ROLLOUT_RECEIPT_DOMAIN, payload.as_bytes()),
        };
        self.last_transition = Some(receipt.clone());
        Ok(receipt)
    }
}
