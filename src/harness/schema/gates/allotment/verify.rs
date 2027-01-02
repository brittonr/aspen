pub(in super::super::super) fn parse_basalt_resource_preflight_evidence(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<super::BasaltResourcePreflightEvidence> {
    let value = crate::codec::value_to_iovalue(value);
    let receipt = super::super::super::model::fields::simple_record(&value, "basalt-resource-preflight", 8)?;
    check_basalt_resource_header(&receipt)?;
    let envelope_ref = super::super::super::model::fields::required_record_hash(
        &receipt[4],
        "envelope-ref",
        crate::codec::FieldLabel("Basalt resource preflight envelope ref"),
    )?;
    let budget_ref = super::super::super::model::fields::required_record_hash(
        &receipt[5],
        "budget-ref",
        crate::codec::FieldLabel("Basalt resource preflight budget ref"),
    )?;
    let normalized_source_ref = super::super::super::model::fields::required_record_hash(
        &receipt[6],
        "normalized-source-ref",
        crate::codec::FieldLabel("Basalt resource preflight source ref"),
    )?;
    let reason = super::super::super::model::fields::required_record_string(
        &receipt[7],
        "reason",
        crate::codec::FieldLabel("Basalt resource preflight reason"),
    )?;
    if reason != "accepted" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt resource preflight reason {reason}"
        )));
    }
    debug_assert_eq!(reason, "accepted");
    debug_assert!(!envelope_ref.is_empty());
    Ok(super::BasaltResourcePreflightEvidence {
        receipt_ref: crate::codec::canonical_hash(&value)?,
        envelope_ref,
        budget_ref,
        normalized_source_ref,
    })
}

fn check_basalt_resource_header(
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<()> {
    let schema = super::super::super::model::fields::required_string(&receipt[0], "Basalt resource preflight schema")?;
    if schema != crate::codec::HARNESS_BASALT_RESOURCE_PREFLIGHT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt resource preflight schema {schema}; expected {}",
            crate::codec::HARNESS_BASALT_RESOURCE_PREFLIGHT_SCHEMA
        )));
    }
    let decision = super::super::super::model::fields::required_record_string(
        &receipt[1],
        "decision",
        crate::codec::FieldLabel("Basalt resource preflight decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt resource preflight decision {decision}"
        )));
    }
    let backend = super::super::super::model::fields::required_record_string(
        &receipt[2],
        "backend",
        crate::codec::FieldLabel("Basalt resource preflight backend"),
    )?;
    if backend != "nickel" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Basalt resource preflight requires Nickel backend, got {backend}"
        )));
    }
    let contract_id = super::super::super::model::fields::required_record_string(
        &receipt[3],
        "contract-id",
        crate::codec::FieldLabel("Basalt resource preflight contract id"),
    )?;
    if contract_id != super::BUDGET_CONTRACT_ID {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt resource preflight contract id {contract_id}; expected {}",
            super::BUDGET_CONTRACT_ID
        )));
    }
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(backend, "nickel");
    Ok(())
}
