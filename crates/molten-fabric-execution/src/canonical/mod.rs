mod records;

use self::records::*;
use super::*;

const EXECUTION_SOURCE_RECORD: &str = "fabric-execution-source-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub profile: AdmittedRunnerSpec,
    pub profile_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub plan: AdmittedRunnerPlan,
    pub request_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub receipt_ref: String,
    pub request_ref: String,
    pub profile_ref: String,
    pub operation_ref: String,
    pub generation: u64,
    pub process: ProcessObservation,
    pub stdout_publication: StreamPublication,
    pub stderr_publication: StreamPublication,
    pub non_claims: Vec<RunnerNonClaim>,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundedExecSourceCohort {
    pub repository: String,
    pub revision: String,
    pub license: String,
    pub package: String,
    pub platform: RunnerPlatform,
    pub non_claims: Vec<RunnerNonClaim>,
    pub source_ref: String,
    pub value: preserves::IOValue,
}

// r[impl molten.fabric_execution.component_pin]
pub fn bounded_exec_source_cohort(
    platform: RunnerPlatform,
) -> molten_node_host::error::Result<BoundedExecSourceCohort> {
    let value = molten_preserves_shell::record(EXECUTION_SOURCE_RECORD, vec![
        field("repository", molten_preserves_shell::string(BOUNDED_EXEC_REPOSITORY)),
        field("revision", molten_preserves_shell::string(BOUNDED_EXEC_REVISION)),
        field("license", molten_preserves_shell::string(BOUNDED_EXEC_LICENSE)),
        field("package", molten_preserves_shell::string(BOUNDED_EXEC_PACKAGE)),
        field("platform", molten_preserves_shell::string(platform.as_str())),
        field(
            "non-claims",
            molten_preserves_shell::sequence(
                REQUIRED_EXECUTION_NON_CLAIMS
                    .iter()
                    .map(|claim| molten_preserves_shell::string(claim.as_str()))
                    .collect(),
            ),
        ),
    ]);
    let source_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!source_ref.is_empty());
    debug_assert!(!REQUIRED_EXECUTION_NON_CLAIMS.is_empty());
    Ok(BoundedExecSourceCohort {
        repository: BOUNDED_EXEC_REPOSITORY.to_string(),
        revision: BOUNDED_EXEC_REVISION.to_string(),
        license: BOUNDED_EXEC_LICENSE.to_string(),
        package: BOUNDED_EXEC_PACKAGE.to_string(),
        platform,
        non_claims: REQUIRED_EXECUTION_NON_CLAIMS.to_vec(),
        source_ref,
        value,
    })
}

// r[impl molten.fabric_execution.port_contract]
// r[impl molten.fabric_execution.nonclaims]
pub fn admit_profile(descriptor: &RunnerSpecDescriptor) -> molten_node_host::error::Result<Profile> {
    let profile = admit_runner_profile(descriptor).map_err(|issues| validation_error("execution profile", &issues))?;
    let value = profile_value(&profile);
    let profile_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(Profile {
        profile,
        profile_ref,
        value,
    })
}

// r[impl molten.fabric_execution.request]
// r[impl molten.fabric_execution.authority]
pub fn admit_request(
    profile: &Profile,
    request: &RunnerJob,
    authority: &RunnerAuthorityFacts,
    resources: RunnerResourceGrant,
    active_generation: u64,
) -> molten_node_host::error::Result<Request> {
    let plan = admit_runner_request(&profile.profile, request, authority, resources, active_generation)
        .map_err(|issues| validation_error("execution request", &issues))?;
    let value = request_value(&plan, &profile.profile_ref);
    let request_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(Request {
        plan,
        request_ref,
        value,
    })
}

// r[impl molten.fabric_execution.output]
// r[impl molten.fabric_execution.lifecycle]
pub fn receipt(
    request: &Request,
    profile: &Profile,
    process: ProcessObservation,
    stdout_publication: StreamPublication,
    stderr_publication: StreamPublication,
) -> molten_node_host::error::Result<Receipt> {
    admit_runner_completion(
        &request.plan.request.identity(),
        &request.plan.request.identity(),
        process.lifecycle,
        request.plan.request.generation,
    )
    .map_err(|issues| validation_error("execution completion", &issues))?;
    let value = receipt_value(request, profile, &process, &stdout_publication, &stderr_publication);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!request.request_ref.is_empty());
    Ok(Receipt {
        receipt_ref,
        request_ref: request.request_ref.clone(),
        profile_ref: profile.profile_ref.clone(),
        operation_ref: request.plan.request.operation_ref.clone(),
        generation: request.plan.request.generation,
        process,
        stdout_publication,
        stderr_publication,
        non_claims: REQUIRED_EXECUTION_NON_CLAIMS.to_vec(),
        value,
    })
}

// r[impl molten.fabric_execution.port_contract]
pub fn runner_port_descriptor(profile: &Profile) -> molten_transport_fabric::fabric::FabricPortDescriptor {
    let (determinism, replay) = match profile.profile.descriptor.kind {
        RunnerSpecKind::LiveBoundedProcess => (
            molten_transport_fabric::fabric::DeterminismClass::ExternalEffect,
            molten_transport_fabric::fabric::ReplayClass::RecordedEffectRequired,
        ),
        RunnerSpecKind::DeterministicSimulation => (
            molten_transport_fabric::fabric::DeterminismClass::DeterministicWithRecordedInputs,
            molten_transport_fabric::fabric::ReplayClass::Recompute,
        ),
    };
    debug_assert!(!profile.profile.descriptor.profile_id.is_empty());
    debug_assert!(!molten_transport_fabric::fabric::REQUIRED_FABRIC_NON_CLAIMS.is_empty());
    molten_transport_fabric::fabric::FabricPortDescriptor {
        schema: molten_transport_fabric::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: EXECUTION_PORT_ID.to_string(),
        version: EXECUTION_PORT_VERSION.to_string(),
        class: molten_transport_fabric::fabric::FabricPortClass::Execution,
        operation_classes: vec![
            "cancel".to_string(),
            "execute".to_string(),
            "poll".to_string(),
            "reconcile".to_string(),
        ],
        input_schema_refs: vec![EXECUTION_INPUT_SCHEMA.to_string()],
        output_schema_refs: vec![EXECUTION_OUTPUT_SCHEMA.to_string()],
        authority_requirements: vec![
            molten_transport_fabric::fabric::FabricAuthority::Execution,
            molten_transport_fabric::fabric::FabricAuthority::Resources,
            molten_transport_fabric::fabric::FabricAuthority::Evidence,
        ],
        resource_requirements: vec![
            molten_transport_fabric::fabric::FabricResource::Memory,
            molten_transport_fabric::fabric::FabricResource::StorageBytes,
            molten_transport_fabric::fabric::FabricResource::ExecutionMillis,
            molten_transport_fabric::fabric::FabricResource::InputBytes,
            molten_transport_fabric::fabric::FabricResource::OutputBytes,
            molten_transport_fabric::fabric::FabricResource::Concurrency,
            molten_transport_fabric::fabric::FabricResource::QueueDepth,
            molten_transport_fabric::fabric::FabricResource::LogicalTime,
            molten_transport_fabric::fabric::FabricResource::Diagnostics,
        ],
        determinism,
        replay,
        implementation_profile: profile.profile.descriptor.profile_id.clone(),
        conformance_refs: profile.profile.descriptor.conformance_refs.clone(),
        non_claims: molten_transport_fabric::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    }
}

fn validation_error(label: &str, issues: &impl std::fmt::Debug) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} denied: {issues:?}"))
}
