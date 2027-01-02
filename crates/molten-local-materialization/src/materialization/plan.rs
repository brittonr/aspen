#[path = "plan/bounds.rs"]
mod bounds;

pub use self::bounds::*;
use super::*;

pub(in crate::materialization) const HARD_MAX_MATERIALIZATION_MEMBERS: usize = 16_384;
pub(super) const HARD_MAX_MATERIALIZATION_MEMBER_BYTES: u64 = 256 * 1_024 * 1_024;
pub(super) const HARD_MAX_MATERIALIZATION_TOTAL_BYTES: u64 = 1_024 * 1_024 * 1_024;
pub(super) const HARD_MAX_MATERIALIZATION_PATH_BYTES: usize = 4_096;

pub(super) const STAGING_DIRECTORY: &str = ".molten-materialize";
pub(super) const STAGING_TREE_DIRECTORY: &str = "tree";
pub(super) const STAGING_BACKUP_DIRECTORY: &str = "backup";
pub(in crate::materialization) const ARCHIVE_READ_ONLY_MODE: u32 = 0o444;
pub(super) const MATERIALIZATION_PLAN_SCHEMA: &str = "molten.filesystem-materialization.plan.v1";
pub(super) const MATERIALIZATION_RECEIPT_SCHEMA: &str = "molten.filesystem-materialization.receipt.v1";
pub(in crate::materialization) const DECISION_PASS: &str = "pass";
pub(super) const DESTINATION_AUTHORITY_CAPABILITY_ROOT: &str = "capability-root";
pub(super) const MATERIALIZATION_RECEIPT_FIELD_COUNT: usize = 10;
pub(super) const MATERIALIZATION_PLAN_FIELD_COUNT: usize = 7;
pub(super) const MATERIALIZATION_PLAN_MEMBER_FIELD_COUNT: usize = 4;
pub(super) const MATERIALIZATION_RECEIPT_MEMBER_FIELD_COUNT: usize = 2;
pub(super) const MATERIALIZATION_PLAN_RECORD_FIELD_COUNT: usize = 2;
pub(super) const MATERIALIZATION_SUMMARY_FIELD_COUNT: usize = 2;
pub(super) const MATERIALIZATION_BOUNDS_FIELD_COUNT: usize = 4;
pub(super) const MATERIALIZATION_NON_CLAIMS: &[&str] = &[
    "not-authenticity-proof",
    "not-signature-validity-proof",
    "not-policy-authority",
    "not-confidentiality-proof",
    "not-artifact-semantic-correctness",
    "not-source-trust",
    "not-disclosure-authorization",
    "not-release-eligibility",
    "not-distributed-atomicity",
    "not-durability-proof",
    "not-concurrent-adversarial-race-proof",
    "not-crash-atomic-persistence",
];

const _: () = assert!(DEFAULT_MAX_MATERIALIZATION_MEMBERS > 0);
const _: () = assert!(DEFAULT_MAX_MATERIALIZATION_MEMBER_BYTES > 0);
const _: () = assert!(DEFAULT_MAX_MATERIALIZATION_TOTAL_BYTES >= DEFAULT_MAX_MATERIALIZATION_MEMBER_BYTES);
const _: () = assert!(DEFAULT_MAX_MATERIALIZATION_PATH_BYTES > 0);
const _: () = assert!(HARD_MAX_MATERIALIZATION_MEMBERS >= DEFAULT_MAX_MATERIALIZATION_MEMBERS);
const _: () = assert!(HARD_MAX_MATERIALIZATION_MEMBER_BYTES >= DEFAULT_MAX_MATERIALIZATION_MEMBER_BYTES);
const _: () = assert!(HARD_MAX_MATERIALIZATION_TOTAL_BYTES >= DEFAULT_MAX_MATERIALIZATION_TOTAL_BYTES);
const _: () = assert!(HARD_MAX_MATERIALIZATION_PATH_BYTES >= DEFAULT_MAX_MATERIALIZATION_PATH_BYTES);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberInput {
    pub logical_path: String,
    pub kind: MemberKind,
    pub expected_content_ref: String,
    pub expected_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub logical_path: Path,
    pub kind: MemberKind,
    pub expected_content_ref: String,
    pub expected_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub profile: String,
    pub replacement: ReplacementPolicy,
    pub members: Vec<Member>,
    pub total_bytes: u64,
    pub plan_ref: String,
    pub value: preserves::IOValue,
}

pub fn plan(policy: &Policy, inputs: &[MemberInput]) -> molten_node_host::error::Result<Plan> {
    // r[impl molten.filesystem_materialization.plan]
    let mut policy = policy.clone();
    policy.reserved_top_level_names.sort();
    validate_policy(&policy)?;
    if inputs.is_empty() {
        return Err(invalid("materialization plan must contain at least one member"));
    }
    if inputs.len() > policy.max_members {
        return Err(invalid(format!(
            "materialization member count {} exceeds maximum {}",
            inputs.len(),
            policy.max_members
        )));
    }

    let reserved = policy
        .reserved_top_level_names
        .iter()
        .map(String::as_str)
        .collect::<std::collections::BTreeSet<_>>();
    let mut members = Vec::with_capacity(inputs.len());
    let mut seen = std::collections::BTreeSet::new();
    let mut total_bytes = 0u64;
    for input in inputs {
        let logical_path = Path::parse_within(&input.logical_path, policy.max_path_bytes)?;
        validate_member_input(&policy, &reserved, &logical_path, input)?;
        total_bytes = total_bytes
            .checked_add(input.expected_bytes)
            .ok_or_else(|| invalid("materialization total byte count overflow"))?;
        if total_bytes > policy.max_total_bytes {
            return Err(invalid(format!(
                "materialization total bytes {total_bytes} exceed maximum {}",
                policy.max_total_bytes
            )));
        }
        if !seen.insert(logical_path.clone()) {
            return Err(invalid(format!("duplicate normalized materialization member: {}", logical_path.as_str())));
        }
        members.push(Member {
            logical_path,
            kind: input.kind,
            expected_content_ref: input.expected_content_ref.clone(),
            expected_bytes: input.expected_bytes,
        });
    }
    members.sort_by(|left, right| left.logical_path.cmp(&right.logical_path));
    let value = plan_value(&policy, &members, total_bytes)?;
    let plan_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert_eq!(members.len(), inputs.len());
    debug_assert!(total_bytes <= policy.max_total_bytes);
    Ok(Plan {
        profile: policy.profile.clone(),
        replacement: policy.replacement,
        members,
        total_bytes,
        plan_ref,
        value,
    })
}

/// Denies a member with reserved top-level name, non-regular kind, bad ref, or oversize bytes.
fn validate_member_input(
    policy: &Policy,
    reserved: &std::collections::BTreeSet<&str>,
    logical_path: &Path,
    input: &MemberInput,
) -> molten_node_host::error::Result<()> {
    if reserved.contains(logical_path.top_level()) {
        return Err(invalid(format!(
            "materialization member {} uses reserved top-level name {}",
            logical_path.as_str(),
            logical_path.top_level()
        )));
    }
    if input.kind != MemberKind::RegularFile {
        return Err(invalid(format!(
            "materialization member {} has unsupported kind {}",
            logical_path.as_str(),
            input.kind.as_str()
        )));
    }
    molten_preserves_shell::validate_content_ref(&input.expected_content_ref)
        .map_err(|error| invalid(format!("materialization member content ref is invalid: {error}")))?;
    if input.expected_bytes > policy.max_member_bytes {
        return Err(invalid(format!(
            "materialization member {} size {} exceeds maximum {}",
            logical_path.as_str(),
            input.expected_bytes,
            policy.max_member_bytes
        )));
    }
    debug_assert_eq!(input.kind, MemberKind::RegularFile);
    debug_assert!(input.expected_bytes <= policy.max_member_bytes);
    Ok(())
}

pub fn validate_plan(plan: &Plan) -> molten_node_host::error::Result<()> {
    let parsed = parse_plan_value(&plan.value)?;
    if parsed != *plan {
        return Err(invalid("materialization plan fields do not match canonical plan value"));
    }
    Ok(())
}

pub(super) fn validate_policy(policy: &Policy) -> molten_node_host::error::Result<()> {
    validate_profile(&policy.profile)?;
    validate_bounds(policy.checked_limits())?;
    let mut reserved = std::collections::BTreeSet::new();
    for name in &policy.reserved_top_level_names {
        validate_reserved_name(name)?;
        if !reserved.insert(name) {
            return Err(invalid("materialization policy contains duplicate reserved names"));
        }
    }
    Ok(())
}

pub(super) fn validate_bounds(limits: CheckedLimits) -> molten_node_host::error::Result<()> {
    if [limits.max_members, limits.max_path_bytes].contains(&0)
        || [limits.max_member_bytes, limits.max_total_bytes].contains(&0)
    {
        return Err(invalid("materialization bounds must be non-zero"));
    }
    if limits.max_total_bytes < limits.max_member_bytes {
        return Err(invalid("materialization total-byte bound cannot be smaller than member-byte bound"));
    }
    let has_excess_count = limits.max_members > HARD_MAX_MATERIALIZATION_MEMBERS
        || limits.max_path_bytes > HARD_MAX_MATERIALIZATION_PATH_BYTES;
    let has_excess_bytes = limits.max_member_bytes > HARD_MAX_MATERIALIZATION_MEMBER_BYTES
        || limits.max_total_bytes > HARD_MAX_MATERIALIZATION_TOTAL_BYTES;
    if has_excess_count || has_excess_bytes {
        return Err(invalid("materialization bounds exceed hard safety ceilings"));
    }
    Ok(())
}

pub(super) fn validate_profile(profile: &str) -> molten_node_host::error::Result<()> {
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

fn validate_reserved_name(name: &str) -> molten_node_host::error::Result<()> {
    if matches!(name, "" | "." | "..") || name.contains(['/', '\\']) {
        return Err(invalid("materialization reserved name must be one logical component"));
    }
    Ok(())
}
