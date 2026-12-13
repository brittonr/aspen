use crate::fabric_execution::ExecutionFabricPort;
use crate::fabric_execution::ExecutionOutputPublisher;

const HASH_A: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const HASH_B: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const HASH_C: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const HASH_D: &str = "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const HASH_E: &str = "blake3:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const HASH_F: &str = "blake3:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const GENERATION: u64 = 1;
const TIMEOUT_MS: u64 = 1_000;
const POLL_INTERVAL_MS: u64 = 5;
const TEARDOWN_TIMEOUT_MS: u64 = 500;
const STREAM_BYTES: u64 = 4_096;
const MEMORY_BYTES: u64 = STREAM_BYTES * 2;
const STORAGE_BYTES: u64 = 16_384;
const ARGUMENT_COUNT: usize = 8;
const ARGUMENT_BYTES: usize = 256;
const ENVIRONMENT_COUNT: usize = 8;
const ENVIRONMENT_NAME_BYTES: usize = 64;
const ENVIRONMENT_VALUE_BYTES: usize = 256;
const CONCURRENCY_UNITS: u64 = 1;
const QUEUE_UNITS: u64 = 1;
const DEADLINE_TICKS: u64 = 2_000;
const SUCCESS_EXIT_CODE: i32 = 0;
const EXPECTED_STDOUT: &[u8] = b"bounded:input";
const INPUT_BYTES: &[u8] = b"input\n";

#[derive(Debug, Clone, Default)]
struct MemoryPublisher {
    published: Vec<(String, String, Vec<u8>)>,
}

impl ExecutionOutputPublisher for MemoryPublisher {
    fn publish(
        &mut self,
        operation_ref: &str,
        stream: &crate::fabric_execution::RetainedStream,
    ) -> Result<crate::fabric_execution::PublishedStream, crate::fabric_execution::OutputPublicationError> {
        let content_ref = crate::codec::content_ref_from_bytes(&stream.retained_bytes);
        let receipt_material = format!("{operation_ref}\0{}\0{content_ref}", stream.role);
        let publication_receipt_ref = crate::codec::content_ref_from_bytes(receipt_material.as_bytes());
        self.published.push((operation_ref.to_string(), stream.role.clone(), stream.retained_bytes.clone()));
        Ok(crate::fabric_execution::PublishedStream {
            content_ref,
            publication_receipt_ref,
        })
    }
}

fn descriptor(
    kind: crate::fabric_execution::ExecutionProfileKind,
) -> crate::fabric_execution::ExecutionProfileDescriptor {
    crate::fabric_execution::ExecutionProfileDescriptor {
        schema: crate::fabric_execution::EXECUTION_PROFILE_SCHEMA.to_string(),
        profile_id: match kind {
            crate::fabric_execution::ExecutionProfileKind::LiveBoundedProcess => "bounded-process-live-v1",
            crate::fabric_execution::ExecutionProfileKind::DeterministicSimulation => "bounded-process-simulation-v1",
        }
        .to_string(),
        profile_ref: HASH_A.to_string(),
        kind,
        platform: crate::fabric_execution::ExecutionPlatform::UnixProcessGroup,
        supported_termination_scopes: vec![crate::fabric_execution::ExecutionTerminationScope::ProcessGroup],
        max_timeout_ms: TIMEOUT_MS,
        max_stdin_bytes: STREAM_BYTES,
        max_stdout_bytes: STREAM_BYTES,
        max_stderr_bytes: STREAM_BYTES,
        max_poll_interval_ms: POLL_INTERVAL_MS,
        max_teardown_timeout_ms: TEARDOWN_TIMEOUT_MS,
        max_arguments: ARGUMENT_COUNT,
        max_argument_bytes: ARGUMENT_BYTES,
        max_environment_entries: ENVIRONMENT_COUNT,
        max_environment_name_bytes: ENVIRONMENT_NAME_BYTES,
        max_environment_value_bytes: ENVIRONMENT_VALUE_BYTES,
        max_concurrency_units: CONCURRENCY_UNITS,
        max_queue_units: QUEUE_UNITS,
        component_repository: crate::fabric_execution::BOUNDED_EXEC_REPOSITORY.to_string(),
        component_revision: crate::fabric_execution::BOUNDED_EXEC_REVISION.to_string(),
        component_license: crate::fabric_execution::BOUNDED_EXEC_LICENSE.to_string(),
        component_package: crate::fabric_execution::BOUNDED_EXEC_PACKAGE.to_string(),
        conformance_refs: vec![HASH_B.to_string()],
        fabric_non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        non_claims: crate::fabric_execution::REQUIRED_EXECUTION_NON_CLAIMS.to_vec(),
    }
}

fn shell_identity_ref() -> String {
    crate::codec::content_ref_from_bytes(
        &std::fs::read(super::interpreter::non_multicall_shell()).expect("read fixture shell"),
    )
}

fn request(arguments: Vec<String>) -> crate::fabric_execution::ExecutionRequest {
    crate::fabric_execution::ExecutionRequest {
        schema: crate::fabric_execution::EXECUTION_REQUEST_SCHEMA.to_string(),
        operation_ref: HASH_B.to_string(),
        idempotency_ref: HASH_C.to_string(),
        extension_id: "fixture-extension".to_string(),
        service_id: "fixture-service".to_string(),
        callback_ref: HASH_D.to_string(),
        effect_ref: HASH_E.to_string(),
        generation: GENERATION,
        profile_ref: HASH_A.to_string(),
        executable_artifact_ref: HASH_B.to_string(),
        executable_identity_ref: shell_identity_ref(),
        arguments,
        environment: vec![crate::fabric_execution::EnvironmentEntry {
            name: "FIXTURE".to_string(),
            value: "bounded".to_string(),
            value_class: crate::fabric_execution::EnvironmentValueClass::Public,
        }],
        environment_mode: crate::fabric_execution::ExecutionEnvironmentMode::Clear,
        invocation_mode: crate::fabric_execution::ExecutionInvocationMode::Direct,
        executable_resolution: crate::fabric_execution::ExecutableResolutionMode::ExactArtifact,
        workspace_ref: HASH_D.to_string(),
        workspace_mode: crate::fabric_execution::WorkspaceMode::CapabilityRoot,
        stdin_ref: Some(crate::codec::content_ref_from_bytes(INPUT_BYTES)),
        limits: crate::fabric_execution::ExecutionRequestLimits {
            timeout_ms: TIMEOUT_MS,
            stdin_max_bytes: STREAM_BYTES,
            stdout_max_bytes: STREAM_BYTES,
            stderr_max_bytes: STREAM_BYTES,
            poll_interval_ms: POLL_INTERVAL_MS,
            teardown_timeout_ms: TEARDOWN_TIMEOUT_MS,
            concurrency_units: CONCURRENCY_UNITS,
            queue_units: QUEUE_UNITS,
        },
        termination_scope: crate::fabric_execution::ExecutionTerminationScope::ProcessGroup,
        accepted_exit_codes: vec![SUCCESS_EXIT_CODE],
        reject_stdout_truncation: true,
        reject_stderr_truncation: true,
        authority_ref: HASH_E.to_string(),
        resource_grant_ref: HASH_F.to_string(),
    }
}

fn authority(request: &crate::fabric_execution::ExecutionRequest) -> crate::fabric_execution::ExecutionAuthorityFacts {
    crate::fabric_execution::ExecutionAuthorityFacts {
        authority_ref: request.authority_ref.clone(),
        executable_authority_ref: HASH_A.to_string(),
        provenance_ref: HASH_B.to_string(),
        effect_admission_ref: HASH_C.to_string(),
        workspace_authority_ref: HASH_D.to_string(),
        process_authority_ref: HASH_E.to_string(),
        resource_grant_ref: request.resource_grant_ref.clone(),
        policy_ref: HASH_F.to_string(),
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
        memory_bytes: MEMORY_BYTES,
        storage_bytes: STORAGE_BYTES,
        diagnostic_bytes: MEMORY_BYTES,
        logical_deadline_ticks: DEADLINE_TICKS,
        concurrency_units: CONCURRENCY_UNITS,
        queue_units: QUEUE_UNITS,
    }
}

fn canonical_request(
    kind: crate::fabric_execution::ExecutionProfileKind,
    arguments: Vec<String>,
) -> (crate::fabric_execution::Profile, crate::fabric_execution::Request) {
    let profile = crate::fabric_execution::admit_profile(&descriptor(kind)).expect("canonical profile");
    let execution = request(arguments);
    let authority = authority(&execution);
    let admitted = crate::fabric_execution::admit_request(&profile, &execution, &authority, resources(), GENERATION)
        .expect("canonical request");
    (profile, admitted)
}

fn resolved(stdin_bytes: Option<Vec<u8>>) -> crate::fabric_execution::ResolvedContext {
    crate::fabric_execution::ResolvedContext {
        executable_path: super::interpreter::non_multicall_shell(),
        executable_artifact_ref: HASH_B.to_string(),
        executable_identity_ref: shell_identity_ref(),
        workspace_path: std::path::PathBuf::from("/"),
        workspace_ref: HASH_D.to_string(),
        stdin_ref: stdin_bytes.as_deref().map(crate::codec::content_ref_from_bytes),
        stdin_bytes,
    }
}

fn script_arguments(script: &str) -> Vec<String> {
    vec!["-c".to_string(), script.to_string()]
}

fn scripted_process(
    lifecycle: crate::fabric_execution::ExecutionLifecycleState,
    bytes: &[u8],
) -> crate::fabric_execution::ProcessObservation {
    let byte_count = u64::try_from(bytes.len()).expect("fixture output byte count");
    crate::fabric_execution::ProcessObservation {
        lifecycle,
        start_observed: lifecycle != crate::fabric_execution::ExecutionLifecycleState::FailedBeforeStart,
        terminal_observed: !matches!(
            lifecycle,
            crate::fabric_execution::ExecutionLifecycleState::Unknown
                | crate::fabric_execution::ExecutionLifecycleState::TeardownIncomplete
        ),
        teardown_observed: !matches!(
            lifecycle,
            crate::fabric_execution::ExecutionLifecycleState::Unknown
                | crate::fabric_execution::ExecutionLifecycleState::TeardownIncomplete
        ),
        exit_code: Some(SUCCESS_EXIT_CODE),
        signal: None,
        disposition: crate::fabric_execution::ObservedDisposition::ExitPolicyAccepted,
        stdout: crate::fabric_execution::RetainedStream {
            role: "stdout-retained-prefix".to_string(),
            retained_bytes: bytes.to_vec(),
            observed_bytes: byte_count,
            retained_byte_count: byte_count,
            truncated: false,
        },
        stderr: crate::fabric_execution::RetainedStream {
            role: "stderr-retained-prefix".to_string(),
            retained_bytes: Vec::new(),
            observed_bytes: 0,
            retained_byte_count: 0,
            truncated: false,
        },
    }
}

// r[verify molten.fabric_execution.simulation]
// r[verify molten.fabric_execution.validation]
#[test]
fn live_and_compositions_share_command_and_outcome_shape() {
    let arguments = script_arguments("IFS= read -r value; printf 'bounded:%s' \"$value\"");
    let (live_profile, live_request) =
        canonical_request(crate::fabric_execution::ExecutionProfileKind::LiveBoundedProcess, arguments.clone());
    let mut live = crate::system_extension::compose_execution_fabric(
        live_profile,
        MemoryPublisher::default(),
        std::collections::BTreeMap::new(),
    )
    .expect("live composition");
    let live_receipt = live
        .execute(&live_request, &resolved(Some(INPUT_BYTES.to_vec())), None)
        .expect("live composed execution");

    let (simulation_profile, simulation_request) =
        canonical_request(crate::fabric_execution::ExecutionProfileKind::DeterministicSimulation, arguments);
    let mut scripts = std::collections::BTreeMap::new();
    scripts.insert(HASH_B.to_string(), crate::fabric_execution::ScriptedObservation {
        process: scripted_process(crate::fabric_execution::ExecutionLifecycleState::Exited, EXPECTED_STDOUT),
    });
    let mut simulation =
        crate::system_extension::compose_execution_fabric(simulation_profile, MemoryPublisher::default(), scripts)
            .expect("simulation composition");
    let simulation_receipt = simulation
        .execute(&simulation_request, &resolved(Some(INPUT_BYTES.to_vec())), None)
        .expect("simulated composed execution");

    assert_eq!(live_request.plan.request.arguments, simulation_request.plan.request.arguments);
    assert_eq!(live_receipt.process.lifecycle, simulation_receipt.process.lifecycle);
    assert_eq!(live_receipt.process.disposition, simulation_receipt.process.disposition);
    assert_eq!(live_receipt.process.stdout.retained_bytes, simulation_receipt.process.stdout.retained_bytes);
}

// r[verify molten.fabric_execution.port_contract]
#[test]
fn composition_selects_only_the_exact_profile() {
    let live = crate::fabric_execution::admit_profile(&descriptor(
        crate::fabric_execution::ExecutionProfileKind::LiveBoundedProcess,
    ))
    .expect("live profile");
    let selected = crate::system_extension::compose_execution_fabric(
        live.clone(),
        MemoryPublisher::default(),
        std::collections::BTreeMap::new(),
    )
    .expect("live composition");
    assert!(matches!(selected, crate::system_extension::ExecutionFabric::Live(_)));

    let mut scripts = std::collections::BTreeMap::new();
    scripts.insert(HASH_B.to_string(), crate::fabric_execution::ScriptedObservation {
        process: scripted_process(crate::fabric_execution::ExecutionLifecycleState::Exited, &[]),
    });
    assert_eq!(
        crate::system_extension::compose_execution_fabric(live, MemoryPublisher::default(), scripts).err(),
        Some(crate::system_extension::ExecutionFabricSelectionError::LiveProfileHasSimulationScripts)
    );
}
