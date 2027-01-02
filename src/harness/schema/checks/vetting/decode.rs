pub(super) fn parse_admission_authority(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<super::super::super::model::observed::AdmissionAuthorityEvidence> {
    let authority_value = crate::codec::value_to_iovalue(value);
    let fields = super::super::super::model::fields::simple_record(&authority_value, "authority", 10)?;
    let (basalt_enforcement_receipt_ref, basalt_enforcement_receipt_value) = parse_authority_basalt(&fields)?;
    debug_assert_eq!(fields.fields_iter().count(), 10);
    debug_assert!(!basalt_enforcement_receipt_ref.is_empty());
    Ok(super::super::super::model::observed::AdmissionAuthorityEvidence {
        source: super::super::super::model::fields::required_record_string(
            &fields[0],
            "source",
            crate::codec::FieldLabel("admission authority source"),
        )?,
        capability_ref: super::super::super::model::fields::required_record_hash(
            &fields[1],
            "capability-ref",
            crate::codec::FieldLabel("admission authority capability ref"),
        )?,
        authorized: super::super::super::model::fields::required_record_bool(
            &fields[2],
            "authorized",
            crate::codec::FieldLabel("admission authority authorized"),
        )?,
        grant_ref: super::super::super::model::fields::optional_request_string(
            &fields[3],
            "admission authority grant ref",
        )?,
        request_ref: super::super::super::model::fields::required_record_hash(
            &fields[4],
            "request-ref",
            crate::codec::FieldLabel("admission authority request ref"),
        )?,
        proofset_ref: super::super::super::model::fields::required_record_hash(
            &fields[5],
            "ucan-proofset-ref",
            crate::codec::FieldLabel("admission authority UCAN proofset ref"),
        )?,
        ucan_verification_receipt_refs: super::super::super::model::fields::required_record_hash_sequence(
            &fields[6],
            "ucan-verification-receipt-refs",
            crate::codec::FieldLabel("admission authority UCAN verification receipt refs"),
        )?,
        derived_grant_refs: super::super::super::model::fields::required_record_hash_sequence(
            &fields[7],
            "derived-grant-refs",
            crate::codec::FieldLabel("admission authority derived grant refs"),
        )?,
        basalt_enforcement_receipt_ref,
        basalt_enforcement_receipt_value,
    })
}

fn parse_authority_basalt(
    fields: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<(String, preserves::IOValue)> {
    let receipt_ref = super::super::super::model::fields::required_record_hash(
        &fields[8],
        "basalt-enforcement-receipt-ref",
        crate::codec::FieldLabel("admission authority Basalt enforcement receipt ref"),
    )?;
    let receipt_value = super::super::super::model::fields::required_record_iovalue(
        &fields[9],
        "basalt-enforcement-receipt",
        crate::codec::FieldLabel("admission authority Basalt enforcement receipt"),
    )?;
    if crate::codec::canonical_hash(&receipt_value)? != receipt_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "admission authority Basalt enforcement receipt ref does not match embedded receipt",
        ));
    }
    Ok((receipt_ref, receipt_value))
}

pub(super) fn parse_admission_decision(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<crate::engine::GateDecision> {
    let decision_value = crate::codec::value_to_iovalue(value);
    let decision = super::super::super::model::fields::simple_record(&decision_value, "decision", 2)?;
    let status = super::super::super::model::fields::required_string(&decision[0], "admission decision status")?;
    let reason = super::super::super::model::fields::required_string(&decision[1], "admission decision reason")?;
    match status.as_str() {
        "allow" => Ok(crate::engine::GateDecision::Allow { reason }),
        "deny" => Ok(crate::engine::GateDecision::Deny { reason }),
        other => Err(crate::failures::Failure::invalid_harness(format!("unknown admission decision status {other}"))),
    }
}
