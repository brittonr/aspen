mod checks;
mod io;
#[cfg(test)]
mod tests;

/// These pins are deployment authority input, not values copied from a submitted receipt.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trust {
    pub mantle: Tool,
    pub octet: Tool,
    pub chaos: Tool,
    pub bundle_identity: String,
    pub octet_profile_identity: String,
    pub cohort_identity: String,
    pub probe_blake3: String,
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub path: std::path::PathBuf,
    pub blake3: String,
}

pub struct Sources<'a> {
    pub root: &'a cap_std::fs::Dir,
    pub bundle: &'a std::path::Path,
    pub octet: &'a std::path::Path,
    pub module: &'a std::path::Path,
    pub input: &'a std::path::Path,
    pub probe: &'a std::path::Path,
    pub chaos_report: &'a std::path::Path,
}

/// Constructible only by running the pinned external verifiers and binding their outputs.
#[derive(Clone, Debug)]
pub struct Verified {
    artifact_ref: String,
    evidence_ref: String,
    fixture_name: String,
    input_ref: String,
}

impl Verified {
    pub fn artifact_ref(&self) -> &str {
        &self.artifact_ref
    }
    pub fn evidence_ref(&self) -> &str {
        &self.evidence_ref
    }
    pub fn fixture_name(&self) -> &str {
        &self.fixture_name
    }
    pub fn input_ref(&self) -> &str {
        &self.input_ref
    }
}

struct OpenedSources {
    _bundle: cap_std::fs::Dir,
    _octet_dir: cap_std::fs::Dir,
    _module_file: cap_std::fs::File,
    _probe_file: cap_std::fs::File,
    _input_file: cap_std::fs::File,
    _report_file: cap_std::fs::File,
    bundle_path: std::path::PathBuf,
    octet_path: std::path::PathBuf,
    module_path: std::path::PathBuf,
    probe_path: std::path::PathBuf,
    input_path: std::path::PathBuf,
    report_path: std::path::PathBuf,
}

fn open_sources(sources: &Sources<'_>) -> Result<OpenedSources, String> {
    for path in [
        sources.bundle,
        sources.octet,
        sources.module,
        sources.probe,
        sources.input,
        sources.chaos_report,
    ] {
        io::relative(path)?;
    }
    let bundle = sources.root.open_dir(sources.bundle).map_err(|error| error.to_string())?;
    let octet_dir = sources.root.open_dir(sources.octet).map_err(|error| error.to_string())?;
    let module_file = sources.root.open(sources.module).map_err(|error| error.to_string())?;
    let probe_file = sources.root.open(sources.probe).map_err(|error| error.to_string())?;
    let input_file = sources.root.open(sources.input).map_err(|error| error.to_string())?;
    let report_file = sources.root.create(sources.chaos_report).map_err(|error| error.to_string())?;
    let bundle_path = io::directory_path(&bundle)?;
    let octet_path = io::directory_path(&octet_dir)?;
    let module_path = io::command_path(&module_file)?;
    let probe_path = io::command_path(&probe_file)?;
    let input_path = io::command_path(&input_file)?;
    let report_path = io::command_path(&report_file)?;
    debug_assert!(!bundle_path.as_os_str().is_empty());
    debug_assert!(!module_path.as_os_str().is_empty());
    Ok(OpenedSources {
        _bundle: bundle,
        _octet_dir: octet_dir,
        _module_file: module_file,
        _probe_file: probe_file,
        _input_file: input_file,
        _report_file: report_file,
        bundle_path,
        octet_path,
        module_path,
        probe_path,
        input_path,
        report_path,
    })
}

fn verify_bundle_and_octet(
    trust: &Trust,
    sources: &Sources<'_>,
    opened: &OpenedSources,
) -> Result<(serde_json::Value, serde_json::Value, String, String), String> {
    run(&trust.mantle, &[std::ffi::OsStr::new("verify"), opened.bundle_path.as_os_str()])?;
    let manifest = io::read_json(sources.root, &sources.bundle.join("manifest.json"))?;
    checks::equal(&manifest, molten_preserves_shell::FieldLabel("/schema"), crate::profile::MATERIALIZATION_SCHEMA)?;
    checks::equal(
        &manifest,
        molten_preserves_shell::FieldLabel("/profile_id"),
        crate::profile::MATERIALIZATION_PROFILE,
    )?;
    checks::equal(&manifest, molten_preserves_shell::FieldLabel("/bundle_identity_blake3"), &trust.bundle_identity)?;
    checks::equal(&manifest, molten_preserves_shell::FieldLabel("/cohort_identity_blake3"), &trust.cohort_identity)?;
    let module = io::read_bounded(sources.root, sources.module, 65_536)?;
    let digest = blake3::hash(&module).to_hex().to_string();
    let fixture_name = checks::require_bundle_member(&manifest, &digest)?;
    run(&trust.octet, &[
        std::ffi::OsStr::new("artifact"),
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--artifact-dir"),
        opened.octet_path.as_os_str(),
    ])?;
    let submitted = io::read_bounded(sources.root, &sources.octet.join("wasm-artifact.bin"), 65_536)?;
    if submitted != module {
        return Err("Octet artifact bytes differ".into());
    }
    let octet = io::read_json(sources.root, &sources.octet.join("evidence-rail-receipt.json"))?;
    checks::verify_octet(&octet, trust, &digest)?;
    debug_assert_eq!(submitted, module);
    debug_assert_eq!(digest.len(), 64);
    Ok((manifest, octet, digest, fixture_name))
}

// r[impl molten.spacewasm_core.materialization]
pub fn verify(trust: &Trust, sources: &Sources<'_>) -> Result<Verified, String> {
    validate_pins(trust)?;
    let opened = open_sources(sources)?;
    let (manifest, octet, digest, fixture_name) = verify_bundle_and_octet(trust, sources, &opened)?;
    let probe = io::read_bounded(sources.root, sources.probe, 67_108_864)?;
    if blake3::hash(&probe).to_hex().as_str() != trust.probe_blake3 {
        return Err("differential probe is not authority-pinned".into());
    }
    let input = io::read_bounded(sources.root, sources.input, 65_536)?;
    molten_preserves_shell::parse_canonical_bytes(&input).map_err(|error| error.to_string())?;
    let input_digest = blake3::hash(&input).to_hex().to_string();
    run(&trust.chaos, &[
        opened.probe_path.as_os_str(),
        opened.module_path.as_os_str(),
        opened.input_path.as_os_str(),
        opened.report_path.as_os_str(),
    ])?;
    let chaos = io::read_json(sources.root, sources.chaos_report)?;
    checks::verify_chaos(&chaos, trust, checks::ChaosDigests {
        module_digest: &digest,
        input_digest: &input_digest,
    })?;
    let reports = [manifest, octet, chaos]
        .iter()
        .map(|report| {
            serde_json::to_string(report).map(molten_preserves_shell::string).map_err(|error| error.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let value = molten_preserves_shell::record("molten-spacewasm-verified-external-evidence-v1", reports);
    let evidence_ref = molten_preserves_shell::canonical_hash(&value).map_err(|error| error.to_string())?;
    debug_assert_eq!(digest.len(), 64);
    debug_assert_eq!(input_digest.len(), 64);
    Ok(Verified {
        artifact_ref: format!("blake3:{digest}"),
        fixture_name,
        input_ref: format!("blake3:{input_digest}"),
        evidence_ref,
    })
}

fn validate_pins(trust: &Trust) -> Result<(), String> {
    for pin in [
        &trust.bundle_identity,
        &trust.octet_profile_identity,
        &trust.cohort_identity,
        &trust.probe_blake3,
    ] {
        let digest = pin.strip_prefix("blake3:").or_else(|| pin.strip_prefix("b3:")).unwrap_or(pin);
        // r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
        if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()) {
            return Err("missing authority-pinned external identity".into());
        }
    }
    Ok(())
}

fn hash_bounded_file(file: std::fs::File) -> std::io::Result<(u64, blake3::Hash)> {
    let mut hasher = blake3::Hasher::new();
    let mut reader = std::io::Read::take(file, 134_217_729);
    let mut bytes = [0_u8; 8192];
    let mut count = 0_u64;
    loop {
        let read_bytes = std::io::Read::read(&mut reader, &mut bytes)?;
        if read_bytes == 0 {
            break;
        }
        count = count.saturating_add(read_bytes as u64);
        hasher.update(&bytes[..read_bytes]);
    }
    Ok((count, hasher.finalize()))
}

fn run(tool: &Tool, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    if !tool.path.is_absolute() {
        return Err("verifier must reside in immutable store (/mantle/store or /nix/store)".into());
    }
    let resolved = std::fs::canonicalize(&tool.path).map_err(|error| error.to_string())?;
    let is_canonical_store = resolved.to_str().is_some_and(crate::store_path::is_canonical_store_subpath);
    if !is_canonical_store {
        return Err("verifier must reside in immutable store (/mantle/store or /nix/store)".into());
    }
    let file = std::fs::File::open(&resolved).map_err(|error| error.to_string())?;
    let (count, digest) = hash_bounded_file(file).map_err(|error| error.to_string())?;
    if count > 134_217_728 || digest.to_hex().as_str() != tool.blake3 {
        return Err("external verifier executable differs from bounded authority pin".into());
    }
    let mut command = std::process::Command::new(&resolved);
    command
        .args(args)
        .env_clear()
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    debug_assert!(is_canonical_store);
    debug_assert_eq!(digest.to_hex().as_str(), tool.blake3);
    crate::process::run(command)
}
