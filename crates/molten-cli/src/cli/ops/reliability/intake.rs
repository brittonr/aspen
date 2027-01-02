//! Reads one retained OnixOS live campaign directory and writes the expected and observed inputs of
//! `molten reliability import`. The conversion is pure; this shell only reads bounded regular
//! files.

pub(super) struct Paths {
    pub campaign: std::path::PathBuf,
    pub fault: std::path::PathBuf,
    pub checker: std::path::PathBuf,
    pub reference_checker: Option<std::path::PathBuf>,
    pub identities: std::path::PathBuf,
    pub expected_out: std::path::PathBuf,
    pub evidence_out: std::path::PathBuf,
}

const MAX_FILE_BYTES: u64 = super::MAX_INPUT_BYTES;
const MAX_LISTED_FILES: usize = 128;

pub(super) fn run(paths: Paths) -> molten::failures::Result<()> {
    let root = cap_std::fs::Dir::open_ambient_dir(&paths.campaign, cap_std::ambient_authority())
        .map_err(molten::failures::Failure::from)?;
    let campaign = load(&root)?;
    let operator = molten::live_reliability::intake::Operator {
        fault: super::read(&paths.fault)?,
        checker: super::read(&paths.checker)?,
        reference_checker: paths.reference_checker.as_deref().map(super::read).transpose()?,
        identities: super::read(&paths.identities)?,
    };
    let intake = molten::live_reliability::intake::convert(&campaign, &operator)
        .map_err(|issue| molten::failures::Failure::invalid_harness(format!("intake-denied:{issue:?}")))?;
    super::write(&paths.expected_out, &intake.expected)?;
    super::write(&paths.evidence_out, &intake.observed)?;
    let effect_ref = intake.expected.fault.effect_ref.as_deref().unwrap_or("none");
    println!(
        "live reliability intake endpoints={} effect={effect_ref} teardown={} production-admitted=false",
        intake.expected.endpoints.len(),
        intake.observed.teardown
    );
    debug_assert!(paths.expected_out.exists());
    debug_assert!(paths.evidence_out.exists());
    Ok(())
}

pub(super) fn load(root: &cap_std::fs::Dir) -> molten::failures::Result<molten::live_reliability::intake::Campaign> {
    let product_profile = member(root, "product-profile.json", MAX_FILE_BYTES)?;
    let document_bytes = document_limit(&product_profile)?;
    debug_assert!(!product_profile.is_empty());
    debug_assert!(document_bytes > 0);
    Ok(molten::live_reliability::intake::Campaign {
        profile: member(root, "profile.json", MAX_FILE_BYTES)?,
        targets: member(root, "targets.json", MAX_FILE_BYTES)?,
        product_profile,
        plan: member(root, "operation-plan.json", MAX_FILE_BYTES)?,
        source_artifact: member(root, "source-artifact.json", MAX_FILE_BYTES)?,
        history: member(root, "history.json", document_bytes)?,
        rail_receipt: member(root, "live-receipt.json", MAX_FILE_BYTES)?,
        teardown: member(root, "teardown.json", MAX_FILE_BYTES)?,
        // Together at most the primary and reference reports the import reads.
        reports: listed(root, "report-", ListBounds {
            per_file_bytes: document_bytes,
            total_bytes: u64::saturating_mul(2, document_bytes),
        })?,
        effects: subdirectory(root, "effects")?,
        readiness: subdirectory(root, "readiness")?,
    })
}

/// The single-document bound of the campaign's own admitted register profile.
// r[impl molten.testing.live_reliability_import_bounds]
fn document_limit(product_profile: &[u8]) -> molten::failures::Result<u64> {
    let register: molten::live_reliability::profile::Register = serde_json::from_slice(product_profile)
        .map_err(|error| molten::failures::Failure::invalid_harness(error.to_string()))?;
    let admitted = molten::live_reliability::profile::admit(&register)
        .map_err(|issue| molten::failures::Failure::invalid_harness(format!("intake-denied:profile:{issue:?}")))?;
    Ok(molten::live_reliability::evidence::max_document_bytes(admitted.profile().evidence.max_bytes))
}

/// Every `<key>.json` of an optional subdirectory; an absent one is empty and the intake decides.
fn subdirectory(
    root: &cap_std::fs::Dir,
    name: &str,
) -> molten::failures::Result<std::collections::BTreeMap<String, Vec<u8>>> {
    use cap_fs_ext::DirExt;

    let metadata = root.symlink_metadata(name);
    if metadata.as_ref().is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound) {
        return Ok(std::collections::BTreeMap::new());
    }
    if !metadata.map_err(molten::failures::Failure::from)?.is_dir() {
        return Err(molten::failures::Failure::invalid_harness(format!("campaign {name} is not a directory")));
    }
    let directory = root.open_dir_nofollow(name).map_err(molten::failures::Failure::from)?;
    // `MAX_LISTED_FILES` regular files of `MAX_FILE_BYTES` each bound the total.
    listed(&directory, "", ListBounds {
        per_file_bytes: MAX_FILE_BYTES,
        total_bytes: u64::MAX,
    })
}

fn read_listed_entry(
    directory: &cap_std::fs::Dir,
    entry: &cap_std::fs::DirEntry,
    prefix: &str,
    limit_bytes: u64,
) -> molten::failures::Result<Option<(String, Vec<u8>)>> {
    let name = entry.file_name();
    let name = name
        .to_str()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("campaign file name is not UTF-8"))?;
    let Some(key) = name.strip_prefix(prefix).and_then(|rest| rest.strip_suffix(".json")) else {
        return Ok(None);
    };
    let bytes = member(directory, name, limit_bytes)?;
    Ok(Some((key.to_owned(), bytes)))
}

struct ListBounds {
    per_file_bytes: u64,
    total_bytes: u64,
}

/// `<prefix><key>.json` regular files of one directory keyed by `<key>`, each at most
/// `bounds.per_file_bytes` bytes and together at most `bounds.total_bytes`.
fn listed(
    directory: &cap_std::fs::Dir,
    prefix: &str,
    bounds: ListBounds,
) -> molten::failures::Result<std::collections::BTreeMap<String, Vec<u8>>> {
    let mut files = std::collections::BTreeMap::new();
    let mut kept = 0_u64;
    for entry in directory.entries().map_err(molten::failures::Failure::from)? {
        let entry = entry.map_err(molten::failures::Failure::from)?;
        let Some((key, bytes)) = read_listed_entry(
            directory,
            &entry,
            prefix,
            bounds.per_file_bytes.min(bounds.total_bytes.saturating_sub(kept)),
        )?
        else {
            continue;
        };
        if files.len() >= MAX_LISTED_FILES {
            return Err(molten::failures::Failure::invalid_harness("campaign directory exceeds its file bound"));
        }
        kept = kept.saturating_add(bytes.len() as u64);
        files.insert(key, bytes);
    }
    debug_assert!(files.len() <= MAX_LISTED_FILES);
    debug_assert!(kept <= bounds.total_bytes);
    Ok(files)
}

/// One regular file of at most `limit_bytes` bytes, opened without following a symlink or blocking
/// on a FIFO.
fn member(directory: &cap_std::fs::Dir, name: &str, limit_bytes: u64) -> molten::failures::Result<Vec<u8>> {
    use std::io::Read;

    use cap_fs_ext::OpenOptionsFollowExt;
    #[cfg(unix)]
    use cap_std::fs::OpenOptionsExt;

    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    #[cfg(unix)]
    options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    let file = directory.open_with(name, &options).map_err(molten::failures::Failure::from)?;
    let metadata = file.metadata().map_err(molten::failures::Failure::from)?;
    if !metadata.is_file() || metadata.len() > limit_bytes {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "campaign {name} is not a bounded regular file"
        )));
    }
    let mut bytes = Vec::new();
    file.take(limit_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > limit_bytes {
        return Err(molten::failures::Failure::invalid_harness(format!("campaign {name} grew past its bound")));
    }
    debug_assert!(metadata.is_file());
    debug_assert!(bytes.len() as u64 <= limit_bytes);
    Ok(bytes)
}
