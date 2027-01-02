use super::*;

pub(super) struct ControlEvidence {
    pub(super) inbox: Option<crate::kernel::ControlRequest>,
    pub(super) queue: Option<ControlQueueReceipt>,
    pub(super) dispatch: Option<crate::kernel::ControlReceipt>,
    pub(super) has_dispatch_gap: bool,
    pub(super) has_conflict: bool,
}

impl ControlEvidence {
    pub(super) fn read(
        root: &crate::node_state::DirectoryRoot,
        request: &crate::kernel::ControlRequest,
    ) -> crate::failures::Result<Self> {
        let inbox = read_optional(root, &super::super::store::paths::control_inbox_path(&request.request_ref)?)?
            .map(|value| crate::kernel::parse_control_request(&value))
            .transpose()?;
        let queue = read_optional(root, &super::super::store::paths::queue_receipt_path(&request.request_ref)?)?
            .map(|value| parse_control_queue_receipt(&value))
            .transpose()?;
        let dispatch =
            read_optional(root, &super::super::store::paths::control_outbox_receipt_path(&request.request_ref)?)?
                .map(|value| crate::kernel::parse_control_receipt(&value))
                .transpose()?;
        let archived =
            read_optional(root, &super::super::store::paths::control_outbox_request_path(&request.request_ref)?)?
                .map(|value| crate::kernel::parse_control_request(&value))
                .transpose()?;
        let dispatch_queue =
            read_optional(root, &super::super::store::paths::dispatch_receipt_path(&request.request_ref)?)?
                .map(|value| parse_control_queue_receipt(&value))
                .transpose()?;
        let operation_value =
            read_optional(root, &super::super::store::paths::control_operation_receipt_path(&request.request_ref)?)?;
        let has_conflict = archived
            .as_ref()
            .is_some_and(|value| value.request_ref != request.request_ref || value.operation != request.operation)
            || dispatch_queue.as_ref().is_some_and(|value| {
                value.decision != "pass"
                    || value.request_ref != request.request_ref
                    || value.operation != request.operation
            });
        let has_dispatch_gap =
            dispatch.is_none() && (archived.is_some() || dispatch_queue.is_some() || operation_value.is_some());
        let evidence = Self {
            inbox,
            queue,
            dispatch,
            has_dispatch_gap,
            has_conflict,
        };
        evidence.validate_queue_location(root, request)?;
        debug_assert!(!request.request_ref.is_empty());
        debug_assert!(!evidence.has_dispatch_gap || evidence.dispatch.is_none());
        Ok(evidence)
    }

    pub(super) fn inbox_observation(&self) -> PublicationObservation<'_> {
        self.inbox.as_ref().map_or(PublicationObservation::Absent, |request| PublicationObservation::Bound {
            operation: &request.operation,
            request_ref: &request.request_ref,
        })
    }

    pub(super) fn queue_observation(&self) -> PublicationObservation<'_> {
        match &self.queue {
            Some(queue) if queue.decision == "pass" => PublicationObservation::Bound {
                operation: &queue.operation,
                request_ref: &queue.request_ref,
            },
            Some(_) => PublicationObservation::Conflict,
            None => PublicationObservation::Absent,
        }
    }

    pub(super) fn dispatch_observation<'a>(
        &'a self,
        request: &'a crate::kernel::ControlRequest,
    ) -> PublicationObservation<'a> {
        if self.has_conflict {
            return PublicationObservation::Conflict;
        }
        if self.has_dispatch_gap {
            return PublicationObservation::Unavailable;
        }
        self.dispatch
            .as_ref()
            .map_or(PublicationObservation::Absent, |control| PublicationObservation::Bound {
                // The canonical request reference binds the operation; control receipts do not repeat it.
                operation: &request.operation,
                request_ref: &control.request_ref,
            })
    }

    fn validate_queue_location(
        &self,
        _root: &crate::node_state::DirectoryRoot,
        request: &crate::kernel::ControlRequest,
    ) -> crate::failures::Result<()> {
        let Some(queue) = &self.queue else {
            return Ok(());
        };
        let expected = match queue.phase.as_str() {
            "enqueue" | "publication-observed" => super::super::store::storage::local_ref(
                "node-control-inbox-path",
                crate::codec::FieldLabel(
                    &super::super::store::paths::control_inbox_path(&request.request_ref)?.display(),
                ),
            )?,
            "dispatch-observed" => super::super::store::storage::local_ref(
                "node-control-outbox-path",
                crate::codec::FieldLabel(
                    &super::super::store::paths::control_outbox_receipt_path(&request.request_ref)?.display(),
                ),
            )?,
            _ => {
                return Err(crate::failures::Failure::invalid_harness(
                    "unsupported publication queue observation phase",
                ));
            }
        };
        if queue.location_ref != expected {
            return Err(crate::failures::Failure::invalid_harness("queue observation location conflicts with request"));
        }
        debug_assert_eq!(queue.location_ref, expected);
        debug_assert!(!expected.is_empty());
        Ok(())
    }
}

pub(super) fn read_optional(
    root: &crate::node_state::DirectoryRoot,
    path: &crate::node_state::RelativePath,
) -> crate::failures::Result<Option<preserves::IOValue>> {
    match root.entry_kind(path)? {
        None => Ok(None),
        Some(crate::node_state::EntryKind::RegularFile) => {
            super::super::store::storage::read_preserves(root, path).map(Some)
        }
        Some(_) => Err(crate::failures::Failure::invalid_harness("publication observation is not a regular file")),
    }
}
