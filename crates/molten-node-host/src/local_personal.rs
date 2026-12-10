//! Zero-ceremony single-node personal-vault host profile (`LocalPersonalNode`).
//!
//! Provides local-first personal hosts with:
//! 1. Auto-bootstrapped `0600` user-owned local UCAN trust root persisted atomically in the
//!    `Secrets` namespace (crash-safe, symlink-refusing, strict `0600` mode verification on
//!    reopen).
//! 2. Kernel `SO_PEERCRED` peer-UID verification and short-lived session-scoped UCAN credential
//!    delegation bound to the exact `fabric-port-descriptor-v1` registry contract shared with
//!    clustered `node_service_host::installed::Owner`.
//! 3. Single-node deterministic logical-tick clock persisted atomically in the `Ledger` namespace
//!    with zero Raft quorum wait (`< 50 ms` cold start).
//! 4. Clean handoff descriptor (`ClusterUpgradeHandoff`) to upgrade onto operator-signed
//!    `service-host-trust` without changing port descriptors.

use std::collections::BTreeSet;
use std::io::Read;
use std::time::Duration;
use std::time::Instant;

use molten_core::fabric::FabricPortBinding;
use molten_core::fabric::FabricPortDescriptor;
use molten_core::fabric::FabricPortRegistry;
use molten_core::fabric::FabricPortRequirement;
use molten_core::fabric::build_fabric_port_registry;
use molten_core::fabric::resolve_fabric_port_binding;
use molten_core::protocol_oracle::domain_ref;
use molten_core::protocol_oracle::is_content_ref;

use crate::error::Failure;
use crate::error::FailureClass;
use crate::error::Result;
use crate::node_state::DirectoryRoot;
use crate::node_state::FileObservation;
use crate::node_state::RelativePath;
use crate::node_state::Scope;

const TRUST_ROOT_FILE: &str = "local-personal-trust-root.v1";
const LOGICAL_TICK_FILE: &str = "local-personal-logical-tick.v1";
const SECRET_MODE: u32 = 0o600;
const TRUST_ROOT_SECRET_BYTES: usize = 32;
const MAX_TRUST_ROOT_FILE_BYTES: u64 = 512;
const MAX_TICK_FILE_BYTES: u64 = 128;
const MAX_SCOPES_PER_SESSION: usize = 64;
const TRUST_ROOT_DOMAIN: &str = "onixresearch.molten.local-personal.trust-root.v1";
const SESSION_UCAN_DOMAIN: &str = "onixresearch.molten.local-personal.session-ucan.v1";
const UPGRADE_HANDOFF_DOMAIN: &str = "onixresearch.molten.local-personal.cluster-upgrade.v1";

/// Configuration for opening a [`LocalPersonalNode`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPersonalNodeConfig {
    /// Stable local node identifier (non-empty).
    pub node_id: String,
    /// Local POSIX UID permitted to receive `SO_PEERCRED`-delegated session
    /// credentials. When `None`, derived fail-closed from the trust-root file owner.
    pub owner_uid: Option<u32>,
    /// Positive logical-tick TTL for each delegated session UCAN credential.
    pub session_ttl_ticks: u64,
    /// Exact `fabric-port-descriptor-v1` descriptors admitted on this personal node.
    /// Validated via `molten_core::fabric::build_fabric_port_registry`, sharing
    /// the identical port contract as clustered `node_service_host::installed::Owner`.
    pub port_descriptors: Vec<FabricPortDescriptor>,
}

/// Short-lived session-scoped UCAN delegation minted by [`LocalPersonalNode`]
/// after verifying a local peer via `SO_PEERCRED`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionUcanDelegation {
    /// Canonical BLAKE3 token reference MAC'd under the local `0600` trust root.
    pub token_ref: String,
    /// Canonical BLAKE3 reference of the issuing local personal trust root.
    pub trust_root_ref: String,
    /// Local node ID.
    pub node_id: String,
    /// Kernel-verified POSIX UID bound to this session credential.
    pub bound_uid: u32,
    /// Exact resolved `fabric-port-descriptor-v1` binding.
    pub binding: FabricPortBinding,
    /// Explicit, sorted, non-empty authorized scope set.
    pub scopes: Vec<String>,
    /// Inclusive logical tick at issuance.
    pub issued_at_tick: u64,
    /// Exclusive logical tick expiry.
    pub expires_at_tick: u64,
    /// Monotonic per-node session nonce.
    pub session_nonce: u64,
}

/// Explicit handoff descriptor emitted when upgrading a [`LocalPersonalNode`]
/// to full operator-signed cluster admission (`service-host-trust`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterUpgradeHandoff {
    pub handoff_ref: String,
    pub node_id: String,
    pub prior_local_trust_root_ref: String,
    pub cluster_trust_ref: String,
    pub logical_tick: u64,
    pub descriptors: Vec<FabricPortDescriptor>,
}

/// Startup telemetry recorded when [`LocalPersonalNode::open`] completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColdStartMetrics {
    /// Elapsed wall-clock duration of node open (target: `< 50 ms`, zero Raft wait).
    pub elapsed: Duration,
    /// Whether this open bootstrapped a brand-new `0600` local trust root.
    pub bootstrapped_trust_root: bool,
    /// Whether an existing logical tick was recovered from durable ledger state.
    pub recovered_logical_tick: bool,
    /// Always `0` for `LocalPersonalNode` (single-node, zero Raft quorum wait).
    pub raft_quorum_wait_ms: u64,
}

/// Zero-ceremony single-node personal-vault host profile.
pub struct LocalPersonalNode {
    node_id: String,
    owner_uid: u32,
    session_ttl_ticks: u64,
    trust_root_secret: [u8; TRUST_ROOT_SECRET_BYTES],
    trust_root_ref: String,
    logical_tick: u64,
    next_session_nonce: u64,
    ledger_scope: Scope,
    port_registry: FabricPortRegistry,
    revoked_tokens: BTreeSet<String>,
    startup_metrics: ColdStartMetrics,
}

impl std::fmt::Debug for LocalPersonalNode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LocalPersonalNode")
            .field("node_id", &self.node_id)
            .field("owner_uid", &self.owner_uid)
            .field("trust_root_ref", &self.trust_root_ref)
            .field("logical_tick", &self.logical_tick)
            .field("port_count", &self.port_registry.descriptors().len())
            .field("revoked_count", &self.revoked_tokens.len())
            .finish_non_exhaustive()
    }
}

impl LocalPersonalNode {
    /// Open or bootstrap a single-node personal-vault host profile under `root`.
    ///
    /// Performs zero Raft quorum wait, enforces strict `0600` permissions on the
    /// local UCAN trust root, validates all `fabric-port-descriptor-v1` entries
    /// fail-closed, and recovers any persisted logical tick monotonically.
    pub fn open(root: &DirectoryRoot, config: LocalPersonalNodeConfig) -> Result<Self> {
        let started = Instant::now();
        validate_node_id(&config.node_id)?;
        if config.session_ttl_ticks == 0 {
            return Err(Failure::invalid_harness("local personal node session_ttl_ticks must be positive"));
        }

        let port_registry = build_fabric_port_registry(&config.port_descriptors).map_err(|issues| {
            Failure::invalid_harness(format!("fabric-port-descriptor-v1 registry validation failed: {issues:?}"))
        })?;

        let secrets_scope = root.secrets()?;
        let ledger_scope = root.ledger()?;
        let (trust_root_secret, trust_root_ref, bootstrapped_trust_root, detected_uid) =
            load_or_bootstrap_trust_root(&secrets_scope)?;
        let owner_uid = match config.owner_uid {
            Some(uid) => uid,
            None => detected_uid.ok_or_else(|| {
                Failure::classified(
                    FailureClass::CapabilityUnavailable,
                    "unable to determine local personal node owner UID",
                )
            })?,
        };
        let (logical_tick, recovered_logical_tick) = load_or_init_logical_tick(&ledger_scope)?;

        let startup_metrics = ColdStartMetrics {
            elapsed: started.elapsed(),
            bootstrapped_trust_root,
            recovered_logical_tick,
            raft_quorum_wait_ms: 0,
        };

        Ok(Self {
            node_id: config.node_id,
            owner_uid,
            session_ttl_ticks: config.session_ttl_ticks,
            trust_root_secret,
            trust_root_ref,
            logical_tick,
            next_session_nonce: 1,
            ledger_scope,
            port_registry,
            revoked_tokens: BTreeSet::new(),
            startup_metrics,
        })
    }

    /// Node identifier.
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    /// Authorized local POSIX owner UID.
    pub fn owner_uid(&self) -> u32 {
        self.owner_uid
    }

    /// Canonical BLAKE3 reference of the `0600` local UCAN trust root.
    pub fn trust_root_ref(&self) -> &str {
        &self.trust_root_ref
    }

    /// Current deterministic single-node logical tick.
    pub fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    /// Admitted `fabric-port-descriptor-v1` registry shared with clustered hosts.
    pub fn port_registry(&self) -> &FabricPortRegistry {
        &self.port_registry
    }

    /// Cold-start timing and bootstrap/recovery metrics.
    pub fn startup_metrics(&self) -> ColdStartMetrics {
        self.startup_metrics
    }

    /// Advance the deterministic single-node logical tick by 1 and persist it
    /// atomically so restarts never roll back logical time.
    pub fn advance_tick(&mut self) -> Result<u64> {
        let next = self
            .logical_tick
            .checked_add(1)
            .ok_or_else(|| Failure::invalid_harness("local personal node logical tick overflow"))?;
        persist_logical_tick(&self.ledger_scope, next)?;
        self.logical_tick = next;
        Ok(next)
    }

    /// Delegate a short-lived session UCAN credential to a local Unix socket
    /// peer after reading and verifying kernel `SO_PEERCRED`.
    #[cfg(unix)]
    pub fn delegate_unix_peer(
        &mut self,
        stream: &std::os::unix::net::UnixStream,
        requirement: &FabricPortRequirement,
        scopes: &[String],
    ) -> Result<SessionUcanDelegation> {
        let cred = stream.peer_cred().map_err(|error| {
            Failure::classified(FailureClass::CapabilityUnavailable, format!("SO_PEERCRED lookup failed: {error}"))
        })?;
        self.delegate_for_uid(cred.uid, requirement, scopes)
    }

    /// Delegate a short-lived session UCAN credential for an already-observed
    /// kernel peer UID (`SO_PEERCRED`). Fails closed if `peer_uid != owner_uid`,
    /// scopes are empty/excessive, or the requested port violates
    /// `fabric-port-descriptor-v1` admission rules.
    pub fn delegate_for_uid(
        &mut self,
        peer_uid: u32,
        requirement: &FabricPortRequirement,
        scopes: &[String],
    ) -> Result<SessionUcanDelegation> {
        if peer_uid != self.owner_uid {
            return Err(Failure::classified(
                FailureClass::CapabilityUnavailable,
                format!("SO_PEERCRED UID {peer_uid} does not match local personal node owner UID {}", self.owner_uid),
            ));
        }
        let normalized_scopes = normalize_scopes(scopes)?;
        let binding = resolve_fabric_port_binding(&self.port_registry, requirement).map_err(|issues| {
            Failure::invalid_harness(format!("fabric-port-descriptor-v1 binding refused: {issues:?}"))
        })?;

        let issued_at_tick = self.advance_tick()?;
        let expires_at_tick = issued_at_tick
            .checked_add(self.session_ttl_ticks)
            .ok_or_else(|| Failure::invalid_harness("session UCAN expiry tick overflow"))?;
        let session_nonce = self.next_session_nonce;
        self.next_session_nonce = self
            .next_session_nonce
            .checked_add(1)
            .ok_or_else(|| Failure::invalid_harness("session nonce overflow"))?;

        let token_ref = compute_session_token_ref(
            &self.trust_root_secret,
            &self.node_id,
            peer_uid,
            &binding,
            &normalized_scopes,
            issued_at_tick,
            expires_at_tick,
            session_nonce,
        );

        Ok(SessionUcanDelegation {
            token_ref,
            trust_root_ref: self.trust_root_ref.clone(),
            node_id: self.node_id.clone(),
            bound_uid: peer_uid,
            binding,
            scopes: normalized_scopes,
            issued_at_tick,
            expires_at_tick,
            session_nonce,
        })
    }

    /// Verify a presented [`SessionUcanDelegation`] fail-closed against the
    /// current logical tick, `SO_PEERCRED` peer UID, revocation set, and local
    /// `0600` trust root MAC.
    pub fn verify_session(&self, delegation: &SessionUcanDelegation, peer_uid: u32) -> Result<()> {
        if delegation.trust_root_ref != self.trust_root_ref || delegation.node_id != self.node_id {
            return Err(Failure::classified(
                FailureClass::CapabilityUnavailable,
                "session UCAN trust root or node id mismatch",
            ));
        }
        if delegation.bound_uid != peer_uid || peer_uid != self.owner_uid {
            return Err(Failure::classified(
                FailureClass::CapabilityUnavailable,
                format!("session UCAN UID mismatch: bound {}, peer {peer_uid}", delegation.bound_uid),
            ));
        }
        if self.revoked_tokens.contains(&delegation.token_ref) {
            return Err(Failure::classified(
                FailureClass::CapabilityUnavailable,
                "session UCAN credential has been revoked",
            ));
        }
        if self.logical_tick < delegation.issued_at_tick || self.logical_tick >= delegation.expires_at_tick {
            return Err(Failure::classified(
                FailureClass::CapabilityUnavailable,
                format!(
                    "session UCAN expired or not yet valid at logical tick {} (valid {}..{})",
                    self.logical_tick, delegation.issued_at_tick, delegation.expires_at_tick
                ),
            ));
        }
        let expected = compute_session_token_ref(
            &self.trust_root_secret,
            &self.node_id,
            delegation.bound_uid,
            &delegation.binding,
            &delegation.scopes,
            delegation.issued_at_tick,
            delegation.expires_at_tick,
            delegation.session_nonce,
        );
        if expected != delegation.token_ref {
            return Err(Failure::classified(
                FailureClass::CapabilityUnavailable,
                "session UCAN token verification failed",
            ));
        }
        Ok(())
    }

    /// Revoke a previously delegated session UCAN token immediately.
    pub fn revoke_session(&mut self, token_ref: &str) {
        self.revoked_tokens.insert(token_ref.to_owned());
    }

    /// Emit a canonical upgrade handoff binding this node's exact admitted
    /// `fabric-port-descriptor-v1` contracts to an operator-signed cluster
    /// `service-host-trust` reference.
    pub fn export_cluster_upgrade_handoff(&self, cluster_trust_ref: &str) -> Result<ClusterUpgradeHandoff> {
        if !is_content_ref(cluster_trust_ref) {
            return Err(Failure::invalid_harness("cluster_trust_ref must be a canonical blake3 ref"));
        }
        let descriptors = self.port_registry.descriptors().to_vec();
        let mut payload = Vec::new();
        push_field(&mut payload, self.node_id.as_bytes());
        push_field(&mut payload, self.trust_root_ref.as_bytes());
        push_field(&mut payload, cluster_trust_ref.as_bytes());
        payload.extend_from_slice(&self.logical_tick.to_be_bytes());
        for descriptor in &descriptors {
            push_field(&mut payload, descriptor.port_id.as_bytes());
            push_field(&mut payload, descriptor.version.as_bytes());
            push_field(&mut payload, descriptor.implementation_profile.as_bytes());
        }
        let handoff_ref = domain_ref(UPGRADE_HANDOFF_DOMAIN, &payload);
        Ok(ClusterUpgradeHandoff {
            handoff_ref,
            node_id: self.node_id.clone(),
            prior_local_trust_root_ref: self.trust_root_ref.clone(),
            cluster_trust_ref: cluster_trust_ref.to_owned(),
            logical_tick: self.logical_tick,
            descriptors,
        })
    }
}

fn validate_node_id(node_id: &str) -> Result<()> {
    if node_id.trim().is_empty() || node_id.len() > 128 {
        return Err(Failure::invalid_harness("local personal node_id must be 1..=128 non-blank characters"));
    }
    if !node_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')) {
        return Err(Failure::invalid_harness("local personal node_id contains invalid characters"));
    }
    Ok(())
}

fn normalize_scopes(scopes: &[String]) -> Result<Vec<String>> {
    if scopes.is_empty() || scopes.len() > MAX_SCOPES_PER_SESSION {
        return Err(Failure::invalid_harness(format!(
            "session UCAN delegation requires 1..={MAX_SCOPES_PER_SESSION} explicit scopes"
        )));
    }
    let mut set = BTreeSet::new();
    for scope in scopes {
        if scope.trim().is_empty() || scope.contains('\n') || scope.contains('\0') {
            return Err(Failure::invalid_harness("session UCAN scope must be non-empty single-line text"));
        }
        set.insert(scope.clone());
    }
    Ok(set.into_iter().collect())
}

fn load_or_bootstrap_trust_root(
    secrets_scope: &Scope,
) -> Result<([u8; TRUST_ROOT_SECRET_BYTES], String, bool, Option<u32>)> {
    let path = RelativePath::parse(TRUST_ROOT_FILE)?;
    match secrets_scope.observe_file(&path)? {
        FileObservation::Missing => {
            let secret = read_os_entropy()?;
            let root_ref = domain_ref(TRUST_ROOT_DOMAIN, &secret);
            let encoded = format!("{}\n{root_ref}\n", encode_hex(&secret));
            secrets_scope.write_new_restricted(&path, encoded.as_bytes(), SECRET_MODE)?;
            let uid = read_file_owner_uid(secrets_scope, &path)?;
            Ok((secret, root_ref, true, uid))
        }
        FileObservation::NonRegular(kind) => Err(Failure::invalid_harness(format!(
            "local personal trust root must be a regular file, found {kind:?}"
        ))),
        FileObservation::Regular(handle) => {
            if let Some(mode) = handle.unix_mode()
                && (mode & 0o077) != 0
            {
                return Err(Failure::invalid_harness(format!(
                    "local personal trust root has overly permissive mode {:o}; expected 0600",
                    mode & 0o777
                )));
            }
            let raw = handle.read_bounded(MAX_TRUST_ROOT_FILE_BYTES)?;
            let text = std::str::from_utf8(&raw)
                .map_err(|_| Failure::invalid_harness("local personal trust root is not UTF-8"))?;
            let mut lines = text.lines();
            let secret_hex =
                lines.next().ok_or_else(|| Failure::invalid_harness("local personal trust root missing secret"))?;
            let stored_ref =
                lines.next().ok_or_else(|| Failure::invalid_harness("local personal trust root missing ref"))?;
            if lines.next().is_some() {
                return Err(Failure::invalid_harness("local personal trust root has unexpected trailing lines"));
            }
            let secret = decode_hex_32(secret_hex)?;
            let expected_ref = domain_ref(TRUST_ROOT_DOMAIN, &secret);
            if stored_ref != expected_ref {
                return Err(Failure::invalid_harness("local personal trust root ref integrity mismatch"));
            }
            let uid = read_file_owner_uid(secrets_scope, &path)?;
            Ok((secret, expected_ref, false, uid))
        }
    }
}

fn read_file_owner_uid(scope: &Scope, path: &RelativePath) -> Result<Option<u32>> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let file = scope.open_database_file(path)?;
        let metadata = file.metadata().map_err(Failure::from)?;
        Ok(Some(metadata.uid()))
    }
    #[cfg(not(unix))]
    {
        let _ = (scope, path);
        Ok(None)
    }
}

fn load_or_init_logical_tick(ledger_scope: &Scope) -> Result<(u64, bool)> {
    let path = RelativePath::parse(LOGICAL_TICK_FILE)?;
    match ledger_scope.observe_file(&path)? {
        FileObservation::Missing => {
            persist_logical_tick(ledger_scope, 1)?;
            Ok((1, false))
        }
        FileObservation::NonRegular(kind) => Err(Failure::invalid_harness(format!(
            "local personal logical tick state must be a regular file, found {kind:?}"
        ))),
        FileObservation::Regular(handle) => {
            let raw = handle.read_bounded(MAX_TICK_FILE_BYTES)?;
            let text = std::str::from_utf8(&raw)
                .map_err(|_| Failure::invalid_harness("local personal logical tick state is not UTF-8"))?;
            let tick = text
                .trim()
                .parse::<u64>()
                .map_err(|_| Failure::invalid_harness("local personal logical tick state is corrupt"))?;
            if tick == 0 {
                return Err(Failure::invalid_harness("local personal logical tick must be >= 1"));
            }
            Ok((tick, true))
        }
    }
}

fn persist_logical_tick(ledger_scope: &Scope, tick: u64) -> Result<()> {
    let path = RelativePath::parse(LOGICAL_TICK_FILE)?;
    let bytes = format!("{tick}\n");
    ledger_scope.write_restricted(&path, bytes.as_bytes(), SECRET_MODE)
}

fn read_os_entropy() -> Result<[u8; TRUST_ROOT_SECRET_BYTES]> {
    #[cfg(unix)]
    {
        let mut file = std::fs::File::open("/dev/urandom").map_err(|error| {
            Failure::classified(
                FailureClass::CapabilityUnavailable,
                format!("failed to open /dev/urandom for local personal trust root: {error}"),
            )
        })?;
        let mut bytes = [0u8; TRUST_ROOT_SECRET_BYTES];
        file.read_exact(&mut bytes).map_err(|error| {
            Failure::classified(
                FailureClass::CapabilityUnavailable,
                format!("failed to read OS entropy for local personal trust root: {error}"),
            )
        })?;
        Ok(bytes)
    }
    #[cfg(not(unix))]
    {
        Err(Failure::classified(
            FailureClass::CapabilityUnavailable,
            "local personal trust root OS entropy requires unix /dev/urandom",
        ))
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_session_token_ref(
    secret: &[u8; TRUST_ROOT_SECRET_BYTES],
    node_id: &str,
    bound_uid: u32,
    binding: &FabricPortBinding,
    scopes: &[String],
    issued_at_tick: u64,
    expires_at_tick: u64,
    session_nonce: u64,
) -> String {
    let mut payload = Vec::with_capacity(256);
    push_field(&mut payload, secret);
    push_field(&mut payload, node_id.as_bytes());
    payload.extend_from_slice(&bound_uid.to_be_bytes());
    push_field(&mut payload, binding.key.port_id.as_bytes());
    push_field(&mut payload, binding.key.version.as_bytes());
    push_field(&mut payload, binding.class.as_str().as_bytes());
    push_field(&mut payload, binding.implementation_profile.as_bytes());
    for scope in scopes {
        push_field(&mut payload, scope.as_bytes());
    }
    payload.extend_from_slice(&issued_at_tick.to_be_bytes());
    payload.extend_from_slice(&expires_at_tick.to_be_bytes());
    payload.extend_from_slice(&session_nonce.to_be_bytes());
    domain_ref(SESSION_UCAN_DOMAIN, &payload)
}

fn push_field(target: &mut Vec<u8>, bytes: &[u8]) {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    target.extend_from_slice(&len.to_be_bytes());
    target.extend_from_slice(bytes);
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    out
}

fn decode_hex_32(text: &str) -> Result<[u8; TRUST_ROOT_SECRET_BYTES]> {
    if text.len() != TRUST_ROOT_SECRET_BYTES * 2 {
        return Err(Failure::invalid_harness("local personal trust root secret must be 64 hex chars"));
    }
    let bytes = text.as_bytes();
    let mut out = [0u8; TRUST_ROOT_SECRET_BYTES];
    for (index, slot) in out.iter_mut().enumerate() {
        let hi = hex_nibble(bytes[index * 2])?;
        let lo = hex_nibble(bytes[index * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(Failure::invalid_harness("local personal trust root secret contains non-hex byte")),
    }
}
