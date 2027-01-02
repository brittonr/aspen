pub fn capabilities_value(
    capabilities: &crate::engine::CapabilityContext,
) -> crate::failures::Result<preserves::IOValue> {
    let grants = capabilities
        .grants()
        .iter()
        .map(capability_grant_value)
        .collect::<crate::failures::Result<Vec<_>>>()?;
    Ok(crate::codec::record("capabilities-v1", vec![
        crate::codec::string(crate::codec::HARNESS_CAPABILITIES_SCHEMA),
        crate::codec::sequence(grants),
    ]))
}

pub fn capability_gate_value(
    capabilities: &crate::engine::CapabilityContext,
) -> crate::failures::Result<preserves::IOValue> {
    let preflight = super::super::grants::warrant::capability_preflight_material(capabilities)?;
    Ok(crate::codec::record("capability-gate-v1", vec![
        crate::codec::string(crate::codec::HARNESS_CAPABILITY_GATE_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("capability-ref", vec![crate::codec::string(&preflight.capability_ref)]),
        preflight.authority_contract_value,
        preflight.authority_preflight_value,
        preflight.proofset_value,
        capability_gate_checks_value(),
    ]))
}

const REQUIRED_CAPABILITY_GATE_CHECKS: &[&str] = &[
    "capability-schema",
    "canonical-capability-context",
    "deny-by-default",
    "explicit-capability-fixture",
    "no-implicit-authority",
    "basalt-authority-preflight",
    "basalt-authority-receipt",
    "capability-proofset-binding",
    "ucan-verification-receipt-binding",
    "basalt-enforcement-receipt-binding",
    "grant-ref-binding",
    "derived-grant-ref-binding",
    "fixture-authority-evidence-only",
];

pub fn parse_capability_gate(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::observed::CapabilityGateEvidence> {
    let gate = super::super::model::fields::simple_record(value, "capability-gate-v1", 7)?;
    let schema = super::super::model::fields::required_string(&gate[0], "capability gate schema")?;
    if schema != crate::codec::HARNESS_CAPABILITY_GATE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported capability gate schema {schema}; expected {}",
            crate::codec::HARNESS_CAPABILITY_GATE_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &gate[1],
        "decision",
        crate::codec::FieldLabel("capability gate decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported capability gate decision {decision}"
        )));
    }
    let capability_ref = super::super::model::fields::required_record_hash(
        &gate[2],
        "capability-ref",
        crate::codec::FieldLabel("capability gate capability ref"),
    )?;
    let authority_contract = super::super::grants::warrant::parse_authority_contract_evidence(&gate[3])?;
    let authority_preflight = super::super::grants::warrant::parse_basalt_authority_preflight_evidence(&gate[4])?;
    let proofset = super::super::grants::proofs::parse_ucan_proofset_evidence(&gate[5])?;
    verify_capability_gate_refs(&capability_ref, &authority_contract, &authority_preflight, &proofset)?;
    let ctx = crate::codec::FieldLabel("capability gate");
    let checks = crate::codec::parse_pass_checks(&gate[6], "checks", ctx)?;
    for check in REQUIRED_CAPABILITY_GATE_CHECKS {
        crate::codec::require_check_name(&checks, check, ctx)?;
    }
    let derived_grant_refs = if proofset.derived_grant_refs.is_empty() {
        authority_preflight.grant_refs.clone()
    } else {
        proofset.derived_grant_refs.clone()
    };
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(authority_preflight.capability_ref, capability_ref);
    Ok(super::super::model::observed::CapabilityGateEvidence {
        value: value.clone(),
        capability_ref,
        authority_preflight_ref: authority_preflight.receipt_ref,
        proofset_ref: proofset.proofset_ref,
        grant_refs: authority_preflight.grant_refs,
        ucan_verification_receipt_refs: proofset.verification_receipt_refs,
        derived_grant_refs,
        checks,
    })
}

fn verify_capability_gate_refs(
    capability_ref: &str,
    authority_contract: &super::super::grants::warrant::AuthorityContractEvidence,
    authority_preflight: &super::super::grants::warrant::BasaltAuthorityPreflightEvidence,
    proofset: &super::super::grants::proofs::UcanProofsetEvidence,
) -> crate::failures::Result<()> {
    if authority_contract.normalized_capability_ref != capability_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "authority contract normalized capability ref does not match capability gate ref",
        ));
    }
    if authority_preflight.capability_ref != capability_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Basalt authority preflight capability ref does not match capability gate ref",
        ));
    }
    if authority_preflight.envelope_ref != authority_contract.envelope_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Basalt authority preflight envelope ref does not match authority contract envelope",
        ));
    }
    if authority_preflight.proofset_ref != proofset.proofset_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Basalt authority preflight proofset ref does not match UCAN proofset evidence",
        ));
    }
    debug_assert_eq!(authority_preflight.capability_ref, capability_ref);
    debug_assert_eq!(authority_preflight.proofset_ref, proofset.proofset_ref);
    Ok(())
}

pub fn validate_capability_gate_evidence(
    suite: &super::super::model::Suite,
    capability_gate: Option<&super::super::model::observed::CapabilityGateEvidence>,
) -> crate::failures::Result<()> {
    if !suite.capabilities_explicit {
        return Err(crate::failures::Failure::invalid_harness(
            "missing explicit capability fixture; implicit authority cannot satisfy evidence gates",
        ));
    }
    let capability_gate = capability_gate.ok_or_else(|| {
        crate::failures::Failure::invalid_harness(
            "missing capability gate evidence; authority context must pass preflight before side effects",
        )
    })?;
    let expected_ref = crate::codec::canonical_hash(&capabilities_value(&suite.capabilities)?)?;
    let ctx = crate::codec::FieldLabel("capability gate");
    crate::codec::require_check_name(&capability_gate.checks, "explicit-capability-fixture", ctx)?;
    crate::codec::require_check_name(&capability_gate.checks, "no-implicit-authority", ctx)?;
    if capability_gate.capability_ref != expected_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "capability gate ref mismatch: gate has {}, embedded capabilities hash to {expected_ref}",
            capability_gate.capability_ref
        )));
    }
    let expected_grant_refs = capability_grant_refs(&suite.capabilities)?;
    if capability_gate.grant_refs != expected_grant_refs {
        return Err(crate::failures::Failure::invalid_harness(
            "capability gate grant refs do not match embedded capabilities",
        ));
    }
    if capability_gate.ucan_verification_receipt_refs.is_empty()
        && capability_gate.derived_grant_refs != expected_grant_refs
    {
        return Err(crate::failures::Failure::invalid_harness(
            "local fixture derived grant refs do not match embedded capabilities",
        ));
    }
    let expected_gate = capability_gate_value(&suite.capabilities)?;
    let expected_gate_ref = crate::codec::canonical_hash(&expected_gate)?;
    let actual_gate_ref = crate::codec::canonical_hash(&capability_gate.value)?;
    if actual_gate_ref != expected_gate_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "capability gate evidence does not match embedded authority preflight: gate hashes to {actual_gate_ref}, expected {expected_gate_ref}"
        )));
    }
    debug_assert_eq!(capability_gate.capability_ref, expected_ref);
    debug_assert_eq!(actual_gate_ref, expected_gate_ref);
    Ok(())
}

pub(in super::super) fn capability_grant_refs(
    capabilities: &crate::engine::CapabilityContext,
) -> crate::failures::Result<Vec<String>> {
    capabilities
        .grants()
        .iter()
        .map(|grant| crate::codec::canonical_hash(&capability_grant_value(grant)?))
        .collect()
}

pub fn parse_capabilities(value: &preserves::IOValue) -> crate::failures::Result<crate::engine::CapabilityContext> {
    let capabilities = super::super::model::fields::simple_record(value, "capabilities-v1", 2)?;
    let schema = super::super::model::fields::required_string(&capabilities[0], "capabilities schema")?;
    if schema != crate::codec::HARNESS_CAPABILITIES_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported capabilities schema {schema}; expected {}",
            crate::codec::HARNESS_CAPABILITIES_SCHEMA
        )));
    }
    let grant_values = super::super::model::fields::required_sequence(&capabilities[1], "capability grants")?;
    let mut grants = Vec::with_capacity(grant_values.len());
    for grant in grant_values.iter() {
        let grant_value = crate::codec::value_to_iovalue(grant);
        let grant = super::super::model::fields::simple_record(&grant_value, "grant", 4)?;
        grants.push(crate::engine::CapabilityGrant {
            actor: super::super::model::fields::optional_string(&grant[0], "capability grant actor")?,
            action: super::super::model::fields::optional_action(&grant[1], "capability grant action")?,
            target: super::super::model::fields::optional_string(&grant[2], "capability grant target")?,
            value: super::super::model::fields::optional_runtime_match_value(&grant[3])?,
        });
    }
    debug_assert_eq!(schema, crate::codec::HARNESS_CAPABILITIES_SCHEMA);
    debug_assert_eq!(grants.len(), grant_values.len());
    Ok(crate::engine::CapabilityContext::from_grants(grants))
}

pub(in super::super) fn capability_grant_value(
    grant: &crate::engine::CapabilityGrant,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("grant", vec![
        super::super::gates::rules::optional_policy_string(grant.actor.as_deref()),
        super::super::gates::rules::optional_policy_action(grant.action.as_ref()),
        super::super::gates::rules::optional_policy_string(grant.target.as_deref()),
        super::super::gates::rules::optional_policy_runtime_value(grant.value.as_ref())?,
    ]))
}

fn capability_gate_checks_value() -> preserves::IOValue {
    crate::codec::passing_checks_value(&[
        "capability-schema",
        "canonical-capability-context",
        "deny-by-default",
        "explicit-capability-fixture",
        "no-implicit-authority",
        "basalt-authority-preflight",
        "basalt-authority-receipt",
        "capability-proofset-binding",
        "ucan-verification-receipt-binding",
        "basalt-enforcement-receipt-binding",
        "grant-ref-binding",
        "derived-grant-ref-binding",
        "fixture-authority-evidence-only",
    ])
}
