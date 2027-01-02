mod validation;

pub const COMPONENT_RECEIPT_SCHEMA: &str = "molten.wasm-component-receipt.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Stage {
    Inspection,
    Instantiation,
    Execution,
    Hostcall,
    Denial,
    Migration,
}

impl Stage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inspection => "inspection",
            Self::Instantiation => "instantiation",
            Self::Execution => "execution",
            Self::Hostcall => "hostcall",
            Self::Denial => "denial",
            Self::Migration => "migration",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Decision {
    Pass,
    Deny,
}

impl Decision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub stage: Stage,
    pub decision: Decision,
    pub evidence_scope: super::super::model::EvidenceScope,
    pub consumer: super::super::model::Consumer,
    pub component_ref: String,
    pub wit_ref: String,
    pub profile_ref: String,
    pub runtime_configuration_ref: String,
    pub bundle_ref: Option<String>,
    pub imports: Vec<String>,
    pub capabilities: Vec<String>,
    pub mantle_evidence_refs: Vec<String>,
    pub valence_evidence_refs: Vec<String>,
    pub cairn_evidence_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub recorded_effect_refs: Vec<String>,
    pub input_ref: Option<String>,
    pub output_ref: Option<String>,
    pub fuel_limit: Option<u64>,
    pub fuel_remaining: Option<u64>,
    pub trap_class: Option<String>,
    pub parent_refs: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionRecord {
    pub input: Input,
    pub non_claims: Vec<String>,
    pub receipt_ref: String,
}

pub fn build(input: Input) -> super::super::model::Result<ExecutionRecord> {
    validation::validate_input_bounds(&input)?;
    let non_claims = super::super::profile::COMPONENT_NON_CLAIMS
        .iter()
        .map(|value| (*value).to_string())
        .collect::<Vec<_>>();
    let mut receipt = ExecutionRecord {
        input: normalize_input(input),
        non_claims,
        receipt_ref: String::new(),
    };
    validation::validate_shape(&receipt)?;
    receipt.receipt_ref = crate::codec::canonical_hash(&value(&receipt))
        .map_err(|error| super::super::model::Denial::new(format!("component receipt hashing failed: {error}")))?;
    Ok(receipt)
}

pub fn validate(receipt: &ExecutionRecord) -> super::super::model::Result<()> {
    validation::validate_input_bounds(&receipt.input)?;
    validation::validate_shape(receipt)?;
    let expected = crate::codec::canonical_hash(&value(receipt))
        .map_err(|error| super::super::model::Denial::new(format!("component receipt hashing failed: {error}")))?;
    if receipt.receipt_ref != expected {
        return Err(super::super::model::Denial::new("component receipt identity is stale or cross-profile"));
    }
    Ok(())
}

pub fn validate_against(receipt: &ExecutionRecord, expected_input: &Input) -> super::super::model::Result<()> {
    validate(receipt)?;
    let expected = build(expected_input.clone())?;
    if receipt != &expected {
        return Err(super::super::model::Denial::new(
            "component receipt differs from the expected inspected bytes or execution plan",
        ));
    }
    Ok(())
}

/// A chain is one execution: every stage binds the same runtime configuration.
/// A chain that mixes configurations mixes execution and receipt cohorts, which
/// a coupled cutover or rollback must never produce.
// r[impl molten.wasm_component_adoption.rollback]
pub fn validate_chain(receipts: &[ExecutionRecord]) -> super::super::model::Result<()> {
    if receipts.is_empty() {
        return Err(super::super::model::Denial::new("component receipt chain cannot be empty"));
    }
    let mut previous_ref = None;
    let mut configuration_ref = None;
    for receipt in receipts {
        validate(receipt)?;
        let expected_configuration = configuration_ref.get_or_insert(&receipt.input.runtime_configuration_ref);
        if *expected_configuration != &receipt.input.runtime_configuration_ref {
            return Err(super::super::model::Denial::new(
                "component receipt chain mixes runtime configuration cohorts",
            ));
        }
        let expected_parent_refs = previous_ref.iter().cloned().collect::<Vec<_>>();
        if receipt.input.parent_refs != expected_parent_refs {
            return Err(super::super::model::Denial::new(
                "component receipt parent does not match the preceding canonical stage",
            ));
        }
        previous_ref = Some(receipt.receipt_ref.clone());
    }
    debug_assert!(previous_ref.is_some());
    debug_assert!(configuration_ref.is_some());
    Ok(())
}

pub fn value(receipt: &ExecutionRecord) -> preserves::IOValue {
    crate::codec::record("wasm-component-receipt-v1", vec![
        crate::codec::record("schema", vec![crate::codec::string(COMPONENT_RECEIPT_SCHEMA)]),
        crate::codec::record("stage", vec![crate::codec::string(receipt.input.stage.as_str())]),
        crate::codec::record("decision", vec![crate::codec::string(receipt.input.decision.as_str())]),
        crate::codec::record("evidence-scope", vec![crate::codec::string(receipt.input.evidence_scope.as_str())]),
        crate::codec::record("consumer", vec![crate::codec::string(receipt.input.consumer.as_str())]),
        crate::codec::record("component-ref", vec![crate::codec::string(&receipt.input.component_ref)]),
        crate::codec::record("wit-ref", vec![crate::codec::string(&receipt.input.wit_ref)]),
        crate::codec::record("profile-ref", vec![crate::codec::string(&receipt.input.profile_ref)]),
        crate::codec::record("runtime-configuration-ref", vec![crate::codec::string(
            &receipt.input.runtime_configuration_ref,
        )]),
        crate::codec::record("bundle-ref", vec![crate::codec::optional_ref_value(receipt.input.bundle_ref.as_deref())]),
        crate::codec::record("imports", vec![strings(&receipt.input.imports)]),
        crate::codec::record("capabilities", vec![strings(&receipt.input.capabilities)]),
        crate::codec::record("mantle-evidence-refs", vec![strings(&receipt.input.mantle_evidence_refs)]),
        crate::codec::record("valence-evidence-refs", vec![strings(&receipt.input.valence_evidence_refs)]),
        crate::codec::record("cairn-evidence-refs", vec![strings(&receipt.input.cairn_evidence_refs)]),
        crate::codec::record("policy-refs", vec![strings(&receipt.input.policy_refs)]),
        crate::codec::record("authority-refs", vec![strings(&receipt.input.authority_refs)]),
        crate::codec::record("resource-refs", vec![strings(&receipt.input.resource_refs)]),
        crate::codec::record("recorded-effect-refs", vec![strings(&receipt.input.recorded_effect_refs)]),
        crate::codec::record("input-ref", vec![crate::codec::optional_ref_value(receipt.input.input_ref.as_deref())]),
        crate::codec::record("output-ref", vec![crate::codec::optional_ref_value(receipt.input.output_ref.as_deref())]),
        crate::codec::record("fuel-limit", vec![optional_u64(receipt.input.fuel_limit)]),
        crate::codec::record("fuel-remaining", vec![optional_u64(receipt.input.fuel_remaining)]),
        crate::codec::record("trap-class", vec![receipt.input.trap_class.as_deref().map_or_else(
            || crate::codec::record("none", Vec::new()),
            |value| crate::codec::record("some", vec![crate::codec::string(value)]),
        )]),
        crate::codec::record("parent-refs", vec![strings(&receipt.input.parent_refs)]),
        crate::codec::record("diagnostics", vec![strings(&receipt.input.diagnostics)]),
        crate::codec::record("non-claims", vec![crate::codec::sequence(
            receipt.non_claims.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("fuel-observation", vec![
            crate::codec::u64_value(receipt.input.fuel_limit.unwrap_or(0)),
            crate::codec::u64_value(receipt.input.fuel_remaining.unwrap_or(0)),
        ]),
    ])
}

pub fn summary(receipt: &ExecutionRecord) -> String {
    format!(
        "wasm component {} {} profile={} component={} receipt={} (non-normative)",
        receipt.input.stage.as_str(),
        receipt.input.decision.as_str(),
        receipt.input.profile_ref,
        receipt.input.component_ref,
        receipt.receipt_ref
    )
}

pub fn replay_receipts_match(left: &[ExecutionRecord], right: &[ExecutionRecord]) -> bool {
    left == right && validate_chain(left).is_ok() && validate_chain(right).is_ok()
}

fn normalize_input(mut input: Input) -> Input {
    input.imports = super::super::model::sorted_unique(&input.imports);
    input.capabilities = super::super::model::sorted_unique(&input.capabilities);
    input.mantle_evidence_refs = super::super::model::sorted_unique(&input.mantle_evidence_refs);
    input.valence_evidence_refs = super::super::model::sorted_unique(&input.valence_evidence_refs);
    input.cairn_evidence_refs = super::super::model::sorted_unique(&input.cairn_evidence_refs);
    input.policy_refs = super::super::model::sorted_unique(&input.policy_refs);
    input.authority_refs = super::super::model::sorted_unique(&input.authority_refs);
    input.resource_refs = super::super::model::sorted_unique(&input.resource_refs);
    input.recorded_effect_refs = super::super::model::sorted_unique(&input.recorded_effect_refs);
    input.parent_refs = super::super::model::sorted_unique(&input.parent_refs);
    input.diagnostics = super::super::model::sorted_unique(&input.diagnostics);
    input
}

fn strings(values: &[String]) -> preserves::IOValue {
    crate::codec::sequence(values.iter().map(crate::codec::string).collect())
}

fn optional_u64(value: Option<u64>) -> preserves::IOValue {
    value.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |value| crate::codec::record("some", vec![crate::codec::u64_value(value)]),
    )
}
