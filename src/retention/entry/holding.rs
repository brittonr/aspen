//! Pins, unpins, reference indexes, and retention evaluations against the capability store.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

#[derive(Debug, Clone, Copy)]
pub struct UnpinObjectInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub pin_ref: &'a str,
    pub requester_ref: &'a str,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub has_authority: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct ReferenceIndexForObjectInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retained_refs: &'a [String],
    pub remote_refs: &'a [String],
    pub is_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub requester_ref: &'a str,
    pub is_reference_index_complete: bool,
    pub retained_refs: &'a [String],
    pub remote_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub has_delete_authority: bool,
    pub has_remote_gc_clearance: bool,
}

pub fn pin_object(
    root: &std::path::Path,
    input: molten_retention_core::holds::anchor::PinInput,
) -> crate::failures::Result<molten_retention_core::holds::anchor::PinOperation> {
    pin_object_with_root(&super::super::stockroom::open_capability_retention_root(root)?, input)
}

pub fn pin_object_with_root(
    root: &super::super::CapabilityRetentionRoot,
    input: molten_retention_core::holds::anchor::PinInput,
) -> crate::failures::Result<molten_retention_core::holds::anchor::PinOperation> {
    super::super::stockroom::ensure_store(root)?;
    let pin =
        molten_retention_core::holds::anchor::parse_pin(&molten_retention_core::holds::anchor::pin_value(&input)?)?;
    let pins = molten_retention_core::port::Directory::Pins;
    super::super::stockroom::write_artifact(root, pins, &pin.pin_ref, &pin.value)?;
    let store = super::super::stockroom::Shelf(root);
    let operation = molten_retention_core::holds::anchor::pin_operation(&store, &input, pin)?;
    let receipts = molten_retention_core::port::Directory::Receipts;
    super::super::stockroom::write_artifact(root, receipts, &operation.receipt.receipt_ref, &operation.receipt.value)?;
    Ok(operation)
}

pub fn unpin_object(
    input: UnpinObjectInput<'_>,
) -> crate::failures::Result<molten_retention_core::holds::verdict::Receipt> {
    let root = super::super::stockroom::open_capability_retention_root(input.root)?;
    unpin_object_with_root(UnpinObjectInput {
        root: &root,
        pin_ref: input.pin_ref,
        requester_ref: input.requester_ref,
        policy_refs: input.policy_refs,
        evidence_refs: input.evidence_refs,
        has_authority: input.has_authority,
    })
}

pub fn unpin_object_with_root(
    input: UnpinObjectInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::holds::verdict::Receipt> {
    super::super::stockroom::ensure_store(input.root)?;
    let request = molten_retention_core::holds::anchor::UnpinInput {
        pin_ref: input.pin_ref,
        requester_ref: input.requester_ref,
        policy_refs: input.policy_refs,
        evidence_refs: input.evidence_refs,
        has_authority: input.has_authority,
    };
    let store = super::super::stockroom::Shelf(input.root);
    let unpinning = molten_retention_core::holds::anchor::begin_unpin(&store, &request)?;
    if let Some(pin_ref) = unpinning.removable_pin_ref.as_deref() {
        super::super::stockroom::remove_artifact(input.root, molten_retention_core::port::Directory::Pins, pin_ref)?;
    }
    let receipt = molten_retention_core::holds::anchor::finish_unpin(&store, &request, &unpinning)?;
    let receipts = molten_retention_core::port::Directory::Receipts;
    super::super::stockroom::write_artifact(input.root, receipts, &receipt.receipt_ref, &receipt.value)?;
    Ok(receipt)
}

pub fn reference_index_for_object(
    input: ReferenceIndexForObjectInput<'_>,
) -> crate::failures::Result<molten_retention_core::holds::reach::ReferenceIndex> {
    let root = super::super::stockroom::open_capability_retention_root(input.root)?;
    reference_index_for_object_with_root(ReferenceIndexForObjectInput {
        root: &root,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retained_refs: input.retained_refs,
        remote_refs: input.remote_refs,
        is_complete: input.is_complete,
    })
}

pub fn reference_index_for_object_with_root(
    input: ReferenceIndexForObjectInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::holds::reach::ReferenceIndex> {
    super::super::stockroom::ensure_store(input.root)?;
    let query = molten_retention_core::holds::reach::IndexQuery {
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retained_refs: input.retained_refs,
        remote_refs: input.remote_refs,
        is_complete: input.is_complete,
    };
    Ok(molten_retention_core::holds::reach::reference_index_for_object(
        &super::super::stockroom::Shelf(input.root),
        &query,
    )?)
}

pub fn evaluate(
    input: EvaluationInput<'_>,
) -> crate::failures::Result<molten_retention_core::holds::judge::Evaluation> {
    let root = super::super::stockroom::open_capability_retention_root(input.root)?;
    evaluate_with_root(EvaluationInput {
        root: &root,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        requester_ref: input.requester_ref,
        is_reference_index_complete: input.is_reference_index_complete,
        retained_refs: input.retained_refs,
        remote_refs: input.remote_refs,
        policy_refs: input.policy_refs,
        evidence_refs: input.evidence_refs,
        has_delete_authority: input.has_delete_authority,
        has_remote_gc_clearance: input.has_remote_gc_clearance,
    })
}

pub fn evaluate_with_root(
    input: EvaluationInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::holds::judge::Evaluation> {
    super::super::stockroom::ensure_store(input.root)?;
    let request = kernel_evaluation(&input);
    let evaluation =
        molten_retention_core::holds::judge::evaluate(&super::super::stockroom::Shelf(input.root), &request)?;
    let receipt = &evaluation.receipt;
    let receipts = molten_retention_core::port::Directory::Receipts;
    super::super::stockroom::write_artifact(input.root, receipts, &receipt.receipt_ref, &receipt.value)?;
    if let Some(tombstone) = evaluation.tombstone.as_ref() {
        let tombstones = molten_retention_core::port::Directory::Tombstones;
        super::super::stockroom::write_artifact(input.root, tombstones, &tombstone.tombstone_ref, &tombstone.value)?;
    }
    Ok(evaluation)
}

/// The rootless kernel request of an evaluation input.
pub(in crate::custody) fn kernel_evaluation<'a, Root: ?Sized>(
    input: &EvaluationInput<'a, Root>,
) -> molten_retention_core::holds::judge::EvaluationInput<'a> {
    molten_retention_core::holds::judge::EvaluationInput {
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        requester_ref: input.requester_ref,
        is_reference_index_complete: input.is_reference_index_complete,
        retained_refs: input.retained_refs,
        remote_refs: input.remote_refs,
        policy_refs: input.policy_refs,
        evidence_refs: input.evidence_refs,
        has_delete_authority: input.has_delete_authority,
        has_remote_gc_clearance: input.has_remote_gc_clearance,
    }
}
