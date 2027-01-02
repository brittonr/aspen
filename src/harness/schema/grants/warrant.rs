pub struct CapabilityPreflightMaterial {
    pub(in super::super) capability_ref: String,
    pub(in super::super) authority_contract_value: preserves::IOValue,
    pub(in super::super) authority_preflight_value: preserves::IOValue,
    pub(in super::super) proofset_value: preserves::IOValue,
}

pub struct AuthorityContractEvidence {
    pub(in super::super) envelope_ref: String,
    pub(in super::super) normalized_capability_ref: String,
}

pub struct BasaltAuthorityPreflightEvidence {
    pub(in super::super) receipt_ref: String,
    pub(in super::super) envelope_ref: String,
    pub(in super::super) capability_ref: String,
    pub(in super::super) proofset_ref: String,
    pub(in super::super) grant_refs: Vec<String>,
}

const CAPABILITY_CONTRACT_ID: &str = "molten.harness.capability-context";

const CAPABILITY_CONTRACT_VERSION: &str = "v1";

const CAPABILITY_INPUT_ID: &str = "molten.runtime.admission-request.v1";

pub(in super::super) fn capability_preflight_material(
    capabilities: &crate::engine::CapabilityContext,
) -> crate::failures::Result<CapabilityPreflightMaterial> {
    let capability_snapshot = super::super::grants::capabilities_value(capabilities)?;
    let capability_ref = crate::codec::canonical_hash(&capability_snapshot)?;
    let grant_refs: Vec<String> = super::super::grants::capability_grant_refs(capabilities)?;
    let proofset_value = super::super::grants::proofs::ucan_proofset_value();
    let proofset_ref = crate::codec::canonical_hash(&proofset_value)?;
    let envelope = basalt::ContractEnvelope::new(
        "nickel",
        CAPABILITY_CONTRACT_ID,
        CAPABILITY_CONTRACT_VERSION,
        capability_ref.clone(),
        CAPABILITY_INPUT_ID,
        crate::codec::RUNTIME_CAPABILITY_AUTHORIZATION_SCHEMA,
        crate::codec::HARNESS_BASALT_AUTHORITY_PREFLIGHT_SCHEMA,
    );
    let envelope_value = super::super::gates::covenant::contract_envelope_value(&envelope);
    let envelope_ref = crate::codec::canonical_hash(&envelope_value)?;
    let receipt = basalt::validate_contract_envelope(&envelope);
    if !receipt.is_accepted() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Basalt authority preflight denied capability contract envelope: {}",
            receipt.reason
        )));
    }
    let authority_contract_value = crate::codec::record("authority-contract", vec![
        crate::codec::string(crate::codec::HARNESS_CAPABILITY_CONTRACT_SCHEMA),
        envelope_value,
        crate::codec::record("envelope-ref", vec![crate::codec::string(&envelope_ref)]),
    ]);
    let mut grant_ref_values = Vec::with_capacity(grant_refs.len());
    for grant_ref in &grant_refs {
        grant_ref_values.push(crate::codec::string(grant_ref.as_str()));
    }
    let authority_preflight_value = crate::codec::record("basalt-authority-preflight", vec![
        crate::codec::string(crate::codec::HARNESS_BASALT_AUTHORITY_PREFLIGHT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("backend", vec![crate::codec::string("nickel")]),
        crate::codec::record("contract-id", vec![crate::codec::string(CAPABILITY_CONTRACT_ID)]),
        crate::codec::record("envelope-ref", vec![crate::codec::string(envelope_ref)]),
        crate::codec::record("capability-ref", vec![crate::codec::string(&capability_ref)]),
        crate::codec::record("proofset-ref", vec![crate::codec::string(proofset_ref)]),
        crate::codec::record("grant-refs", vec![crate::codec::sequence(grant_ref_values)]),
        crate::codec::record("reason", vec![crate::codec::string(&receipt.reason)]),
    ]);
    debug_assert!(receipt.is_accepted());
    debug_assert!(!capability_ref.is_empty());
    Ok(CapabilityPreflightMaterial {
        capability_ref,
        authority_contract_value,
        authority_preflight_value,
        proofset_value,
    })
}

pub(in super::super) fn parse_authority_contract_evidence(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<AuthorityContractEvidence> {
    let value = crate::codec::value_to_iovalue(value);
    let contract = super::super::model::fields::simple_record(&value, "authority-contract", 3)?;
    let schema = super::super::model::fields::required_string(&contract[0], "authority contract schema")?;
    if schema != crate::codec::HARNESS_CAPABILITY_CONTRACT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported authority contract schema {schema}; expected {}",
            crate::codec::HARNESS_CAPABILITY_CONTRACT_SCHEMA
        )));
    }
    let envelope_value = crate::codec::value_to_iovalue(&contract[1]);
    let envelope = parse_capability_contract_envelope(&envelope_value)?;
    let envelope_ref = super::super::model::fields::required_record_hash(
        &contract[2],
        "envelope-ref",
        crate::codec::FieldLabel("authority contract envelope ref"),
    )?;
    let actual_envelope_ref = crate::codec::canonical_hash(&envelope_value)?;
    if envelope_ref != actual_envelope_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "authority contract envelope ref mismatch: evidence has {envelope_ref}, envelope hashes to {actual_envelope_ref}"
        )));
    }
    let receipt = basalt::validate_contract_envelope(&envelope);
    if !receipt.is_accepted() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Basalt rejected authority contract envelope: {}",
            receipt.reason
        )));
    }
    debug_assert_eq!(envelope_ref, actual_envelope_ref);
    debug_assert!(receipt.is_accepted());
    Ok(AuthorityContractEvidence {
        envelope_ref,
        normalized_capability_ref: envelope.normalized_source_hash,
    })
}

const CAPABILITY_ENVELOPE_EXPECTATION: super::super::gates::covenant::ContractEnvelopeExpectation<'static> =
    super::super::gates::covenant::ContractEnvelopeExpectation {
        label: "capability contract",
        preflight_label: "capability authority preflight",
        normalized_ref_label: "capability contract normalized context ref",
        contract_id: CAPABILITY_CONTRACT_ID,
        contract_version: CAPABILITY_CONTRACT_VERSION,
        input_schema: CAPABILITY_INPUT_ID,
        output_schema: crate::codec::RUNTIME_CAPABILITY_AUTHORIZATION_SCHEMA,
        receipt_schema_version: crate::codec::HARNESS_BASALT_AUTHORITY_PREFLIGHT_SCHEMA,
    };

fn parse_capability_contract_envelope(value: &preserves::IOValue) -> crate::failures::Result<basalt::ContractEnvelope> {
    super::super::gates::covenant::parse_expected_contract_envelope(value, &CAPABILITY_ENVELOPE_EXPECTATION)
}

pub(in super::super) fn parse_basalt_authority_preflight_evidence(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<BasaltAuthorityPreflightEvidence> {
    let value = crate::codec::value_to_iovalue(value);
    let receipt = super::super::model::fields::simple_record(&value, "basalt-authority-preflight", 9)?;
    let req_str = super::super::model::fields::required_record_string;
    let req_hash = super::super::model::fields::required_record_hash;
    let schema = super::super::model::fields::required_string(&receipt[0], "Basalt authority preflight schema")?;
    if schema != crate::codec::HARNESS_BASALT_AUTHORITY_PREFLIGHT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt authority preflight schema {schema}; expected {}",
            crate::codec::HARNESS_BASALT_AUTHORITY_PREFLIGHT_SCHEMA
        )));
    }
    let decision = req_str(&receipt[1], "decision", crate::codec::FieldLabel("Basalt authority preflight decision"))?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt authority preflight decision {decision}"
        )));
    }
    let backend = req_str(&receipt[2], "backend", crate::codec::FieldLabel("Basalt authority preflight backend"))?;
    if backend != "nickel" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Basalt authority preflight requires Nickel backend, got {backend}"
        )));
    }
    let contract_id =
        req_str(&receipt[3], "contract-id", crate::codec::FieldLabel("Basalt authority preflight contract id"))?;
    if contract_id != CAPABILITY_CONTRACT_ID {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt authority preflight contract id {contract_id}; expected {CAPABILITY_CONTRACT_ID}"
        )));
    }
    let envelope_ref =
        req_hash(&receipt[4], "envelope-ref", crate::codec::FieldLabel("Basalt authority preflight envelope ref"))?;
    let capability_ref =
        req_hash(&receipt[5], "capability-ref", crate::codec::FieldLabel("Basalt authority preflight capability ref"))?;
    let proofset_ref =
        req_hash(&receipt[6], "proofset-ref", crate::codec::FieldLabel("Basalt authority preflight proofset ref"))?;
    let grant_refs = super::super::model::fields::required_record_hash_sequence(
        &receipt[7],
        "grant-refs",
        crate::codec::FieldLabel("Basalt authority preflight grant refs"),
    )?;
    let reason = req_str(&receipt[8], "reason", crate::codec::FieldLabel("Basalt authority preflight reason"))?;
    if reason != "accepted" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Basalt authority preflight reason {reason}"
        )));
    }
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(reason, "accepted");
    Ok(BasaltAuthorityPreflightEvidence {
        receipt_ref: crate::codec::canonical_hash(&value)?,
        envelope_ref,
        capability_ref,
        proofset_ref,
        grant_refs,
    })
}
