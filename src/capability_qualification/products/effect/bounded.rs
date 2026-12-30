//! The production live bounded execution adapter running one admitted child
//! process whose descendant retains stdout past the direct-child teardown bound.

use crate::fabric_execution::ExecutionFabricPort;

/// One admitted live execution request whose child starts an effect and leaves
/// a descendant holding stdout open past teardown, so the run has no definitive
/// completion.
pub(super) struct LiveEffect {
    adapter: crate::fabric_execution::Adapter<RetainedPublisher>,
    request: crate::fabric_execution::Request,
    /// The child's working directory; the admitted script creates
    /// `CHILD_STARTED_MARKER` there as its first (externally visible) effect.
    workspace: tempfile::TempDir,
    /// The caller-supplied shell whose measurement the request admits: a real
    /// distinct OS process, never a shell builtin inside this process.
    shell: std::path::PathBuf,
}

impl LiveEffect {
    pub(super) fn new(shell: &std::path::Path) -> crate::failures::Result<Self> {
        let descriptor = descriptor();
        let profile = crate::fabric_execution::admit_profile(&descriptor)?;
        // The live adapter measures the resolved executable before it spawns
        // anything, so the admitted identity is the measurement of the supplied
        // shell. That identity is host-specific and therefore never enters the
        // deterministic observation (only the adapter's typed outcomes do).
        let executable = std::fs::read(shell).map_err(crate::failures::Failure::from)?;
        let request = execution_request(crate::codec::content_ref_from_bytes(&executable));
        let authority = authority(&request);
        let request =
            crate::fabric_execution::admit_request(&profile, &request, &authority, resources(), super::GENERATION)?;
        let adapter = crate::fabric_execution::Adapter::new(profile, RetainedPublisher::default())
            .map_err(|_| super::super::super::invalid("live execution adapter requires the live profile"))?;
        Ok(Self {
            adapter,
            request,
            workspace: super::super::scratch("effect-workspace")?,
            shell: shell.to_path_buf(),
        })
    }

    /// Whether a child process actually ran the admitted script.
    pub(super) fn child_started(&self) -> bool {
        self.workspace.path().join(super::CHILD_STARTED_MARKER).is_file()
    }

    /// Consume the start marker so a later attempt must start its own child.
    pub(super) fn take_child_started(&self) -> crate::failures::Result<bool> {
        let marker = self.workspace.path().join(super::CHILD_STARTED_MARKER);
        if !marker.is_file() {
            return Ok(false);
        }
        std::fs::remove_file(marker).map_err(crate::failures::Failure::from)?;
        Ok(true)
    }

    pub(super) fn profile_value(&self) -> preserves::IOValue {
        self.adapter.profile().value.clone()
    }

    /// Output streams the adapter published through its retained publisher.
    pub(super) fn published(&self) -> u64 {
        self.adapter.publisher().published
    }

    /// The resolved context naming the caller-supplied shell.
    pub(super) fn shell_resolution(&self) -> crate::fabric_execution::ResolvedContext {
        self.resolved(&self.shell)
    }

    pub(super) fn resolved(&self, program: &std::path::Path) -> crate::fabric_execution::ResolvedContext {
        let plan = &self.request.plan.resolution;
        crate::fabric_execution::ResolvedContext {
            executable_path: program.to_path_buf(),
            executable_artifact_ref: plan.executable_artifact_ref.clone(),
            executable_identity_ref: plan.executable_identity_ref.clone(),
            workspace_path: self.workspace.path().to_path_buf(),
            workspace_ref: plan.workspace_ref.clone(),
            stdin_ref: plan.stdin_ref.clone(),
            stdin_bytes: None,
        }
    }

    /// Run the admitted request; a completed run is not the expected outcome here.
    pub(super) fn execute(
        &mut self,
        resolved: &crate::fabric_execution::ResolvedContext,
    ) -> crate::failures::Result<Box<crate::fabric_execution::PortFailure>> {
        let release_marker = self.workspace.path().join(super::CHILD_RELEASE_MARKER);
        if release_marker.is_file() {
            std::fs::remove_file(&release_marker).map_err(crate::failures::Failure::from)?;
        }
        let outcome = self.adapter.execute(&self.request, resolved, None);
        self.release_descendant()?;
        match outcome {
            Ok(_) => Err(super::super::super::invalid(
                "live effect completed definitively; uncertainty boundary not reached",
            )),
            Err(failure) => Ok(failure),
        }
    }

    fn release_descendant(&self) -> crate::failures::Result<()> {
        if self.child_started() {
            std::fs::write(self.workspace.path().join(super::CHILD_RELEASE_MARKER), b"")
                .map_err(crate::failures::Failure::from)?;
        }
        Ok(())
    }

    pub(super) fn reconcile(&self) -> crate::fabric_execution::ReconciliationStatus {
        self.adapter.reconcile(&self.request.plan.request.operation_ref, super::GENERATION)
    }
}

impl Drop for LiveEffect {
    fn drop(&mut self) {
        if self.child_started() {
            let _ = std::fs::write(self.workspace.path().join(super::CHILD_RELEASE_MARKER), b"");
        }
    }
}

/// Retains published streams in memory; the scenarios assert nothing is
/// published for an uncertain or pre-start-failed effect.
#[derive(Debug, Default)]
struct RetainedPublisher {
    published: u64,
}

impl crate::fabric_execution::ExecutionOutputPublisher for RetainedPublisher {
    fn publish(
        &mut self,
        operation_ref: &str,
        stream: &crate::fabric_execution::RetainedStream,
    ) -> Result<crate::fabric_execution::PublishedStream, crate::fabric_execution::OutputPublicationError> {
        self.published = self.published.saturating_add(1);
        let content_ref = crate::codec::content_ref_from_bytes(&stream.retained_bytes);
        let material = format!("{operation_ref}\0{}\0{content_ref}", stream.role);
        Ok(crate::fabric_execution::PublishedStream {
            content_ref,
            publication_receipt_ref: crate::codec::content_ref_from_bytes(material.as_bytes()),
        })
    }
}

/// Canonical projection of the adapter's typed port failure (kind, code and
/// operation binding). Adapter detail text is excluded.
pub(super) fn failure_value(failure: &crate::fabric_execution::PortFailure) -> preserves::IOValue {
    crate::codec::record("execution-port-failure-v1", vec![
        crate::codec::string(format!("{:?}", failure.kind)),
        crate::codec::string(failure.diagnostic_code),
        crate::codec::string(&failure.operation_ref),
        crate::codec::bool_value(failure.process_observation.is_some()),
        crate::codec::bool_value(failure.receipt.is_some()),
    ])
}

fn descriptor() -> crate::fabric_execution::ExecutionProfileDescriptor {
    crate::fabric_execution::ExecutionProfileDescriptor {
        schema: crate::fabric_execution::EXECUTION_PROFILE_SCHEMA.to_string(),
        profile_id: "bounded-process-live-v1".to_string(),
        profile_ref: super::reference("qualification effect execution profile declaration"),
        kind: crate::fabric_execution::ExecutionProfileKind::LiveBoundedProcess,
        platform: crate::fabric_execution::ExecutionPlatform::UnixProcessGroup,
        supported_termination_scopes: vec![crate::fabric_execution::ExecutionTerminationScope::DirectChild],
        max_timeout_ms: super::TIMEOUT_MS,
        max_stdin_bytes: super::STREAM_BYTES,
        max_stdout_bytes: super::STREAM_BYTES,
        max_stderr_bytes: super::STREAM_BYTES,
        max_poll_interval_ms: super::POLL_INTERVAL_MS,
        max_teardown_timeout_ms: super::TEARDOWN_TIMEOUT_MS,
        max_arguments: 8,
        max_argument_bytes: 256,
        max_environment_entries: 8,
        max_environment_name_bytes: 64,
        max_environment_value_bytes: 256,
        max_concurrency_units: super::UNITS,
        max_queue_units: super::UNITS,
        component_repository: crate::fabric_execution::BOUNDED_EXEC_REPOSITORY.to_string(),
        component_revision: crate::fabric_execution::BOUNDED_EXEC_REVISION.to_string(),
        component_license: crate::fabric_execution::BOUNDED_EXEC_LICENSE.to_string(),
        component_package: crate::fabric_execution::BOUNDED_EXEC_PACKAGE.to_string(),
        conformance_refs: vec![super::reference("qualification effect bounded-exec conformance")],
        fabric_non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        non_claims: crate::fabric_execution::REQUIRED_EXECUTION_NON_CLAIMS.to_vec(),
    }
}

fn execution_request(executable_identity_ref: String) -> crate::fabric_execution::ExecutionRequest {
    crate::fabric_execution::ExecutionRequest {
        schema: crate::fabric_execution::EXECUTION_REQUEST_SCHEMA.to_string(),
        operation_ref: super::reference("qualification effect operation"),
        idempotency_ref: super::reference("qualification effect idempotency"),
        extension_id: super::EXTENSION_ID.to_string(),
        service_id: super::SERVICE_ID.to_string(),
        callback_ref: super::reference("qualification effect callback"),
        effect_ref: super::reference("qualification effect intent"),
        generation: super::GENERATION,
        profile_ref: super::reference("qualification effect execution profile declaration"),
        executable_artifact_ref: super::reference("qualification effect executable artifact"),
        executable_identity_ref,
        arguments: vec!["-c".to_string(), super::EFFECT_SCRIPT.to_string()],
        environment: vec![crate::fabric_execution::EnvironmentEntry {
            name: "ASPEN_QUALIFICATION".to_string(),
            value: "effect".to_string(),
            value_class: crate::fabric_execution::EnvironmentValueClass::Public,
        }],
        environment_mode: crate::fabric_execution::ExecutionEnvironmentMode::Clear,
        invocation_mode: crate::fabric_execution::ExecutionInvocationMode::Direct,
        executable_resolution: crate::fabric_execution::ExecutableResolutionMode::ExactArtifact,
        workspace_ref: super::reference("qualification effect workspace"),
        workspace_mode: crate::fabric_execution::WorkspaceMode::CapabilityRoot,
        stdin_ref: None,
        limits: crate::fabric_execution::ExecutionRequestLimits {
            timeout_ms: super::TIMEOUT_MS,
            stdin_max_bytes: super::STREAM_BYTES,
            stdout_max_bytes: super::STREAM_BYTES,
            stderr_max_bytes: super::STREAM_BYTES,
            poll_interval_ms: super::POLL_INTERVAL_MS,
            teardown_timeout_ms: super::TEARDOWN_TIMEOUT_MS,
            concurrency_units: super::UNITS,
            queue_units: super::UNITS,
        },
        termination_scope: crate::fabric_execution::ExecutionTerminationScope::DirectChild,
        accepted_exit_codes: vec![0],
        reject_stdout_truncation: true,
        reject_stderr_truncation: true,
        authority_ref: super::reference("qualification effect authority"),
        resource_grant_ref: super::reference("qualification effect resource grant"),
    }
}

fn authority(request: &crate::fabric_execution::ExecutionRequest) -> crate::fabric_execution::ExecutionAuthorityFacts {
    crate::fabric_execution::ExecutionAuthorityFacts {
        authority_ref: request.authority_ref.clone(),
        executable_authority_ref: super::reference("qualification effect executable authority"),
        provenance_ref: super::reference("qualification effect provenance"),
        effect_admission_ref: super::reference("qualification effect admission"),
        workspace_authority_ref: super::reference("qualification effect workspace authority"),
        process_authority_ref: super::reference("qualification effect process authority"),
        resource_grant_ref: request.resource_grant_ref.clone(),
        policy_ref: super::reference("qualification effect policy"),
        executable_artifact_ref: request.executable_artifact_ref.clone(),
        executable_identity_ref: request.executable_identity_ref.clone(),
        workspace_ref: request.workspace_ref.clone(),
        operation_ref: request.operation_ref.clone(),
        extension_id: request.extension_id.clone(),
        service_id: request.service_id.clone(),
        generation: request.generation,
        profile_ref: request.profile_ref.clone(),
    }
}

const fn resources() -> crate::fabric_execution::ExecutionResourceGrant {
    crate::fabric_execution::ExecutionResourceGrant {
        memory_bytes: super::STREAM_BYTES * 4,
        storage_bytes: super::STREAM_BYTES * 4,
        diagnostic_bytes: super::STREAM_BYTES * 4,
        logical_deadline_ticks: super::DEADLINE_TICKS,
        concurrency_units: super::UNITS,
        queue_units: super::UNITS,
    }
}
