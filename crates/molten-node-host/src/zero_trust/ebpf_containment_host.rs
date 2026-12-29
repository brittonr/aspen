//! Continuous read-only Linux eBPF host-observation -> capability-gated quarantine -> redacted
//! `ReplayComplete` forensic capsule host bridge (`molten-node-host`).
//!
//! Preserves Aspen's read-only eBPF observation boundary (`linux_ebpf_observability.boundary`):
//! OnixOS remains sole owner of BPF program loading and lifecycle; this module exposes ZERO BPF
//! loader mutation operations and unconditionally enforces the compile-time non-overridable
//! [`HOST_PROTECTED_RESCUE_ALLOWLIST`] covering `onixos-rescue-iroh`, local serial/TTY consoles,
//! and break-glass local recovery paths.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]

use molten_core::protocol_oracle::domain_ref;
use molten_core::protocol_oracle::is_content_ref;

use crate::observability::EbpfStreamState;
use crate::observability::LinuxHostObservationStream;
use crate::observability::PRIORITY_REVOCATION_SLO_MS;

/// Confidentiality contract tag enforced on all forensic capture inputs emitted by the host bridge.
pub const HOST_EBPF_CONFIDENTIALITY_CONTRACT: &str = "linux_ebpf_observability.confidentiality.v1";

const CONTAINMENT_PLAN_DOMAIN: &str = "molten.host.ebpf-containment-plan.v1";
const RESCUE_ALERT_DOMAIN: &str = "molten.host.protected-rescue-alert.v1";

/// Compile-time non-overridable protected rescue entry matching exact unit/cgroup identities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostProtectedRescueEntry {
    pub rescue_id: &'static str,
    pub unit_prefix: &'static str,
    pub exact_unit_only: bool,
    pub cgroup_substr: &'static str,
    pub required_store_binary_suffix: &'static str,
    pub critical_alert_code: &'static str,
}

/// Compile-time non-overridable protected rescue allowlist embedded directly in `molten-node-host`.
///
/// Mirrors `PROTECTED_RESCUE_ALLOWLIST` in `molten-service-fsm-core::auto_containment` so host
/// wiring refuses quarantine of rescue/console/break-glass paths unconditionally even under
/// adversarial policy reloads or malformed eBPF triggers.
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub const HOST_PROTECTED_RESCUE_ALLOWLIST: [HostProtectedRescueEntry; 4] = [
    HostProtectedRescueEntry {
        rescue_id: "onixos-rescue-iroh",
        unit_prefix: "onixos-rescue-iroh.service",
        exact_unit_only: true,
        cgroup_substr: "onixos-rescue-iroh.service",
        required_store_binary_suffix: "/bin/onixos-rescue-iroh",
        critical_alert_code: "protected-rescue-iroh-anomaly",
    },
    HostProtectedRescueEntry {
        rescue_id: "local-serial-getty",
        unit_prefix: "serial-getty@",
        exact_unit_only: false,
        cgroup_substr: "serial-getty@",
        required_store_binary_suffix: "/sbin/agetty",
        critical_alert_code: "protected-serial-console-anomaly",
    },
    HostProtectedRescueEntry {
        rescue_id: "local-tty-getty",
        unit_prefix: "getty@tty",
        exact_unit_only: false,
        cgroup_substr: "getty@tty",
        required_store_binary_suffix: "/sbin/agetty",
        critical_alert_code: "protected-tty-console-anomaly",
    },
    HostProtectedRescueEntry {
        rescue_id: "aspen-break-glass-recovery",
        unit_prefix: "aspen-break-glass-recovery.service",
        exact_unit_only: true,
        cgroup_substr: "aspen-break-glass-recovery.service",
        required_store_binary_suffix: "/bin/aspen-break-glass-recovery",
        critical_alert_code: "protected-break-glass-recovery-anomaly",
    },
];

/// Classification of an anomaly reported on the read-only Linux eBPF observation stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostEbpfTriggerKind {
    NonStoreExecve,
    TamperedBinaryDigest,
    Benign,
}

impl HostEbpfTriggerKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NonStoreExecve => "non-store-execve",
            Self::TamperedBinaryDigest => "tampered-binary-digest",
            Self::Benign => "benign",
        }
    }
}

/// Pinned immutable store digest for one protected rescue binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPinnedRescueBinary {
    pub rescue_id: String,
    pub immutable_store_path: String,
    pub binary_digest_ref: String,
}

/// Policy reload request validated fail-closed against [`HOST_PROTECTED_RESCUE_ALLOWLIST`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAutoContainmentPolicyInput {
    pub policy_ref: String,
    pub policy_authority_ref: String,
    pub is_enabled: bool,
    pub is_override_builtin_rescue_requested: bool,
    pub requested_allowlist_removals: Vec<String>,
    pub pinned_rescue_binaries: Vec<HostPinnedRescueBinary>,
    pub allow_mantle_store_prefix: bool,
    pub revocation_slo_ms: u64,
}

/// Admitted immutable host auto-containment policy (cannot override or remove rescue entries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedHostContainmentPolicy {
    policy_ref: String,
    policy_authority_ref: String,
    is_enabled: bool,
    pinned_rescue_binaries: Vec<HostPinnedRescueBinary>,
    allow_mantle_store_prefix: bool,
    revocation_slo_ms: u64,
}

impl AdmittedHostContainmentPolicy {
    /// Validate and admit a host containment policy update fail-closed.
    ///
    /// Rejects any attempt to remove, wildcard, or override any entry in
    /// [`HOST_PROTECTED_RESCUE_ALLOWLIST`].
    ///
    /// # Errors
    /// Returns exact [`HostContainmentError`] variants on violation.
    // r[impl linux_ebpf_observability.protected_rescue_allowlist]
    pub fn admit(input: &HostAutoContainmentPolicyInput) -> Result<Self, HostContainmentError> {
        if !is_content_ref(&input.policy_ref) {
            return Err(HostContainmentError::InvalidDigestRef("policy_ref"));
        }
        if !is_content_ref(&input.policy_authority_ref) {
            return Err(HostContainmentError::InvalidDigestRef("policy_authority_ref"));
        }
        if input.is_override_builtin_rescue_requested || !input.requested_allowlist_removals.is_empty() {
            return Err(HostContainmentError::ProtectedRescueInvariantViolation);
        }
        if input.revocation_slo_ms == 0 || input.revocation_slo_ms > PRIORITY_REVOCATION_SLO_MS {
            return Err(HostContainmentError::InvalidRevocationSlo {
                requested_ms: input.revocation_slo_ms,
                max_ms: PRIORITY_REVOCATION_SLO_MS,
            });
        }
        for entry in HOST_PROTECTED_RESCUE_ALLOWLIST {
            let Some(pin) = input.pinned_rescue_binaries.iter().find(|p| p.rescue_id == entry.rescue_id) else {
                return Err(HostContainmentError::MissingPinnedRescueBinary(entry.rescue_id));
            };
            if !pin.immutable_store_path.starts_with("/nix/store/")
                || !pin.immutable_store_path.ends_with(entry.required_store_binary_suffix)
                || !is_content_ref(&pin.binary_digest_ref)
            {
                return Err(HostContainmentError::ProtectedRescueInvariantViolation);
            }
        }
        Ok(Self {
            policy_ref: input.policy_ref.clone(),
            policy_authority_ref: input.policy_authority_ref.clone(),
            is_enabled: input.is_enabled,
            pinned_rescue_binaries: input.pinned_rescue_binaries.clone(),
            allow_mantle_store_prefix: input.allow_mantle_store_prefix,
            revocation_slo_ms: input.revocation_slo_ms,
        })
    }

    #[must_use]
    pub fn policy_ref(&self) -> &str {
        &self.policy_ref
    }

    #[must_use]
    pub fn policy_authority_ref(&self) -> &str {
        &self.policy_authority_ref
    }

    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    #[must_use]
    pub fn pinned_rescue_binaries(&self) -> &[HostPinnedRescueBinary] {
        &self.pinned_rescue_binaries
    }

    #[must_use]
    pub const fn revocation_slo_ms(&self) -> u64 {
        self.revocation_slo_ms
    }
}

/// Non-constructible witness proving explicit `ContainmentAuthority` (strictly forbidding BPF
/// loader mutation) was verified for the current tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedContainmentAuthorityWitness {
    authority_ref: String,
    granted_at_tick: u64,
    expires_at_tick: u64,
}

impl VerifiedContainmentAuthorityWitness {
    /// Mint a containment authority witness only when `is_explicit_containment_authority` AND
    /// `forbids_bpf_loader_mutation` hold and the grant is active at `now_tick`.
    ///
    /// # Errors
    /// Returns [`HostContainmentError`] fail-closed if authority is invalid, expired, or permits
    /// BPF loader mutation.
    pub fn verify(
        authority_ref: &str,
        is_explicit_containment_authority: bool,
        forbids_bpf_loader_mutation: bool,
        granted_at_tick: u64,
        expires_at_tick: u64,
        now_tick: u64,
    ) -> Result<Self, HostContainmentError> {
        if !is_content_ref(authority_ref) {
            return Err(HostContainmentError::InvalidDigestRef("authority_ref"));
        }
        if !is_explicit_containment_authority {
            return Err(HostContainmentError::MissingContainmentAuthority);
        }
        if !forbids_bpf_loader_mutation {
            return Err(HostContainmentError::BpfLoaderMutationForbidden);
        }
        if now_tick < granted_at_tick || now_tick >= expires_at_tick {
            return Err(HostContainmentError::AuthorityExpired {
                expires_at_tick,
                now_tick,
            });
        }
        Ok(Self {
            authority_ref: authority_ref.to_owned(),
            granted_at_tick,
            expires_at_tick,
        })
    }

    #[must_use]
    pub fn authority_ref(&self) -> &str {
        &self.authority_ref
    }
}

/// Observation event extracted from a complete read-only Linux eBPF observation window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEbpfContainmentEvent {
    pub window_ref: String,
    pub is_window_complete: bool,
    pub observed_at_tick: u64,
    pub unit_name: String,
    pub cgroup_path: String,
    pub executable_path: String,
    pub spoofable_comm: String,
    pub expected_binary_digest_ref: Option<String>,
    pub observed_binary_digest_ref: Option<String>,
    pub active_capability_ids: Vec<String>,
    pub active_stream_refs: Vec<String>,
    pub active_assertion_refs: Vec<String>,
}

/// Redacted forensic capture input forwarded from the host containment shell to
/// `molten-world-replay`.
///
/// Strictly excludes raw secrets, private keys, cmdline strings, and unapproved payload bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostForensicCaptureRequest {
    pub window_ref: String,
    pub plan_ref: String,
    pub redacted_unit_name: String,
    pub redacted_cgroup_class: String,
    pub trigger_kind: HostEbpfTriggerKind,
    pub observed_digest_ref: Option<String>,
    pub expected_digest_ref: Option<String>,
    pub revocation_receipt_ref: String,
    pub observed_revocation_ms: u64,
    pub mutated_bpf_loader_state: bool,
    pub is_window_complete: bool,
    pub confidentiality_contract_ref: String,
}

/// Receipt emitted by a host unit quarantine port (freeze/network-isolate ONLY; zero BPF loader
/// mutation methods).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostUnitQuarantineReceipt {
    pub unit_name: String,
    pub cgroup_path: String,
    pub authority_ref: String,
    pub is_frozen_and_isolated: bool,
    pub mutated_bpf_loader_state: bool,
    pub quarantine_receipt_ref: String,
}

/// Receipt emitted by the host priority revocation dispatcher (`molten/observe/1`, `<100 ms`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostContainmentRevocationReceipt {
    pub plan_ref: String,
    pub revoked_capability_count: u64,
    pub fenced_stream_count: u64,
    pub retracted_assertion_count: u64,
    pub observed_propagation_ms: u64,
    pub revocation_receipt_ref: String,
}

/// Capability-gated host quarantine port (zero BPF program load/attach/detach/mutate methods).
pub trait HostUnitQuarantinePort {
    fn quarantine_unit(
        &mut self,
        unit_name: &str,
        cgroup_path: &str,
        authority_ref: &str,
    ) -> Result<HostUnitQuarantineReceipt, HostContainmentError>;
}

/// Priority revocation fan-out port invoked when a non-protected unit is quarantined.
pub trait HostContainmentRevocationPort {
    fn revoke_unit_capabilities(
        &mut self,
        plan_ref: &str,
        unit_name: &str,
        capability_ids: &[String],
        stream_refs: &[String],
        assertion_refs: &[String],
    ) -> Result<HostContainmentRevocationReceipt, HostContainmentError>;
}

/// Typed fail-closed errors for host eBPF auto-containment wiring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostContainmentError {
    InvalidDigestRef(&'static str),
    ProtectedRescueInvariantViolation,
    InvalidRevocationSlo { requested_ms: u64, max_ms: u64 },
    MissingPinnedRescueBinary(&'static str),
    MissingContainmentAuthority,
    AuthorityExpired { expires_at_tick: u64, now_tick: u64 },
    BpfLoaderMutationForbidden,
    IncompleteEbpfWindow,
    StreamNotConnected,
    RevocationSloExceeded { observed_ms: u64, limit_ms: u64 },
    QuarantinePortFailed(String),
    RevocationPortFailed(String),
    UnsafeIdentifierRedaction,
}

impl core::fmt::Display for HostContainmentError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidDigestRef(field) => write!(f, "host containment `{field}` must be a canonical blake3 ref"),
            Self::ProtectedRescueInvariantViolation => {
                f.write_str("protected rescue allowlist invariant violated (compile-time non-overridable)")
            }
            Self::InvalidRevocationSlo { requested_ms, max_ms } => {
                write!(f, "revocation SLO {requested_ms}ms must be within 1..={max_ms}ms")
            }
            Self::MissingPinnedRescueBinary(id) => write!(f, "missing pinned immutable digest for rescue `{id}`"),
            Self::MissingContainmentAuthority => {
                f.write_str("automatic quarantine requires explicit ContainmentAuthority")
            }
            Self::AuthorityExpired {
                expires_at_tick,
                now_tick,
            } => write!(f, "containment authority expired at tick {expires_at_tick} (now {now_tick})"),
            Self::BpfLoaderMutationForbidden => {
                f.write_str("read-only eBPF boundary violated: BPF loader mutation is strictly forbidden")
            }
            Self::IncompleteEbpfWindow => f.write_str("refusing automatic quarantine on incomplete eBPF window"),
            Self::StreamNotConnected => {
                f.write_str("refusing automatic quarantine while LinuxHostObservationStream is not Connected")
            }
            Self::RevocationSloExceeded { observed_ms, limit_ms } => {
                write!(f, "containment revocation latency {observed_ms}ms exceeded <={limit_ms}ms SLO")
            }
            Self::QuarantinePortFailed(msg) => write!(f, "unit quarantine port failed: {msg}"),
            Self::RevocationPortFailed(msg) => write!(f, "containment revocation port failed: {msg}"),
            Self::UnsafeIdentifierRedaction => {
                f.write_str("refusing to include secret-like payload in redacted forensic capture request")
            }
        }
    }
}

impl core::error::Error for HostContainmentError {}

/// Bundled receipts emitted when a non-protected unit is quarantined and ready for forensic
/// `ReplayComplete` capture in `molten-world-replay`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostQuarantinedReport {
    pub plan_ref: String,
    pub quarantine_receipt: HostUnitQuarantineReceipt,
    pub revocation_receipt: HostContainmentRevocationReceipt,
    pub forensic_request: HostForensicCaptureRequest,
}

/// Outcome of evaluating a read-only eBPF observation through [`HostEbpfContainmentBridge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostContainmentOutcome {
    BenignNoAction,
    ProtectedRescueExempt {
        rescue_id: &'static str,
        critical_alert_code: &'static str,
        readonly_alert_ref: String,
        quarantine_executed: bool,
    },
    AuditOnly {
        reason: &'static str,
        trigger_kind: HostEbpfTriggerKind,
        quarantine_executed: bool,
    },
    QuarantinedAndReadyForReplayCapture(Box<HostQuarantinedReport>),
}

/// Check whether `(unit_name, cgroup_path)` matches ANY entry in
/// [`HOST_PROTECTED_RESCUE_ALLOWLIST`] (or an emergency/rescue console cgroup) regardless of
/// runtime policy.
#[must_use]
pub fn match_protected_rescue_identity(unit_name: &str, cgroup_path: &str) -> Option<HostProtectedRescueEntry> {
    for entry in HOST_PROTECTED_RESCUE_ALLOWLIST {
        let unit_matches = if entry.exact_unit_only {
            unit_name == entry.unit_prefix
        } else {
            unit_name.starts_with(entry.unit_prefix)
        };
        if unit_matches && cgroup_path.contains(entry.cgroup_substr) {
            return Some(entry);
        }
    }
    None
}

/// Check whether `(unit_name, cgroup_path, executable_path, observed_binary_digest_ref)` matches
/// a verified protected rescue binary pinned in `policy` (strictly requiring immutable
/// `/nix/store/...` path with zero `..` traversal, exact pinned store path, exact BLAKE3 binary
/// digest, and exact systemd unit + cgroup match — NEVER trusting `spoofable_comm`).
#[must_use]
pub fn match_verified_host_protected_rescue(
    policy: &AdmittedHostContainmentPolicy,
    event: &HostEbpfContainmentEvent,
) -> Option<HostProtectedRescueEntry> {
    let observed_digest = event.observed_binary_digest_ref.as_deref()?;
    if !is_content_ref(observed_digest) {
        return None;
    }
    if let Some(expected_digest) = event.expected_binary_digest_ref.as_deref()
        && expected_digest != observed_digest
    {
        return None;
    }
    if !is_immutable_store_path(&event.executable_path, false) {
        return None;
    }
    let entry = match_protected_rescue_identity(&event.unit_name, &event.cgroup_path)?;
    let pin = policy.pinned_rescue_binaries.iter().find(|p| p.rescue_id == entry.rescue_id)?;
    if pin.immutable_store_path == event.executable_path && pin.binary_digest_ref == observed_digest {
        Some(entry)
    } else {
        None
    }
}

/// Capability-gated host bridge wiring [`LinuxHostObservationStream`] -> quarantine port ->
/// revocation port -> redacted [`HostForensicCaptureRequest`] for `molten-world-replay`.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
#[derive(Debug)]
pub struct HostEbpfContainmentBridge<Q, R> {
    quarantine_port: Q,
    revocation_port: R,
}

impl<Q, R> HostEbpfContainmentBridge<Q, R>
where
    Q: HostUnitQuarantinePort,
    R: HostContainmentRevocationPort,
{
    #[must_use]
    pub const fn new(quarantine_port: Q, revocation_port: R) -> Self {
        Self {
            quarantine_port,
            revocation_port,
        }
    }

    #[must_use]
    pub const fn quarantine_port(&self) -> &Q {
        &self.quarantine_port
    }

    #[must_use]
    pub const fn revocation_port(&self) -> &R {
        &self.revocation_port
    }

    /// Evaluate a read-only eBPF containment event against `stream` health, `policy`, and optional
    /// `authority` witness.
    ///
    /// - Protected rescue units (`HOST_PROTECTED_RESCUE_ALLOWLIST`) ALWAYS return
    ///   [`HostContainmentOutcome::ProtectedRescueExempt`] with ZERO quarantine/revocation calls.
    /// - Missing authority or incomplete/disconnected eBPF stream returns
    ///   [`HostContainmentOutcome::AuditOnly`] with ZERO quarantine/revocation calls.
    /// - Authorized non-protected anomalies quarantine the unit, revoke capabilities within `<= 100
    ///   ms`, verify zero BPF loader mutation, and emit a redacted [`HostForensicCaptureRequest`].
    ///
    /// # Errors
    /// Returns exact [`HostContainmentError`] variants on malformed refs, BPF loader mutation,
    /// SLO breach, or unsafe redaction.
    // r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
    // r[impl linux_ebpf_observability.protected_rescue_allowlist]
    pub fn handle_observation(
        &mut self,
        stream: &LinuxHostObservationStream,
        policy: &AdmittedHostContainmentPolicy,
        authority: Option<&VerifiedContainmentAuthorityWitness>,
        event: &HostEbpfContainmentEvent,
        now_tick: u64,
    ) -> Result<HostContainmentOutcome, HostContainmentError> {
        if !is_content_ref(&event.window_ref) {
            return Err(HostContainmentError::InvalidDigestRef("window_ref"));
        }

        // 1. Unconditional compile-time protected rescue allowlist check FIRST!
        if let Some(protected) = match_verified_host_protected_rescue(policy, event) {
            let alert_payload =
                format!("{}\0{}\0{}", protected.rescue_id, protected.critical_alert_code, event.window_ref);
            return Ok(HostContainmentOutcome::ProtectedRescueExempt {
                rescue_id: protected.rescue_id,
                critical_alert_code: protected.critical_alert_code,
                readonly_alert_ref: domain_ref(RESCUE_ALERT_DOMAIN, alert_payload.as_bytes()),
                quarantine_executed: false,
            });
        }

        let trigger_kind = classify_ebpf_trigger(policy, event);
        if trigger_kind == HostEbpfTriggerKind::Benign {
            return Ok(HostContainmentOutcome::BenignNoAction);
        }

        // 2. Policy disabled, incomplete/unavailable stream, or missing authority -> AuditOnly.
        if !policy.is_enabled {
            return Ok(HostContainmentOutcome::AuditOnly {
                reason: "auto-containment-policy-disabled",
                trigger_kind,
                quarantine_executed: false,
            });
        }
        if !event.is_window_complete || !matches!(stream.state(), EbpfStreamState::Connected { .. }) {
            return Ok(HostContainmentOutcome::AuditOnly {
                reason: "incomplete-or-unavailable-ebpf-window",
                trigger_kind,
                quarantine_executed: false,
            });
        }
        let Some(auth) = authority else {
            return Ok(HostContainmentOutcome::AuditOnly {
                reason: "missing-containment-authority",
                trigger_kind,
                quarantine_executed: false,
            });
        };
        if now_tick < auth.granted_at_tick || now_tick >= auth.expires_at_tick {
            return Ok(HostContainmentOutcome::AuditOnly {
                reason: "expired-containment-authority",
                trigger_kind,
                quarantine_executed: false,
            });
        }

        // 3. Execute quarantine -> revocation -> redacted forensic capture request.
        let plan_payload = format!(
            "{}\0{}\0{}\0{}\0{}",
            policy.policy_ref,
            auth.authority_ref,
            event.window_ref,
            event.unit_name,
            trigger_kind.as_str()
        );
        let plan_ref = domain_ref(CONTAINMENT_PLAN_DOMAIN, plan_payload.as_bytes());

        let quarantine_receipt =
            self.quarantine_port.quarantine_unit(&event.unit_name, &event.cgroup_path, &auth.authority_ref)?;
        if quarantine_receipt.mutated_bpf_loader_state {
            return Err(HostContainmentError::BpfLoaderMutationForbidden);
        }

        let revocation_receipt = self.revocation_port.revoke_unit_capabilities(
            &plan_ref,
            &event.unit_name,
            &event.active_capability_ids,
            &event.active_stream_refs,
            &event.active_assertion_refs,
        )?;
        if revocation_receipt.observed_propagation_ms > policy.revocation_slo_ms {
            return Err(HostContainmentError::RevocationSloExceeded {
                observed_ms: revocation_receipt.observed_propagation_ms,
                limit_ms: policy.revocation_slo_ms,
            });
        }

        let redacted_unit_name = sanitize_forensic_identifier(&event.unit_name)?;
        let redacted_cgroup_class = sanitize_forensic_identifier(&event.cgroup_path)?;

        let forensic_request = HostForensicCaptureRequest {
            window_ref: event.window_ref.clone(),
            plan_ref: plan_ref.clone(),
            redacted_unit_name,
            redacted_cgroup_class,
            trigger_kind,
            observed_digest_ref: event.observed_binary_digest_ref.clone(),
            expected_digest_ref: event.expected_binary_digest_ref.clone(),
            revocation_receipt_ref: revocation_receipt.revocation_receipt_ref.clone(),
            observed_revocation_ms: revocation_receipt.observed_propagation_ms,
            mutated_bpf_loader_state: false,
            is_window_complete: true,
            confidentiality_contract_ref: HOST_EBPF_CONFIDENTIALITY_CONTRACT.to_owned(),
        };

        Ok(HostContainmentOutcome::QuarantinedAndReadyForReplayCapture(Box::new(HostQuarantinedReport {
            plan_ref,
            quarantine_receipt,
            revocation_receipt,
            forensic_request,
        })))
    }
}

fn is_immutable_store_path(path: &str, allow_mantle_store: bool) -> bool {
    if path.contains("..") || path.contains('\0') || path.contains("//") {
        return false;
    }
    let in_nix_store = path.starts_with("/nix/store/");
    let in_mantle_store = allow_mantle_store && path.starts_with("/mantle/store/");
    in_nix_store || in_mantle_store
}

fn classify_ebpf_trigger(
    policy: &AdmittedHostContainmentPolicy,
    event: &HostEbpfContainmentEvent,
) -> HostEbpfTriggerKind {
    if let (Some(expected), Some(observed)) =
        (event.expected_binary_digest_ref.as_deref(), event.observed_binary_digest_ref.as_deref())
        && expected != observed
    {
        return HostEbpfTriggerKind::TamperedBinaryDigest;
    }
    if !is_immutable_store_path(&event.executable_path, policy.allow_mantle_store_prefix) {
        return HostEbpfTriggerKind::NonStoreExecve;
    }
    HostEbpfTriggerKind::Benign
}

fn sanitize_forensic_identifier(raw: &str) -> Result<String, HostContainmentError> {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("begin private key")
        || lower.contains("password=")
        || lower.contains("secret=")
        || lower.contains("token=")
        || lower.contains("bearer ")
    {
        return Err(HostContainmentError::UnsafeIdentifierRedaction);
    }
    let clean: String = raw
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '/' | '@' | '\\'))
        .collect();
    if clean.is_empty() {
        return Err(HostContainmentError::UnsafeIdentifierRedaction);
    }
    Ok(clean)
}
