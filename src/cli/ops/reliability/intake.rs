//! Reads one retained OnixOS live campaign directory and writes the expected and observed inputs of
//! `molten reliability import`. The conversion is pure; this shell only reads bounded regular files.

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

pub(super) fn run(paths: Paths) -> molten::error::Result<()> {
    let root = cap_std::fs::Dir::open_ambient_dir(&paths.campaign, cap_std::ambient_authority())
        .map_err(molten::error::Failure::from)?;
    let campaign = load(&root)?;
    let operator = molten::live_reliability::intake::Operator {
        fault: super::read(&paths.fault)?,
        checker: super::read(&paths.checker)?,
        reference_checker: paths.reference_checker.as_deref().map(super::read).transpose()?,
        identities: super::read(&paths.identities)?,
    };
    let intake = molten::live_reliability::intake::convert(&campaign, &operator)
        .map_err(|issue| molten::error::Failure::invalid_harness(format!("intake-denied:{issue:?}")))?;
    super::write(&paths.expected_out, &intake.expected)?;
    super::write(&paths.evidence_out, &intake.observed)?;
    let effect_ref = intake.expected.fault.effect_ref.as_deref().unwrap_or("none");
    println!(
        "live reliability intake endpoints={} effect={effect_ref} teardown={} production-admitted=false",
        intake.expected.endpoints.len(),
        intake.observed.teardown
    );
    Ok(())
}

fn load(root: &cap_std::fs::Dir) -> molten::error::Result<molten::live_reliability::intake::Campaign> {
    Ok(molten::live_reliability::intake::Campaign {
        profile: member(root, "profile.json")?,
        targets: member(root, "targets.json")?,
        product_profile: member(root, "product-profile.json")?,
        plan: member(root, "operation-plan.json")?,
        source_artifact: member(root, "source-artifact.json")?,
        history: member(root, "history.json")?,
        rail_receipt: member(root, "live-receipt.json")?,
        teardown: member(root, "teardown.json")?,
        reports: listed(root, "report-")?,
        effects: subdirectory(root, "effects")?,
        readiness: subdirectory(root, "readiness")?,
    })
}

/// Every `<key>.json` of an optional subdirectory; an absent one is empty and the intake decides.
fn subdirectory(
    root: &cap_std::fs::Dir,
    name: &str,
) -> molten::error::Result<std::collections::BTreeMap<String, Vec<u8>>> {
    use cap_fs_ext::DirExt;

    let metadata = root.symlink_metadata(name);
    if metadata.as_ref().is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound) {
        return Ok(std::collections::BTreeMap::new());
    }
    if !metadata.map_err(molten::error::Failure::from)?.is_dir() {
        return Err(molten::error::Failure::invalid_harness(format!("campaign {name} is not a directory")));
    }
    let directory = root.open_dir_nofollow(name).map_err(molten::error::Failure::from)?;
    listed(&directory, "")
}

/// `<prefix><key>.json` regular files of one directory keyed by `<key>`.
fn listed(
    directory: &cap_std::fs::Dir,
    prefix: &str,
) -> molten::error::Result<std::collections::BTreeMap<String, Vec<u8>>> {
    let mut files = std::collections::BTreeMap::new();
    for entry in directory.entries().map_err(molten::error::Failure::from)? {
        let name = entry.map_err(molten::error::Failure::from)?.file_name();
        let name = name
            .to_str()
            .ok_or_else(|| molten::error::Failure::invalid_harness("campaign file name is not UTF-8"))?;
        let Some(key) = name.strip_prefix(prefix).and_then(|rest| rest.strip_suffix(".json")) else {
            continue;
        };
        if files.len() >= MAX_LISTED_FILES {
            return Err(molten::error::Failure::invalid_harness("campaign directory exceeds its file bound"));
        }
        files.insert(key.to_owned(), member(directory, name)?);
    }
    Ok(files)
}

/// One bounded regular file, opened without following a symlink or blocking on a FIFO.
fn member(directory: &cap_std::fs::Dir, name: &str) -> molten::error::Result<Vec<u8>> {
    use std::io::Read;

    use cap_fs_ext::OpenOptionsFollowExt;
    #[cfg(unix)]
    use cap_std::fs::OpenOptionsExt;

    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    #[cfg(unix)]
    options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    let file = directory.open_with(name, &options).map_err(molten::error::Failure::from)?;
    let metadata = file.metadata().map_err(molten::error::Failure::from)?;
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
        return Err(molten::error::Failure::invalid_harness(format!("campaign {name} is not a bounded regular file")));
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes).map_err(molten::error::Failure::from)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(molten::error::Failure::invalid_harness(format!("campaign {name} grew past its bound")));
    }
    Ok(bytes)
}
