use super::*;
pub(super) fn read_receipt(value: &crate::system_extension::GuestCallbackValue) -> crate::failures::Result<Receipt> {
    let decoded = crate::codec::strict_canonical_decode_with_ref(
        &value.bytes,
        &value.value_ref,
        crate::codec::FieldLabel("native actor callback receipt"),
    )?;
    let fields = crate::codec::simple_record_fields(
        &decoded.value,
        "system-extension-callback-receipt-v1",
        CALLBACK_RECEIPT_FIELDS,
    )?;
    let is_request_schema = crate::codec::required_string_field(&fields[0], "callback schema")?
        == crate::system_extension::SYSTEM_EXTENSION_CALLBACK_SCHEMA
        && crate::codec::record_string_field(&fields[4], crate::codec::RecordField {
            record: "callback",
            field: "callback kind",
        })? == "request";
    if !is_request_schema {
        return Err(super::super::invalid(
            "native actor requires original successful effect-free request callback receipt",
        ));
    }
    let is_effect_free_success = crate::codec::record_string_field(&fields[9], crate::codec::RecordField {
        record: "decision",
        field: "callback decision",
    })? == "succeeded"
        && crate::codec::record_content_ref_strings(
            &fields[11],
            crate::codec::RecordField {
                record: "effect-refs",
                field: "callback effects",
            },
            0,
        )?
        .is_empty();
    if !is_effect_free_success {
        return Err(super::super::invalid(
            "native actor requires original successful effect-free request callback receipt",
        ));
    }
    let state_field = crate::codec::value_to_iovalue(&fields[12]);
    let state_record = crate::codec::simple_record_fields(&state_field, "state-ref", 1)?;
    let state_ref = crate::codec::optional_content_ref_string(&state_record[0], "callback state")?
        .ok_or_else(|| super::super::invalid("native actor callback has no semantic state result"))?;
    let manifest_ref = crate::codec::record_content_ref_string(&fields[1], crate::codec::RecordField {
        record: "manifest-ref",
        field: "callback manifest",
    })?;
    let event_ref = crate::codec::record_content_ref_string(&fields[7], crate::codec::RecordField {
        record: "event-ref",
        field: "callback event",
    })?;
    debug_assert!(!manifest_ref.is_empty());
    debug_assert!(!state_ref.is_empty());
    Ok(Receipt {
        manifest_ref,
        generation: number_field(&fields[5], "generation")?,
        sequence: number_field(&fields[6], "sequence")?,
        event_ref,
        state_ref,
    })
}

pub(super) fn number_field(value: &preserves::Value<preserves::IOValue>, label: &str) -> crate::failures::Result<u64> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = crate::codec::simple_record_fields(&value, label, 1)?;
    fields[0]
        .as_u64()
        .ok_or_else(|| super::super::invalid(format!("native actor callback {label} is not u64")))?
        .map_err(super::super::problem)
}

pub(super) struct PublicationSpec<'a> {
    pub(super) parent_ref: &'a str,
    pub(super) role: &'a str,
    pub(super) value_ref: &'a str,
    pub(super) generation: u64,
}

pub(super) struct PublicationCheck<'a> {
    pub(super) operation_ref: &'a str,
    pub(super) parent_ref: &'a str,
    pub(super) generation: u64,
}

pub(super) fn publication_ref(spec: PublicationSpec<'_>) -> String {
    crate::system_extension::guest_identity_ref(&[
        "native-value-publication-operation-v2",
        spec.parent_ref,
        spec.role,
        spec.value_ref,
        &spec.generation.to_string(),
    ])
}

pub(super) fn publication_completed(
    record: &crate::system_extension::GuestInstanceRecord,
    check: PublicationCheck<'_>,
) -> bool {
    record.completed_operations.iter().any(|operation| {
        completed(operation, crate::system_extension::GuestOperationKind::ValuePublication, check.generation)
            && operation.operation_ref == check.operation_ref
            && operation.parent_ref == check.parent_ref
    })
}

pub(super) fn completed(
    operation: &crate::system_extension::GuestOperationRecord,
    kind: crate::system_extension::GuestOperationKind,
    generation: u64,
) -> bool {
    operation.kind == kind
        && operation.generation.get() == generation
        && operation.state == crate::system_extension::GuestOperationState::Terminal
        && operation.terminal_ref.is_some()
}
