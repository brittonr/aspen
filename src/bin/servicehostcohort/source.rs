use std::io::Read;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;

pub(super) struct Prepared {
    pub root: molten::node_state::DirectoryRoot,
    pub root_path: std::path::PathBuf,
    pub output: std::path::PathBuf,
    pub validation: molten::daemon_core::SelectedNodeOutputValidation,
    pub callback_ref: String,
    pub artifact_ref: String,
    pub closure_ref: String,
    pub kind_ref: String,
    pub target_ref: String,
    pub materialization_ref: String,
    pub provenance_ref: String,
    pub profile: super::Profile,
}

pub(super) fn prepare(args: &super::Arguments) -> molten::failures::Result<Prepared> {
    let root = create_root(args)?;
    let trust = read_input(&args.source_trust, 16_384)?;
    let parsed: serde_json::Value =
        serde_json::from_slice(&trust).map_err(|error| super::invalid(error.to_string()))?;
    let selected = parsed
        .get("output")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| super::invalid("source trust must select one actual signed output"))?;
    if std::path::Path::new(selected) != args.signed_output {
        return Err(super::invalid("explicit output differs from independent trust selection"));
    }
    root.write_new(&molten::node_state::RelativePath::parse("source-gate-trust.json")?, &trust)?;
    let validation = molten::daemon_core::verify_selected_node_output_with_root(&root)?;
    root.write_new(
        &molten::node_state::RelativePath::parse("selected-source-validation.preserves")?,
        &molten::codec::canonical_bytes(&validation.selected_output_validation_value)?,
    )?;
    let output = cap_std::fs::Dir::open_ambient_dir(&args.signed_output, cap_std::ambient_authority())
        .map_err(molten::failures::Failure::from)?;
    let (callback_ref, callback_size, header) = publish_elf(&root, &output, args.profile.executable())?;
    let (kind_ref, target_ref) = elf(&root, &header)?;
    let (closure_ref, attestation_ref) = closure(&output, &validation)?;
    // The selected output is the runtime binding; `attestation_ref` is its build attestation's
    // `provenance_ref`, which the approval host verifies off-node.
    let provenance_ref = record(&root, "signed-nix-native-provenance-v2", vec![
        molten::codec::string(selected),
        molten::codec::string(&validation.binding_ref),
        molten::codec::string(&validation.selected_output_validation_ref),
        molten::codec::string(args.profile.executable()),
        molten::codec::string(&callback_ref),
        molten::codec::string(&closure_ref),
        molten::codec::string(&attestation_ref),
    ])?;
    let materialization_ref = record(&root, "owned-native-materialization-v1", vec![
        molten::codec::string(&callback_ref),
        molten::codec::string("artifacts/native-callback"),
        molten::codec::u64_value(callback_size),
        molten::codec::string(&provenance_ref),
    ])?;
    let artifact_ref = record(&root, "experimental-native-artifact-v1", vec![
        molten::codec::string(&callback_ref),
        molten::codec::string(&kind_ref),
        molten::codec::string(&target_ref),
        molten::codec::string(&closure_ref),
        molten::codec::string(&provenance_ref),
    ])?;
    debug_assert!(!callback_ref.is_empty());
    debug_assert!(!artifact_ref.is_empty());
    Ok(Prepared {
        root,
        root_path: args.output_parent.join(&args.name),
        output: args.signed_output.clone(),
        validation,
        callback_ref,
        artifact_ref,
        closure_ref,
        kind_ref,
        target_ref,
        materialization_ref,
        provenance_ref,
        profile: args.profile,
    })
}

fn create_root(args: &super::Arguments) -> molten::failures::Result<molten::node_state::DirectoryRoot> {
    let has_valid_name_len = !args.name.is_empty() && args.name.len() <= 96;
    let has_safe_name = !matches!(args.name.as_str(), "." | "..")
        && args.name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'));
    if !args.output_parent.is_absolute() || !has_valid_name_len || !has_safe_name {
        return Err(super::invalid("output requires an absolute existing parent and one bounded owned name"));
    }
    molten::node_state::DirectoryRoot::open_existing(&args.output_parent)?;
    let owned = args.output_parent.join(&args.name);
    // Exclusive creation: an existing child is never reused or clobbered.
    std::fs::create_dir(&owned).map_err(molten::failures::Failure::from)?;
    let root = molten::node_state::DirectoryRoot::open_existing(&owned)?;
    root.create_layout()?;
    root.create_dir_all(&molten::node_state::RelativePath::parse("evidence")?)?;
    root.create_dir_all(&molten::node_state::RelativePath::parse("artifacts")?)?;
    Ok(root)
}

/// The binding's runtime-closure ref and its build attestation's `provenance_ref`.
fn closure(
    output: &cap_std::fs::Dir,
    validation: &molten::daemon_core::SelectedNodeOutputValidation,
) -> molten::failures::Result<(String, String)> {
    let binding_bytes = read_capability(output, "binding.json", 65_536)?;
    if molten::codec::content_ref_from_bytes(&binding_bytes) != validation.binding_ref {
        return Err(super::invalid("selected immutable source binding changed during authoring"));
    }
    let binding: molten::core_api::startup_binding::Binding = serde_json::from_slice(&binding_bytes)
        .map_err(|_| super::invalid("verified source binding cannot be decoded"))?;
    Ok((binding.dependencies_ref, binding.provenance_ref))
}

pub(super) fn record(
    root: &molten::node_state::DirectoryRoot,
    tag: &str,
    fields: Vec<preserves::IOValue>,
) -> molten::failures::Result<String> {
    retain(root, &preserves::IOValue::record(preserves::IOValue::symbol(tag.to_owned()), fields))
}

pub(super) fn retain(
    root: &molten::node_state::DirectoryRoot,
    value: &preserves::IOValue,
) -> molten::failures::Result<String> {
    let bytes = molten::codec::canonical_bytes(value)?;
    let reference = molten::codec::content_ref_from_bytes(&bytes);
    let path = molten::node_state::RelativePath::parse(&format!("evidence/{}.preserves", &reference[7..]))?;
    if root.entry_kind(&path)?.is_some() {
        if root.read(&path, 1_048_576)? != bytes {
            return Err(super::invalid("owned evidence identity collision"));
        }
    } else {
        root.write_new(&path, &bytes)?;
    }
    Ok(reference)
}

pub(super) fn read_input(path: &std::path::Path, maximum: u64) -> molten::failures::Result<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    if !file.metadata().map_err(molten::failures::Failure::from)?.is_file() {
        return Err(super::invalid("authoring input must be a regular file"));
    }
    read_file(file, maximum)
}

fn read_capability(root: &cap_std::fs::Dir, path: &str, maximum: u64) -> molten::failures::Result<Vec<u8>> {
    let file = root.open(path).map_err(molten::failures::Failure::from)?;
    if !file.metadata().map_err(molten::failures::Failure::from)?.is_file() {
        return Err(super::invalid("signed producer member is not a regular file"));
    }
    read_file(file, maximum)
}

fn read_file(file: impl Read, maximum: u64) -> molten::failures::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(maximum.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > maximum {
        return Err(super::invalid("authoring input exceeds its byte bound"));
    }
    Ok(bytes)
}

fn publish_elf(
    root: &molten::node_state::DirectoryRoot,
    output: &cap_std::fs::Dir,
    executable: &str,
) -> molten::failures::Result<(String, u64, [u8; 20])> {
    let mut source = output.open(executable).map_err(molten::failures::Failure::from)?;
    if !source.metadata().map_err(molten::failures::Failure::from)?.is_file() {
        return Err(super::invalid("signed callback artifact must be a regular file"));
    }
    let mut target = root.open_database_file(&molten::node_state::RelativePath::parse("artifacts/native-callback")?)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0_u8; 65_536];
    let mut header = [0_u8; 20];
    let mut header_len = 0;
    let mut total = 0_u64;
    loop {
        let count = source.read(&mut buffer).map_err(molten::failures::Failure::from)?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count as u64).ok_or_else(|| super::invalid("ELF size overflow"))?;
        if total > 536_870_912 {
            return Err(super::invalid("actual callback ELF exceeds its authoring bound"));
        }
        let copied = header.len().saturating_sub(header_len).min(count);
        header[header_len..header_len.saturating_add(copied)].copy_from_slice(&buffer[..copied]);
        header_len = header_len.saturating_add(copied);
        hasher.update(&buffer[..count]);
        target.write_all(&buffer[..count]).map_err(molten::failures::Failure::from)?;
    }
    if header_len != header.len() {
        return Err(super::invalid("actual callback ELF is truncated"));
    }
    debug_assert_eq!(header_len, header.len());
    debug_assert!(total <= 536_870_912);
    target
        .set_permissions(std::fs::Permissions::from_mode(0o500))
        .map_err(molten::failures::Failure::from)?;
    target.sync_all().map_err(molten::failures::Failure::from)?;
    Ok((format!("blake3:{}", hasher.finalize().to_hex()), total, header))
}

fn elf(root: &molten::node_state::DirectoryRoot, bytes: &[u8]) -> molten::failures::Result<(String, String)> {
    if bytes.len() < 20 || &bytes[..4] != b"\x7fELF" {
        return Err(super::invalid("experimental callback cohort requires an actual ELF64 little-endian artifact"));
    }
    if bytes[4] != 2 || bytes[5] != 1 {
        return Err(super::invalid("experimental callback cohort requires an actual ELF64 little-endian artifact"));
    }
    let machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) || machine != 62 {
        return Err(super::invalid("experimental native cohort is scoped to Linux x86-64 process groups"));
    }
    let kind = record(root, "observed-native-artifact-kind-v1", vec![molten::codec::string("ELF64-little-endian")])?;
    let target = record(root, "observed-native-target-v1", vec![
        molten::codec::u64_value(u64::from(machine)),
        molten::codec::u64_value(u64::from(bytes[7])),
    ])?;
    Ok((kind, target))
}
