use super::*;

pub(super) struct Publication {
    pub(super) submitted: ControlSubmit,
    pub(super) has_enqueued: bool,
}

struct QueuePublication {
    path: crate::node_state::RelativePath,
    location_ref: String,
    prior: Option<preserves::IOValue>,
}

pub(super) fn write_new(
    root: &crate::node_state::DirectoryRoot,
    path: &crate::node_state::RelativePath,
    value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    let text = crate::codec::to_text(value)?;
    root.write_new(path, text.as_bytes())
}

fn observe_inbox(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    path: &crate::node_state::RelativePath,
) -> crate::failures::Result<bool> {
    if let Some(value) = observations::read_optional(root, path)? {
        let prior = crate::kernel::parse_control_request(&value)?;
        if prior.request_ref != request.request_ref || prior.operation != request.operation {
            return Err(crate::failures::Failure::invalid_harness(
                "existing inbox conflicts with exact control request",
            ));
        }
        return Ok(true);
    }
    Ok(false)
}

fn observe_queue(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
) -> crate::failures::Result<QueuePublication> {
    let path = super::super::store::paths::queue_receipt_path(&request.request_ref)?;
    let location_ref = super::super::store::storage::local_ref(
        "node-control-inbox-path",
        crate::codec::FieldLabel(&super::super::store::paths::control_inbox_path(&request.request_ref)?.display()),
    )?;
    let prior = observations::read_optional(root, &path)?;
    if let Some(value) = &prior {
        let receipt = parse_control_queue_receipt(value)?;
        let is_matching_request = receipt.decision == "pass" && receipt.request_ref == request.request_ref;
        let is_matching_target = receipt.operation == request.operation && receipt.location_ref == location_ref;
        if !is_matching_request || !is_matching_target {
            return Err(crate::failures::Failure::invalid_harness(
                "existing queue evidence conflicts with exact publication",
            ));
        }
    }
    debug_assert!(!location_ref.is_empty());
    debug_assert!(!request.request_ref.is_empty());
    Ok(QueuePublication {
        path,
        location_ref,
        prior,
    })
}

pub(super) fn publish_queue(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    phase: &'static str,
) -> crate::failures::Result<ControlSubmit> {
    let publication = observe_queue(root, request)?;
    write_queue(root, request, phase, publication)
}

fn write_queue(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    phase: &'static str,
    publication: QueuePublication,
) -> crate::failures::Result<ControlSubmit> {
    let receipt_value = match publication.prior {
        Some(value) => value,
        None => {
            let value = super::super::stamping::operations::queue_receipt_value(
                &super::super::stamping::operations::QueueReceiptValueInput {
                    decision: "pass",
                    phase,
                    operation: &request.operation,
                    request_ref: &request.request_ref,
                    location_ref: &publication.location_ref,
                    diagnostics: &[],
                },
            )?;
            write_new(root, &publication.path, &value)?;
            value
        }
    };
    let queue_receipt_ref = super::super::store::storage::import_artifact(root, &receipt_value)?;
    debug_assert!(!queue_receipt_ref.is_empty());
    debug_assert!(receipt_value.is_record());
    Ok(ControlSubmit {
        request_ref: request.request_ref.clone(),
        inbox_entry: super::super::store::paths::control_inbox_entry_name(&request.request_ref),
        queue_receipt_ref,
        queue_receipt_value: receipt_value,
    })
}

pub(super) fn publish_request(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    store: &mut crate::dedupe::PublicationStore<'_>,
) -> crate::failures::Result<Publication> {
    let inbox_path = super::super::store::paths::control_inbox_path(&request.request_ref)?;
    let has_inbox = observe_inbox(root, request, &inbox_path)?;
    let queue = observe_queue(root, request)?;
    debug_assert!(!queue.location_ref.is_empty());
    debug_assert!(!request.request_ref.is_empty());
    let result: crate::failures::Result<Publication> = (|| {
        super::super::store::storage::import_artifact(root, &request.value)?;
        if !has_inbox {
            write_new(root, &inbox_path, &request.value)?;
        }
        let submitted = write_queue(root, request, "enqueue", queue)?;
        Ok(Publication {
            submitted,
            has_enqueued: !has_inbox,
        })
    })();
    result.or_else(|error| {
        store.quarantine()?;
        Err(error)
    })
}

pub(super) fn observe_dispatch(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    control: &crate::kernel::ControlReceipt,
) -> crate::failures::Result<String> {
    if control.request_ref != request.request_ref {
        return Err(crate::failures::Failure::invalid_harness("dispatch observation conflicts with exact request"));
    }
    let value = super::super::stamping::operations::queue_receipt_value(
        &super::super::stamping::operations::QueueReceiptValueInput {
            decision: "pass",
            phase: "dispatch-observed",
            operation: &request.operation,
            request_ref: &request.request_ref,
            location_ref: &control.receipt_ref,
            diagnostics: &[],
        },
    )?;
    // A new observation references the immutable result. It is not an original enqueue receipt.
    super::super::store::storage::import_artifact(root, &value)
}
