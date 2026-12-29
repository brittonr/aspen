//! Zero-network, zero-Raft local Break-Glass Recovery host adapter (`molten-node-host`).
//!
//! Structural isolation guarantee: `molten-node-host` links ZERO networking crates (`iroh`,
//! `tokio::net`) and ZERO Raft consensus crates. This adapter verifies local offline Break-Glass
//! Local Recovery drill & execution receipts, mints non-constructible
//! [`VerifiedBreakGlassDrillWitness`] tokens for the `Audit -> Enforce` rollout controller, and
//! queues tamper-evident local audit records via `cap-std` for delayed reconciliation onto
//! `molten/observe/1`.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]

use std::io::Write as _;

use cap_fs_ext::OpenOptionsFollowExt as _;
use molten_core::protocol_oracle::domain_ref;
use molten_core::protocol_oracle::is_content_ref;

/// Maximum permitted TTL in seconds for a local Break-Glass Recovery capability (`<= 15m`).
pub const MAX_BREAK_GLASS_RECOVERY_TTL_SECS: u64 = 900;
/// Filename inside the capability-rooted host state directory holding pending local break-glass
/// audit records queued for delayed `molten/observe/1` reconciliation.
pub const HOST_BREAK_GLASS_PENDING_LOG: &str = "break-glass-pending-observe.log";

const BREAK_GLASS_DRILL_WITNESS_DOMAIN: &str = "molten.host.break-glass-drill-witness.v1";

/// Mechanism used during an offline Break-Glass Local Recovery execution or drill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostBreakGlassRecoveryKind {
    OfflineTwoOfFourShares,
    PhysicalHardwareKeyConsole,
}

impl HostBreakGlassRecoveryKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OfflineTwoOfFourShares => "offline-2-of-4-shares",
            Self::PhysicalHardwareKeyConsole => "physical-hardware-key-console",
        }
    }
}

/// Canonical receipt emitted by an offline Break-Glass Local Recovery drill or execution
/// (`aspen-vault` / `molten-vault-shell`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostBreakGlassDrillReceipt {
    pub node_id: String,
    pub target_generation: u64,
    pub recovery_kind: HostBreakGlassRecoveryKind,
    pub requires_network: bool,
    pub requires_raft_quorum: bool,
    pub capability_ttl_secs: u64,
    pub is_delegable: bool,
    pub completed_at_tick: u64,
    pub audit_receipt_ref: String,
    pub capability_receipt_ref: String,
}

/// Typed fail-closed errors returned when verifying or persisting local Break-Glass receipts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostBreakGlassError {
    EmptyNodeId,
    InvalidGeneration,
    NetworkDependencyForbidden,
    RaftQuorumDependencyForbidden,
    OverTtlCeiling { requested_ttl_secs: u64, max_ttl_secs: u64 },
    ZeroTtlForbidden,
    DelegationForbidden,
    InvalidAuditReceiptRef,
    InvalidCapabilityReceiptRef,
    GenerationMismatch { expected: u64, actual: u64 },
    NodeIdMismatch { expected: String, actual: String },
    PersistenceFailed(String),
}

impl core::fmt::Display for HostBreakGlassError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptyNodeId => f.write_str("break-glass receipt node_id must not be empty"),
            Self::InvalidGeneration => f.write_str("break-glass receipt target_generation must be positive"),
            Self::NetworkDependencyForbidden => {
                f.write_str("break-glass local recovery MUST require zero network connectivity")
            }
            Self::RaftQuorumDependencyForbidden => {
                f.write_str("break-glass local recovery MUST require zero Raft quorum")
            }
            Self::OverTtlCeiling {
                requested_ttl_secs,
                max_ttl_secs,
            } => write!(f, "break-glass capability TTL {requested_ttl_secs}s exceeds <= {max_ttl_secs}s ceiling"),
            Self::ZeroTtlForbidden => f.write_str("break-glass capability TTL must be positive"),
            Self::DelegationForbidden => f.write_str("break-glass recovery capability MUST be non-delegable"),
            Self::InvalidAuditReceiptRef => f.write_str("break-glass audit_receipt_ref must be a canonical blake3 ref"),
            Self::InvalidCapabilityReceiptRef => {
                f.write_str("break-glass capability_receipt_ref must be a canonical blake3 ref")
            }
            Self::GenerationMismatch { expected, actual } => {
                write!(f, "break-glass drill generation mismatch: expected {expected}, got {actual}")
            }
            Self::NodeIdMismatch { expected, actual } => {
                write!(f, "break-glass drill node_id mismatch: expected `{expected}`, got `{actual}`")
            }
            Self::PersistenceFailed(msg) => write!(f, "break-glass local audit persistence failed: {msg}"),
        }
    }
}

impl core::error::Error for HostBreakGlassError {}

/// Non-constructible witness proving an offline, zero-network, zero-Raft Break-Glass Local
/// Recovery drill verified cleanly for `(node_id, target_generation)`.
///
/// Private fields and zero `Deserialize` ensure callers cannot forge drill evidence when
/// promoting a host from `Audit` to `Enforce`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedBreakGlassDrillWitness {
    node_id: String,
    target_generation: u64,
    recovery_kind: HostBreakGlassRecoveryKind,
    completed_at_tick: u64,
    audit_receipt_ref: String,
    witness_digest_ref: String,
}

impl VerifiedBreakGlassDrillWitness {
    #[must_use]
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    #[must_use]
    pub const fn target_generation(&self) -> u64 {
        self.target_generation
    }

    #[must_use]
    pub const fn recovery_kind(&self) -> HostBreakGlassRecoveryKind {
        self.recovery_kind
    }

    #[must_use]
    pub const fn completed_at_tick(&self) -> u64 {
        self.completed_at_tick
    }

    #[must_use]
    pub fn audit_receipt_ref(&self) -> &str {
        &self.audit_receipt_ref
    }

    #[must_use]
    pub fn witness_digest_ref(&self) -> &str {
        &self.witness_digest_ref
    }
}

/// Local-only Break-Glass host adapter operating with ZERO network and ZERO Raft consensus quorum.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
#[derive(Debug)]
pub struct HostBreakGlassLocalAdapter {
    node_id: String,
    state_dir: Option<cap_std::fs::Dir>,
    pending_reconciliation_refs: Vec<String>,
}

impl HostBreakGlassLocalAdapter {
    #[must_use]
    pub fn new(node_id: impl Into<String>, state_dir: Option<cap_std::fs::Dir>) -> Self {
        Self {
            node_id: node_id.into(),
            state_dir,
            pending_reconciliation_refs: Vec::new(),
        }
    }

    /// Structural guarantee: this adapter performs zero network I/O.
    #[must_use]
    pub const fn requires_network(&self) -> bool {
        false
    }

    /// Structural guarantee: this adapter requires zero Raft consensus quorum.
    #[must_use]
    pub const fn requires_raft_quorum(&self) -> bool {
        false
    }

    #[must_use]
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    #[must_use]
    pub fn pending_reconciliation_refs(&self) -> &[String] {
        &self.pending_reconciliation_refs
    }

    /// Verify a local offline Break-Glass drill/recovery receipt against `(node_id,
    /// expected_generation)`, queue its audit digest for delayed `molten/observe/1`
    /// reconciliation, and mint a non-constructible [`VerifiedBreakGlassDrillWitness`].
    ///
    /// # Errors
    /// Returns [`HostBreakGlassError`] fail-closed if the receipt requires network or Raft,
    /// exceeds `<= 900s` TTL, allows delegation, carries invalid `blake3:` refs, or mismatches the
    /// host `node_id` or `expected_generation`.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn verify_and_record_drill(
        &mut self,
        receipt: &HostBreakGlassDrillReceipt,
        expected_generation: u64,
    ) -> Result<VerifiedBreakGlassDrillWitness, HostBreakGlassError> {
        let witness = verify_break_glass_drill_receipt(receipt, &self.node_id, expected_generation)?;
        self.append_pending_reconciliation_line(&witness)?;
        self.pending_reconciliation_refs.push(witness.audit_receipt_ref.clone());
        Ok(witness)
    }

    /// Drain queued local break-glass audit refs after network connectivity returns and
    /// `molten/observe/1` reconciliation succeeds.
    pub fn drain_reconciled_refs(&mut self) -> Vec<String> {
        core::mem::take(&mut self.pending_reconciliation_refs)
    }

    fn append_pending_reconciliation_line(
        &self,
        witness: &VerifiedBreakGlassDrillWitness,
    ) -> Result<(), HostBreakGlassError> {
        let Some(dir) = &self.state_dir else {
            return Ok(());
        };
        let mut opts = cap_std::fs::OpenOptions::new();
        opts.create(true).append(true).follow(cap_fs_ext::FollowSymlinks::No);
        let mut file = dir
            .open_with(HOST_BREAK_GLASS_PENDING_LOG, &opts)
            .map_err(|err| HostBreakGlassError::PersistenceFailed(err.to_string()))?;
        writeln!(
            file,
            "node={} gen={} kind={} audit={} witness={}",
            witness.node_id,
            witness.target_generation,
            witness.recovery_kind.as_str(),
            witness.audit_receipt_ref,
            witness.witness_digest_ref
        )
        .map_err(|err| HostBreakGlassError::PersistenceFailed(err.to_string()))?;
        file.sync_all().map_err(|err| HostBreakGlassError::PersistenceFailed(err.to_string()))?;
        Ok(())
    }
}

/// Pure validation of a [`HostBreakGlassDrillReceipt`], minting a non-constructible
/// [`VerifiedBreakGlassDrillWitness`] only when every anti-lockout invariant holds.
///
/// # Errors
/// Returns exact [`HostBreakGlassError`] variants on any violation.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn verify_break_glass_drill_receipt(
    receipt: &HostBreakGlassDrillReceipt,
    expected_node_id: &str,
    expected_generation: u64,
) -> Result<VerifiedBreakGlassDrillWitness, HostBreakGlassError> {
    if receipt.node_id.trim().is_empty() {
        return Err(HostBreakGlassError::EmptyNodeId);
    }
    if receipt.target_generation == 0 {
        return Err(HostBreakGlassError::InvalidGeneration);
    }
    if receipt.requires_network {
        return Err(HostBreakGlassError::NetworkDependencyForbidden);
    }
    if receipt.requires_raft_quorum {
        return Err(HostBreakGlassError::RaftQuorumDependencyForbidden);
    }
    if receipt.capability_ttl_secs == 0 {
        return Err(HostBreakGlassError::ZeroTtlForbidden);
    }
    if receipt.capability_ttl_secs > MAX_BREAK_GLASS_RECOVERY_TTL_SECS {
        return Err(HostBreakGlassError::OverTtlCeiling {
            requested_ttl_secs: receipt.capability_ttl_secs,
            max_ttl_secs: MAX_BREAK_GLASS_RECOVERY_TTL_SECS,
        });
    }
    if receipt.is_delegable {
        return Err(HostBreakGlassError::DelegationForbidden);
    }
    if !is_content_ref(&receipt.audit_receipt_ref) {
        return Err(HostBreakGlassError::InvalidAuditReceiptRef);
    }
    if !is_content_ref(&receipt.capability_receipt_ref) {
        return Err(HostBreakGlassError::InvalidCapabilityReceiptRef);
    }
    if receipt.node_id != expected_node_id {
        return Err(HostBreakGlassError::NodeIdMismatch {
            expected: expected_node_id.to_owned(),
            actual: receipt.node_id.clone(),
        });
    }
    if receipt.target_generation != expected_generation {
        return Err(HostBreakGlassError::GenerationMismatch {
            expected: expected_generation,
            actual: receipt.target_generation,
        });
    }

    let payload = format!(
        "{}\0{}\0{}\0{}\0{}\0{}",
        receipt.node_id,
        receipt.target_generation,
        receipt.recovery_kind.as_str(),
        receipt.completed_at_tick,
        receipt.audit_receipt_ref,
        receipt.capability_receipt_ref
    );
    let witness_digest_ref = domain_ref(BREAK_GLASS_DRILL_WITNESS_DOMAIN, payload.as_bytes());
    Ok(VerifiedBreakGlassDrillWitness {
        node_id: receipt.node_id.clone(),
        target_generation: receipt.target_generation,
        recovery_kind: receipt.recovery_kind,
        completed_at_tick: receipt.completed_at_tick,
        audit_receipt_ref: receipt.audit_receipt_ref.clone(),
        witness_digest_ref,
    })
}
