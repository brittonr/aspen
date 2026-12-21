//! Pure Aspen-owned Mantle GC coordination (`MantleGcLease`, `MantleGcPlan`, fail-closed
//! `evaluate_gc_plan_safety`) and fleet-wide Flake-Replay / Debug-Snapshot index
//! (`FlakeReplayRecord`, `FlakeReplayIndex`).
//!
//! This module is pure `#![no_std]` + `alloc` with zero filesystem, clock, or environment I/O.

pub const MANTLE_GC_LEASE_SCHEMA: &str = "aspen.mantle.gc-lease.v1";
pub const MANTLE_GC_PLAN_SCHEMA: &str = "aspen.mantle.gc-plan.v1";
pub const MANTLE_GC_DECISION_SCHEMA: &str = "aspen.mantle.gc-decision.v1";
pub const FLAKE_REPLAY_V1_SCHEMA: &str = "aspen.mantle.flake-replay-index-entry.v1";
pub const DEBUG_SNAPSHOT_V1_SCHEMA: &str = "mantle.debug-snapshot.v1";
pub const FLAKE_REPLAY_INDEX_SCHEMA: &str = "aspen.mantle.flake-replay-index.v1";

pub const ALLOWED_FLAKE_REPLAY_SCHEMAS: [&str; 2] = [FLAKE_REPLAY_V1_SCHEMA, DEBUG_SNAPSHOT_V1_SCHEMA];

pub const MANTLE_GC_DECISION_DIGEST_DOMAIN: &[u8] = b"aspen.mantle.gc-decision.v1\0";
pub const FLAKE_REPLAY_RECORD_DIGEST_DOMAIN: &[u8] = b"aspen.mantle.flake-replay-record.v1\0";
pub const FLAKE_REPLAY_INDEX_DIGEST_DOMAIN: &[u8] = b"aspen.mantle.flake-replay-index.v1\0";

pub const DEFAULT_PROTECTED_TCB_PATHS: [&str; 2] =
    ["/etc/onixos/fleet-tcb-ca-path", "/run/current-system/onixos-rescue"];

const BLAKE3_HEX_LEN: usize = 64;
const MAX_SAFE_STEM_LEN: usize = 128;

/// Typed errors returned by Mantle GC coordination and Flake-Replay index validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MantleCoordError {
    InvalidSchema {
        expected: &'static str,
        actual: alloc::string::String,
    },
    EmptyField(&'static str),
    EmptyNonClaims,
    BlankNonClaim {
        index: usize,
    },
    InvalidHexDigest {
        field: &'static str,
        detail: &'static str,
    },
    InvalidSafeStem {
        field: &'static str,
        value: alloc::string::String,
        detail: &'static str,
    },
    InvalidStorePath {
        field: &'static str,
        path: alloc::string::String,
        detail: &'static str,
    },
    InvalidLease(alloc::string::String),
    InvalidIrohTicket {
        detail: &'static str,
    },
    DuplicateReplayId(alloc::string::String),
    GenerationFenceOverflow {
        host: alloc::string::String,
    },
}

impl core::fmt::Display for MantleCoordError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidSchema { expected, actual } => {
                write!(formatter, "invalid schema: expected {expected}, got `{actual}`")
            }
            Self::EmptyField(field) => write!(formatter, "required field `{field}` must not be empty"),
            Self::EmptyNonClaims => formatter.write_str("`non_claims` must contain at least one explicit non-claim"),
            Self::BlankNonClaim { index } => {
                write!(formatter, "`non_claims[{index}]` must not be empty or whitespace")
            }
            Self::InvalidHexDigest { field, detail } => {
                write!(formatter, "invalid hex digest for `{field}`: {detail}")
            }
            Self::InvalidSafeStem { field, value, detail } => {
                write!(formatter, "invalid safe stem for `{field}` (`{value}`): {detail}")
            }
            Self::InvalidStorePath { field, path, detail } => {
                write!(formatter, "invalid store path for `{field}` (`{path}`): {detail}")
            }
            Self::InvalidLease(detail) => write!(formatter, "invalid mantle GC lease: {detail}"),
            Self::InvalidIrohTicket { detail } => write!(formatter, "invalid iroh_blob_ticket: {detail}"),
            Self::DuplicateReplayId(replay_id) => {
                write!(formatter, "conflicting duplicate replay_id `{replay_id}` in flake-replay index")
            }
            Self::GenerationFenceOverflow { host } => {
                write!(formatter, "host `{host}` GC generation_fence overflow")
            }
        }
    }
}

impl core::error::Error for MantleCoordError {}

/// Aspen-owned active fleet build lease pinning Mantle store paths against garbage collection
/// (`aspen.mantle.gc-lease.v1`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MantleGcLease {
    pub schema: alloc::string::String,
    pub lease_id: alloc::string::String,
    pub host: alloc::string::String,
    pub pinned_store_paths: alloc::vec::Vec<alloc::string::String>,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
}

impl MantleGcLease {
    /// Validates all structural invariants of a fleet GC pin lease.
    pub fn validate(&self) -> Result<(), MantleCoordError> {
        if self.schema != MANTLE_GC_LEASE_SCHEMA {
            return Err(MantleCoordError::InvalidSchema {
                expected: MANTLE_GC_LEASE_SCHEMA,
                actual: self.schema.clone(),
            });
        }
        validate_safe_stem(&self.lease_id, "lease_id")?;
        validate_safe_stem(&self.host, "host")?;
        if self.pinned_store_paths.is_empty() {
            return Err(MantleCoordError::InvalidLease(alloc::string::String::from(
                "pinned_store_paths must not be empty",
            )));
        }
        for path in &self.pinned_store_paths {
            validate_store_path(path, "pinned_store_paths")?;
        }
        if self.expires_at_ms <= self.created_at_ms {
            return Err(MantleCoordError::InvalidLease(alloc::format!(
                "expires_at_ms ({}) must be > created_at_ms ({})",
                self.expires_at_ms,
                self.created_at_ms
            )));
        }
        Ok(())
    }

    /// Returns `true` once `now_ms >= expires_at_ms`.
    ///
    /// Note: when `now_ms < created_at_ms` (e.g. under cross-host clock skew), this returns
    /// `false` so the lease stays fail-closed active until `expires_at_ms` is reached.
    pub fn is_expired(&self, now_ms: u64) -> bool {
        now_ms >= self.expires_at_ms
    }

    /// Returns `true` when the lease is still active at `now_ms` (including fail-closed active
    /// when `now_ms < created_at_ms` under cross-host clock skew).
    pub fn is_active(&self, now_ms: u64) -> bool {
        !self.is_expired(now_ms)
    }
}

/// Candidate `mantle store gc` eviction plan submitted by a host for Aspen coordination.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MantleGcPlan {
    pub host: alloc::string::String,
    pub store_dir: alloc::string::String,
    pub plan_digest_blake3: alloc::string::String,
    pub evict_paths: alloc::vec::Vec<alloc::string::String>,
    pub generation_fence: u64,
    pub fabric_time_ms: u64,
    pub override_reason: Option<alloc::string::String>,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
}

/// Fail-closed decision returned by [`evaluate_gc_plan_safety`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum GcSafetyDecision {
    Allow {
        schema: alloc::string::String,
        host: alloc::string::String,
        store_dir: alloc::string::String,
        plan_digest_blake3: alloc::string::String,
        generation_fence: u64,
        fabric_time_ms: u64,
        evict_paths: alloc::vec::Vec<alloc::string::String>,
        decision_digest_blake3: alloc::string::String,
        active_lease_ids: alloc::vec::Vec<alloc::string::String>,
        non_claims: alloc::vec::Vec<alloc::string::String>,
    },
    Deny {
        schema: alloc::string::String,
        host: alloc::string::String,
        plan_digest_blake3: alloc::string::String,
        fabric_time_ms: u64,
        conflicting_paths: alloc::vec::Vec<alloc::string::String>,
        blocking_lease_ids: alloc::vec::Vec<alloc::string::String>,
        reason: alloc::string::String,
    },
}

impl GcSafetyDecision {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow { .. })
    }

    pub fn decision_digest_blake3(&self) -> Option<&str> {
        match self {
            Self::Allow {
                decision_digest_blake3, ..
            } => Some(decision_digest_blake3.as_str()),
            Self::Deny { .. } => None,
        }
    }

    pub fn conflicting_paths(&self) -> &[alloc::string::String] {
        match self {
            Self::Allow { .. } => &[],
            Self::Deny { conflicting_paths, .. } => conflicting_paths.as_slice(),
        }
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Allow { .. } => None,
            Self::Deny { reason, .. } => Some(reason.as_str()),
        }
    }
}

/// Pure, fail-closed evaluation of a host's `mantle store gc` eviction plan against active fleet
/// build leases, unpromoted Rising-Tide candidate store roots, and protected TCB/rescue paths.
///
/// Denies when:
/// - `plan.host`, `plan.store_dir`, or `plan.plan_digest_blake3` (64 lowercase hex chars) is
///   invalid
/// - any path in `plan.evict_paths`, `candidate_roots`, `protected_paths`, or any lease is unsafe,
///   relative, or contains `..`/`.`/control bytes
/// - an override is requested (`override_reason.is_some()`) with blank reason or empty/blank
///   `non_claims`
/// - any eviction path overlaps (exact, ancestor, or descendant on path-component boundaries) an
///   unexpired fleet build lease, an unpromoted Rising-Tide candidate root, or a protected
///   TCB/rescue path
/// - `plan.generation_fence` would overflow `u64`
pub fn evaluate_gc_plan_safety(
    plan: &MantleGcPlan,
    active_leases: &[MantleGcLease],
    candidate_roots: &[alloc::string::String],
    protected_paths: &[alloc::string::String],
) -> GcSafetyDecision {
    let deny = |conflicting_paths: alloc::vec::Vec<alloc::string::String>,
                blocking_lease_ids: alloc::vec::Vec<alloc::string::String>,
                reason: alloc::string::String| GcSafetyDecision::Deny {
        schema: alloc::string::String::from(MANTLE_GC_DECISION_SCHEMA),
        host: plan.host.clone(),
        plan_digest_blake3: plan.plan_digest_blake3.clone(),
        fabric_time_ms: plan.fabric_time_ms,
        conflicting_paths,
        blocking_lease_ids,
        reason,
    };

    if let Err(error) = validate_safe_stem(&plan.host, "host") {
        return deny(alloc::vec::Vec::new(), alloc::vec::Vec::new(), alloc::format!("{error}"));
    }
    let normalized_store_dir = match normalize_and_validate_store_path(&plan.store_dir, "store_dir") {
        Ok(path) => path,
        Err(error) => return deny(alloc::vec::Vec::new(), alloc::vec::Vec::new(), alloc::format!("{error}")),
    };
    if let Err(error) = validate_blake3_hex(&plan.plan_digest_blake3, "plan_digest_blake3") {
        return deny(alloc::vec::Vec::new(), alloc::vec::Vec::new(), alloc::format!("{error}"));
    }
    if let Err(reason) = validate_plan_override_and_non_claims(plan) {
        return deny(alloc::vec::Vec::new(), alloc::vec::Vec::new(), reason);
    }

    let normalized_evict = match normalize_path_set(&plan.evict_paths, "evict_paths") {
        Ok(paths) => paths,
        Err((bad_paths, reason)) => return deny(bad_paths, alloc::vec::Vec::new(), reason),
    };
    let normalized_candidates = match normalize_path_set(candidate_roots, "candidate_roots") {
        Ok(paths) => paths,
        Err((bad_paths, reason)) => return deny(bad_paths, alloc::vec::Vec::new(), reason),
    };
    let normalized_protected = match normalize_path_set(protected_paths, "protected_paths") {
        Ok(paths) => paths,
        Err((bad_paths, reason)) => return deny(bad_paths, alloc::vec::Vec::new(), reason),
    };

    let (active_lease_ids, unexpired_leases) = match collect_active_leases(active_leases, plan.fabric_time_ms) {
        Ok(res) => res,
        Err((bad_paths, bad_ids, reason)) => return deny(bad_paths, bad_ids, reason),
    };

    let (conflicting_paths, blocking_lease_ids, conflict_reasons) =
        collect_gc_conflicts(&normalized_evict, &unexpired_leases, &normalized_candidates, &normalized_protected);

    if !conflicting_paths.is_empty() {
        let reasons_joined = conflict_reasons.into_iter().collect::<alloc::vec::Vec<_>>().join("; ");
        return deny(conflicting_paths.into_iter().collect(), blocking_lease_ids.into_iter().collect(), reasons_joined);
    }

    let Some(next_fence) = plan.generation_fence.checked_add(1) else {
        return deny(
            alloc::vec::Vec::new(),
            alloc::vec::Vec::new(),
            alloc::format!("host `{}` GC generation_fence overflow", plan.host),
        );
    };

    let active_lease_ids_vec: alloc::vec::Vec<alloc::string::String> = active_lease_ids.into_iter().collect();
    let decision_digest_blake3 = compute_gc_decision_digest(&DecisionDigestInput {
        host: &plan.host,
        store_dir: &normalized_store_dir,
        plan_digest_blake3: &plan.plan_digest_blake3,
        generation_fence: next_fence,
        fabric_time_ms: plan.fabric_time_ms,
        evict_paths: &normalized_evict,
        active_lease_ids: &active_lease_ids_vec,
        candidate_roots: &normalized_candidates,
        protected_paths: &normalized_protected,
        override_reason: plan.override_reason.as_deref(),
        non_claims: &plan.non_claims,
    });

    GcSafetyDecision::Allow {
        schema: alloc::string::String::from(MANTLE_GC_DECISION_SCHEMA),
        host: plan.host.clone(),
        store_dir: normalized_store_dir,
        plan_digest_blake3: plan.plan_digest_blake3.clone(),
        generation_fence: next_fence,
        fabric_time_ms: plan.fabric_time_ms,
        evict_paths: normalized_evict,
        decision_digest_blake3,
        active_lease_ids: active_lease_ids_vec,
        non_claims: plan.non_claims.clone(),
    }
}

type ActiveLeasePins<'a> = (&'a str, alloc::vec::Vec<alloc::string::String>);
type LeaseCollectError = (
    alloc::vec::Vec<alloc::string::String>,
    alloc::vec::Vec<alloc::string::String>,
    alloc::string::String,
);

fn collect_active_leases(
    active_leases: &[MantleGcLease],
    fabric_time_ms: u64,
) -> Result<
    (alloc::collections::BTreeSet<alloc::string::String>, alloc::vec::Vec<ActiveLeasePins<'_>>),
    LeaseCollectError,
> {
    let mut unexpired_leases = alloc::vec::Vec::with_capacity(active_leases.len());
    let mut active_lease_ids = alloc::collections::BTreeSet::new();
    for lease in active_leases {
        if let Err(error) = lease.validate() {
            return Err((
                alloc::vec::Vec::new(),
                alloc::vec::Vec::new(),
                alloc::format!("malformed fleet GC lease `{}`: {error}", lease.lease_id),
            ));
        }
        if lease.is_active(fabric_time_ms) {
            let mut normalized_pins = alloc::vec::Vec::with_capacity(lease.pinned_store_paths.len());
            for pin in &lease.pinned_store_paths {
                match normalize_and_validate_store_path(pin, "pinned_store_paths") {
                    Ok(norm) => normalized_pins.push(norm),
                    Err(error) => {
                        return Err((
                            alloc::vec![pin.clone()],
                            alloc::vec![lease.lease_id.clone()],
                            alloc::format!("malformed lease `{}` path: {error}", lease.lease_id),
                        ));
                    }
                }
            }
            active_lease_ids.insert(lease.lease_id.clone());
            unexpired_leases.push((lease.lease_id.as_str(), normalized_pins));
        }
    }
    Ok((active_lease_ids, unexpired_leases))
}

fn collect_gc_conflicts(
    normalized_evict: &[alloc::string::String],
    unexpired_leases: &[ActiveLeasePins<'_>],
    normalized_candidates: &[alloc::string::String],
    normalized_protected: &[alloc::string::String],
) -> (
    alloc::collections::BTreeSet<alloc::string::String>,
    alloc::collections::BTreeSet<alloc::string::String>,
    alloc::collections::BTreeSet<alloc::string::String>,
) {
    let mut conflicting_paths = alloc::collections::BTreeSet::new();
    let mut blocking_lease_ids = alloc::collections::BTreeSet::new();
    let mut conflict_reasons = alloc::collections::BTreeSet::new();

    for evict in normalized_evict {
        for (lease_id, pins) in unexpired_leases {
            for pin in pins {
                if store_paths_overlap(evict, pin) {
                    conflicting_paths.insert(evict.clone());
                    blocking_lease_ids.insert(alloc::string::String::from(*lease_id));
                    conflict_reasons.insert(alloc::format!(
                        "evict path `{evict}` overlaps active lease `{lease_id}` pinned path `{pin}`"
                    ));
                }
            }
        }
        for candidate in normalized_candidates {
            if store_paths_overlap(evict, candidate) {
                conflicting_paths.insert(evict.clone());
                conflict_reasons.insert(alloc::format!(
                    "evict path `{evict}` overlaps unpromoted Rising-Tide candidate root `{candidate}`"
                ));
            }
        }
        for protected in normalized_protected {
            if store_paths_overlap(evict, protected) {
                conflicting_paths.insert(evict.clone());
                conflict_reasons
                    .insert(alloc::format!("evict path `{evict}` overlaps protected TCB/rescue path `{protected}`"));
            }
        }
    }

    (conflicting_paths, blocking_lease_ids, conflict_reasons)
}

fn validate_plan_override_and_non_claims(plan: &MantleGcPlan) -> Result<(), alloc::string::String> {
    if let Some(reason) = plan.override_reason.as_deref() {
        if reason.trim().is_empty() {
            return Err(alloc::string::String::from("override_reason must not be empty or whitespace"));
        }
        if plan.non_claims.is_empty() {
            return Err(alloc::string::String::from(
                "override requires at least one explicit non-claim in `non_claims`",
            ));
        }
    }
    for (index, item) in plan.non_claims.iter().enumerate() {
        if item.trim().is_empty() {
            return Err(alloc::format!("`non_claims[{index}]` must not be empty or whitespace"));
        }
    }
    Ok(())
}

fn normalize_path_set(
    paths: &[alloc::string::String],
    field: &'static str,
) -> Result<alloc::vec::Vec<alloc::string::String>, (alloc::vec::Vec<alloc::string::String>, alloc::string::String)> {
    let mut normalized = alloc::collections::BTreeSet::new();
    let mut bad_paths = alloc::vec::Vec::with_capacity(paths.len());
    let mut first_error = None;
    for path in paths {
        match normalize_and_validate_store_path(path, field) {
            Ok(norm) => {
                normalized.insert(norm);
            }
            Err(error) => {
                bad_paths.push(path.clone());
                if first_error.is_none() {
                    first_error = Some(alloc::format!("{error}"));
                }
            }
        }
    }
    if let Some(reason) = first_error {
        return Err((bad_paths, reason));
    }
    Ok(normalized.into_iter().collect())
}

struct DecisionDigestInput<'a> {
    host: &'a str,
    store_dir: &'a str,
    plan_digest_blake3: &'a str,
    generation_fence: u64,
    fabric_time_ms: u64,
    evict_paths: &'a [alloc::string::String],
    active_lease_ids: &'a [alloc::string::String],
    candidate_roots: &'a [alloc::string::String],
    protected_paths: &'a [alloc::string::String],
    override_reason: Option<&'a str>,
    non_claims: &'a [alloc::string::String],
}

fn compute_gc_decision_digest(input: &DecisionDigestInput<'_>) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(MANTLE_GC_DECISION_DIGEST_DOMAIN);
    hash_len_prefixed_str(&mut hasher, MANTLE_GC_DECISION_SCHEMA);
    hash_len_prefixed_str(&mut hasher, input.host);
    hash_len_prefixed_str(&mut hasher, input.store_dir);
    hash_len_prefixed_str(&mut hasher, input.plan_digest_blake3);
    hasher.update(&input.generation_fence.to_le_bytes());
    hasher.update(&input.fabric_time_ms.to_le_bytes());
    hash_str_slice(&mut hasher, input.evict_paths);
    hash_str_slice(&mut hasher, input.active_lease_ids);
    hash_str_slice(&mut hasher, input.candidate_roots);
    hash_str_slice(&mut hasher, input.protected_paths);
    hash_opt_str(&mut hasher, input.override_reason);
    hash_str_slice(&mut hasher, input.non_claims);
    alloc::string::String::from(hasher.finalize().to_hex().as_str())
}

/// Aspen-indexed record of an `aspen.mantle.flake-replay-index-entry.v1` or
/// `mantle.debug-snapshot.v1` bundle so failure reproduction bundles are discoverable across the
/// fleet instead of stranded on one host.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlakeReplayRecord {
    pub replay_id: alloc::string::String,
    pub schema: alloc::string::String,
    pub host: alloc::string::String,
    pub repo: alloc::string::String,
    pub rev: alloc::string::String,
    pub target: alloc::string::String,
    pub bundle_blake3: alloc::string::String,
    pub iroh_blob_ticket: alloc::string::String,
    pub fabric_time_ms: u64,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
}

impl FlakeReplayRecord {
    /// Validates schema allowlist, safe `replay_id` stem, required fields, strict 64-hex
    /// `bundle_blake3`, and well-formed `iroh_blob_ticket`.
    pub fn validate(&self) -> Result<(), MantleCoordError> {
        validate_safe_stem(&self.replay_id, "replay_id")?;
        if !ALLOWED_FLAKE_REPLAY_SCHEMAS.contains(&self.schema.as_str()) {
            return Err(MantleCoordError::InvalidSchema {
                expected: "aspen.mantle.flake-replay-index-entry.v1 or mantle.debug-snapshot.v1",
                actual: self.schema.clone(),
            });
        }
        require_non_empty_clean(&self.host, "host")?;
        require_non_empty_clean(&self.repo, "repo")?;
        require_non_empty_clean(&self.rev, "rev")?;
        require_non_empty_clean(&self.target, "target")?;
        validate_blake3_hex(&self.bundle_blake3, "bundle_blake3")?;
        validate_iroh_blob_ticket(&self.iroh_blob_ticket)?;
        for (index, item) in self.non_claims.iter().enumerate() {
            if item.trim().is_empty() {
                return Err(MantleCoordError::BlankNonClaim { index });
            }
        }
        Ok(())
    }

    /// Deterministic domain-separated BLAKE3 digest of this replay record.
    pub fn record_digest_blake3(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(FLAKE_REPLAY_RECORD_DIGEST_DOMAIN);
        hash_len_prefixed_str(&mut hasher, &self.replay_id);
        hash_len_prefixed_str(&mut hasher, &self.schema);
        hash_len_prefixed_str(&mut hasher, &self.host);
        hash_len_prefixed_str(&mut hasher, &self.repo);
        hash_len_prefixed_str(&mut hasher, &self.rev);
        hash_len_prefixed_str(&mut hasher, &self.target);
        hash_len_prefixed_str(&mut hasher, &self.bundle_blake3);
        hash_len_prefixed_str(&mut hasher, &self.iroh_blob_ticket);
        hasher.update(&self.fabric_time_ms.to_le_bytes());
        hash_str_slice(&mut hasher, &self.non_claims);
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }
}

/// Deterministic fleet-wide Aspen World State index of `aspen.mantle.flake-replay-index-entry.v1`
/// and `mantle.debug-snapshot.v1` bundles.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlakeReplayIndex {
    pub schema: alloc::string::String,
    pub records: alloc::collections::BTreeMap<alloc::string::String, FlakeReplayRecord>,
}

impl Default for FlakeReplayIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl FlakeReplayIndex {
    pub fn new() -> Self {
        Self {
            schema: alloc::string::String::from(FLAKE_REPLAY_INDEX_SCHEMA),
            records: alloc::collections::BTreeMap::new(),
        }
    }

    /// Validates and inserts a [`FlakeReplayRecord`]. Re-inserting an identical record for the
    /// same `replay_id` is idempotent; inserting a conflicting record for an existing `replay_id`
    /// fails closed with [`MantleCoordError::DuplicateReplayId`].
    pub fn insert(&mut self, record: FlakeReplayRecord) -> Result<(), MantleCoordError> {
        record.validate()?;
        if let Some(existing) = self.records.get(&record.replay_id) {
            if existing == &record {
                return Ok(());
            }
            return Err(MantleCoordError::DuplicateReplayId(record.replay_id));
        }
        self.records.insert(record.replay_id.clone(), record);
        Ok(())
    }

    /// Builds a validated [`FlakeReplayIndex`] from an iterator of records.
    pub fn from_records(records: impl IntoIterator<Item = FlakeReplayRecord>) -> Result<Self, MantleCoordError> {
        let mut index = Self::new();
        for record in records {
            index.insert(record)?;
        }
        Ok(index)
    }

    pub fn get(&self, replay_id: &str) -> Option<&FlakeReplayRecord> {
        self.records.get(replay_id)
    }

    pub fn count(&self) -> u64 {
        self.records.len() as u64
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Filters indexed replay records by optional `repo` and `host`, returning results sorted
    /// deterministically by `(fabric_time_ms, replay_id)`.
    pub fn filter(&self, repo: Option<&str>, host: Option<&str>) -> alloc::vec::Vec<&FlakeReplayRecord> {
        let mut matches: alloc::vec::Vec<&FlakeReplayRecord> = self
            .records
            .values()
            .filter(|record| {
                repo.is_none_or(|expected| record.repo == expected)
                    && host.is_none_or(|expected| record.host == expected)
            })
            .collect();
        matches.sort_by(|left, right| {
            left.fabric_time_ms.cmp(&right.fabric_time_ms).then_with(|| left.replay_id.cmp(&right.replay_id))
        });
        matches
    }

    /// Deterministic domain-separated BLAKE3 digest covering all records in canonical order.
    pub fn index_digest_blake3(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(FLAKE_REPLAY_INDEX_DIGEST_DOMAIN);
        hash_len_prefixed_str(&mut hasher, &self.schema);
        hasher.update(&(self.records.len() as u64).to_le_bytes());
        for record in self.records.values() {
            let record_digest = record.record_digest_blake3();
            hash_len_prefixed_str(&mut hasher, &record_digest);
        }
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }
}

/// Validates a safe filename stem (no path separators, no leading dot, no `..`, ASCII
/// `[A-Za-z0-9._-]`).
pub fn validate_safe_stem(value: &str, field: &'static str) -> Result<(), MantleCoordError> {
    if value.is_empty() {
        return Err(MantleCoordError::InvalidSafeStem {
            field,
            value: alloc::string::String::from(value),
            detail: "must not be empty",
        });
    }
    if value.len() > MAX_SAFE_STEM_LEN {
        return Err(MantleCoordError::InvalidSafeStem {
            field,
            value: alloc::string::String::from(value),
            detail: "exceeds maximum safe stem length of 128 bytes",
        });
    }
    if value == "."
        || value == ".."
        || value.starts_with('.')
        || value.contains("..")
        || !value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(MantleCoordError::InvalidSafeStem {
            field,
            value: alloc::string::String::from(value),
            detail: "must contain only [A-Za-z0-9._-] without leading dot or path traversal",
        });
    }
    Ok(())
}

/// Validates a strict 64-character lowercase hex BLAKE3 digest.
pub fn validate_blake3_hex(value: &str, field: &'static str) -> Result<(), MantleCoordError> {
    if value.len() != BLAKE3_HEX_LEN {
        return Err(MantleCoordError::InvalidHexDigest {
            field,
            detail: "must be exactly 64 lowercase hex characters",
        });
    }
    if !value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) {
        return Err(MantleCoordError::InvalidHexDigest {
            field,
            detail: "must contain only lowercase hex digits 0-9a-f",
        });
    }
    Ok(())
}

/// Validates a Mantle/Nix store or system path: must be absolute, non-root, free of NUL/control
/// bytes, and free of `.` / `..` / empty segments.
pub fn validate_store_path(path: &str, field: &'static str) -> Result<(), MantleCoordError> {
    normalize_and_validate_store_path(path, field).map(|_| ())
}

/// Validates an iroh blob ticket: non-empty, starts with `blob` or `iroh://` followed by payload
/// bytes, and contains zero whitespace, NUL, or ASCII control characters.
pub fn validate_iroh_blob_ticket(ticket: &str) -> Result<(), MantleCoordError> {
    if ticket.is_empty() {
        return Err(MantleCoordError::InvalidIrohTicket {
            detail: "must not be empty",
        });
    }
    if ticket.bytes().any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f) || ticket.chars().any(char::is_whitespace) {
        return Err(MantleCoordError::InvalidIrohTicket {
            detail: "must not contain whitespace, NUL, or control characters",
        });
    }
    let has_valid_prefix = (ticket.starts_with("blob") && ticket.len() > "blob".len())
        || (ticket.starts_with("iroh://") && ticket.len() > "iroh://".len());
    if !has_valid_prefix {
        return Err(MantleCoordError::InvalidIrohTicket {
            detail: "must start with `blob` or `iroh://` followed by ticket payload",
        });
    }
    Ok(())
}

fn normalize_and_validate_store_path(
    path: &str,
    field: &'static str,
) -> Result<alloc::string::String, MantleCoordError> {
    if path.is_empty() {
        return Err(MantleCoordError::InvalidStorePath {
            field,
            path: alloc::string::String::from(path),
            detail: "must not be empty",
        });
    }
    if path.bytes().any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f) {
        return Err(MantleCoordError::InvalidStorePath {
            field,
            path: alloc::string::String::from(path),
            detail: "must not contain NUL or control characters",
        });
    }
    if !path.starts_with('/') {
        return Err(MantleCoordError::InvalidStorePath {
            field,
            path: alloc::string::String::from(path),
            detail: "must be an absolute path starting with `/`",
        });
    }
    let trimmed = path.strip_suffix('/').unwrap_or(path);
    if trimmed.is_empty() {
        return Err(MantleCoordError::InvalidStorePath {
            field,
            path: alloc::string::String::from(path),
            detail: "filesystem root `/` is not a valid store path",
        });
    }
    for segment in trimmed[1..].split('/') {
        if segment.is_empty() {
            return Err(MantleCoordError::InvalidStorePath {
                field,
                path: alloc::string::String::from(path),
                detail: "must not contain empty `//` path segments",
            });
        }
        if segment == "." || segment == ".." {
            return Err(MantleCoordError::InvalidStorePath {
                field,
                path: alloc::string::String::from(path),
                detail: "must not contain `.` or `..` traversal components",
            });
        }
    }
    Ok(alloc::string::String::from(trimmed))
}

/// Returns `true` when two normalized absolute paths are equal or one is an ancestor of the other
/// on a `/` component boundary.
fn store_paths_overlap(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    is_path_prefix(left, right) || is_path_prefix(right, left)
}

fn is_path_prefix(ancestor: &str, descendant: &str) -> bool {
    descendant.strip_prefix(ancestor).is_some_and(|rest| rest.starts_with('/'))
}

fn require_non_empty_clean(value: &str, field: &'static str) -> Result<(), MantleCoordError> {
    if value.trim().is_empty() || value.bytes().any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f) {
        Err(MantleCoordError::EmptyField(field))
    } else {
        Ok(())
    }
}

fn hash_len_prefixed_str(hasher: &mut blake3::Hasher, value: &str) {
    hasher.update(&(value.len() as u64).to_le_bytes());
    hasher.update(value.as_bytes());
}

fn hash_opt_str(hasher: &mut blake3::Hasher, value: Option<&str>) {
    match value {
        None => {
            hasher.update(&[0u8]);
        }
        Some(text) => {
            hasher.update(&[1u8]);
            hash_len_prefixed_str(hasher, text);
        }
    }
}

fn hash_str_slice(hasher: &mut blake3::Hasher, values: &[alloc::string::String]) {
    hasher.update(&(values.len() as u64).to_le_bytes());
    for item in values {
        hash_len_prefixed_str(hasher, item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_digest(label: &str) -> alloc::string::String {
        alloc::string::String::from(blake3::hash(label.as_bytes()).to_hex().as_str())
    }

    fn sample_lease(lease_id: &str, pinned: &[&str], created_at_ms: u64, expires_at_ms: u64) -> MantleGcLease {
        MantleGcLease {
            schema: alloc::string::String::from(MANTLE_GC_LEASE_SCHEMA),
            lease_id: alloc::string::String::from(lease_id),
            host: alloc::string::String::from("aspen1"),
            pinned_store_paths: pinned.iter().map(|s| alloc::string::String::from(*s)).collect(),
            created_at_ms,
            expires_at_ms,
        }
    }

    fn sample_plan(evict: &[&str], fabric_time_ms: u64) -> MantleGcPlan {
        MantleGcPlan {
            host: alloc::string::String::from("britton-desktop"),
            store_dir: alloc::string::String::from("/nix/store"),
            plan_digest_blake3: hex_digest("gc-plan-v1"),
            evict_paths: evict.iter().map(|s| alloc::string::String::from(*s)).collect(),
            generation_fence: 4,
            fabric_time_ms,
            override_reason: None,
            non_claims: alloc::vec::Vec::new(),
        }
    }

    fn sample_replay(replay_id: &str, schema: &str, host: &str, repo: &str, time_ms: u64) -> FlakeReplayRecord {
        FlakeReplayRecord {
            replay_id: alloc::string::String::from(replay_id),
            schema: alloc::string::String::from(schema),
            host: alloc::string::String::from(host),
            repo: alloc::string::String::from(repo),
            rev: alloc::string::String::from("076dea2d4"),
            target: alloc::string::String::from(".#checks.x86_64-linux.ci"),
            bundle_blake3: hex_digest(replay_id),
            iroh_blob_ticket: alloc::string::String::from("blobaaabbbccc123456"),
            fabric_time_ms: time_ms,
            non_claims: alloc::vec![alloc::string::String::from(
                "bundle digest indexed; remote fetch not verified"
            )],
        }
    }

    #[test]
    fn allow_when_evict_paths_are_disjoint_and_deterministic_digest_is_stable() {
        let lease_a = sample_lease("build-a", &["/nix/store/aaa-active-build"], 1_000, 10_000);
        let lease_b = sample_lease("build-b", &["/nix/store/bbb-other-build"], 1_000, 10_000);
        let candidates = alloc::vec![alloc::string::String::from("/nix/store/ccc-rising-tide-candidate")];
        let protected = alloc::vec![
            alloc::string::String::from("/etc/onixos/fleet-tcb-ca-path"),
            alloc::string::String::from("/nix/store/ddd-onixos-rescue"),
        ];

        // Prefix-similar path `/nix/store/aaa-active-build-old` must NOT falsely collide with
        // `/nix/store/aaa-active-build`.
        let plan_1 = sample_plan(&["/nix/store/zzz-stale-pkg", "/nix/store/aaa-active-build-old"], 5_000);
        let plan_2 = sample_plan(&["/nix/store/aaa-active-build-old", "/nix/store/zzz-stale-pkg"], 5_000);

        let dec_1 = evaluate_gc_plan_safety(&plan_1, &[lease_a.clone(), lease_b.clone()], &candidates, &protected);
        let dec_2 = evaluate_gc_plan_safety(&plan_2, &[lease_b, lease_a], &candidates, &protected);

        assert!(dec_1.is_allowed());
        assert_eq!(dec_1, dec_2, "decision and BLAKE3 digest must be independent of input ordering");
        if let GcSafetyDecision::Allow {
            generation_fence,
            decision_digest_blake3,
            active_lease_ids,
            ..
        } = dec_1
        {
            assert_eq!(generation_fence, 5);
            assert_eq!(decision_digest_blake3.len(), 64);
            assert_eq!(active_lease_ids, alloc::vec![
                alloc::string::String::from("build-a"),
                alloc::string::String::from("build-b")
            ]);
        } else {
            panic!("expected Allow");
        }
    }

    #[test]
    fn unexpired_lease_denies_exact_and_subtree_overlap_while_expired_lease_allows() {
        let lease = sample_lease("build-1", &["/nix/store/aaa-pkg"], 1_000, 5_000);

        // Exact overlap while active (now = 4_999 < 5_000).
        let exact_plan = sample_plan(&["/nix/store/aaa-pkg", "/nix/store/zzz-ok"], 4_999);
        let exact_dec = evaluate_gc_plan_safety(&exact_plan, core::slice::from_ref(&lease), &[], &[]);
        assert!(!exact_dec.is_allowed());
        assert_eq!(exact_dec.conflicting_paths(), &[alloc::string::String::from("/nix/store/aaa-pkg")]);
        assert!(exact_dec.reason().expect("reason").contains("build-1"));

        // Subpath eviction inside pinned path denies.
        let sub_plan = sample_plan(&["/nix/store/aaa-pkg/lib/foo.so"], 4_999);
        let sub_dec = evaluate_gc_plan_safety(&sub_plan, core::slice::from_ref(&lease), &[], &[]);
        assert!(!sub_dec.is_allowed());
        assert_eq!(sub_dec.conflicting_paths(), &[alloc::string::String::from("/nix/store/aaa-pkg/lib/foo.so")]);

        // Parent directory eviction covering pinned path denies.
        let parent_plan = sample_plan(&["/nix/store"], 4_999);
        let parent_dec = evaluate_gc_plan_safety(&parent_plan, core::slice::from_ref(&lease), &[], &[]);
        assert!(!parent_dec.is_allowed());

        // Expired lease (now == expires_at_ms == 5_000) allows eviction.
        let expired_plan = sample_plan(&["/nix/store/aaa-pkg"], 5_000);
        let expired_dec = evaluate_gc_plan_safety(&expired_plan, core::slice::from_ref(&lease), &[], &[]);
        assert!(expired_dec.is_allowed());
    }

    #[test]
    fn unpromoted_candidate_root_and_protected_tcb_paths_deny_eviction() {
        let candidates = alloc::vec![alloc::string::String::from("/nix/store/cand-rising-tide-gen42")];
        let protected = alloc::vec![
            alloc::string::String::from("/etc/onixos/fleet-tcb-ca-path"),
            alloc::string::String::from("/nix/store/tcb-onixos-rescue"),
        ];

        let plan_cand = sample_plan(&["/nix/store/cand-rising-tide-gen42"], 2_000);
        let dec_cand = evaluate_gc_plan_safety(&plan_cand, &[], &candidates, &protected);
        assert!(!dec_cand.is_allowed());
        assert_eq!(dec_cand.conflicting_paths(), &[alloc::string::String::from("/nix/store/cand-rising-tide-gen42")]);
        assert!(dec_cand.reason().expect("reason").contains("Rising-Tide candidate"));

        let plan_tcb = sample_plan(&["/etc/onixos/fleet-tcb-ca-path", "/nix/store/tcb-onixos-rescue"], 2_000);
        let dec_tcb = evaluate_gc_plan_safety(&plan_tcb, &[], &candidates, &protected);
        assert!(!dec_tcb.is_allowed());
        assert_eq!(dec_tcb.conflicting_paths().len(), 2);
        assert!(dec_tcb.reason().expect("reason").contains("protected TCB/rescue"));
    }

    #[test]
    fn invalid_digest_unsafe_paths_override_without_non_claims_and_fence_overflow_all_deny() {
        // Invalid plan digest (too short / uppercase).
        let mut bad_hex = sample_plan(&["/nix/store/ok"], 2_000);
        bad_hex.plan_digest_blake3 = alloc::string::String::from("ABCD");
        assert!(!evaluate_gc_plan_safety(&bad_hex, &[], &[], &[]).is_allowed());

        let mut upper_hex = sample_plan(&["/nix/store/ok"], 2_000);
        upper_hex.plan_digest_blake3 = hex_digest("plan").to_uppercase();
        assert!(!evaluate_gc_plan_safety(&upper_hex, &[], &[], &[]).is_allowed());

        // Relative path, `..` traversal, root `/`, and NUL byte in evict_paths.
        for bad_path in ["nix/store/rel", "/nix/store/../etc/shadow", "/", "/nix/store/bad\0path"] {
            let plan = sample_plan(&[bad_path], 2_000);
            let dec = evaluate_gc_plan_safety(&plan, &[], &[], &[]);
            assert!(!dec.is_allowed(), "expected deny for unsafe evict path `{bad_path}`");
            assert_eq!(dec.conflicting_paths(), &[alloc::string::String::from(bad_path)]);
        }

        // Override with empty non_claims denies; override with explicit non_claims allows when safe.
        let mut override_no_nc = sample_plan(&["/nix/store/ok"], 2_000);
        override_no_nc.override_reason = Some(alloc::string::String::from("emergency disk pressure"));
        let dec_no_nc = evaluate_gc_plan_safety(&override_no_nc, &[], &[], &[]);
        assert!(!dec_no_nc.is_allowed());
        assert!(dec_no_nc.reason().expect("reason").contains("non_claims"));

        let mut override_with_nc = override_no_nc;
        override_with_nc.non_claims = alloc::vec![alloc::string::String::from(
            "manual disk recovery; offline hosts not polled"
        )];
        assert!(evaluate_gc_plan_safety(&override_with_nc, &[], &[], &[]).is_allowed());

        // Generation fence overflow fails closed.
        let mut overflow_plan = sample_plan(&["/nix/store/ok"], 2_000);
        overflow_plan.generation_fence = u64::MAX;
        assert!(!evaluate_gc_plan_safety(&overflow_plan, &[], &[], &[]).is_allowed());
    }

    #[test]
    fn flake_replay_record_and_index_validate_filter_and_reject_malformed_inputs() {
        let mut index = FlakeReplayIndex::new();
        let r1 = sample_replay("replay-001", FLAKE_REPLAY_V1_SCHEMA, "aspen1", "OnixResearch/mantle", 2_000);
        let mut r2 =
            sample_replay("debug-002", DEBUG_SNAPSHOT_V1_SCHEMA, "britton-desktop", "OnixResearch/aspen", 1_500);
        r2.iroh_blob_ticket = alloc::string::String::from("iroh://node1/blob/deadbeef");

        index.insert(r1.clone()).expect("insert r1");
        index.insert(r2.clone()).expect("insert r2");
        // Idempotent re-insert succeeds.
        index.insert(r1.clone()).expect("idempotent re-insert");
        assert_eq!(index.count(), 2);

        // Conflicting duplicate replay_id fails closed.
        let mut conflicting = r1.clone();
        conflicting.rev = alloc::string::String::from("deadbeef");
        assert!(matches!(index.insert(conflicting), Err(MantleCoordError::DuplicateReplayId(_))));

        // Deterministic chronological ordering + filtering.
        let all = index.filter(None, None);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].replay_id, "debug-002");
        assert_eq!(all[1].replay_id, "replay-001");

        let by_repo = index.filter(Some("OnixResearch/mantle"), None);
        assert_eq!(by_repo.len(), 1);
        assert_eq!(by_repo[0].replay_id, "replay-001");

        let by_host = index.filter(None, Some("britton-desktop"));
        assert_eq!(by_host.len(), 1);
        assert_eq!(by_host[0].replay_id, "debug-002");

        // Index digest is deterministic regardless of insertion order.
        let index_rev = FlakeReplayIndex::from_records([r2, r1]).expect("from_records");
        assert_eq!(index.index_digest_blake3(), index_rev.index_digest_blake3());
        assert_eq!(index.index_digest_blake3().len(), 64);

        // Schema allowlist enforcement (including rejecting Kiln's colliding `mantle.flake-replay.v1`).
        let bad_schema = sample_replay("replay-bad", "mantle.unknown.v9", "aspen1", "repo", 1_000);
        assert!(matches!(bad_schema.validate(), Err(MantleCoordError::InvalidSchema { .. })));
        let colliding_kiln_schema = sample_replay("replay-kiln", "mantle.flake-replay.v1", "aspen1", "repo", 1_000);
        assert!(matches!(colliding_kiln_schema.validate(), Err(MantleCoordError::InvalidSchema { .. })));

        // Path traversal / unsafe replay_id stem enforcement.
        for bad_id in ["", ".", "..", ".hidden", "../escape", "a/b", "bad id"] {
            let bad = sample_replay(bad_id, FLAKE_REPLAY_V1_SCHEMA, "aspen1", "repo", 1_000);
            assert!(
                matches!(bad.validate(), Err(MantleCoordError::InvalidSafeStem { .. })),
                "expected InvalidSafeStem for `{bad_id}`"
            );
        }

        // Strict 64-lowercase-hex bundle_blake3 enforcement.
        let mut bad_hash = sample_replay("replay-hash", FLAKE_REPLAY_V1_SCHEMA, "aspen1", "repo", 1_000);
        bad_hash.bundle_blake3 = alloc::string::String::from("not-a-blake3-hash");
        assert!(matches!(bad_hash.validate(), Err(MantleCoordError::InvalidHexDigest { .. })));

        // Strict iroh_blob_ticket enforcement.
        for bad_ticket in [
            "",
            "blob",
            "iroh://",
            "https://example.com/blob",
            "blob abc",
            "iroh://a\0b",
        ] {
            let mut bad = sample_replay("replay-ticket", FLAKE_REPLAY_V1_SCHEMA, "aspen1", "repo", 1_000);
            bad.iroh_blob_ticket = alloc::string::String::from(bad_ticket);
            assert!(
                matches!(bad.validate(), Err(MantleCoordError::InvalidIrohTicket { .. })),
                "expected InvalidIrohTicket for `{bad_ticket}`"
            );
        }

        // Blank non_claims entry or control characters in metadata fields fail closed.
        let mut blank_nc = sample_replay("replay-blank-nc", FLAKE_REPLAY_V1_SCHEMA, "aspen1", "repo", 1_000);
        blank_nc.non_claims = alloc::vec![alloc::string::String::from("   ")];
        assert!(matches!(blank_nc.validate(), Err(MantleCoordError::BlankNonClaim { index: 0 })));

        let mut bad_host = sample_replay("replay-bad-host", FLAKE_REPLAY_V1_SCHEMA, "aspen\n1", "repo", 1_000);
        assert!(matches!(bad_host.validate(), Err(MantleCoordError::EmptyField("host"))));
        bad_host.host = alloc::string::String::from("aspen1");
        bad_host.target = alloc::string::String::from("   ");
        assert!(matches!(bad_host.validate(), Err(MantleCoordError::EmptyField("target"))));
    }

    #[test]
    fn malformed_leases_candidate_roots_protected_paths_and_trailing_slashes_fail_closed() {
        // Malformed lease schema fails closed even if evict_paths is empty.
        let mut bad_lease = sample_lease("bad-lease", &["/nix/store/aaa"], 1_000, 5_000);
        bad_lease.schema = alloc::string::String::from("wrong.schema.v0");
        let empty_plan = sample_plan(&[], 2_000);
        assert!(!evaluate_gc_plan_safety(&empty_plan, core::slice::from_ref(&bad_lease), &[], &[]).is_allowed());

        // Lease with expires_at_ms <= created_at_ms fails closed (both inverted and zero-TTL).
        let inverted_lease = sample_lease("inverted", &["/nix/store/aaa"], 5_000, 1_000);
        assert!(!evaluate_gc_plan_safety(&empty_plan, core::slice::from_ref(&inverted_lease), &[], &[]).is_allowed());

        let zero_ttl_lease = sample_lease("zero-ttl", &["/nix/store/aaa"], 5_000, 5_000);
        assert!(zero_ttl_lease.validate().is_err());
        assert!(!evaluate_gc_plan_safety(&empty_plan, core::slice::from_ref(&zero_ttl_lease), &[], &[]).is_allowed());

        // Under cross-host clock skew (now_ms < created_at_ms), lease remains fail-closed active.
        let future_created_lease = sample_lease("skewed-clock", &["/nix/store/skewed"], 5_000, 10_000);
        assert!(future_created_lease.is_active(2_000));
        let skewed_plan = sample_plan(&["/nix/store/skewed"], 2_000);
        assert!(
            !evaluate_gc_plan_safety(&skewed_plan, core::slice::from_ref(&future_created_lease), &[], &[]).is_allowed()
        );

        // Lease with unsafe path fails closed.
        let unsafe_lease = sample_lease("unsafe-pin", &["/nix/store/../etc/passwd"], 1_000, 5_000);
        assert!(!evaluate_gc_plan_safety(&empty_plan, core::slice::from_ref(&unsafe_lease), &[], &[]).is_allowed());

        // Unsafe candidate_roots or protected_paths fail closed.
        let bad_candidates = alloc::vec![alloc::string::String::from("relative/candidate")];
        assert!(!evaluate_gc_plan_safety(&empty_plan, &[], &bad_candidates, &[]).is_allowed());

        let bad_protected = alloc::vec![alloc::string::String::from("/nix/store/../tcb")];
        assert!(!evaluate_gc_plan_safety(&empty_plan, &[], &[], &bad_protected).is_allowed());

        // Trailing slash normalization prevents bypassing lease overlap.
        let lease = sample_lease("slash-lease", &["/nix/store/aaa-pkg/"], 1_000, 5_000);
        let plan_with_slash = sample_plan(&["/nix/store/aaa-pkg"], 2_000);
        let dec = evaluate_gc_plan_safety(&plan_with_slash, core::slice::from_ref(&lease), &[], &[]);
        assert!(!dec.is_allowed());
        assert_eq!(dec.conflicting_paths(), &[alloc::string::String::from("/nix/store/aaa-pkg")]);

        // Blank override_reason or invalid store_dir fails closed.
        let mut blank_override = sample_plan(&["/nix/store/ok"], 2_000);
        blank_override.override_reason = Some(alloc::string::String::from("  "));
        blank_override.non_claims = alloc::vec![alloc::string::String::from("valid non-claim")];
        assert!(!evaluate_gc_plan_safety(&blank_override, &[], &[], &[]).is_allowed());

        let mut bad_store_dir = sample_plan(&["/nix/store/ok"], 2_000);
        bad_store_dir.store_dir = alloc::string::String::from("relative/store");
        assert!(!evaluate_gc_plan_safety(&bad_store_dir, &[], &[], &[]).is_allowed());
    }
}
