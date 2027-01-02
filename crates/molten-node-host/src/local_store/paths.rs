type Failure = crate::error::Failure;
type Path = std::path::Path;
type PathBuf = std::path::PathBuf;
type Result<T> = crate::error::Result<T>;

const MAX_LOCAL_STORE_COMPONENTS: usize = 32;
pub(super) const MAX_LOCAL_STORE_ENTRIES: usize = 100_000;

const _: () = assert!(MAX_LOCAL_STORE_COMPONENTS <= 1_000);
const _: () = assert!(MAX_LOCAL_STORE_ENTRIES <= 1_000_000);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Kind {
    Artifact,
    Chunk,
    Retention,
    Dataspace,
    Exchange,
    Ledger,
    Delivery,
    Durable,
    Upgrade,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Artifact => "artifact",
            Self::Chunk => "chunk",
            Self::Retention => "retention",
            Self::Dataspace => "dataspace",
            Self::Exchange => "exchange",
            Self::Ledger => "ledger",
            Self::Delivery => "delivery",
            Self::Durable => "durable",
            Self::Upgrade => "upgrade",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Locator {
    pub(super) relative: PathBuf,
}

impl Locator {
    pub fn parse(input: &str) -> Result<Self> {
        validate_locator(input)?;
        let path = Path::new(input);
        let mut relative = PathBuf::new();
        let mut component_count = 0usize;
        for component in path.components() {
            match component {
                std::path::Component::Normal(value) => {
                    // Every local-store write, publish, rename, create and remove takes a `Locator`,
                    // so rejecting the reserved publication-artifact prefix here stops any of them from
                    // touching an internal stage or lock before a filesystem effect.
                    // r[impl molten.runtime_spine.admission_and_capability_hardening]
                    if value.to_str().is_some_and(crate::node_state::publication::is_reserved_artifact_name) {
                        return Err(Failure::invalid_harness(format!(
                            "local store path {input} uses the reserved publication-artifact prefix .stage."
                        )));
                    }
                    component_count = checked_component_count(component_count)?;
                    relative.push(value);
                }
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    return Err(Failure::invalid_harness(format!(
                        "local store path {input} cannot contain parent traversal"
                    )));
                }
                std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                    return Err(Failure::invalid_harness(format!("local store path {input} must be relative")));
                }
            }
        }
        if relative.as_os_str().is_empty() {
            return Err(Failure::invalid_harness("local store path cannot be empty"));
        }
        debug_assert!(component_count > 0 && component_count <= MAX_LOCAL_STORE_COMPONENTS);
        debug_assert!(relative.is_relative());
        Ok(Self { relative })
    }

    pub fn join(&self, suffix: &str) -> Result<Self> {
        let suffix = Self::parse(suffix)?;
        let base_count = self.relative.components().count();
        let suffix_count = suffix.relative.components().count();
        let component_count = base_count
            .checked_add(suffix_count)
            .ok_or_else(|| Failure::invalid_harness("local store path component count overflow"))?;
        if component_count > MAX_LOCAL_STORE_COMPONENTS {
            return Err(Failure::invalid_harness(format!(
                "local store path component count {component_count} exceeds maximum {MAX_LOCAL_STORE_COMPONENTS}"
            )));
        }
        Ok(Self {
            relative: self.relative.join(suffix.relative),
        })
    }

    pub fn as_path(&self) -> &Path {
        &self.relative
    }

    pub fn display(&self) -> String {
        self.relative.to_string_lossy().into_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    File,
    Directory,
    Symlink,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub path: Locator,
    pub kind: MemberKind,
}

fn validate_locator(input: &str) -> Result<()> {
    if input.is_empty() {
        return Err(Failure::invalid_harness("local store path cannot be empty"));
    }
    if has_platform_prefix(input) {
        return Err(Failure::invalid_harness(format!(
            "platform-prefixed local store path {input} is not portable relative authority"
        )));
    }
    let has_scheme = input.contains("://") || input.starts_with("iroh:") || input.starts_with("blake3:");
    let has_http_scheme = input.starts_with("http:") || input.starts_with("https:");
    if has_scheme || has_http_scheme {
        return Err(Failure::invalid_harness(format!(
            "remote or content locator {input} cannot be used as a local filesystem path"
        )));
    }
    Ok(())
}

fn has_platform_prefix(input: &str) -> bool {
    let bytes = input.as_bytes();
    let has_drive_prefix = bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.get(1) == Some(&b':');
    has_drive_prefix || input.starts_with("\\\\") || input.contains('\\')
}

fn checked_component_count(count: usize) -> Result<usize> {
    let next = count
        .checked_add(1)
        .ok_or_else(|| Failure::invalid_harness("local store path component count overflow"))?;
    if next > MAX_LOCAL_STORE_COMPONENTS {
        Err(Failure::invalid_harness(format!(
            "local store path component count {next} exceeds maximum {MAX_LOCAL_STORE_COMPONENTS}"
        )))
    } else {
        Ok(next)
    }
}

pub(super) fn entry_kind(file_type: &cap_std::fs::FileType) -> MemberKind {
    if file_type.is_file() {
        MemberKind::File
    } else if file_type.is_dir() {
        MemberKind::Directory
    } else if file_type.is_symlink() {
        MemberKind::Symlink
    } else {
        MemberKind::Other
    }
}

/// The error for one entry past the bound. Listing loops deny the next push once the collection
/// holds `MAX_LOCAL_STORE_ENTRIES`, so the denied count is always one past the maximum.
pub(super) fn entry_limit_error() -> Failure {
    Failure::invalid_harness(format!(
        "local store entry count {} exceeds maximum {MAX_LOCAL_STORE_ENTRIES}",
        MAX_LOCAL_STORE_ENTRIES + 1
    ))
}
