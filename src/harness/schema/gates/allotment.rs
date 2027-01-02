pub struct BudgetPreflightMaterial {
    pub(in super::super) budget_ref: String,
    pub(in super::super) nickel_source_value: preserves::IOValue,
    pub(in super::super) resource_contract_value: preserves::IOValue,
    pub(in super::super) resource_preflight_value: preserves::IOValue,
}

pub struct BudgetNickelSourceEvidence {
    pub(in super::super) source_ref: String,
    pub(in super::super) export_ref: String,
    pub(in super::super) budget_ref: String,
}

pub struct ResourceContractEvidence {
    pub(in super::super) envelope_ref: String,
    pub(in super::super) normalized_budget_ref: String,
}

pub struct BasaltResourcePreflightEvidence {
    pub(in super::super) receipt_ref: String,
    pub(in super::super) envelope_ref: String,
    pub(in super::super) budget_ref: String,
    pub(in super::super) normalized_source_ref: String,
}

const BUDGET_CONTRACT_ID: &str = "molten.harness.resource-budget";

const BUDGET_CONTRACT_VERSION: &str = "v1";

pub(in super::super) fn budget_preflight_material(
    budget: &super::super::model::Budget,
) -> crate::failures::Result<BudgetPreflightMaterial> {
    let budget_snapshot = super::super::gates::allowance::budget_limits_value(budget);
    let budget_ref = crate::codec::canonical_hash(&budget_snapshot)?;
    let source = super::super::gates::spend::nickel_budget_source(budget, &budget_ref);
    let source_ref = crate::codec::canonical_hash(&crate::codec::string(&source))?;
    let export_json = super::super::gates::evaluator::nickel_export_json(&source)?;
    let export_ref = crate::codec::canonical_hash(&crate::codec::string(&export_json))?;
    let nickel_source_value = budget_nickel_source_value(BudgetSourceFields {
        source: &source,
        source_ref: &source_ref,
        export_json: &export_json,
        export_ref: &export_ref,
        budget_ref: &budget_ref,
    });
    let envelope = basalt::ContractEnvelope::new(
        "nickel",
        BUDGET_CONTRACT_ID,
        BUDGET_CONTRACT_VERSION,
        source_ref.clone(),
        crate::codec::HARNESS_BUDGET_SCHEMA,
        crate::codec::HARNESS_BUDGET_USAGE_SCHEMA,
        crate::codec::HARNESS_BASALT_RESOURCE_PREFLIGHT_SCHEMA,
    );
    let envelope_value = super::super::gates::covenant::contract_envelope_value(&envelope);
    let envelope_ref = crate::codec::canonical_hash(&envelope_value)?;
    let receipt = basalt::validate_contract_envelope(&envelope);
    if !receipt.is_accepted() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Basalt resource preflight denied budget contract envelope: {}",
            receipt.reason
        )));
    }
    let resource_contract_value = crate::codec::record("resource-contract", vec![
        crate::codec::string(crate::codec::HARNESS_BUDGET_CONTRACT_SCHEMA),
        envelope_value,
        crate::codec::record("envelope-ref", vec![crate::codec::string(&envelope_ref)]),
    ]);
    let resource_preflight_value = crate::codec::record("basalt-resource-preflight", vec![
        crate::codec::string(crate::codec::HARNESS_BASALT_RESOURCE_PREFLIGHT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("backend", vec![crate::codec::string("nickel")]),
        crate::codec::record("contract-id", vec![crate::codec::string(BUDGET_CONTRACT_ID)]),
        crate::codec::record("envelope-ref", vec![crate::codec::string(envelope_ref)]),
        crate::codec::record("budget-ref", vec![crate::codec::string(&budget_ref)]),
        crate::codec::record("normalized-source-ref", vec![crate::codec::string(source_ref)]),
        crate::codec::record("reason", vec![crate::codec::string(receipt.reason)]),
    ]);
    Ok(BudgetPreflightMaterial {
        budget_ref,
        nickel_source_value,
        resource_contract_value,
        resource_preflight_value,
    })
}

struct BudgetSourceFields<'a> {
    source: &'a str,
    source_ref: &'a str,
    export_json: &'a str,
    export_ref: &'a str,
    budget_ref: &'a str,
}

fn budget_nickel_source_value(fields: BudgetSourceFields<'_>) -> preserves::IOValue {
    crate::codec::record("budget-source", vec![
        crate::codec::string(crate::codec::HARNESS_BUDGET_NICKEL_STATIC_SCHEMA),
        crate::codec::record("source", vec![crate::codec::string(fields.source)]),
        crate::codec::record("source-ref", vec![crate::codec::string(fields.source_ref)]),
        crate::codec::record("export-json", vec![crate::codec::string(fields.export_json)]),
        crate::codec::record("export-ref", vec![crate::codec::string(fields.export_ref)]),
        crate::codec::record("budget-ref", vec![crate::codec::string(fields.budget_ref)]),
    ])
}

pub(in super::super) fn parse_budget_nickel_source_evidence(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<BudgetNickelSourceEvidence> {
    let value = crate::codec::value_to_iovalue(value);
    let source = super::super::model::fields::simple_record(&value, "budget-source", 6)?;
    let schema = super::super::model::fields::required_string(&source[0], "Nickel resource policy schema")?;
    if schema != crate::codec::HARNESS_BUDGET_NICKEL_STATIC_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Nickel resource policy schema {schema}; expected {}",
            crate::codec::HARNESS_BUDGET_NICKEL_STATIC_SCHEMA
        )));
    }
    let source_text = super::super::model::fields::required_record_string(
        &source[1],
        "source",
        crate::codec::FieldLabel("Nickel resource policy source"),
    )?;
    let source_ref = super::super::model::fields::required_record_hash(
        &source[2],
        "source-ref",
        crate::codec::FieldLabel("Nickel resource policy source ref"),
    )?;
    let actual_source_ref = crate::codec::canonical_hash(&crate::codec::string(&source_text))?;
    if source_ref != actual_source_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Nickel resource policy source ref mismatch: evidence has {source_ref}, source hashes to {actual_source_ref}"
        )));
    }
    let export_json = super::super::model::fields::required_record_string(
        &source[3],
        "export-json",
        crate::codec::FieldLabel("Nickel resource policy export JSON"),
    )?;
    let export_ref = super::super::model::fields::required_record_hash(
        &source[4],
        "export-ref",
        crate::codec::FieldLabel("Nickel resource policy export ref"),
    )?;
    let actual_export_ref = crate::codec::canonical_hash(&crate::codec::string(&export_json))?;
    if export_ref != actual_export_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Nickel resource policy export ref mismatch: evidence has {export_ref}, export hashes to {actual_export_ref}"
        )));
    }
    let actual_export = super::super::gates::evaluator::nickel_export_json(&source_text)?;
    if actual_export != export_json {
        return Err(crate::failures::Failure::invalid_harness(
            "Nickel resource policy export JSON does not match source normalization",
        ));
    }
    let budget_ref = super::super::model::fields::required_record_hash(
        &source[5],
        "budget-ref",
        crate::codec::FieldLabel("Nickel resource policy budget ref"),
    )?;
    Ok(BudgetNickelSourceEvidence {
        source_ref,
        export_ref,
        budget_ref,
    })
}

pub(in super::super) fn parse_resource_contract_evidence(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<ResourceContractEvidence> {
    let value = crate::codec::value_to_iovalue(value);
    let contract = super::super::model::fields::simple_record(&value, "resource-contract", 3)?;
    let schema = super::super::model::fields::required_string(&contract[0], "resource contract schema")?;
    if schema != crate::codec::HARNESS_BUDGET_CONTRACT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported resource contract schema {schema}; expected {}",
            crate::codec::HARNESS_BUDGET_CONTRACT_SCHEMA
        )));
    }
    let envelope_value = crate::codec::value_to_iovalue(&contract[1]);
    let envelope = parse_budget_contract_envelope(&envelope_value)?;
    let envelope_ref = super::super::model::fields::required_record_hash(
        &contract[2],
        "envelope-ref",
        crate::codec::FieldLabel("resource contract envelope ref"),
    )?;
    let actual_envelope_ref = crate::codec::canonical_hash(&envelope_value)?;
    if envelope_ref != actual_envelope_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "resource contract envelope ref mismatch: evidence has {envelope_ref}, envelope hashes to {actual_envelope_ref}"
        )));
    }
    let receipt = basalt::validate_contract_envelope(&envelope);
    if !receipt.is_accepted() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Basalt rejected resource contract envelope: {}",
            receipt.reason
        )));
    }
    Ok(ResourceContractEvidence {
        envelope_ref,
        normalized_budget_ref: envelope.normalized_source_hash,
    })
}

const BUDGET_ENVELOPE_EXPECTATION: super::super::gates::covenant::ContractEnvelopeExpectation<'static> =
    super::super::gates::covenant::ContractEnvelopeExpectation {
        label: "budget contract",
        preflight_label: "resource preflight",
        normalized_ref_label: "budget contract normalized source ref",
        contract_id: BUDGET_CONTRACT_ID,
        contract_version: BUDGET_CONTRACT_VERSION,
        input_schema: crate::codec::HARNESS_BUDGET_SCHEMA,
        output_schema: crate::codec::HARNESS_BUDGET_USAGE_SCHEMA,
        receipt_schema_version: crate::codec::HARNESS_BASALT_RESOURCE_PREFLIGHT_SCHEMA,
    };

fn parse_budget_contract_envelope(value: &preserves::IOValue) -> crate::failures::Result<basalt::ContractEnvelope> {
    super::super::gates::covenant::parse_expected_contract_envelope(value, &BUDGET_ENVELOPE_EXPECTATION)
}

pub(in super::super) fn parse_basalt_resource_preflight_evidence(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<BasaltResourcePreflightEvidence> {
    let value = crate::codec::value_to_iovalue(value);
    let receipt = super::super::model::fields::simple_record(&value, "basalt-resource-preflight", 8)?;
    let schema = super::super::model::fields::required_string(&receipt[0], "Basalt resource preflight schema")?;
    if schema != crate::codec::HARNESS_BASALT_RESOURCE_PREFLIGHT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt resource preflight schema {schema}; expected {}",
            crate::codec::HARNESS_BASALT_RESOURCE_PREFLIGHT_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &receipt[1],
        "decision",
        crate::codec::FieldLabel("Basalt resource preflight decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt resource preflight decision {decision}"
        )));
    }
    let backend = super::super::model::fields::required_record_string(
        &receipt[2],
        "backend",
        crate::codec::FieldLabel("Basalt resource preflight backend"),
    )?;
    if backend != "nickel" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Basalt resource preflight requires Nickel backend, got {backend}"
        )));
    }
    let contract_id = super::super::model::fields::required_record_string(
        &receipt[3],
        "contract-id",
        crate::codec::FieldLabel("Basalt resource preflight contract id"),
    )?;
    if contract_id != BUDGET_CONTRACT_ID {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt resource preflight contract id {contract_id}; expected {BUDGET_CONTRACT_ID}"
        )));
    }
    let envelope_ref = super::super::model::fields::required_record_hash(
        &receipt[4],
        "envelope-ref",
        crate::codec::FieldLabel("Basalt resource preflight envelope ref"),
    )?;
    let budget_ref = super::super::model::fields::required_record_hash(
        &receipt[5],
        "budget-ref",
        crate::codec::FieldLabel("Basalt resource preflight budget ref"),
    )?;
    let normalized_source_ref = super::super::model::fields::required_record_hash(
        &receipt[6],
        "normalized-source-ref",
        crate::codec::FieldLabel("Basalt resource preflight source ref"),
    )?;
    let reason = super::super::model::fields::required_record_string(
        &receipt[7],
        "reason",
        crate::codec::FieldLabel("Basalt resource preflight reason"),
    )?;
    if reason != "accepted" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt resource preflight reason {reason}"
        )));
    }
    Ok(BasaltResourcePreflightEvidence {
        receipt_ref: crate::codec::canonical_hash(&value)?,
        envelope_ref,
        budget_ref,
        normalized_source_ref,
    })
}
