//! Pure, fail-closed evaluation of host `mantle store gc` eviction plans.

use super::checks::*;
use super::hashing::*;
use super::*;

type ActiveLeasePins<'a> = (&'a str, alloc::vec::Vec<alloc::string::String>);
type LeaseCollectError = (
    alloc::vec::Vec<alloc::string::String>,
    alloc::vec::Vec<alloc::string::String>,
    alloc::string::String,
);

/// Pure, fail-closed evaluation of a host's `mantle store gc` eviction plan against active fleet
/// build leases, unpromoted Rising-Tide candidate store roots, and protected TCB/rescue paths.
pub fn evaluate_gc_plan_safety(
    plan: &MantleGcPlan,
    active_leases: &[MantleGcLease],
    candidate_roots: &[alloc::string::String],
    protected_paths: &[alloc::string::String],
) -> GcSafetyDecision {
    let normalized_store_dir = match validate_plan_header(plan) {
        Ok(dir) => dir,
        Err(reason) => return deny_plan(plan, alloc::vec::Vec::new(), alloc::vec::Vec::new(), reason),
    };
    let (normalized_evict, normalized_candidates, normalized_protected) =
        match normalize_plan_inputs(plan, candidate_roots, protected_paths) {
            Ok(sets) => sets,
            Err((bad_paths, reason)) => return deny_plan(plan, bad_paths, alloc::vec::Vec::new(), reason),
        };
    let (active_lease_ids, unexpired_leases) = match collect_active_leases(active_leases, plan.fabric_time_ms) {
        Ok(res) => res,
        Err((bad_paths, bad_ids, reason)) => return deny_plan(plan, bad_paths, bad_ids, reason),
    };
    let (conflicting_paths, blocking_lease_ids, conflict_reasons) =
        collect_gc_conflicts(&normalized_evict, &unexpired_leases, &normalized_candidates, &normalized_protected);
    if !conflicting_paths.is_empty() {
        let reasons_joined = conflict_reasons.into_iter().collect::<alloc::vec::Vec<_>>().join("; ");
        return deny_plan(
            plan,
            conflicting_paths.into_iter().collect(),
            blocking_lease_ids.into_iter().collect(),
            reasons_joined,
        );
    }
    let Some(next_fence) = plan.generation_fence.checked_add(1) else {
        return deny_plan(
            plan,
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
    debug_assert!(conflicting_paths.is_empty());
    debug_assert!(next_fence > plan.generation_fence);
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

fn deny_plan(
    plan: &MantleGcPlan,
    conflicting_paths: alloc::vec::Vec<alloc::string::String>,
    blocking_lease_ids: alloc::vec::Vec<alloc::string::String>,
    reason: alloc::string::String,
) -> GcSafetyDecision {
    GcSafetyDecision::Deny {
        schema: alloc::string::String::from(MANTLE_GC_DECISION_SCHEMA),
        host: plan.host.clone(),
        plan_digest_blake3: plan.plan_digest_blake3.clone(),
        fabric_time_ms: plan.fabric_time_ms,
        conflicting_paths,
        blocking_lease_ids,
        reason,
    }
}

fn validate_plan_header(plan: &MantleGcPlan) -> Result<alloc::string::String, alloc::string::String> {
    validate_safe_stem(&plan.host, molten_preserves_core::view::FieldLabel("host"))
        .map_err(|error| alloc::format!("{error}"))?;
    let normalized_store_dir =
        normalize_and_validate_store_path(&plan.store_dir, molten_preserves_core::view::FieldLabel("store_dir"))
            .map_err(|error| alloc::format!("{error}"))?;
    validate_blake3_hex(&plan.plan_digest_blake3, molten_preserves_core::view::FieldLabel("plan_digest_blake3"))
        .map_err(|error| alloc::format!("{error}"))?;
    validate_plan_override_and_non_claims(plan)?;
    Ok(normalized_store_dir)
}

type NormalizedInputs = (
    alloc::vec::Vec<alloc::string::String>,
    alloc::vec::Vec<alloc::string::String>,
    alloc::vec::Vec<alloc::string::String>,
);

fn normalize_plan_inputs(
    plan: &MantleGcPlan,
    candidate_roots: &[alloc::string::String],
    protected_paths: &[alloc::string::String],
) -> Result<NormalizedInputs, (alloc::vec::Vec<alloc::string::String>, alloc::string::String)> {
    let evict = normalize_path_set(&plan.evict_paths, "evict_paths")?;
    let candidates = normalize_path_set(candidate_roots, "candidate_roots")?;
    let protected = normalize_path_set(protected_paths, "protected_paths")?;
    Ok((evict, candidates, protected))
}

fn normalize_lease_pins(lease: &MantleGcLease) -> Result<alloc::vec::Vec<alloc::string::String>, LeaseCollectError> {
    let mut normalized_pins = alloc::vec::Vec::with_capacity(lease.pinned_store_paths.len());
    for pin in &lease.pinned_store_paths {
        match normalize_and_validate_store_path(pin, molten_preserves_core::view::FieldLabel("pinned_store_paths")) {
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
    Ok(normalized_pins)
}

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
            let normalized_pins = normalize_lease_pins(lease)?;
            active_lease_ids.insert(lease.lease_id.clone());
            unexpired_leases.push((lease.lease_id.as_str(), normalized_pins));
        }
    }
    debug_assert!(unexpired_leases.len() <= active_leases.len());
    debug_assert!(active_lease_ids.len() <= unexpired_leases.len());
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
    let mut blocking_lease_ids: alloc::collections::BTreeSet<&str> = alloc::collections::BTreeSet::new();
    let mut conflict_reasons = alloc::collections::BTreeSet::new();

    for evict in normalized_evict {
        for (lease_id, pins) in unexpired_leases {
            for pin in pins {
                if store_paths_overlap(StorePathPair {
                    left: evict,
                    right: pin,
                }) {
                    conflicting_paths.insert(evict.clone());
                    blocking_lease_ids.insert(*lease_id);
                    conflict_reasons.insert(alloc::format!(
                        "evict path `{evict}` overlaps active lease `{lease_id}` pinned path `{pin}`"
                    ));
                }
            }
        }
        for candidate in normalized_candidates {
            if store_paths_overlap(StorePathPair {
                left: evict,
                right: candidate,
            }) {
                conflicting_paths.insert(evict.clone());
                conflict_reasons.insert(alloc::format!(
                    "evict path `{evict}` overlaps unpromoted Rising-Tide candidate root `{candidate}`"
                ));
            }
        }
        for protected in normalized_protected {
            if store_paths_overlap(StorePathPair {
                left: evict,
                right: protected,
            }) {
                conflicting_paths.insert(evict.clone());
                conflict_reasons
                    .insert(alloc::format!("evict path `{evict}` overlaps protected TCB/rescue path `{protected}`"));
            }
        }
    }

    let blocking_lease_ids = blocking_lease_ids.into_iter().map(alloc::string::String::from).collect();
    debug_assert!(conflicting_paths.len() <= normalized_evict.len());
    debug_assert_eq!(conflicting_paths.is_empty(), conflict_reasons.is_empty());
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
        match normalize_and_validate_store_path(path, molten_preserves_core::view::FieldLabel(field)) {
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
    debug_assert!(bad_paths.is_empty());
    debug_assert!(normalized.len() <= paths.len());
    Ok(normalized.into_iter().collect())
}
