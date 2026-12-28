//! Mantle GC lease pinning and lease-directory loading.

use super::args::LEASES_SUBDIR;
use super::args::LeasePinArgs;
use super::args::LeasePinOutput;
use super::io::acquire_state_lock;
use super::io::check_optional_regular_file;
use super::io::invalid;
use super::io::list_json_files;
use super::io::read_bounded_json;
use super::io::validate_clean_state_root;
use super::io::validate_state_subdir;
use super::io::write_atomic;

pub(super) fn run_lease_pin(args: LeasePinArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    molten::mantle_coord::validate_safe_stem(&args.lease_id, "lease_id")
        .map_err(|error| invalid(format!("{error}")))?;
    molten::mantle_coord::validate_safe_stem(&args.host, "host").map_err(|error| invalid(format!("{error}")))?;
    if args.ttl_ms == 0 {
        return Err(invalid("ttl_ms must be greater than zero"));
    }
    let expires_at_ms = args.now_ms.checked_add(args.ttl_ms).ok_or_else(|| invalid("now_ms + ttl_ms overflow"))?;

    let lease = molten::mantle_coord::MantleGcLease {
        schema: String::from(molten::mantle_coord::MANTLE_GC_LEASE_SCHEMA),
        lease_id: args.lease_id,
        host: args.host,
        pinned_store_paths: args.paths,
        created_at_ms: args.now_ms,
        expires_at_ms,
    };
    lease.validate().map_err(|error| invalid(format!("invalid GC lease: {error}")))?;

    let leases_dir = validate_state_subdir(&args.state_root, LEASES_SUBDIR)?;
    std::fs::create_dir_all(&leases_dir).map_err(molten::failures::Failure::from)?;
    validate_state_subdir(&args.state_root, LEASES_SUBDIR)?;
    let _lock = acquire_state_lock(&args.state_root)?;

    let lease_path = leases_dir.join(format!("{}.json", lease.lease_id));
    check_optional_regular_file(&lease_path, "lease")?;

    let mut rendered_file =
        serde_json::to_string_pretty(&lease).map_err(|error| invalid(format!("serialize lease: {error}")))?;
    rendered_file.push('\n');
    write_atomic(&lease_path, rendered_file.as_bytes())?;

    if args.json {
        let output = LeasePinOutput {
            path: lease_path.display().to_string(),
            lease,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| invalid(format!("serialize lease-pin output: {error}")))?;
        println!("{rendered}");
    } else {
        println!(
            "mantle-coord lease-pin lease_id={} host={} paths={} expires_at_ms={} path={}",
            lease.lease_id,
            lease.host,
            lease.pinned_store_paths.len(),
            lease.expires_at_ms,
            lease_path.display()
        );
    }
    Ok(())
}

pub(super) fn load_leases(dir: &std::path::Path) -> molten::failures::Result<Vec<molten::mantle_coord::MantleGcLease>> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid(format!("leases directory `{}` must be a regular directory", dir.display())));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    let mut paths = list_json_files(dir)?;
    paths.sort();
    let mut leases = Vec::with_capacity(paths.len());
    let mut seen_ids = std::collections::BTreeSet::new();
    for path in paths {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid(format!("non-UTF-8 lease filename: {}", path.display())))?;
        let lease: molten::mantle_coord::MantleGcLease = read_bounded_json(&path)?;
        if lease.lease_id != stem {
            return Err(invalid(format!(
                "lease file `{stem}.json` lease_id `{}` does not match filename stem",
                lease.lease_id
            )));
        }
        lease.validate().map_err(|error| invalid(format!("invalid lease file `{stem}.json`: {error}")))?;
        if !seen_ids.insert(lease.lease_id.clone()) {
            return Err(invalid(format!("duplicate lease_id `{}` in leases directory", lease.lease_id)));
        }
        leases.push(lease);
    }
    Ok(leases)
}
