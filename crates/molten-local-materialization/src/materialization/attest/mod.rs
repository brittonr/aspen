use super::*;

mod decode;
pub(super) use self::decode::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub receipt_ref: String,
    pub decision: String,
    pub profile: String,
    pub plan_ref: String,
    pub plan_value: preserves::IOValue,
    pub replacement: ReplacementPolicy,
    pub destination_authority: String,
    pub member_refs: Vec<(String, String)>,
    pub member_count: usize,
    pub total_bytes: u64,
    pub diagnostics: Vec<String>,
    pub non_claims: Vec<String>,
    pub value: preserves::IOValue,
}

impl Receipt {
    pub fn valid(&self) -> bool {
        validate_receipt(self).is_ok()
    }
}

pub fn validate_receipt(receipt: &Receipt) -> molten_node_host::error::Result<()> {
    // r[impl molten.filesystem_materialization.receipt]
    if receipt.decision != DECISION_PASS || !receipt.diagnostics.is_empty() {
        return Err(invalid("materialization receipt is not a passing receipt"));
    }
    if receipt.destination_authority != DESTINATION_AUTHORITY_CAPABILITY_ROOT {
        return Err(invalid("materialization receipt destination authority is unsupported"));
    }
    validate_profile(&receipt.profile)?;
    molten_preserves_shell::validate_content_ref(&receipt.plan_ref)?;
    molten_preserves_shell::validate_content_ref(&receipt.receipt_ref)?;
    if molten_preserves_shell::canonical_hash(&receipt.plan_value)? != receipt.plan_ref {
        return Err(invalid("materialization receipt embedded plan identity mismatch"));
    }
    let embedded_plan = parse_plan_value(&receipt.plan_value)?;
    let embedded_member_refs = embedded_plan
        .members
        .iter()
        .map(|member| (member.logical_path.as_str().to_string(), member.expected_content_ref.clone()))
        .collect::<Vec<_>>();
    let is_policy_matched =
        receipt.profile == embedded_plan.profile && receipt.replacement == embedded_plan.replacement;
    let is_totals_matched = receipt.member_refs == embedded_member_refs
        && receipt.member_count == embedded_plan.members.len()
        && receipt.total_bytes == embedded_plan.total_bytes;
    if !is_policy_matched || !is_totals_matched {
        return Err(invalid("materialization receipt does not match its embedded plan"));
    }
    if receipt.member_count != receipt.member_refs.len() {
        return Err(invalid("materialization receipt member count is inconsistent"));
    }
    let mut previous = None;
    for (path, reference) in &receipt.member_refs {
        Path::parse_within(path, HARD_MAX_MATERIALIZATION_PATH_BYTES)?;
        molten_preserves_shell::validate_content_ref(reference)?;
        if previous.as_ref().is_some_and(|previous: &&String| *previous >= path) {
            return Err(invalid("materialization receipt members are not uniquely sorted"));
        }
        previous = Some(path);
    }
    let expected_non_claims = MATERIALIZATION_NON_CLAIMS.iter().map(|claim| (*claim).to_string()).collect::<Vec<_>>();
    if receipt.non_claims != expected_non_claims {
        return Err(invalid("materialization receipt non-claims are incomplete or reordered"));
    }
    let expected_value = receipt_value(&ReceiptValueInput {
        decision: &receipt.decision,
        profile: &receipt.profile,
        plan_ref: &receipt.plan_ref,
        plan_value: &receipt.plan_value,
        replacement: receipt.replacement,
        destination_authority: &receipt.destination_authority,
        member_refs: &receipt.member_refs,
        member_count: receipt.member_count,
        total_bytes: receipt.total_bytes,
        diagnostics: &receipt.diagnostics,
        non_claims: &receipt.non_claims,
    })?;
    if expected_value != receipt.value {
        return Err(invalid("materialization receipt fields do not match canonical value"));
    }
    if molten_preserves_shell::canonical_hash(&receipt.value)? != receipt.receipt_ref {
        return Err(invalid("materialization receipt identity mismatch"));
    }
    debug_assert_eq!(receipt.decision, DECISION_PASS);
    debug_assert_eq!(receipt.member_count, receipt.member_refs.len());
    Ok(())
}

pub fn parse_receipt(value: &preserves::IOValue) -> molten_node_host::error::Result<Receipt> {
    let record = value
        .collect_simple_record("filesystem-materialization-receipt-v1", Some(MATERIALIZATION_RECEIPT_FIELD_COUNT))
        .ok_or_else(|| invalid("expected filesystem materialization receipt"))?;
    let fields = record.fields_iter().cloned().collect::<Vec<_>>();
    let [
        schema_field,
        decision_field,
        profile_field,
        plan_field,
        replacement_field,
        destination_field,
        members_field,
        summary_field,
        diagnostics_field,
        non_claims_field,
    ] = fields.as_slice()
    else {
        return Err(invalid("materialization receipt field count changed after parsing"));
    };
    let schema = required_preserves_string(schema_field, "materialization receipt schema")?;
    if schema != MATERIALIZATION_RECEIPT_SCHEMA {
        return Err(invalid("unsupported materialization receipt schema"));
    }
    let decision = required_named_string(decision_field, "decision")?;
    let profile = required_named_string(profile_field, "profile")?;
    let plan_fields = required_record_fields(plan_field, "plan", MATERIALIZATION_PLAN_RECORD_FIELD_COUNT)?;
    let [plan_ref_field, plan_value_field] = plan_fields.as_slice() else {
        return Err(invalid("materialization receipt plan field count changed after parsing"));
    };
    let plan_ref = required_preserves_string(plan_ref_field, "materialization receipt plan ref")?;
    let plan_value = molten_preserves_shell::value_to_iovalue(plan_value_field);
    let replacement = parse_replacement_policy(&required_named_string(replacement_field, "replacement")?)?;
    let destination_authority = required_named_string(destination_field, "destination-authority")?;
    let member_refs = parse_receipt_member_refs(members_field)?;
    let summary = required_record_fields(summary_field, "summary", MATERIALIZATION_SUMMARY_FIELD_COUNT)?;
    let [member_count_field, total_bytes_field] = summary.as_slice() else {
        return Err(invalid("materialization receipt summary field count changed after parsing"));
    };
    let member_count_u64 = required_preserves_u64(member_count_field, "materialization receipt member count")?;
    let member_count = usize::try_from(member_count_u64)
        .map_err(|_| invalid("materialization receipt member count does not fit usize"))?;
    let total_bytes = required_preserves_u64(total_bytes_field, "materialization receipt total bytes")?;
    let diagnostics = parse_named_string_sequence(diagnostics_field, "diagnostics")?;
    let non_claims = parse_named_string_sequence(non_claims_field, "non-claims")?;
    let receipt = Receipt {
        receipt_ref: molten_preserves_shell::canonical_hash(value)?,
        decision,
        profile,
        plan_ref,
        plan_value,
        replacement,
        destination_authority,
        member_refs,
        member_count,
        total_bytes,
        diagnostics,
        non_claims,
        value: value.clone(),
    };
    validate_receipt(&receipt)?;
    debug_assert_eq!(fields.len(), MATERIALIZATION_RECEIPT_FIELD_COUNT);
    debug_assert_eq!(receipt.member_count, receipt.member_refs.len());
    Ok(receipt)
}
