use super::*;
pub(super) fn plan_value(
    policy: &Policy,
    members: &[Member],
    total_bytes: u64,
) -> crate::failures::Result<preserves::IOValue> {
    let member_count =
        u64::try_from(members.len()).map_err(|_| invalid("materialization member count does not fit u64"))?;
    let maximum_members =
        u64::try_from(policy.max_members).map_err(|_| invalid("materialization member bound does not fit u64"))?;
    let maximum_path_bytes =
        u64::try_from(policy.max_path_bytes).map_err(|_| invalid("materialization path bound does not fit u64"))?;
    Ok(crate::codec::record("filesystem-materialization-plan-v1", vec![
        crate::codec::string(MATERIALIZATION_PLAN_SCHEMA),
        crate::codec::record("profile", vec![crate::codec::string(&policy.profile)]),
        crate::codec::record("replacement", vec![crate::codec::string(policy.replacement.as_str())]),
        crate::codec::record("members", vec![crate::codec::sequence(
            members
                .iter()
                .map(|member| {
                    crate::codec::record("member", vec![
                        crate::codec::string(member.logical_path.as_str()),
                        crate::codec::string(member.kind.as_str()),
                        crate::codec::string(&member.expected_content_ref),
                        crate::codec::u64_value(member.expected_size),
                    ])
                })
                .collect(),
        )]),
        crate::codec::record("summary", vec![
            crate::codec::u64_value(member_count),
            crate::codec::u64_value(total_bytes),
        ]),
        crate::codec::record("reserved-top-level", vec![crate::codec::sequence(
            policy.reserved_top_level_names.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("bounds", vec![
            crate::codec::u64_value(maximum_members),
            crate::codec::u64_value(policy.max_member_bytes),
            crate::codec::u64_value(policy.max_total_bytes),
            crate::codec::u64_value(maximum_path_bytes),
        ]),
    ]))
}

pub(super) fn parse_receipt_member_refs(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<Vec<(String, String)>> {
    let fields = required_record_fields(value, "members", 1)?;
    let entries = fields[0]
        .collect_sequence()
        .ok_or_else(|| invalid("expected materialization receipt member sequence"))?;
    if entries.len() > HARD_MAX_MATERIALIZATION_MEMBERS {
        return Err(invalid("materialization receipt member sequence exceeds item bound"));
    }
    let mut members = Vec::with_capacity(entries.len());
    for entry in entries.iter() {
        let entry = crate::codec::value_to_iovalue(entry);
        let member = entry
            .collect_simple_record("member", Some(MATERIALIZATION_RECEIPT_MEMBER_FIELD_COUNT))
            .ok_or_else(|| invalid("expected materialization receipt member"))?;
        let member_fields = member.fields_iter().collect::<Vec<_>>();
        let [path_field, reference_field] = member_fields.as_slice() else {
            return Err(invalid("materialization receipt member field count changed after parsing"));
        };
        members.push((
            required_preserves_string(path_field, "materialization receipt member path")?,
            required_preserves_string(reference_field, "materialization receipt member ref")?,
        ));
    }
    Ok(members)
}

pub(super) fn parse_replacement_policy(value: &str) -> crate::failures::Result<ReplacementPolicy> {
    match value {
        "no-replace" => Ok(ReplacementPolicy::NoReplace),
        "replace-regular-files" => Ok(ReplacementPolicy::ReplaceRegularFiles),
        _ => Err(invalid(format!("unsupported materialization replacement policy {value}"))),
    }
}

pub(super) fn build_receipt(plan: &Plan) -> crate::failures::Result<Receipt> {
    // r[impl molten.filesystem_materialization.receipt]
    validate_plan(plan)?;
    let member_refs = plan
        .members
        .iter()
        .map(|member| (member.logical_path.as_str().to_string(), member.expected_content_ref.clone()))
        .collect::<Vec<_>>();
    let non_claims = MATERIALIZATION_NON_CLAIMS.iter().map(|claim| (*claim).to_string()).collect::<Vec<_>>();
    let value = receipt_value(&ReceiptValueInput {
        decision: DECISION_PASS,
        profile: &plan.profile,
        plan_ref: &plan.plan_ref,
        plan_value: &plan.value,
        replacement: plan.replacement,
        destination_authority: DESTINATION_AUTHORITY_CAPABILITY_ROOT,
        member_refs: &member_refs,
        member_count: plan.members.len(),
        total_bytes: plan.total_bytes,
        diagnostics: &[],
        non_claims: &non_claims,
    })?;
    let receipt_ref = crate::codec::canonical_hash(&value)?;
    Ok(Receipt {
        receipt_ref,
        decision: DECISION_PASS.to_string(),
        profile: plan.profile.clone(),
        plan_ref: plan.plan_ref.clone(),
        plan_value: plan.value.clone(),
        replacement: plan.replacement,
        destination_authority: DESTINATION_AUTHORITY_CAPABILITY_ROOT.to_string(),
        member_refs,
        member_count: plan.members.len(),
        total_bytes: plan.total_bytes,
        diagnostics: Vec::new(),
        non_claims,
        value,
    })
}

pub(super) struct ReceiptValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) profile: &'a str,
    pub(super) plan_ref: &'a str,
    pub(super) plan_value: &'a preserves::IOValue,
    pub(super) replacement: ReplacementPolicy,
    pub(super) destination_authority: &'a str,
    pub(super) member_refs: &'a [(String, String)],
    pub(super) member_count: usize,
    pub(super) total_bytes: u64,
    pub(super) diagnostics: &'a [String],
    pub(super) non_claims: &'a [String],
}

pub(super) fn receipt_value(input: &ReceiptValueInput<'_>) -> crate::failures::Result<preserves::IOValue> {
    let member_count =
        u64::try_from(input.member_count).map_err(|_| invalid("materialization member count does not fit u64"))?;
    Ok(crate::codec::record("filesystem-materialization-receipt-v1", vec![
        crate::codec::string(MATERIALIZATION_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("profile", vec![crate::codec::string(input.profile)]),
        crate::codec::record("plan", vec![crate::codec::string(input.plan_ref), input.plan_value.clone()]),
        crate::codec::record("replacement", vec![crate::codec::string(input.replacement.as_str())]),
        crate::codec::record("destination-authority", vec![crate::codec::string(input.destination_authority)]),
        crate::codec::record("members", vec![crate::codec::sequence(
            input
                .member_refs
                .iter()
                .map(|(path, reference)| {
                    crate::codec::record("member", vec![crate::codec::string(path), crate::codec::string(reference)])
                })
                .collect(),
        )]),
        crate::codec::record("summary", vec![
            crate::codec::u64_value(member_count),
            crate::codec::u64_value(input.total_bytes),
        ]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("non-claims", vec![crate::codec::sequence(
            input.non_claims.iter().map(crate::codec::string).collect(),
        )]),
    ]))
}

pub(super) fn validate_payloads<'a>(
    plan: &Plan,
    payloads: &'a [Payload],
) -> crate::failures::Result<std::collections::BTreeMap<Path, &'a [u8]>> {
    validate_plan(plan)?;
    let planned_paths = plan
        .members
        .iter()
        .map(|member| (member.logical_path.as_str(), &member.logical_path))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut payload_map = std::collections::BTreeMap::new();
    for payload in payloads {
        let path = planned_paths
            .get(payload.logical_path.as_str())
            .ok_or_else(|| invalid(format!("unplanned materialization payload: {}", payload.logical_path)))?;
        if payload_map.insert((*path).clone(), payload.bytes.as_slice()).is_some() {
            return Err(invalid(format!("duplicate materialization payload: {}", path.as_str())));
        }
    }
    if payload_map.len() != plan.members.len() {
        return Err(invalid("materialization payload set does not match planned member count"));
    }
    for member in &plan.members {
        let bytes = payload_map
            .get(&member.logical_path)
            .ok_or_else(|| invalid(format!("missing materialization payload: {}", member.logical_path.as_str())))?;
        verify_payload_bytes(member, bytes)?;
    }
    Ok(payload_map)
}

pub(super) fn verify_payload_bytes(member: &Member, bytes: &[u8]) -> crate::failures::Result<()> {
    let size = u64::try_from(bytes.len()).map_err(|_| invalid("materialization payload size does not fit u64"))?;
    if size != member.expected_size {
        return Err(invalid(format!(
            "materialization payload {} size mismatch: expected {} observed {size}",
            member.logical_path.as_str(),
            member.expected_size
        )));
    }
    let observed_ref = crate::codec::content_ref_from_bytes(bytes);
    if observed_ref != member.expected_content_ref {
        return Err(invalid(format!(
            "materialization payload {} ref mismatch: expected {} observed {observed_ref}",
            member.logical_path.as_str(),
            member.expected_content_ref
        )));
    }
    Ok(())
}

pub(super) fn verify_member_bytes(
    member: &Member,
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
) -> crate::failures::Result<()> {
    let bytes = read_regular_file_bounded(dir, path, member.expected_size)?;
    verify_payload_bytes(member, &bytes)
}

pub(super) fn verify_published_members(dir: &cap_std::fs::Dir, plan: &Plan) -> crate::failures::Result<()> {
    for member in &plan.members {
        verify_member_bytes(member, dir, member.logical_path.as_path())?;
    }
    Ok(())
}

pub(super) fn validate_policy(policy: &Policy) -> crate::failures::Result<()> {
    validate_profile(&policy.profile)?;
    validate_bounds(policy.max_members, policy.max_member_bytes, policy.max_total_bytes, policy.max_path_bytes)?;
    let mut reserved = std::collections::BTreeSet::new();
    for name in &policy.reserved_top_level_names {
        validate_reserved_name(name)?;
        if !reserved.insert(name) {
            return Err(invalid("materialization policy contains duplicate reserved names"));
        }
    }
    Ok(())
}

pub(super) fn validate_bounds(
    max_members: usize,
    max_member_bytes: u64,
    max_total_bytes: u64,
    max_path_bytes: usize,
) -> crate::failures::Result<()> {
    if max_members == 0 || max_member_bytes == 0 || max_total_bytes == 0 || max_path_bytes == 0 {
        return Err(invalid("materialization bounds must be non-zero"));
    }
    if max_total_bytes < max_member_bytes {
        return Err(invalid("materialization total-byte bound cannot be smaller than member-byte bound"));
    }
    if max_members > HARD_MAX_MATERIALIZATION_MEMBERS
        || max_member_bytes > HARD_MAX_MATERIALIZATION_MEMBER_BYTES
        || max_total_bytes > HARD_MAX_MATERIALIZATION_TOTAL_BYTES
        || max_path_bytes > HARD_MAX_MATERIALIZATION_PATH_BYTES
    {
        return Err(invalid("materialization bounds exceed hard safety ceilings"));
    }
    Ok(())
}

pub(super) fn validate_profile(profile: &str) -> crate::failures::Result<()> {
    if profile.is_empty() {
        return Err(invalid("materialization profile cannot be empty"));
    }
    if !profile
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte == b'.')
    {
        return Err(invalid("materialization profile contains unsupported characters"));
    }
    Ok(())
}

fn validate_reserved_name(name: &str) -> crate::failures::Result<()> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
        return Err(invalid("materialization reserved name must be one logical component"));
    }
    Ok(())
}
