use super::*;

pub const DEFAULT_MAX_MATERIALIZATION_MEMBERS: usize = 4_096;
pub const DEFAULT_MAX_MATERIALIZATION_MEMBER_BYTES: u64 = 16 * 1_024 * 1_024;
pub const DEFAULT_MAX_MATERIALIZATION_TOTAL_BYTES: u64 = 256 * 1_024 * 1_024;
pub const DEFAULT_MAX_MATERIALIZATION_PATH_BYTES: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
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
#[octet::sealed_enum]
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

    pub(in crate::materialization) fn top_level(&self) -> &str {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyLimits {
    pub max_members: u64,
    pub max_member_bytes: u64,
    pub max_total_bytes: u64,
    pub max_path_bytes: u64,
}

pub(in crate::materialization) struct CheckedLimits {
    pub max_members: usize,
    pub max_member_bytes: u64,
    pub max_total_bytes: u64,
    pub max_path_bytes: usize,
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

    pub fn with_bounds(mut self, limits: PolicyLimits) -> molten_node_host::error::Result<Self> {
        let max_members =
            molten_preserves_core::bounded::Count::to_usize(limits.max_members, "materialization member bound")?;
        let max_path_bytes =
            molten_preserves_core::bounded::Count::to_usize(limits.max_path_bytes, "materialization path byte bound")?;
        validate_bounds(CheckedLimits {
            max_members,
            max_member_bytes: limits.max_member_bytes,
            max_total_bytes: limits.max_total_bytes,
            max_path_bytes,
        })?;
        self.max_members = max_members;
        self.max_member_bytes = limits.max_member_bytes;
        self.max_total_bytes = limits.max_total_bytes;
        self.max_path_bytes = max_path_bytes;
        Ok(self)
    }

    pub fn parse_path(&self, value: &str) -> molten_node_host::error::Result<Path> {
        Path::parse_within(value, self.max_path_bytes)
    }

    pub(in crate::materialization) const fn checked_limits(&self) -> CheckedLimits {
        CheckedLimits {
            max_members: self.max_members,
            max_member_bytes: self.max_member_bytes,
            max_total_bytes: self.max_total_bytes,
            max_path_bytes: self.max_path_bytes,
        }
    }
}
