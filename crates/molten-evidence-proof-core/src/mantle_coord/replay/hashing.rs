//! Domain-separated BLAKE3 digest helpers for Mantle GC decisions and Flake-Replay records.

use super::*;

pub(super) struct DecisionDigestInput<'a> {
    pub host: &'a str,
    pub store_dir: &'a str,
    pub plan_digest_blake3: &'a str,
    pub generation_fence: u64,
    pub fabric_time_ms: u64,
    pub evict_paths: &'a [alloc::string::String],
    pub active_lease_ids: &'a [alloc::string::String],
    pub candidate_roots: &'a [alloc::string::String],
    pub protected_paths: &'a [alloc::string::String],
    pub override_reason: Option<&'a str>,
    pub non_claims: &'a [alloc::string::String],
}

pub(super) fn compute_gc_decision_digest(input: &DecisionDigestInput<'_>) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(MANTLE_GC_DECISION_DIGEST_DOMAIN);
    hasher = hash_len_prefixed_str(hasher, MANTLE_GC_DECISION_SCHEMA);
    hasher = hash_len_prefixed_str(hasher, input.host);
    hasher = hash_len_prefixed_str(hasher, input.store_dir);
    hasher = hash_len_prefixed_str(hasher, input.plan_digest_blake3);
    hasher.update(&input.generation_fence.to_le_bytes());
    hasher.update(&input.fabric_time_ms.to_le_bytes());
    hasher = hash_str_slice(hasher, input.evict_paths);
    hasher = hash_str_slice(hasher, input.active_lease_ids);
    hasher = hash_str_slice(hasher, input.candidate_roots);
    hasher = hash_str_slice(hasher, input.protected_paths);
    hasher = hash_opt_str(hasher, input.override_reason);
    hasher = hash_str_slice(hasher, input.non_claims);
    alloc::string::String::from(hasher.finalize().to_hex().as_str())
}

pub(super) fn hash_len_prefixed_str(mut hasher: blake3::Hasher, value: &str) -> blake3::Hasher {
    hasher.update(&(value.len() as u64).to_le_bytes());
    hasher.update(value.as_bytes());
    hasher
}

fn hash_opt_str(mut hasher: blake3::Hasher, value: Option<&str>) -> blake3::Hasher {
    match value {
        None => {
            hasher.update(&[0u8]);
            hasher
        }
        Some(text) => {
            hasher.update(&[1u8]);
            hash_len_prefixed_str(hasher, text)
        }
    }
}

pub(super) fn hash_str_slice(mut hasher: blake3::Hasher, values: &[alloc::string::String]) -> blake3::Hasher {
    hasher.update(&(values.len() as u64).to_le_bytes());
    for item in values {
        hasher = hash_len_prefixed_str(hasher, item);
    }
    hasher
}
