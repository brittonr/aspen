//! Effect shell for the immutable semantic-history-contract executable.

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
    // Reserve the second work directory before either execution can overwrite a report.
    let leaf = "reference-checker";
    files.root.create_dir(leaf).map_err(|error| format!("reference-checker-directory:{error}"))?;
    let directory =
        files.root.open_dir_nofollow(leaf).map_err(|error| format!("reference-checker-directory:{error}"))?;
    let primary = run(primary, files)?;
    let reference = run(reference, &Files {
        root: &directory,
        history: files.history,
    })?;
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
    // Caller supplies a dedicated admitted directory; no ambient path reconstruction.
    files.root.write("history.json", bytes).map_err(|e| e.to_string())?;
    match files.root.remove_file("report.json") {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    let process = std::process::id();
    let binary = format!("/proc/{process}/fd/{}", executable.as_raw_fd());
    let directory = format!("/proc/{process}/fd/{}", files.root.as_raw_fd());
    for action in ["check", "validate"] {
        execute(&binary, action, &directory, checker.timeout_ms)?;
    }
    let file = files.root.open("report.json").map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(file, (checker.max_bytes as u64).saturating_add(1)),
        &mut bytes,
    )
    .map_err(|e| e.to_string())?;
    if bytes.len() > checker.max_bytes {
        return Err("report-bound".into());
    }
    let report = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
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
fn execute(binary: &str, action: &str, directory: &str, timeout_ms: u64) -> Result<(), String> {
    let mut child = std::process::Command::new(binary)
        .arg(action)
        .arg(format!("{directory}/history.json"))
        .arg(format!("{directory}/report.json"))
        .env_clear()
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let timeout = std::time::Duration::from_millis(timeout_ms);
    let mut deadline = match crate::fabric_time::SupervisionDeadline::after(timeout) {
        Ok(deadline) => deadline,
        Err(e) => return Err(terminate(&mut child, e.to_string())),
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err(format!("checker-{action}-failed")),
            Err(e) => return Err(terminate(&mut child, e.to_string())),
            Ok(None) => {}
        }
        match deadline.is_expired() {
            Ok(false) => {}
            Ok(true) => return Err(terminate(&mut child, "checker-time-bound".into())),
            Err(e) => return Err(terminate(&mut child, e.to_string())),
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Stops and reaps the checker; a failed stop is reported with the original diagnostic, never
/// hidden.
#[cfg(target_os = "linux")]
fn terminate(child: &mut std::process::Child, diagnostic: String) -> String {
    match child.kill().and_then(|()| child.wait()) {
        Ok(_) => diagnostic,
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
    project(value, 0, &mut remaining)
}

fn project(value: &serde_json::Value, depth: usize, remaining: &mut u64) -> Result<preserves::IOValue, String> {
    if depth > 32 || *remaining == 0 {
        return Err("canonical-value-bound".into());
    }
    *remaining = (*remaining).saturating_sub(1);
    let fields = match value {
        serde_json::Value::Null => return Ok(crate::codec::record("null", vec![])),
        serde_json::Value::Bool(v) => return Ok(crate::codec::bool_value(*v)),
        serde_json::Value::Number(v) => {
            return Ok(crate::codec::record("integer", vec![crate::codec::string(v.to_string())]));
        }
        serde_json::Value::String(v) if v.len() <= 1_048_576 => return Ok(crate::codec::string(v)),
        serde_json::Value::String(_) => return Err("canonical-string-bound".into()),
        serde_json::Value::Array(values) => {
            let values = values
                .iter()
                .map(|v| project(v, depth.saturating_add(1), remaining))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(crate::codec::sequence(values));
        }
        serde_json::Value::Object(values) => {
            let ordered: std::collections::BTreeMap<_, _> = values.iter().collect();
            ordered
                .into_iter()
                .map(|(k, v)| {
                    Ok(crate::codec::record("entry", vec![
                        crate::codec::string(k),
                        project(v, depth.saturating_add(1), remaining)?,
                    ]))
                })
                .collect::<Result<Vec<_>, String>>()?
        }
    };
    Ok(crate::codec::record("map", fields))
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
mod tests {
    // r[verify molten.consensus.live_linearizability]
    #[test]
    fn executes_only_the_pinned_image_for_both_actions() {
        use std::os::unix::fs::PermissionsExt;

        // A shell fixture exercises execution and substitution, not register semantics.
        let script = "#!/bin/sh\nset -eu\ncase \"$1\" in\ncheck) printf '%s\\n' '{\"verdict\":\"valid\"}' > \"$3\"; [ -f \"${3%/*}/rewrite\" ] && printf '#!/bin/sh\\nexit 0\\n' > \"${3%/*}/checker\" ;;\nvalidate) [ ! -f \"${3%/*}/rewrite\" ] ;;\n*) exit 2 ;;\nesac\n";
        let workspace = crate::test_support::process_workspace("live-checker-image").expect("owned workspace");
        let root: &std::path::Path = workspace.as_ref();
        let directory =
            cap_std::fs::Dir::open_ambient_dir(root, cap_std::ambient_authority()).expect("open work directory");
        let executable = root.join("checker");
        std::fs::write(&executable, script).expect("write checker");
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).expect("make checker executable");
        let config = super::Admitted {
            executable,
            executable_blake3: format!("blake3:{}", blake3::hash(script.as_bytes()).to_hex()),
            checker_ref: format!("blake3:{}", blake3::hash(b"reference-fixture").to_hex()),
            timeout_ms: 5_000,
            max_bytes: 1024,
        };
        let history = serde_json::json!({"input":"synthetic"});
        let files = super::Files {
            root: &directory,
            history: &history,
        };
        let checked = super::run(&config, &files).expect("execute check then validate with the original image");
        assert_eq!(checked.report(), &serde_json::json!({"verdict":"valid"}));

        directory.write("rewrite", b"").expect("enable substitution during check");
        assert_eq!(super::run(&config, &files).unwrap_err(), "checker-validate-failed");
        assert_eq!(directory.read("checker").expect("rewritten inode").as_slice(), b"#!/bin/sh\nexit 0\n");

        directory.remove_file("history.json").expect("clear work history");
        assert_eq!(super::run(&config, &files).unwrap_err(), "checker-identity");
        assert!(!directory.exists("history.json"));
    }
}
