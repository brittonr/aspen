use molten_core::world_state_oracle::*;

use super::scripts::*;
use super::*;

const ORACLE_TIMEOUT_MS: u64 = 10_000;
const ORACLE_POLL_INTERVAL_MS: u64 = 10;
const ORACLE_TEARDOWN_TIMEOUT_MS: u64 = 1_000;
const ORACLE_STDIN_BYTES: usize = 65_536;
const ORACLE_STDOUT_BYTES: usize = 262_144;
const ORACLE_STDERR_BYTES: usize = 65_536;
const ACCEPTED_EXIT_CODE: i32 = 0;
const MAX_DATABASE_ID_BYTES: usize = 96;

#[derive(Debug)]
pub struct DoltLiteProcessOracle {
    executable: std::path::PathBuf,
    workspace: std::path::PathBuf,
    source: ExternalOriginDescriptor,
    adapter_ref: String,
}

impl DoltLiteProcessOracle {
    pub fn new(
        executable: std::path::PathBuf,
        workspace: std::path::PathBuf,
        source: ExternalOriginDescriptor,
        adapter_ref: String,
    ) -> OraclePortResult<Self> {
        if !executable.is_absolute() || !workspace.is_absolute() {
            return Err(OraclePortError::new(
                "oracle-path-not-absolute",
                "oracle executable and workspace must be absolute",
                false,
            ));
        }
        let issues = validate_source_descriptor(&source);
        if !issues.is_empty() {
            return Err(OraclePortError::new(
                "oracle-source-denied",
                format!("source descriptor denied: {issues:?}"),
                false,
            ));
        }
        if !is_blake3_ref(&adapter_ref) {
            return Err(OraclePortError::new("oracle-adapter-ref-invalid", "adapter reference is invalid", false));
        }
        Ok(Self {
            executable,
            workspace,
            source,
            adapter_ref,
        })
    }

    fn run_case(&self, request: &OracleCaseRequest) -> OraclePortResult<ParsedOracleOutput> {
        validate_request(request, self.source.bounds)?;
        let database = self.workspace.join(format!("{}.db", request.database_id));
        remove_if_present(&database)?;
        match request.case {
            ExternalCaseKind::HistoryIndependentState => self.run_sql(&database, &state_script(request, true)),
            ExternalCaseKind::BranchIsolation => self.run_sql(&database, &branch_script(request)),
            ExternalCaseKind::ReaderSafeGarbageCollection => self.run_sql(&database, &gc_script(request)),
            ExternalCaseKind::ExactFormatReopen => {
                self.run_sql(&database, &state_script(request, true))?;
                self.run_sql(&database, &read_script(ExternalOutcome::Applied))
            }
            ExternalCaseKind::DetachedRead => self.run_detached_case(&database, request),
            ExternalCaseKind::RemoteDisabled
            | ExternalCaseKind::RowIdRejected
            | ExternalCaseKind::CustomCollationRejected
            | ExternalCaseKind::MultiFileWriteUnsupported => self.run_expected_denial(&database, request),
            ExternalCaseKind::CompareAndAdvance
            | ExternalCaseKind::SerializationRoundTrip
            | ExternalCaseKind::StaleWriterDenied
            | ExternalCaseKind::CompetingWriterClassified
            | ExternalCaseKind::MissingSourcePin
            | ExternalCaseKind::TamperedStorage
            | ExternalCaseKind::WrongFormatRejected
            | ExternalCaseKind::MalformedSerialization
            | ExternalCaseKind::IdentityOverclaimRejected => Ok(ParsedOracleOutput {
                branch: request.branch.clone(),
                rows: Vec::new(),
                outcome: ExternalOutcome::Unsupported,
                backend_root: None,
                diagnostics: vec!["case-requires-reviewed-external-evidence".to_string()],
                commit_ref: None,
            }),
        }
    }

    fn run_detached_case(
        &self,
        database: &std::path::Path,
        request: &OracleCaseRequest,
    ) -> OraclePortResult<ParsedOracleOutput> {
        let first = self.run_sql(database, &detached_setup_script(request))?;
        let commit_ref = first.commit_ref.ok_or_else(|| {
            OraclePortError::new("oracle-detached-commit-missing", "setup did not emit a commit", true)
        })?;
        let qualified = std::path::PathBuf::from(format!("{}/{}", database.display(), commit_ref));
        let mut output = self.run_sql(&qualified, &read_script(ExternalOutcome::ReadOnly))?;
        output.branch = None;
        Ok(output)
    }

    fn run_expected_denial(
        &self,
        database: &std::path::Path,
        request: &OracleCaseRequest,
    ) -> OraclePortResult<ParsedOracleOutput> {
        let script = denial_script(request.case, request);
        let output = self.execute(database, &script)?;
        let stderr = String::from_utf8_lossy(&output.stderr.bytes).to_string();
        let expected = expected_denial_needle(request.case);
        if output.disposition == bounded_exec::Disposition::Succeeded || !stderr.contains(expected) {
            return Err(OraclePortError::new(
                "oracle-denial-mismatch",
                format!("expected denial containing {expected:?}, got {stderr:?}"),
                false,
            ));
        }
        Ok(ParsedOracleOutput {
            branch: request.branch.clone(),
            rows: Vec::new(),
            outcome: ExternalOutcome::Rejected,
            backend_root: None,
            diagnostics: vec![denial_code(request.case).to_string()],
            commit_ref: None,
        })
    }

    fn run_sql(&self, database: &std::path::Path, script: &str) -> OraclePortResult<ParsedOracleOutput> {
        let output = self.execute(database, script)?;
        if output.completion != bounded_exec::Completion::Exited
            || output.disposition != bounded_exec::Disposition::Succeeded
        {
            return Err(OraclePortError::new(
                "oracle-process-failed",
                String::from_utf8_lossy(&output.stderr.bytes).to_string(),
                output.completion != bounded_exec::Completion::Exited,
            ));
        }
        parse_output(&output.stdout.bytes)
    }

    fn execute(&self, database: &std::path::Path, script: &str) -> OraclePortResult<bounded_exec::ExecutionOutput> {
        let policy = bounded_exec::OutcomePolicy::new(vec![ACCEPTED_EXIT_CODE], true, true)
            .map_err(|error| OraclePortError::new("oracle-outcome-policy-invalid", format!("{error:?}"), false))?;
        bounded_exec::run(bounded_exec::RunRequest {
            command: bounded_exec::CommandSpec {
                program: self.executable.clone(),
                args: vec![
                    std::ffi::OsString::from("-batch"),
                    std::ffi::OsString::from("-noheader"),
                    std::ffi::OsString::from("-separator"),
                    std::ffi::OsString::from("\t"),
                    database.as_os_str().to_os_string(),
                ],
                current_dir: self.workspace.clone(),
                environment_mode: bounded_exec::EnvironmentMode::Clear,
                environment: Vec::new(),
                input: bounded_exec::Input::Bytes(script.as_bytes().to_vec()),
            },
            limits: bounded_exec::ExecutionLimits {
                timeout_ms: ORACLE_TIMEOUT_MS,
                stdin_max_bytes: ORACLE_STDIN_BYTES,
                stdout_max_bytes: ORACLE_STDOUT_BYTES,
                stderr_max_bytes: ORACLE_STDERR_BYTES,
                poll_interval_ms: ORACLE_POLL_INTERVAL_MS,
                teardown_timeout_ms: ORACLE_TEARDOWN_TIMEOUT_MS,
            },
            termination_scope: bounded_exec::TerminationScope::ProcessGroup,
            outcome_policy: policy,
        })
        .map_err(|error| OraclePortError::new("oracle-process-mechanism", format!("{error:?}"), false))
    }
}

impl SemanticStateOracle for DoltLiteProcessOracle {
    // r[impl molten.world_state_oracle.boundary]
    fn execute_case(&mut self, request: &OracleCaseRequest) -> OraclePortResult<ExternalSighting> {
        let parsed = self.run_case(request)?;
        build_external_observation(&self.source, ExternalSightingInput {
            adapter_ref: self.adapter_ref.clone(),
            case: request.case,
            branch: parsed.branch,
            rows: parsed.rows,
            outcome: parsed.outcome,
            backend_root: parsed.backend_root,
            diagnostics: parsed.diagnostics,
        })
        .map_err(|issues| OraclePortError::new("oracle-observation-denied", format!("{issues:?}"), false))
    }
}

struct ParsedOracleOutput {
    branch: Option<String>,
    rows: Vec<SemanticLedgerRow>,
    outcome: ExternalOutcome,
    backend_root: Option<String>,
    diagnostics: Vec<String>,
    commit_ref: Option<String>,
}

fn validate_request(request: &OracleCaseRequest, bounds: ExternalBounds) -> OraclePortResult<()> {
    if !is_safe_database_id(&request.database_id) {
        return Err(OraclePortError::new("oracle-database-id-invalid", "database id is invalid", false));
    }
    if request.rows.len() > bounds.max_rows || request.mutation_order.len() != request.rows.len() {
        return Err(OraclePortError::new("oracle-case-bound", "row or mutation-order bound is invalid", false));
    }
    let mut seen = vec![false; request.rows.len()];
    for index in &request.mutation_order {
        let Some(slot) = seen.get_mut(*index) else {
            return Err(OraclePortError::new("oracle-mutation-order", "mutation index is out of range", false));
        };
        if *slot {
            return Err(OraclePortError::new("oracle-mutation-order", "mutation index is duplicated", false));
        }
        *slot = true;
    }
    for row in &request.rows {
        if row.key.is_empty() || row.key.len() > bounds.max_key_bytes || row.value.len() > bounds.max_value_bytes {
            return Err(OraclePortError::new("oracle-row-bound", "semantic row is invalid", false));
        }
    }
    Ok(())
}

pub(super) fn is_safe_database_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_DATABASE_ID_BYTES
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn remove_if_present(path: &std::path::Path) -> OraclePortResult<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(OraclePortError::new("oracle-cleanup-failed", error.to_string(), false)),
    }
}

fn parse_output(bytes: &[u8]) -> OraclePortResult<ParsedOracleOutput> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| OraclePortError::new("oracle-output-utf8", error.to_string(), false))?;
    let mut branch = None;
    let mut rows = Vec::with_capacity(64);
    let mut outcome = ExternalOutcome::Applied;
    let mut backend_root = None;
    let mut commit_ref = None;
    for line in text.lines() {
        let mut fields = line.split('\t');
        match (fields.next(), fields.next(), fields.next(), fields.next()) {
            (Some("ROW"), Some(key), Some(value), None) => rows.push((key, value)),
            (Some("ROOT"), Some(root), None, None) => backend_root = Some(root),
            (Some("BRANCH"), Some(name), None, None) => branch = Some(name),
            (Some("COMMIT"), Some(commit), None, None) => commit_ref = Some(commit),
            (Some("OUTCOME"), Some(raw_outcome), None, None) => outcome = parse_outcome(raw_outcome)?,
            _ => {}
        }
    }
    let mut rows: Vec<SemanticLedgerRow> = rows
        .into_iter()
        .map(|(key, value)| SemanticLedgerRow {
            key: key.to_string(),
            value: value.to_string(),
        })
        .collect();
    rows.sort();
    Ok(ParsedOracleOutput {
        branch: branch.map(str::to_string),
        rows,
        outcome,
        backend_root: backend_root.map(str::to_string),
        diagnostics: Vec::new(),
        commit_ref: commit_ref.map(str::to_string),
    })
}

fn parse_outcome(value: &str) -> OraclePortResult<ExternalOutcome> {
    match value {
        "applied" => Ok(ExternalOutcome::Applied),
        "equal-state" => Ok(ExternalOutcome::EqualState),
        "read-only" => Ok(ExternalOutcome::ReadOnly),
        _ => Err(OraclePortError::new("oracle-outcome-unknown", value.to_string(), false)),
    }
}
