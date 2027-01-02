pub(in super::super::super) fn parse_basalt_policy_preflight_evidence(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<super::BasaltPolicyPreflightEvidence> {
    let value = crate::codec::value_to_iovalue(value);
    let receipt = super::super::super::model::fields::simple_record(&value, "basalt-preflight", 8)?;
    check_basalt_policy_header(&receipt)?;
    let envelope_ref = super::super::super::model::fields::required_record_hash(
        &receipt[4],
        "envelope-ref",
        crate::codec::FieldLabel("Basalt policy preflight envelope ref"),
    )?;
    let policy_ref = super::super::super::model::fields::required_record_hash(
        &receipt[5],
        "policy-ref",
        crate::codec::FieldLabel("Basalt policy preflight policy ref"),
    )?;
    let normalized_source_ref = super::super::super::model::fields::required_record_hash(
        &receipt[6],
        "normalized-source-ref",
        crate::codec::FieldLabel("Basalt policy preflight source ref"),
    )?;
    let reason = super::super::super::model::fields::required_record_string(
        &receipt[7],
        "reason",
        crate::codec::FieldLabel("Basalt policy preflight reason"),
    )?;
    if reason != "accepted" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt policy preflight reason {reason}"
        )));
    }
    Ok(super::BasaltPolicyPreflightEvidence {
        receipt_ref: crate::codec::canonical_hash(&value)?,
        envelope_ref,
        policy_ref,
        normalized_source_ref,
    })
}

fn check_basalt_policy_header(
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<()> {
    let schema = super::super::super::model::fields::required_string(&receipt[0], "Basalt policy preflight schema")?;
    if schema != crate::codec::HARNESS_BASALT_POLICY_PREFLIGHT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt policy preflight schema {schema}; expected {}",
            crate::codec::HARNESS_BASALT_POLICY_PREFLIGHT_SCHEMA
        )));
    }
    let decision = super::super::super::model::fields::required_record_string(
        &receipt[1],
        "decision",
        crate::codec::FieldLabel("Basalt policy preflight decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt policy preflight decision {decision}"
        )));
    }
    let backend = super::super::super::model::fields::required_record_string(
        &receipt[2],
        "backend",
        crate::codec::FieldLabel("Basalt policy preflight backend"),
    )?;
    if backend != "nickel" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Basalt policy preflight requires Nickel backend, got {backend}"
        )));
    }
    let contract_id = super::super::super::model::fields::required_record_string(
        &receipt[3],
        "contract-id",
        crate::codec::FieldLabel("Basalt policy preflight contract id"),
    )?;
    if contract_id != super::POLICY_CONTRACT_ID {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt policy preflight contract id {contract_id}; expected {}",
            super::POLICY_CONTRACT_ID
        )));
    }
    Ok(())
}
