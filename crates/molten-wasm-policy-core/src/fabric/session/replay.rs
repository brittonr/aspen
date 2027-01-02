//! Canonical Preserves payload validation and zero-adapter offline replay divergence detection
//! for `molten.wasm.component.fabric.v1`.
// r[impl molten.wasm_component.admitted_fabric_effect_world]

/// Validates canonical packed Preserves guest output or hostcall bytes against strict structural
/// bounds, rejecting trailing bytes, annotations, non-canonical integers, and over-depth payloads.
pub fn validate_canonical_output(bytes: &[u8], max_bytes: u64) -> crate::fabric::Result<alloc::string::String> {
    let limits = molten_preserves_core::reader::DecodeLimits {
        max_bytes,
        max_depth: crate::fabric::MAX_PRESERVES_DEPTH,
        max_nodes: crate::fabric::MAX_PRESERVES_NODES,
        max_container_items: crate::fabric::MAX_CONTAINER_ITEMS,
    };
    let _value = molten_preserves_core::reader::decode_canonical(bytes, &limits).map_err(|error| {
        crate::fabric::Denial::new(
            crate::fabric::DenialClass::NonCanonicalPayload,
            alloc::format!("non-canonical or over-bound Preserves payload: {error}"),
        )
    })?;
    Ok(molten_preserves_core::identity::ContentRef::of_bytes(bytes).into_string())
}

/// Environment invariants required before admitting offline replay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Environment {
    pub live_adapter_count: u32,
    pub authority_grant_count: u32,
}

/// Exact first-divergence diagnostic when offline replay mismatches a persisted effect entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    pub sequence: u64,
    pub field: &'static str,
    pub expected: alloc::string::String,
    pub actual: alloc::string::String,
}

/// Verifies one offline replay step under zero live adapters and zero authority grants, halting
/// at the exact first fence, sequence, operation, request carrier, or recorded response divergence.
pub fn verify_offline_step(
    environment: Environment,
    expected: &super::RecordedEffectEntry,
    observed: &super::RecordedEffectEntry,
) -> crate::fabric::Result<()> {
    if environment.live_adapter_count != 0 || environment.authority_grant_count != 0 {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::ReplayEnvironmentUnsafe,
            alloc::format!(
                "offline replay requires 0 live adapters and 0 authority grants (got {}, {})",
                environment.live_adapter_count,
                environment.authority_grant_count
            ),
        ));
    }
    debug_assert_eq!(environment.live_adapter_count, 0);
    debug_assert_eq!(environment.authority_grant_count, 0);
    match first_divergence(expected, observed) {
        None => Ok(()),
        Some(diff) => Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::ReplayDivergence,
            alloc::format!(
                "first divergence at sequence {} field {}: expected {}, got {}",
                diff.sequence,
                diff.field,
                diff.expected,
                diff.actual
            ),
        )),
    }
}

fn first_divergence(
    expected: &super::RecordedEffectEntry,
    observed: &super::RecordedEffectEntry,
) -> Option<Divergence> {
    if expected.fence != observed.fence {
        return Some(Divergence {
            sequence: expected.sequence,
            field: "fence",
            expected: alloc::format!("({},{})", expected.fence.generation, expected.fence.incarnation),
            actual: alloc::format!("({},{})", observed.fence.generation, observed.fence.incarnation),
        });
    }
    if expected.sequence != observed.sequence {
        return Some(Divergence {
            sequence: expected.sequence,
            field: "sequence",
            expected: alloc::format!("{}", expected.sequence),
            actual: alloc::format!("{}", observed.sequence),
        });
    }
    if expected.operation != observed.operation {
        return Some(Divergence {
            sequence: expected.sequence,
            field: "operation",
            expected: alloc::string::String::from(expected.operation.effect_id()),
            actual: alloc::string::String::from(observed.operation.effect_id()),
        });
    }
    if expected.request_ref != observed.request_ref {
        return Some(Divergence {
            sequence: expected.sequence,
            field: "request_ref",
            expected: expected.request_ref.clone(),
            actual: observed.request_ref.clone(),
        });
    }
    if expected.outcome != observed.outcome {
        return Some(Divergence {
            sequence: expected.sequence,
            field: "outcome",
            expected: alloc::format!("{:?}", expected.outcome),
            actual: alloc::format!("{:?}", observed.outcome),
        });
    }
    debug_assert_eq!(expected.fence, observed.fence);
    debug_assert_eq!(expected.sequence, observed.sequence);
    None
}
