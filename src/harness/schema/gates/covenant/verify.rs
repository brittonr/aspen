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
    debug_assert_eq!(reason, "accepted");
    debug_assert!(!envelope_ref.is_empty());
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
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(backend, "nickel");
    Ok(())
}

pub(in super::super::super) fn parse_expected_contract_envelope(
    value: &preserves::IOValue,
    expected: &super::ContractEnvelopeExpectation<'_>,
) -> crate::failures::Result<basalt::ContractEnvelope> {
    let envelope = super::super::super::model::fields::simple_record(value, "contract-envelope", 7)?;
    let label = crate::codec::FieldLabel(expected.label);
    let backend = super::super::super::model::fields::required_string(&envelope[0], &format!("{} backend", label.0))?;
    if backend != "nickel" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{} requires Nickel backend, got {backend}",
            expected.preflight_label
        )));
    }
    let contract_id = expect_envelope_field(&envelope[1], label, "id", ExpectedValue(expected.contract_id))?;
    let contract_version =
        expect_envelope_field(&envelope[2], label, "version", ExpectedValue(expected.contract_version))?;
    let normalized_source_hash =
        super::super::super::model::fields::required_hash(&envelope[3], expected.normalized_ref_label)?;
    let input_schema =
        expect_envelope_field(&envelope[4], label, "input schema", ExpectedValue(expected.input_schema))?;
    let output_schema =
        expect_envelope_field(&envelope[5], label, "output schema", ExpectedValue(expected.output_schema))?;
    let receipt_schema_version =
        expect_envelope_field(&envelope[6], label, "receipt schema", ExpectedValue(expected.receipt_schema_version))?;
    debug_assert_eq!(backend, "nickel");
    debug_assert_eq!(contract_id, expected.contract_id);
    Ok(basalt::ContractEnvelope::new(
        backend,
        contract_id,
        contract_version,
        normalized_source_hash,
        input_schema,
        output_schema,
        receipt_schema_version,
    ))
}

#[derive(Clone, Copy)]
struct ExpectedValue<'a>(&'a str);

fn expect_envelope_field(
    value: &preserves::Value<preserves::IOValue>,
    label: crate::codec::FieldLabel<'_>,
    field: &str,
    expected: ExpectedValue<'_>,
) -> crate::failures::Result<String> {
    let actual = super::super::super::model::fields::required_string(value, &format!("{} {field}", label.0))?;
    if actual != expected.0 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported {} {field} {actual}; expected {}",
            label.0, expected.0
        )));
    }
    Ok(actual)
}
