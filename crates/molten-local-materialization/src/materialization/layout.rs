use super::*;

pub const DEFAULT_MAX_MATERIALIZATION_MEMBERS: usize = 4_096;
pub const DEFAULT_MAX_MATERIALIZATION_MEMBER_BYTES: u64 = 16 * 1_024 * 1_024;
pub const DEFAULT_MAX_MATERIALIZATION_TOTAL_BYTES: u64 = 256 * 1_024 * 1_024;
pub const DEFAULT_MAX_MATERIALIZATION_PATH_BYTES: usize = 1_024;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplacementPolicy {
    NoReplace,
    ReplaceRegularFiles,
}

impl ReplacementPolicy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoReplace => "no-replace",
            Self::ReplaceRegularFiles => "replace-regular-files",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    RegularFile,
    Directory,
    Symlink,
    HardLink,
    Special,
}

impl MemberKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RegularFile => "regular-file",
            Self::Directory => "directory",
            Self::Symlink => "symlink",
            Self::HardLink => "hard-link",
            Self::Special => "special",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Path {
    normalized: String,
}

impl Path {
    pub fn parse(value: &str, max_path_bytes: u64) -> molten_node_host::error::Result<Self> {
        Self::parse_within(
            value,
            molten_preserves_core::bounded::Count::to_usize(max_path_bytes, "materialization path byte bound")?,
        )
    }

    pub fn parse_default(value: &str) -> molten_node_host::error::Result<Self> {
        Self::parse_within(value, DEFAULT_MAX_MATERIALIZATION_PATH_BYTES)
    }

    pub(crate) fn parse_within(value: &str, max_path_bytes: usize) -> molten_node_host::error::Result<Self> {
        validate_path(value, max_path_bytes)?;
        Ok(Self {
            normalized: value.to_string(),
        })
    }

    pub fn as_str(&self) -> &str {
        &self.normalized
    }

    pub fn as_path(&self) -> &std::path::Path {
        std::path::Path::new(&self.normalized)
    }

    pub(super) fn top_level(&self) -> &str {
        self.normalized.split('/').next().unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub profile: String,
    pub replacement: ReplacementPolicy,
    pub max_members: usize,
    pub max_member_bytes: u64,
    pub max_total_bytes: u64,
    pub max_path_bytes: usize,
    pub reserved_top_level_names: Vec<String>,
}

impl Policy {
    pub fn bounded(profile: &str, replacement: ReplacementPolicy) -> molten_node_host::error::Result<Self> {
        validate_profile(profile)?;
        Ok(Self {
            profile: profile.to_string(),
            replacement,
            max_members: DEFAULT_MAX_MATERIALIZATION_MEMBERS,
            max_member_bytes: DEFAULT_MAX_MATERIALIZATION_MEMBER_BYTES,
            max_total_bytes: DEFAULT_MAX_MATERIALIZATION_TOTAL_BYTES,
            max_path_bytes: DEFAULT_MAX_MATERIALIZATION_PATH_BYTES,
            reserved_top_level_names: vec![STAGING_DIRECTORY.to_string()],
        })
    }

    pub fn with_bounds(
        mut self,
        max_members: u64,
        max_member_bytes: u64,
        max_total_bytes: u64,
        max_path_bytes: u64,
    ) -> molten_node_host::error::Result<Self> {
        let max_members = molten_preserves_core::bounded::Count::to_usize(max_members, "materialization member bound")?;
        let max_path_bytes =
            molten_preserves_core::bounded::Count::to_usize(max_path_bytes, "materialization path byte bound")?;
        validate_bounds(max_members, max_member_bytes, max_total_bytes, max_path_bytes)?;
        self.max_members = max_members;
        self.max_member_bytes = max_member_bytes;
        self.max_total_bytes = max_total_bytes;
        self.max_path_bytes = max_path_bytes;
        Ok(self)
    }

    pub fn parse_path(&self, value: &str) -> molten_node_host::error::Result<Path> {
        Path::parse_within(value, self.max_path_bytes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberInput {
    pub logical_path: String,
    pub kind: MemberKind,
    pub expected_content_ref: String,
    pub expected_size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub logical_path: Path,
    pub kind: MemberKind,
    pub expected_content_ref: String,
    pub expected_size: u64,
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
            .checked_add(input.expected_size)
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
            expected_size: input.expected_size,
        });
    }
    members.sort_by(|left, right| left.logical_path.cmp(&right.logical_path));
    let value = plan_value(&policy, &members, total_bytes)?;
    let plan_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(Plan {
        profile: policy.profile.clone(),
        replacement: policy.replacement,
        members,
        total_bytes,
        plan_ref,
        value,
    })
}

/// Denies a member that uses a reserved top-level name, is not a regular file, has an invalid
/// content ref, or exceeds the per-member byte bound.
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
    if input.expected_size > policy.max_member_bytes {
        return Err(invalid(format!(
            "materialization member {} size {} exceeds maximum {}",
            logical_path.as_str(),
            input.expected_size,
            policy.max_member_bytes
        )));
    }
    Ok(())
}

pub fn validate_plan(plan: &Plan) -> molten_node_host::error::Result<()> {
    let parsed = parse_plan_value(&plan.value)?;
    if parsed != *plan {
        return Err(invalid("materialization plan fields do not match canonical plan value"));
    }
    Ok(())
}
