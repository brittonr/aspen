//! Effect shell for the immutable semantic-history-contract executable.

#[path = "checker/canonical.rs"]
mod canonical;

#[cfg(target_os = "linux")]
#[path = "checker/image.rs"]
mod image;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Admitted {
    pub executable: std::path::PathBuf,
    pub executable_blake3: String,
    pub checker_ref: String,
    pub timeout_ms: u64,
    pub max_bytes: usize,
}

impl Admitted {
    /// The checker writes the whole compact history and reads its report back, each at most
    /// `max_bytes`; a profile admits histories up to `MAX_EVIDENCE_BYTES`, so the cap is that one.
    // r[impl molten.testing.live_reliability_import_bounds]
    pub fn is_admissible(&self) -> bool {
        self.executable.is_absolute()
            && reference(&self.checker_ref)
            && reference(&self.executable_blake3)
            && (1..=120_000).contains(&self.timeout_ms)
            && (1..=molten_reliability_model_core::profile::MAX_EVIDENCE_BYTES).contains(&(self.max_bytes as u64))
    }
}

pub struct Files<'a> {
    pub root: &'a cap_std::fs::Dir,
    pub history: &'a serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct CheckedReport {
    pub(crate) history_ref: String,
    pub(crate) report_ref: String,
    pub(crate) checker_ref: String,
    pub(crate) executable_blake3: String,
    pub(crate) report: serde_json::Value,
}

impl CheckedReport {
    pub fn report(&self) -> &serde_json::Value {
        &self.report
    }
    pub fn history_ref(&self) -> &str {
        &self.history_ref
    }
    pub fn report_ref(&self) -> &str {
        &self.report_ref
    }
    pub fn checker_ref(&self) -> &str {
        &self.checker_ref
    }
}

// r[impl molten.consensus.live_linearizability]
pub fn run_pair(
    primary: &Admitted,
    reference: Option<&Admitted>,
    files: &Files<'_>,
) -> Result<(CheckedReport, Option<CheckedReport>), String> {
    use cap_fs_ext::DirExt as _;
    let Some(reference) = reference else {
        return Ok((run(primary, files)?, None));
    };
    if !cfg!(target_os = "linux") {
        return Err("checker-requires-linux-capability-paths".into());
    }
    if primary.checker_ref == reference.checker_ref || primary.executable_blake3 == reference.executable_blake3 {
        return Err("reference-checker-not-independent".into());
    }
    files
        .root
        .create_dir("reference-checker")
        .map_err(|error| format!("reference-checker-directory:{error}"))?;
    let dir = files
        .root
        .open_dir_nofollow("reference-checker")
        .map_err(|e| format!("reference-checker-directory:{e}"))?;
    let primary = run(primary, files)?;
    let reference = run(reference, &Files {
        root: &dir,
        history: files.history,
    })?;
    debug_assert_ne!(primary.checker_ref, reference.checker_ref);
    debug_assert_ne!(primary.executable_blake3, reference.executable_blake3);
    Ok((primary, Some(reference)))
}

// r[impl molten.consensus.live_linearizability]
#[cfg(target_os = "linux")]
pub fn run(checker: &Admitted, files: &Files<'_>) -> Result<CheckedReport, String> {
    use std::os::fd::AsRawFd;
    if !checker.is_admissible() {
        return Err("checker-admission".into());
    }
    let executable = image::pin(checker)?;
    let bytes = serde_json::to_vec(files.history).map_err(|e| e.to_string())?;
    if bytes.len() > checker.max_bytes {
        return Err("history-bound".into());
    }
    files.root.write("history.json", bytes).map_err(|e| e.to_string())?;
    if let Err(e) = files.root.remove_file("report.json")
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e.to_string());
    }
    let process = std::process::id();
    let binary = format!("/proc/{process}/fd/{}", executable.as_raw_fd());
    let directory = format!("/proc/{process}/fd/{}", files.root.as_raw_fd());
    for action in ["check", "validate"] {
        execute(
            CommandTarget {
                binary: &binary,
                action,
                directory: &directory,
            },
            checker.timeout_ms,
        )?;
    }
    let file = files.root.open("report.json").map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    let limit_bytes = (checker.max_bytes as u64).saturating_add(1);
    std::io::Read::read_to_end(&mut std::io::Read::take(file, limit_bytes), &mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() > checker.max_bytes {
        return Err("report-bound".into());
    }
    let report = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    debug_assert!(bytes.len() <= checker.max_bytes);
    debug_assert!(checker.is_admissible());
    Ok(CheckedReport {
        history_ref: crate::live_reliability::evidence::document_ref(files.history)?,
        report_ref: crate::live_reliability::evidence::document_ref(&report)?,
        checker_ref: checker.checker_ref.clone(),
        executable_blake3: checker.executable_blake3.clone(),
        report,
    })
}

#[cfg(not(target_os = "linux"))]
pub fn run(_: &Admitted, _: &Files<'_>) -> Result<CheckedReport, String> {
    Err("checker-requires-linux-capability-paths".into())
}

#[cfg(target_os = "linux")]
struct CommandTarget<'a> {
    binary: &'a str,
    action: &'a str,
    directory: &'a str,
}

#[cfg(target_os = "linux")]
fn execute(target: CommandTarget<'_>, timeout_ms: u64) -> Result<(), String> {
    let mut child = std::process::Command::new(target.binary)
        .args([
            target.action,
            &format!("{}/history.json", target.directory),
            &format!("{}/report.json", target.directory),
        ])
        .env_clear()
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut deadline =
        match crate::fabric_time::SupervisionDeadline::after(std::time::Duration::from_millis(timeout_ms)) {
            Ok(deadline) => deadline,
            Err(e) => return Err(terminate(&mut child, e)),
        };
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                debug_assert!(timeout_ms > 0);
                debug_assert!(!target.action.is_empty());
                return Ok(());
            }
            Ok(Some(_)) => return Err(format!("checker-{}-failed", target.action)),
            Err(e) => return Err(terminate(&mut child, e)),
            Ok(None) => {}
        }
        if deadline.is_expired().map_err(|e| terminate(&mut child, e))? {
            return Err(terminate(&mut child, "checker-time-bound"));
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Stops and reaps the checker; a failed stop is reported with the original diagnostic, never
/// hidden.
#[cfg(target_os = "linux")]
fn terminate(child: &mut std::process::Child, diagnostic: impl std::fmt::Display) -> String {
    match child.kill().and_then(|()| child.wait()) {
        Ok(_) => diagnostic.to_string(),
        Err(e) => format!("{diagnostic};checker-termination-uncertain:{e}"),
    }
}

pub fn reference(value: &str) -> bool {
    molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_with_policy(
        value,
        molten_preserves_core::kamacite_v2::DigestPrefixPolicy::RequiredBlake3,
    )
    .is_ok()
}

/// JSON values a canonical projection takes outside admitted live evidence.
pub const CANONICAL_VALUE_BUDGET: u64 = 100_000;

/// Molten references are BLAKE3 over canonical packed Preserves, not JSON bytes.
pub fn canonical_ref(value: &serde_json::Value) -> Result<String, String> {
    crate::codec::canonical_hash(&canonical_value(value)?).map_err(|e| e.to_string())
}

pub fn canonical_value(value: &serde_json::Value) -> Result<preserves::IOValue, String> {
    canonical_value_within(value, CANONICAL_VALUE_BUDGET)
}

/// [`canonical_value`] of a document of at most `budget` JSON values.
pub fn canonical_value_within(value: &serde_json::Value, budget: u64) -> Result<preserves::IOValue, String> {
    let mut remaining = budget;
    canonical::project(value, 0, &mut remaining)
}

/// Producer-owned identity protocol, distinct from Molten canonical receipt references.
pub fn semantic_history_id(history: &crate::live_reliability::history::Document) -> Result<String, String> {
    let bytes = serde_json::to_vec(history).map_err(|e| e.to_string())?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"chaoscontrol.semantic-history.v2");
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(&bytes);
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

#[cfg(all(test, target_os = "linux"))]
#[path = "checker/tests.rs"]
mod tests;
