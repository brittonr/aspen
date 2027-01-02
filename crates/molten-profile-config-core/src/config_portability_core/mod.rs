type IoValue = preserves::IOValue;
type Result<T> = molten_node_host::error::Result<T>;
type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
type OrderedSet<T> = std::collections::BTreeSet<T>;

const CONFIG_PORTABILITY_SCHEMA: &str = "molten.project.config-portability-report.v1";
const DECISION_PASS: &str = "pass";
const DECISION_DENY: &str = "deny";
const MAX_CONFIG_FILES: usize = 128;
const MAX_SOURCE_PINS: usize = 64;
const MAX_DIAGNOSTICS: usize = 4096;
const FLOATING_NIGHTLY_DOUBLE_QUOTED: &str = "channel = \"nightly\"";
const FLOATING_NIGHTLY_SINGLE_QUOTED: &str = "channel = 'nightly'";
const USER_HOME_PATH_MARKER: &str = "/home/";
const REVIEWED_HOME_PLACEHOLDER: &str = "/home/<user>/";
const PLACEHOLDER_BLAKE3_ZERO_PREFIX: &str = "blake3:000000";
const PLACEHOLDER_REF_MARKER: &str = "placeholder-ref";
const TODO_MARKER: &str = "TODO";
const RELEASE_SCOPE_MARKER: &str = "release";
const EVIDENCE_ONLY_CAVEAT: &str = "config portability receipts are authoring evidence only and do not grant runtime authority, policy, provenance, resource, transport, source-gate, retention, release, deployment, or execution trust";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRecord {
    pub path: String,
    pub contents: String,
    pub release_scoped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePinRecord {
    pub dependency: String,
    pub cargo_revision: String,
    pub nix_revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub files: Vec<FileRecord>,
    pub source_pins: Vec<SourcePinRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub compared_source_pins: Vec<String>,
    pub report_ref: String,
    pub value: IoValue,
}

// r[impl molten.project.config_portability.relocatable_paths]
// r[impl molten.project.config_portability.toolchain_pin]
// r[impl molten.project.config_portability.git_source_pin_drift]
// r[impl molten.project.config_portability.config_lint]
// r[impl molten.project.config_portability.named_config_constants]
pub fn build_report(input: &Input) -> Result<Report> {
    crate::bounded::ensure_within::<MAX_CONFIG_FILES>(input.files.len(), "config files")?;
    crate::bounded::ensure_within::<MAX_SOURCE_PINS>(input.source_pins.len(), "source pins")?;
    let mut diagnostics = Vec::with_capacity(input.files.len().saturating_add(input.source_pins.len()));
    for file in &input.files {
        validate_file_record(file)?;
        diagnostics.extend(lint_file(file));
    }
    let (compared_source_pins, pin_diagnostics) = lint_source_pins(&input.source_pins)?;
    diagnostics.extend(pin_diagnostics);
    diagnostics.sort();
    diagnostics.dedup();
    crate::bounded::ensure_within::<MAX_DIAGNOSTICS>(diagnostics.len(), "config diagnostics")?;
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = value(input, decision, &diagnostics, &compared_source_pins)?;
    let report_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!report_ref.is_empty());
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    Ok(Report {
        decision: decision.to_string(),
        diagnostics,
        compared_source_pins,
        report_ref,
        value,
    })
}

fn validate_file_record(file: &FileRecord) -> Result<()> {
    validate_text(molten_preserves_shell::FieldLabel("config file path"), &file.path)?;
    validate_text(molten_preserves_shell::FieldLabel("config file contents"), &file.contents)
}

fn lint_file(file: &FileRecord) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(file.contents.lines().count());
    for (line_index, line) in file.contents.lines().enumerate() {
        let line_number = line_index.saturating_add(1);
        if has_user_home_path(line) {
            diagnostics.push(format!("user-home-path:{}:{line_number}", file.path));
        }
        if line.contains(FLOATING_NIGHTLY_DOUBLE_QUOTED) || line.contains(FLOATING_NIGHTLY_SINGLE_QUOTED) {
            diagnostics.push(format!("floating-release-toolchain:{}:{line_number}", file.path));
        }
        if file.release_scoped && has_placeholder_release_ref(line) {
            diagnostics.push(format!("placeholder-release-ref:{}:{line_number}", file.path));
        }
    }
    diagnostics
}

fn has_user_home_path(line: &str) -> bool {
    line.contains(USER_HOME_PATH_MARKER) && !line.contains(REVIEWED_HOME_PLACEHOLDER)
}

fn has_placeholder_release_ref(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    line.contains(PLACEHOLDER_BLAKE3_ZERO_PREFIX)
        || lower.contains(PLACEHOLDER_REF_MARKER)
        || (line.contains(RELEASE_SCOPE_MARKER) && line.contains(TODO_MARKER))
}

fn lint_source_pins(pins: &[SourcePinRecord]) -> Result<(Vec<String>, Vec<String>)> {
    let mut compared = OrderedSet::new();
    let mut seen = OrderedMap::new();
    let mut diagnostics = Vec::with_capacity(pins.len().saturating_mul(2));
    for pin in pins {
        validate_source_pin(pin)?;
        if pin.cargo_revision != pin.nix_revision {
            diagnostics.push(format!(
                "source-pin-drift:{}:cargo={}:nix={}",
                pin.dependency, pin.cargo_revision, pin.nix_revision
            ));
        }
        compared.insert(format!("{}@{}", pin.dependency, pin.cargo_revision));
        if let Some(previous) = seen.insert(pin.dependency.clone(), pin.cargo_revision.clone())
            && previous != pin.cargo_revision
        {
            diagnostics
                .push(format!("conflicting-cargo-source-pin:{}:{}:{}", pin.dependency, previous, pin.cargo_revision));
        }
    }
    debug_assert!(compared.len() <= pins.len());
    debug_assert!(seen.len() <= pins.len());
    Ok((compared.into_iter().collect(), diagnostics))
}

fn validate_source_pin(pin: &SourcePinRecord) -> Result<()> {
    validate_text(molten_preserves_shell::FieldLabel("source pin dependency"), &pin.dependency)?;
    validate_text(molten_preserves_shell::FieldLabel("source pin cargo revision"), &pin.cargo_revision)?;
    validate_text(molten_preserves_shell::FieldLabel("source pin nix revision"), &pin.nix_revision)
}

fn value(input: &Input, decision: &str, diagnostics: &[String], compared_source_pins: &[String]) -> Result<IoValue> {
    Ok(record("config-portability-report-v1", vec![
        string(CONFIG_PORTABILITY_SCHEMA),
        field_string(molten_preserves_shell::FieldLabel("decision"), decision),
        field_sequence("files", file_record_values(&input.files)?),
        field_sequence("source-pins", source_pin_values(&input.source_pins)?),
        field_sequence("compared-source-pins", string_values(compared_source_pins)?),
        field_sequence("diagnostics", string_values(diagnostics)?),
        field_sequence("caveats", string_values(&[EVIDENCE_ONLY_CAVEAT.to_string()])?),
    ]))
}

fn file_record_values(files: &[FileRecord]) -> Result<Vec<IoValue>> {
    files
        .iter()
        .map(|file| {
            Ok(record("file", vec![
                field_string(molten_preserves_shell::FieldLabel("path"), &file.path),
                field_string(
                    molten_preserves_shell::FieldLabel("contents-ref"),
                    &molten_preserves_shell::content_ref_from_bytes(file.contents.as_bytes()),
                ),
                record("release-scoped", vec![bool_value(file.release_scoped)]),
            ]))
        })
        .collect()
}

fn source_pin_values(pins: &[SourcePinRecord]) -> Result<Vec<IoValue>> {
    pins.iter()
        .map(|pin| {
            Ok(record("source-pin", vec![
                field_string(molten_preserves_shell::FieldLabel("dependency"), &pin.dependency),
                field_string(molten_preserves_shell::FieldLabel("cargo-revision"), &pin.cargo_revision),
                field_string(molten_preserves_shell::FieldLabel("nix-revision"), &pin.nix_revision),
            ]))
        })
        .collect()
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

fn field_string(label: molten_preserves_shell::FieldLabel<'static>, value: &str) -> IoValue {
    record(label.0, vec![string(value)])
}

fn field_sequence(label: &'static str, values: Vec<IoValue>) -> IoValue {
    record(label, vec![molten_preserves_shell::sequence(values)])
}

fn string(value: &str) -> IoValue {
    molten_preserves_shell::string(value)
}

fn string_values(values: &[String]) -> Result<Vec<IoValue>> {
    crate::bounded::string_values::<MAX_DIAGNOSTICS>(values, "config diagnostics")
}

fn bool_value(value: bool) -> IoValue {
    molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(value))
}

fn validate_text(label: molten_preserves_shell::FieldLabel<'_>, value: &str) -> Result<()> {
    crate::bounded::validate_text(label, value)
}

#[cfg(test)]
mod tests;
