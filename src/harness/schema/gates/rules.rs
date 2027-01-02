use preserves::ValueImpl;

pub fn policy_value(policy: &crate::engine::GatePolicy) -> crate::failures::Result<preserves::IOValue> {
    let rules = policy.deny_rules().iter().map(deny_rule_value).collect::<crate::failures::Result<Vec<_>>>()?;
    Ok(crate::codec::record("policy-v1", vec![
        crate::codec::string(crate::codec::HARNESS_POLICY_SCHEMA),
        crate::codec::sequence(rules),
    ]))
}

pub fn policy_gate_value(policy: &crate::engine::GatePolicy) -> crate::failures::Result<preserves::IOValue> {
    let preflight = super::super::gates::covenant::policy_preflight_material(policy)?;
    Ok(crate::codec::record("policy-gate-v1", vec![
        crate::codec::string(crate::codec::HARNESS_POLICY_GATE_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("policy-ref", vec![crate::codec::string(&preflight.policy_ref)]),
        preflight.nickel_source_value,
        preflight.nickel_contract_value,
        preflight.basalt_preflight_value,
        crate::codec::record("steel-predicates", vec![crate::codec::sequence(Vec::new())]),
        policy_gate_checks_value(),
    ]))
}

const REQUIRED_POLICY_GATE_CHECKS: &[&str] = &[
    "policy-schema",
    "canonical-policy-snapshot",
    "nickel-static-boundary",
    "nickel-policy-source",
    "nickel-export-normalization",
    "basalt-preflight",
    "basalt-receipt-binding",
    "steel-predicate-review",
];

pub fn parse_policy_gate(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::observed::PolicyGateEvidence> {
    let gate = super::super::model::fields::simple_record(value, "policy-gate-v1", 8)?;
    let schema = super::super::model::fields::required_string(&gate[0], "policy gate schema")?;
    if schema != crate::codec::HARNESS_POLICY_GATE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported policy gate schema {schema}; expected {}",
            crate::codec::HARNESS_POLICY_GATE_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &gate[1],
        "decision",
        crate::codec::FieldLabel("policy gate decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!("unsupported policy gate decision {decision}")));
    }
    let policy_ref = super::super::model::fields::required_record_hash(
        &gate[2],
        "policy-ref",
        crate::codec::FieldLabel("policy gate policy ref"),
    )?;
    let nickel_source = super::super::gates::covenant::parse_nickel_source_evidence(&gate[3])?;
    let nickel_contract = super::super::gates::covenant::parse_nickel_contract_evidence(&gate[4])?;
    let basalt_preflight = super::super::gates::covenant::parse_basalt_policy_preflight_evidence(&gate[5])?;
    verify_policy_gate_refs(&policy_ref, &nickel_source, &nickel_contract, &basalt_preflight)?;
    let steel_predicates = super::super::model::fields::required_record_sequence(
        &gate[6],
        "steel-predicates",
        crate::codec::FieldLabel("policy gate Steel predicates"),
    )?;
    if !steel_predicates.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(
            "Steel predicates require reviewed callable receipts and are disabled in local harness policy gates",
        ));
    }
    let ctx = crate::codec::FieldLabel("policy gate");
    let checks = crate::codec::parse_pass_checks(&gate[7], "checks", ctx)?;
    for check in REQUIRED_POLICY_GATE_CHECKS {
        crate::codec::require_check_name(&checks, check, ctx)?;
    }
    debug_assert_eq!(decision, "pass");
    debug_assert!(steel_predicates.is_empty());
    Ok(super::super::model::observed::PolicyGateEvidence {
        value: value.clone(),
        policy_ref,
        nickel_source_ref: nickel_source.source_ref,
        nickel_export_ref: nickel_source.export_ref,
        basalt_preflight_ref: basalt_preflight.receipt_ref,
        checks,
    })
}

fn verify_policy_gate_refs(
    policy_ref: &str,
    nickel_source: &super::super::gates::covenant::NickelSourceEvidence,
    nickel_contract: &super::super::gates::covenant::NickelContractEvidence,
    basalt_preflight: &super::super::gates::covenant::BasaltPolicyPreflightEvidence,
) -> crate::failures::Result<()> {
    if nickel_source.policy_ref != policy_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Nickel source policy ref does not match policy gate ref",
        ));
    }
    if nickel_contract.normalized_source_ref != nickel_source.source_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Nickel contract normalized source ref does not match Nickel source evidence",
        ));
    }
    if basalt_preflight.policy_ref != policy_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Basalt policy preflight policy ref does not match policy gate ref",
        ));
    }
    if basalt_preflight.envelope_ref != nickel_contract.envelope_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Basalt policy preflight envelope ref does not match Nickel contract envelope",
        ));
    }
    if basalt_preflight.normalized_source_ref != nickel_source.source_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "Basalt policy preflight source ref does not match Nickel source evidence",
        ));
    }
    debug_assert_eq!(nickel_source.policy_ref, policy_ref);
    debug_assert_eq!(basalt_preflight.envelope_ref, nickel_contract.envelope_ref);
    Ok(())
}

pub fn validate_policy_gate_evidence(
    suite: &super::super::model::Suite,
    policy_gate: Option<&super::super::model::observed::PolicyGateEvidence>,
) -> crate::failures::Result<()> {
    let policy_gate = policy_gate.ok_or_else(|| {
        crate::failures::Failure::invalid_harness(
            "missing policy gate evidence; policy must pass preflight before side effects",
        )
    })?;
    let expected_ref = crate::codec::canonical_hash(&policy_value(&suite.policy)?)?;
    if policy_gate.policy_ref != expected_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "policy gate ref mismatch: gate has {}, embedded policy hashes to {expected_ref}",
            policy_gate.policy_ref
        )));
    }
    let expected_gate = policy_gate_value(&suite.policy)?;
    let expected_gate_ref = crate::codec::canonical_hash(&expected_gate)?;
    let actual_gate_ref = crate::codec::canonical_hash(&policy_gate.value)?;
    if actual_gate_ref != expected_gate_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "policy gate evidence does not match embedded suite policy preflight: gate hashes to {actual_gate_ref}, expected {expected_gate_ref}"
        )));
    }
    debug_assert_eq!(policy_gate.policy_ref, expected_ref);
    debug_assert_eq!(actual_gate_ref, expected_gate_ref);
    Ok(())
}

fn deny_rule_value(rule: &crate::engine::DenyRule) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("deny", vec![
        optional_policy_string(rule.actor.as_deref()),
        optional_policy_action(rule.action.as_ref()),
        optional_policy_string(rule.target.as_deref()),
        optional_policy_runtime_value(rule.value.as_ref())?,
        crate::codec::string(&rule.reason),
    ]))
}

pub(in super::super) fn optional_policy_string(value: Option<&str>) -> preserves::IOValue {
    value.map_or_else(|| crate::codec::false_value(), crate::codec::string)
}

pub(in super::super) fn optional_policy_action(value: Option<&crate::engine::GateAction>) -> preserves::IOValue {
    value.map_or_else(|| crate::codec::false_value(), |action| crate::codec::string(action.as_str()))
}

pub(in super::super) fn optional_policy_runtime_value(
    value: Option<&crate::testbed::nucleus::RuntimeValue>,
) -> crate::failures::Result<preserves::IOValue> {
    value.map_or_else(|| Ok(crate::codec::false_value()), crate::engine::runtime_value_iovalue)
}

fn policy_gate_checks_value() -> preserves::IOValue {
    crate::codec::passing_checks_value(&[
        "policy-schema",
        "canonical-policy-snapshot",
        "nickel-static-boundary",
        "nickel-policy-source",
        "nickel-export-normalization",
        "basalt-preflight",
        "basalt-receipt-binding",
        "steel-predicate-review",
    ])
}

pub fn parse_policy(value: &preserves::IOValue) -> crate::failures::Result<crate::engine::GatePolicy> {
    let policy = super::super::model::fields::simple_record(value, "policy-v1", 2)?;
    let schema = super::super::model::fields::required_string(&policy[0], "policy schema")?;
    if schema != crate::codec::HARNESS_POLICY_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported policy schema {schema}; expected {}",
            crate::codec::HARNESS_POLICY_SCHEMA
        )));
    }
    let rule_values = super::super::model::fields::required_sequence(&policy[1], "policy deny rules")?;
    let mut rules = Vec::with_capacity(rule_values.len());
    for rule in rule_values.iter() {
        let rule_value = crate::codec::value_to_iovalue(rule);
        if rule_value.collect_simple_record("steel-predicate", None).is_some()
            || rule_value.collect_simple_record("dynamic-predicate", None).is_some()
        {
            return Err(crate::failures::Failure::invalid_harness(
                "Steel predicates require reviewed callable receipts and are disabled in local harness policy fixtures",
            ));
        }
        let rule = super::super::model::fields::simple_record(&rule_value, "deny", 5)?;
        let actor = super::super::model::fields::optional_string(&rule[0], "policy deny actor")?;
        let action = super::super::model::fields::optional_action(&rule[1], "policy deny action")?;
        let target = super::super::model::fields::optional_string(&rule[2], "policy deny target")?;
        let value = super::super::model::fields::optional_runtime_match_value(&rule[3])?;
        let reason = super::super::model::fields::required_string(&rule[4], "policy deny reason")?;
        if reason.is_empty() {
            return Err(crate::failures::Failure::invalid_harness("policy deny reason must not be empty"));
        }
        rules.push(crate::engine::DenyRule {
            actor,
            action,
            target,
            value,
            reason,
        });
    }
    debug_assert_eq!(schema, crate::codec::HARNESS_POLICY_SCHEMA);
    debug_assert_eq!(rules.len(), rule_values.len());
    Ok(crate::engine::GatePolicy::from_deny_rules(rules))
}
