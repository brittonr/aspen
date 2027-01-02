#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
const SPLITMIX_MIX_A: u64 = 0xBF58_476D_1CE4_E5B9;
const SPLITMIX_MIX_B: u64 = 0x94D0_49BB_1331_11EB;
const SPLITMIX_SHIFT_A: u32 = 30;
const SPLITMIX_SHIFT_B: u32 = 27;
const SPLITMIX_SHIFT_C: u32 = 31;

pub fn draw_deterministic_entropy(
    profile: &super::super::AdmittedTimeProfile,
    active_generation: u64,
    state: &super::EntropyStreamState,
    request: super::EntropyRequest,
) -> Result<super::EntropyTransition, super::EntropyError> {
    validate_request(profile, active_generation, state, request)?;
    if state.mode != super::EntropyMode::DeterministicSimulation {
        return Err(super::EntropyError::WrongMode {
            expected: super::EntropyMode::DeterministicSimulation,
            actual: state.mode,
        });
    }
    let byte_count = request.requested_bytes();
    let output_len = usize::try_from(byte_count).map_err(|_| super::EntropyError::Overflow)?;
    let seed = state.deterministic_state.ok_or(super::EntropyError::MissingSimulationSeed)?;
    let bytes = deterministic_stream_bytes(StreamRange {
        seed,
        start_position: state.position_bytes,
        output_len,
    })?;
    finish_entropy_transition(state, request, bytes, Some(seed))
}

// The production shell obtains cryptographic bytes externally and supplies
// them here. This core validates purpose, capability, generation, and bounds;
// it neither reads ambient entropy nor treats output bytes as evidence.
pub fn consume_production_entropy(
    profile: &super::super::AdmittedTimeProfile,
    active_generation: u64,
    state: &super::EntropyStreamState,
    request: super::EntropyRequest,
    supplied_secret_bytes: Vec<u8>,
) -> Result<super::EntropyTransition, super::EntropyError> {
    validate_request(profile, active_generation, state, request)?;
    if state.mode != super::EntropyMode::ProductionCryptographic {
        return Err(super::EntropyError::WrongMode {
            expected: super::EntropyMode::ProductionCryptographic,
            actual: state.mode,
        });
    }
    let actual = u64::try_from(supplied_secret_bytes.len()).map_err(|_| super::EntropyError::Overflow)?;
    let expected = request.requested_bytes();
    if actual != expected {
        return Err(super::EntropyError::SuppliedByteCountMismatch { expected, actual });
    }
    finish_entropy_transition(state, request, supplied_secret_bytes, None)
}

fn validate_request(
    profile: &super::super::AdmittedTimeProfile,
    active_generation: u64,
    state: &super::EntropyStreamState,
    request: super::EntropyRequest,
) -> Result<(), super::EntropyError> {
    if state.profile_ref != profile.profile_ref {
        return Err(super::EntropyError::ProfileMismatch);
    }
    super::ensure_generation(crate::shared::GenerationCheck {
        expected: active_generation,
        actual: state.generation,
    })?;
    let request_bytes = request.requested_bytes();
    if request_bytes == 0 {
        return Err(super::EntropyError::EmptyRequest);
    }
    if matches!(request, super::EntropyRequest::BoundedChoice { upper_exclusive: 0 }) {
        return Err(super::EntropyError::InvalidChoiceBound);
    }
    if request_bytes > profile.max_entropy_request_bytes {
        return Err(super::EntropyError::RequestLimitExceeded {
            actual: request_bytes,
            maximum: profile.max_entropy_request_bytes,
        });
    }
    let total = state.position_bytes.checked_add(request_bytes).ok_or(super::EntropyError::Overflow)?;
    if total > profile.max_entropy_total_bytes {
        return Err(super::EntropyError::TotalLimitExceeded {
            actual: total,
            maximum: profile.max_entropy_total_bytes,
        });
    }
    debug_assert!(request_bytes > 0 && request_bytes <= profile.max_entropy_request_bytes);
    debug_assert!(total <= profile.max_entropy_total_bytes);
    Ok(())
}

fn finish_entropy_transition(
    state: &super::EntropyStreamState,
    request: super::EntropyRequest,
    bytes: Vec<u8>,
    deterministic_state: Option<u64>,
) -> Result<super::EntropyTransition, super::EntropyError> {
    let request_bytes = request.requested_bytes();
    let mut next = state.clone();
    next.position_bytes = next.position_bytes.checked_add(request_bytes).ok_or(super::EntropyError::Overflow)?;
    next.deterministic_state = deterministic_state;
    let value = match request {
        super::EntropyRequest::Bytes { .. } => super::EntropyValue::Bytes(bytes),
        super::EntropyRequest::BoundedChoice { upper_exclusive } => {
            let sample = u64::from_le_bytes(bytes.as_slice().try_into().map_err(|_| super::EntropyError::Overflow)?);
            super::EntropyValue::Choice(bounded_choice(ChoiceBound {
                sample,
                upper_exclusive,
            })?)
        }
    };
    debug_assert_eq!(next.position_bytes, state.position_bytes.saturating_add(request_bytes));
    debug_assert_eq!(next.deterministic_state, deterministic_state);
    Ok(super::EntropyTransition {
        next,
        value,
        request_bytes,
    })
}

struct StreamRange {
    seed: u64,
    start_position: u64,
    output_len: usize,
}

fn deterministic_stream_bytes(range: StreamRange) -> Result<Vec<u8>, super::EntropyError> {
    let mut bytes = Vec::with_capacity(range.output_len);
    let mut absolute = range.start_position;
    while bytes.len() < range.output_len {
        let block_index = absolute / super::CHOICE_SAMPLE_BYTES;
        let byte_index =
            usize::try_from(absolute % super::CHOICE_SAMPLE_BYTES).map_err(|_| super::EntropyError::Overflow)?;
        let prior_blocks = SPLITMIX_GAMMA.wrapping_mul(block_index);
        let mut generator = range.seed.wrapping_add(prior_blocks);
        let sample_bytes = splitmix64_next(&mut generator).to_le_bytes();
        let remaining = range.output_len.saturating_sub(bytes.len());
        let take = remaining.min(sample_bytes.len().saturating_sub(byte_index));
        bytes.extend_from_slice(&sample_bytes[byte_index..byte_index.saturating_add(take)]);
        absolute = absolute
            .checked_add(u64::try_from(take).map_err(|_| super::EntropyError::Overflow)?)
            .ok_or(super::EntropyError::Overflow)?;
    }
    Ok(bytes)
}

fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(SPLITMIX_GAMMA);
    let mut mixed = *state;
    mixed = (mixed ^ (mixed >> SPLITMIX_SHIFT_A)).wrapping_mul(SPLITMIX_MIX_A);
    mixed = (mixed ^ (mixed >> SPLITMIX_SHIFT_B)).wrapping_mul(SPLITMIX_MIX_B);
    mixed ^ (mixed >> SPLITMIX_SHIFT_C)
}

struct ChoiceBound {
    sample: u64,
    upper_exclusive: u64,
}

/// The high half of a `u64 x u64` product always fits `u64`; the checked conversion cannot fail.
fn bounded_choice(choice: ChoiceBound) -> Result<u64, super::EntropyError> {
    let product = u128::from(choice.sample).saturating_mul(u128::from(choice.upper_exclusive));
    u64::try_from(product >> u64::BITS).map_err(|_| super::EntropyError::Overflow)
}
