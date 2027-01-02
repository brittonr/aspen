use std::io::Read;
use std::io::Write;

use cap_fs_ext::OpenOptionsFollowExt;

use super::*;
pub struct SourceDirectoryRoot {
    dir: cap_std::fs::Dir,
}

impl std::fmt::Debug for SourceDirectoryRoot {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("SourceDirectoryRoot").finish_non_exhaustive()
    }
}

impl SourceDirectoryRoot {
    pub fn open_existing(source: &std::path::Path) -> molten_node_host::error::Result<Self> {
        let metadata = std::fs::symlink_metadata(source).map_err(molten_node_host::error::Failure::from)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(invalid("materialization source must be a real directory"));
        }
        let dir = cap_std::fs::Dir::open_ambient_dir(source, cap_std::ambient_authority())
            .map_err(molten_node_host::error::Failure::from)?;
        Ok(Self { dir })
    }

    pub fn from_dir(dir: cap_std::fs::Dir) -> Self {
        Self { dir }
    }

    pub fn read_payloads(&self, policy: &Policy, plan: &Plan) -> molten_node_host::error::Result<Vec<Payload>> {
        validate_plan(plan)?;
        let planned_inputs = plan
            .members
            .iter()
            .map(|member| MemberInput {
                logical_path: member.logical_path.as_str().to_string(),
                kind: member.kind,
                expected_content_ref: member.expected_content_ref.clone(),
                expected_bytes: member.expected_bytes,
            })
            .collect::<Vec<_>>();
        if super::plan(policy, &planned_inputs)? != *plan {
            return Err(invalid("source read policy does not match materialization plan"));
        }
        let mut payloads = Vec::with_capacity(plan.members.len());
        for member in &plan.members {
            let bytes = read_regular_file_bounded(&self.dir, member.logical_path.as_path(), policy.max_member_bytes)?;
            verify_payload_bytes(member, &bytes)?;
            payloads.push(Payload::new(member.logical_path.as_str(), bytes));
        }
        debug_assert_eq!(payloads.len(), plan.members.len());
        debug_assert!(payloads.len() <= policy.max_members);
        Ok(payloads)
    }

    pub fn read_path(&self, path: &Path, max_bytes: u64) -> molten_node_host::error::Result<Vec<u8>> {
        read_regular_file_bounded(&self.dir, path.as_path(), max_bytes)
    }

    pub fn open_subdir(&self, path: &Path) -> molten_node_host::error::Result<Self> {
        ensure_no_symlink_components(&self.dir, Some(path.as_path()))?;
        let dir = self.dir.open_dir(path.as_path()).map_err(molten_node_host::error::Failure::from)?;
        Ok(Self { dir })
    }

    pub fn list_regular_files_recursive(&self, policy: &Policy) -> molten_node_host::error::Result<Vec<Path>> {
        validate_policy(policy)?;
        let mut directories = vec![std::path::PathBuf::new()];
        let mut files = Vec::new();
        let mut observed_entries = 0usize;
        while let Some(directory) = directories.pop() {
            let read_path = if directory.as_os_str().is_empty() {
                std::path::Path::new(".")
            } else {
                directory.as_path()
            };
            for entry_result in self.dir.read_dir(read_path).map_err(molten_node_host::error::Failure::from)? {
                observed_entries = observed_entries
                    .checked_add(1)
                    .ok_or_else(|| invalid("materialization source entry count overflow"))?;
                if observed_entries > policy.max_members {
                    return Err(invalid("materialization source traversal exceeds member bound"));
                }
                let entry = entry_result.map_err(molten_node_host::error::Failure::from)?;
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| invalid("materialization source name must be UTF-8"))?;
                let relative = directory.join(name);
                let file_type = entry.file_type().map_err(molten_node_host::error::Failure::from)?;
                if file_type.is_dir() {
                    directories.push(relative);
                } else if file_type.is_file() {
                    let rendered = logical_path_from_relative_path(&relative)?;
                    molten_preserves_core::bounded::push(
                        &mut files,
                        Path::parse_within(&rendered, policy.max_path_bytes)?,
                        policy.max_members,
                        "materialization source files",
                    )?;
                } else {
                    return Err(invalid("materialization source contains a link or special entry"));
                }
            }
        }
        files.sort();
        debug_assert!(files.len() <= policy.max_members);
        debug_assert!(observed_entries <= policy.max_members);
        Ok(files)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedArchive {
    pub plan: Plan,
    pub payloads: Vec<Payload>,
}

pub fn write_archive<W: Write>(writer: W, policy: &Policy, payloads: &[Payload]) -> molten_node_host::error::Result<W> {
    // r[impl molten.filesystem_materialization.archive_members]
    let plan = plan_payloads(policy, payloads)?;
    let payload_map = validate_payloads(&plan, payloads)?;
    let mut builder = tar::Builder::new(writer);
    for member in &plan.members {
        let bytes = payload_map
            .get(&member.logical_path)
            .ok_or_else(|| invalid("archive payload disappeared after validation"))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(member.expected_bytes);
        header.set_mode(ARCHIVE_READ_ONLY_MODE);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_cksum();
        builder
            .append_data(&mut header, member.logical_path.as_str(), std::io::Cursor::new(*bytes))
            .map_err(molten_node_host::error::Failure::from)?;
    }
    debug_assert_eq!(payload_map.len(), plan.members.len());
    debug_assert_eq!(plan.members.len(), payloads.len());
    builder.into_inner().map_err(molten_node_host::error::Failure::from)
}

pub fn verify_archive<R: Read>(reader: R, policy: &Policy) -> molten_node_host::error::Result<VerifiedArchive> {
    // r[impl molten.filesystem_materialization.archive_members]
    validate_policy(policy)?;
    let mut archive = tar::Archive::new(reader);
    let mut payloads = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut total_bytes = 0u64;
    let entries = archive.entries().map_err(molten_node_host::error::Failure::from)?;
    for entry_result in entries {
        if payloads.len() >= policy.max_members {
            return Err(invalid("archive member count exceeds materialization policy"));
        }
        let mut entry = entry_result.map_err(molten_node_host::error::Failure::from)?;
        let entry_type = entry.header().entry_type();
        if !entry_type.is_file() {
            return Err(invalid("archive contains a link, directory, or unsupported special entry"));
        }
        let raw_name = entry.path_bytes();
        let name = std::str::from_utf8(raw_name.as_ref()).map_err(|_| invalid("archive member name must be UTF-8"))?;
        let logical_path = Path::parse_within(name, policy.max_path_bytes)?;
        if policy.reserved_top_level_names.iter().any(|reserved| reserved == logical_path.top_level()) {
            return Err(invalid("archive member uses a reserved materialization name"));
        }
        if !seen.insert(logical_path.clone()) {
            return Err(invalid(format!("duplicate normalized archive member: {}", logical_path.as_str())));
        }
        let declared_bytes = entry.header().size().map_err(molten_node_host::error::Failure::from)?;
        if declared_bytes > policy.max_member_bytes {
            return Err(invalid("archive member exceeds materialization byte bound"));
        }
        total_bytes = total_bytes
            .checked_add(declared_bytes)
            .ok_or_else(|| invalid("archive total byte count overflow"))?;
        if total_bytes > policy.max_total_bytes {
            return Err(invalid("archive total bytes exceed materialization policy"));
        }
        let bytes = read_bounded(&mut entry, policy.max_member_bytes)?;
        if u64::try_from(bytes.len()).map_err(|_| invalid("archive member size does not fit u64"))? != declared_bytes {
            return Err(invalid("archive member byte count does not match header"));
        }
        payloads.push(Payload::new(logical_path.as_str(), bytes));
    }
    let plan = plan_payloads(policy, &payloads)?;
    debug_assert_eq!(plan.members.len(), payloads.len());
    debug_assert_eq!(plan.total_bytes, total_bytes);
    Ok(VerifiedArchive { plan, payloads })
}

pub fn create_explicit_output_file(path: &std::path::Path) -> molten_node_host::error::Result<std::fs::File> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let leaf = path.file_name().ok_or_else(|| invalid("explicit output file path has no file name"))?;
    std::fs::create_dir_all(parent).map_err(molten_node_host::error::Failure::from)?;
    let parent_dir = cap_std::fs::Dir::open_ambient_dir(parent, cap_std::ambient_authority())
        .map_err(molten_node_host::error::Failure::from)?;
    let mut options = cap_std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true).follow(cap_fs_ext::FollowSymlinks::No);
    let file = parent_dir
        .open_with(std::path::Path::new(leaf), &options)
        .map_err(molten_node_host::error::Failure::from)?;
    if !file.metadata().map_err(molten_node_host::error::Failure::from)?.is_file() {
        return Err(invalid("explicit output leaf must be a regular file"));
    }
    Ok(file.into_std())
}

pub fn open_explicit_input_file(path: &std::path::Path) -> molten_node_host::error::Result<std::fs::File> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let leaf = path.file_name().ok_or_else(|| invalid("explicit input file path has no file name"))?;
    let parent_dir = cap_std::fs::Dir::open_ambient_dir(parent, cap_std::ambient_authority())
        .map_err(molten_node_host::error::Failure::from)?;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    let file = parent_dir
        .open_with(std::path::Path::new(leaf), &options)
        .map_err(molten_node_host::error::Failure::from)?;
    if !file.metadata().map_err(molten_node_host::error::Failure::from)?.is_file() {
        return Err(invalid("explicit input leaf must be a regular file"));
    }
    Ok(file.into_std())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payload {
    pub logical_path: String,
    pub bytes: Vec<u8>,
}

impl Payload {
    pub fn new(logical_path: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            logical_path: logical_path.into(),
            bytes: bytes.into(),
        }
    }

    pub fn member_input(&self) -> molten_node_host::error::Result<MemberInput> {
        Ok(MemberInput {
            logical_path: self.logical_path.clone(),
            kind: MemberKind::RegularFile,
            expected_content_ref: molten_preserves_shell::content_ref_from_bytes(&self.bytes),
            expected_bytes: u64::try_from(self.bytes.len())
                .map_err(|_| invalid("materialization payload size does not fit u64"))?,
        })
    }
}

pub fn plan_payloads(policy: &Policy, payloads: &[Payload]) -> molten_node_host::error::Result<Plan> {
    let inputs = payloads.iter().map(Payload::member_input).collect::<molten_node_host::error::Result<Vec<_>>>()?;
    plan(policy, &inputs)
}

fn logical_path_from_relative_path(path: &std::path::Path) -> molten_node_host::error::Result<String> {
    let components = path
        .components()
        .map(|component| {
            let std::path::Component::Normal(component) = component else {
                return Err(invalid("materialization source path is not normalized"));
            };
            component.to_str().ok_or_else(|| invalid("materialization source path must be UTF-8"))
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    if components.is_empty() {
        return Err(invalid("materialization source path cannot be empty"));
    }
    Ok(components.join("/"))
}
