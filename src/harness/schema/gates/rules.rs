use preserves::ValueImpl;

pub fn policy_value(policy: &crate::engine::AdmissionPolicy) -> crate::failures::Result<preserves::IOValue> {
    let rules = policy.deny_rules().iter().map(deny_rule_value).collect::<crate::failures::Result<Vec<_>>>()?;
    Ok(crate::codec::record("policy-v1", vec![
        crate::codec::string(crate::codec::HARNESS_POLICY_SCHEMA),
        crate::codec::sequence(rules),
    ]))
}

pub fn policy_gate_value(policy: &crate::engine::AdmissionPolicy) -> crate::failures::Result<preserves::IOValue> {
    let preflight = super::super::covenant::policy_preflight_material(policy)?;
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

pub fn parse_policy_gate(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::observed::PolicyGateEvidence> {
    let gate = super::super::fields::simple_record(value, "policy-gate-v1", 8)?;
    let schema = super::super::fields::required_string(&gate[0], "policy gate schema")?;
    if schema != crate::codec::HARNESS_POLICY_GATE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported policy gate schema {schema}; expected {}",
            crate::codec::HARNESS_POLICY_GATE_SCHEMA
        )));
    }
    let decision = super::super::fields::required_record_string(&gate[1], "decision", "policy gate decision")?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!("unsupported policy gate decision {decision}")));
    }
    let policy_ref = super::super::fields::required_record_hash(&gate[2], "policy-ref", "policy gate policy ref")?;
    let nickel_source = super::super::covenant::parse_nickel_source_evidence(&gate[3])?;
    let nickel_contract = super::super::covenant::parse_nickel_contract_evidence(&gate[4])?;
    let basalt_preflight = super::super::covenant::parse_basalt_policy_preflight_evidence(&gate[5])?;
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
    let steel_predicates =
        super::super::fields::required_record_sequence(&gate[6], "steel-predicates", "policy gate Steel predicates")?;
    if !steel_predicates.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(
            "Steel predicates require reviewed callable receipts and are disabled in local harness policy gates",
        ));
    }
    let checks = parse_policy_gate_checks(&gate[7])?;
    require_policy_gate_check(&checks, "policy-schema")?;
    require_policy_gate_check(&checks, "canonical-policy-snapshot")?;
    require_policy_gate_check(&checks, "nickel-static-boundary")?;
    require_policy_gate_check(&checks, "nickel-policy-source")?;
    require_policy_gate_check(&checks, "nickel-export-normalization")?;
    require_policy_gate_check(&checks, "basalt-preflight")?;
    require_policy_gate_check(&checks, "basalt-receipt-binding")?;
    require_policy_gate_check(&checks, "steel-predicate-review")?;
    Ok(super::super::observed::PolicyGateEvidence {
        value: value.clone(),
        policy_ref,
        nickel_source_ref: nickel_source.source_ref,
        nickel_export_ref: nickel_source.export_ref,
        basalt_preflight_ref: basalt_preflight.receipt_ref,
        checks,
    })
}

pub fn validate_policy_gate_evidence(
    suite: &super::super::model::Suite,
    policy_gate: Option<&super::super::observed::PolicyGateEvidence>,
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
    Ok(())
}

fn deny_rule_value(rule: &crate::engine::AdmissionDenyRule) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("deny", vec![
        optional_policy_string(rule.actor.as_deref()),
        optional_policy_action(rule.action.as_ref()),
        optional_policy_string(rule.target.as_deref()),
        optional_policy_runtime_value(rule.value.as_ref())?,
        crate::codec::string(&rule.reason),
    ]))
}

pub(in super::super) fn optional_policy_string(value: Option<&str>) -> preserves::IOValue {
    value.map_or_else(|| crate::codec::bool_value(false), crate::codec::string)
}

pub(in super::super) fn optional_policy_action(value: Option<&crate::engine::AdmissionAction>) -> preserves::IOValue {
    value.map_or_else(|| crate::codec::bool_value(false), |action| crate::codec::string(action.as_str()))
}

pub(in super::super) fn optional_policy_runtime_value(
    value: Option<&crate::testbed::nucleus::RuntimeValue>,
) -> crate::failures::Result<preserves::IOValue> {
    value.map_or_else(|| Ok(crate::codec::bool_value(false)), crate::engine::runtime_value_iovalue)
}

fn policy_gate_checks_value() -> preserves::IOValue {
    crate::codec::record("checks", vec![crate::codec::sequence(
        [
            "policy-schema",
            "canonical-policy-snapshot",
            "nickel-static-boundary",
            "nickel-policy-source",
            "nickel-export-normalization",
            "basalt-preflight",
            "basalt-receipt-binding",
            "steel-predicate-review",
        ]
        .iter()
        .map(|name| crate::codec::record("check", vec![crate::codec::string(*name), crate::codec::string("pass")]))
        .collect(),
    )])
}

fn parse_policy_gate_checks(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<Vec<String>> {
    let value = crate::codec::value_to_iovalue(value);
    let checks_record = super::super::fields::simple_record(&value, "checks", 1)?;
    let check_values = super::super::fields::required_sequence(&checks_record[0], "policy gate checks")?;
    let mut checks = Vec::with_capacity(check_values.len());
    for check_value in check_values.iter() {
        let check_value = crate::codec::value_to_iovalue(&check_value);
        let check = super::super::fields::simple_record(&check_value, "check", 2)?;
        let name = super::super::fields::required_string(&check[0], "policy gate check name")?;
        let status = super::super::fields::required_string(&check[1], "policy gate check status")?;
        if status != "pass" {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "policy gate check {name} status is {status}"
            )));
        }
        checks.push(name);
    }
    Ok(checks)
}

fn require_policy_gate_check(checks: &[String], expected: &str) -> crate::failures::Result<()> {
    if checks.iter().any(|check| check == expected) {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!("policy gate missing {expected} check")))
    }
}

pub fn parse_policy(value: &preserves::IOValue) -> crate::failures::Result<crate::engine::AdmissionPolicy> {
    let policy = super::super::fields::simple_record(value, "policy-v1", 2)?;
    let schema = super::super::fields::required_string(&policy[0], "policy schema")?;
    if schema != crate::codec::HARNESS_POLICY_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported policy schema {schema}; expected {}",
            crate::codec::HARNESS_POLICY_SCHEMA
        )));
    }
    let rule_values = super::super::fields::required_sequence(&policy[1], "policy deny rules")?;
    let mut rules = Vec::with_capacity(rule_values.len());
    for rule in rule_values.iter() {
        let rule_value = crate::codec::value_to_iovalue(&rule);
        if rule_value.collect_simple_record("steel-predicate", None).is_some()
            || rule_value.collect_simple_record("dynamic-predicate", None).is_some()
        {
            return Err(crate::failures::Failure::invalid_harness(
                "Steel predicates require reviewed callable receipts and are disabled in local harness policy fixtures",
            ));
        }
        let rule = super::super::fields::simple_record(&rule_value, "deny", 5)?;
        let actor = super::super::fields::optional_string(&rule[0], "policy deny actor")?;
        let action = super::super::fields::optional_action(&rule[1], "policy deny action")?;
        let target = super::super::fields::optional_string(&rule[2], "policy deny target")?;
        let value = super::super::fields::optional_runtime_match_value(&rule[3])?;
        let reason = super::super::fields::required_string(&rule[4], "policy deny reason")?;
        if reason.is_empty() {
            return Err(crate::failures::Failure::invalid_harness("policy deny reason must not be empty"));
        }
        rules.push(crate::engine::AdmissionDenyRule {
            actor,
            action,
            target,
            value,
            reason,
        });
    }
    Ok(crate::engine::AdmissionPolicy::from_deny_rules(rules))
}
