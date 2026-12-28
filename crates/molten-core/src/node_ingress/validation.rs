#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
const MAX_OPERATION_CHARS: usize = 256;

pub(super) fn has_valid_identity(input: &super::ReconcileInput<'_>) -> bool {
    crate::shared::is_canonical_blake3_ref(input.operation_ref)
        && crate::shared::is_canonical_blake3_ref(input.request_ref)
        && is_valid_operation(input.operation)
        && input
            .intent
            .is_none_or(|intent| intent.operation_ref == input.operation_ref && intent.request_ref == input.request_ref)
}

pub(super) fn has_conflicting_observation(input: &super::ReconcileInput<'_>) -> bool {
    [input.inbox, input.queue, input.dispatch].into_iter().any(|observation| match observation {
        super::PublicationObservation::Absent | super::PublicationObservation::Unavailable => false,
        super::PublicationObservation::Conflict => true,
        super::PublicationObservation::Bound { operation, request_ref } => {
            operation != input.operation || request_ref != input.request_ref
        }
    })
}

pub(super) fn has_unavailable_observation(input: &super::ReconcileInput<'_>) -> bool {
    [input.inbox, input.queue, input.dispatch].into_iter().any(|observation| match observation {
        super::PublicationObservation::Unavailable => true,
        super::PublicationObservation::Absent
        | super::PublicationObservation::Bound { .. }
        | super::PublicationObservation::Conflict => false,
    })
}

fn is_valid_operation(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_OPERATION_CHARS
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':'))
}
