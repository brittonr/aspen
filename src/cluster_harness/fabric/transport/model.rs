use super::*;

pub const DEFAULT_DISTINCT_PROCESS_TIMEOUT_MS: u64 = 30_000;
pub const MAX_DISTINCT_PROCESS_TIMEOUT_MS: u64 = 300_000;

pub(super) const CHILD_POLL_INTERVAL_MS: u64 = 10;
pub(super) const IROH_SECRET_KEY_BYTES_LOCAL: usize = IROH_SECRET_KEY_BYTES;
pub(super) const LISTENER_SECRET_BYTE: u8 = 17;
pub(super) const CLIENT_SECRET_BYTE: u8 = 29;
pub(super) const PROFILE_LIMIT: u64 = 8;
pub(super) const FRAME_LIMIT: u64 = 4_096;
pub(super) const DATAGRAM_LIMIT: u64 = 1_024;
pub(super) const QUEUE_LIMIT: u64 = 16_384;
pub(super) const INFLIGHT_LIMIT: u64 = 8_192;
pub(super) const DEADLINE_WINDOW: u64 = 64;
pub(super) const LENGTH_PREFIX_BYTES: u64 = 8;
pub(super) const GENERATION: u64 = 1;
pub(super) const VALID_FROM_TICK: u64 = 1;
pub(super) const VALID_UNTIL_TICK: u64 = 100;
pub(super) const OBSERVED_TICK: u64 = 10;
pub(super) const PROFILE_REF: &str = "blake3:7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a";
pub(super) const FRAMING_REF: &str = "blake3:7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b7b";
pub(super) const AUTHORITY_REF: &str = "blake3:7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c";
pub(super) const LISTENER_CAPABILITY_REF: &str =
    "blake3:7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d7d";
pub(super) const CLIENT_CAPABILITY_REF: &str =
    "blake3:7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e7e";
pub(super) const LISTENER_IDENTITY_REF: &str =
    "blake3:7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f";
pub(super) const PEER_CONTEXT_REF: &str = "blake3:8080808080808080808080808080808080808080808080808080808080808080";
pub(super) const LOCATOR_COHORT_REF: &str = "blake3:8181818181818181818181818181818181818181818181818181818181818181";
pub(super) const VALIDITY_REF: &str = "blake3:8282828282828282828282828282828282828282828282828282828282828282";
pub(super) const SESSION_REF: &str = "blake3:8383838383838383838383838383838383838383838383838383838383838383";
pub const DEFAULT_DISTINCT_PROCESS_REQUEST_REF: &str =
    "blake3:8484848484848484848484848484848484848484848484848484848484848484";
pub const DEFAULT_DISTINCT_PROCESS_PAYLOAD: &[u8] = b"distinct-process-bounded-frame";
pub(super) const INVOCATION_DOMAIN: &str = "molten.fabric.transport.distinct-process-invocation.v1";
pub(super) const COMMAND_PROFILE_DOMAIN: &str = "molten.fabric.transport.distinct-process-command.v1";
pub(super) const RUN_INDEX_DOMAIN: &str = "molten.fabric.transport.distinct-process-index.v1";
pub(super) const PARTICIPANT_SCHEMA: &str = "molten.fabric.transport.distinct-process-participant.v1";
pub(super) const START_SCHEMA: &str = "molten.fabric.transport.distinct-process-start.v1";
pub(super) const CLEANUP_SCHEMA: &str = "molten.fabric.transport.distinct-process-cleanup.v1";
pub(super) const RUN_SCHEMA: &str = "molten.fabric.transport.distinct-process-run.v1";
pub(super) const VERIFICATION_SCHEMA: &str = "molten.fabric.transport.distinct-process-verification.v1";
pub(super) const PASS_DECISION: &str = "pass";
pub(super) const DENY_DECISION: &str = "deny";
pub(super) const LISTENER_ROLE: &str = "listener";
pub(super) const CLIENT_ROLE: &str = "client";
pub(super) const NOT_APPLICABLE: &str = "not-applicable";
pub(super) const HANDOFF_FILE: &str = "endpoint-handoff.preserves";
pub(super) const LISTENER_START_FILE: &str = "listener-start.preserves";
pub(super) const CLIENT_START_FILE: &str = "client-start.preserves";
pub(super) const LISTENER_TERMINAL_FILE: &str = "listener-terminal.preserves";
pub(super) const CLIENT_TERMINAL_FILE: &str = "client-terminal.preserves";
pub(super) const CLEANUP_FILE: &str = "cleanup.preserves";
pub(super) const PARENT_RUN_FILE: &str = "parent-run.preserves";
pub(super) const VERIFICATION_FILE: &str = "verification.preserves";
pub(super) const FAILURE_FILE: &str = "failure.preserves";
pub(super) const INDEX_FILE: &str = "artifact-index.tsv";
pub(super) const LISTENER_LOG_FILE: &str = "logs/listener.log";
pub(super) const CLIENT_LOG_FILE: &str = "logs/client.log";
pub(super) const REQUEST_INPUT_FILE: &str = "request-ref.txt";
pub(super) const PAYLOAD_INPUT_FILE: &str = "payload.bin";
pub(super) const INDEX_HEADER: &str = "molten.fabric-transport-distinct-process-index.v1";
pub(super) const PARTICIPANT_FIELD_COUNT: usize = 24;
pub(super) const START_FIELD_COUNT: usize = 6;
pub(super) const CLEANUP_FIELD_COUNT: usize = 9;
pub(super) const MAX_RUN_FILES: usize = 16;
pub(super) const MAX_ARTIFACT_BYTES: u64 = 1_048_576;
pub(super) const EXPECTED_MEMBER_COUNT: usize = 13;

#[derive(Debug, Clone)]
pub struct DistinctProcessRunInput {
    pub run_directory: std::path::PathBuf,
    pub process_binary: std::path::PathBuf,
    pub child_timeout_ms: u64,
    pub force: bool,
    pub request_ref: String,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistinctProcessRun {
    pub decision: String,
    pub parent_ref: String,
    pub verification_ref: String,
    pub diagnostics: Vec<String>,
    pub run_directory: std::path::PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistinctProcessVerification {
    pub decision: String,
    pub parent_ref: String,
    pub verification_ref: String,
    pub diagnostics: Vec<String>,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParticipantArtifact {
    pub(super) role: EndpointParticipantRole,
    pub(super) invocation_ref: String,
    pub(super) descriptor_ref: String,
    pub(super) handoff_ref: String,
    pub(super) profile_id: String,
    pub(super) protocol_id: String,
    pub(super) alpn: String,
    pub(super) service_id: String,
    pub(super) generation: u64,
    pub(super) request_ref: String,
    pub(super) payload_ref: String,
    pub(super) acknowledgement_ref: String,
    pub(super) remote_transport_identity_ref: String,
    pub(super) payload_bytes: u64,
    pub(super) delivery: DeliveryOutcome,
    pub(super) retry: RetryDisposition,
    pub(super) automatic_retry_count: u64,
    pub(super) session_cleanup_ref: String,
    pub(super) endpoint_cleanup_ref: String,
    pub(super) drain_reason: String,
    pub(super) value: preserves::IOValue,
    pub(super) artifact_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StartArtifact {
    pub(super) role: EndpointParticipantRole,
    pub(super) invocation_ref: String,
    pub(super) command_profile_ref: String,
    pub(super) parent_observed: bool,
    pub(super) value: preserves::IOValue,
    pub(super) artifact_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CleanupArtifact {
    pub(super) listener_terminal_ref: String,
    pub(super) client_terminal_ref: String,
    pub(super) listener_cleanup_ref: String,
    pub(super) client_cleanup_ref: String,
    pub(super) listener_exited: bool,
    pub(super) client_exited: bool,
    pub(super) no_orphans: bool,
    pub(super) value: preserves::IOValue,
    pub(super) artifact_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IndexedArtifact {
    pub(super) relative_path: String,
    pub(super) artifact_kind: String,
    pub(super) expected_ref: String,
    pub(super) format: String,
}

pub(super) struct ReapingChild {
    pub(super) child: std::process::Child,
    pub(super) finished: bool,
}

impl ReapingChild {
    pub(super) fn spawn(
        binary: &std::path::Path,
        role_command: &str,
        run_directory: &std::path::Path,
        log_path: &std::path::Path,
    ) -> crate::failures::Result<Self> {
        if let Some(parent) = log_path.parent() {
            std::fs::create_dir_all(parent).map_err(crate::failures::Failure::from)?;
        }
        let stdout = std::fs::File::create(log_path).map_err(crate::failures::Failure::from)?;
        let stderr = stdout.try_clone().map_err(crate::failures::Failure::from)?;
        let child = std::process::Command::new(binary)
            .args(["cluster", role_command, "--run-dir"])
            .arg(run_directory)
            .stdout(std::process::Stdio::from(stdout))
            .stderr(std::process::Stdio::from(stderr))
            .spawn()
            .map_err(crate::failures::Failure::from)?;
        Ok(Self { child, finished: false })
    }

    pub(super) fn id(&self) -> u32 {
        self.child.id()
    }

    pub(super) fn try_wait(&mut self) -> crate::failures::Result<Option<std::process::ExitStatus>> {
        self.child.try_wait().map_err(crate::failures::Failure::from)
    }

    pub(super) fn wait_bounded(
        &mut self,
        timeout: std::time::Duration,
        label: &str,
    ) -> crate::failures::Result<std::process::ExitStatus> {
        let mut deadline = crate::fabric_time::SupervisionDeadline::after(timeout)?;
        loop {
            if let Some(status) = self.try_wait()? {
                self.finished = true;
                return Ok(status);
            }
            if deadline.is_expired()? {
                let _kill = self.child.kill();
                let _wait = self.child.wait();
                self.finished = true;
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "distinct-process {label} child timed out"
                )));
            }
            std::thread::sleep(std::time::Duration::from_millis(CHILD_POLL_INTERVAL_MS));
        }
    }
}

impl Drop for ReapingChild {
    fn drop(&mut self) {
        if !self.finished {
            let _kill = self.child.kill();
            let _wait = self.child.wait();
            self.finished = true;
        }
    }
}

// r[impl molten.fabric_transport.distinct_process_evidence]
// r[impl molten.fabric_transport.cross_process_validation]
pub fn execute_distinct_process_run(input: &DistinctProcessRunInput) -> crate::failures::Result<DistinctProcessRun> {
    validate_run_input(input)?;
    prepare_run_directory(&input.run_directory, input.force)?;
    match run_prepared_distinct_process(input) {
        Ok(run) => Ok(run),
        Err(error) => {
            let failure = failure_value(&text_ref(
                HashDomain("molten.fabric.transport.distinct-process-error.v1"),
                &error.to_string(),
            ));
            let _failure_write = write_preserves(&input.run_directory.join(FAILURE_FILE), &failure);
            Err(error)
        }
    }
}
