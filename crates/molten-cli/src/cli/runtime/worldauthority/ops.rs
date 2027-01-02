use serde::Deserialize;

use super::*;

pub(super) const OPERATOR_REQUEST_SCHEMA: &str = "molten.world-branch-authority-operator-request.v1";
const MAXIMUM_OPERATOR_REQUEST_BYTES: u64 = 1_048_576;
const MAXIMUM_POLICY_BYTES: u64 = 4_194_304;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub enum WorldAuthorityCommand {
    Plan {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    AuthorityInspect {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        policy: std::path::PathBuf,
    },
    Activate {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        receipt_out: std::path::PathBuf,
    },
    Transfer {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        receipt_out: std::path::PathBuf,
    },
    Simulate {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        receipt_out: std::path::PathBuf,
    },
    Recover {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        receipt_out: std::path::PathBuf,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OperatorRequest {
    schema: String,
    pub(super) capability_kind: String,
    action: String,
    source_branch_ref: String,
    destination_branch_ref: String,
    capability_ref: String,
    pub(super) source_scope: ScopeDto,
    destination_scope: ScopeDto,
    policy_generation: u64,
    mapping_lossless: bool,
    current: CurrentDto,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ScopeDto {
    pub(super) resource: String,
    abilities: Vec<String>,
    limit: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CurrentDto {
    observation_ref: String,
    policy: bool,
    capability: bool,
    revocation: bool,
    replay: bool,
    scope: bool,
    ucan_verified: bool,
}

// r[impl molten.world_branch_authority.evidence]
pub fn run_world_authority_command(command: WorldAuthorityCommand) -> molten::failures::Result<()> {
    match command {
        WorldAuthorityCommand::Plan { request, policy, out } => write_plan(&request, &policy, &out),
        WorldAuthorityCommand::AuthorityInspect { request, policy } => inspect_authority(&request, &policy),
        WorldAuthorityCommand::Activate {
            request,
            policy,
            receipt_out,
        } => denied_runtime_command(DeniedCommandInput {
            request_path: &request,
            policy_path: &policy,
            receipt_out: &receipt_out,
            expected_mode: None,
            missing_runtime_diagnostic:
                molten_core::world_branch_authority::LineageGovDiagnostic::MissingObligationEvidence,
            operation: "activation",
        }),
        WorldAuthorityCommand::Transfer {
            request,
            policy,
            receipt_out,
        } => denied_runtime_command(DeniedCommandInput {
            request_path: &request,
            policy_path: &policy,
            receipt_out: &receipt_out,
            expected_mode: Some(molten_core::world_branch_authority::LineageMode::Linear),
            missing_runtime_diagnostic:
                molten_core::world_branch_authority::LineageGovDiagnostic::LinearOwnershipAmbiguous,
            operation: "transfer",
        }),
        WorldAuthorityCommand::Simulate {
            request,
            policy,
            receipt_out,
        } => denied_runtime_command(DeniedCommandInput {
            request_path: &request,
            policy_path: &policy,
            receipt_out: &receipt_out,
            expected_mode: Some(molten_core::world_branch_authority::LineageMode::SimulationOnly),
            missing_runtime_diagnostic:
                molten_core::world_branch_authority::LineageGovDiagnostic::SimulationAdapterMissing,
            operation: "simulation",
        }),
        WorldAuthorityCommand::Recover {
            request,
            policy,
            receipt_out,
        } => denied_runtime_command(DeniedCommandInput {
            request_path: &request,
            policy_path: &policy,
            receipt_out: &receipt_out,
            expected_mode: None,
            missing_runtime_diagnostic:
                molten_core::world_branch_authority::LineageGovDiagnostic::ActivationOutcomeUnknown,
            operation: "recovery",
        }),
    }
}

fn write_plan(
    request_path: &std::path::Path,
    policy_path: &std::path::Path,
    out: &std::path::Path,
) -> molten::failures::Result<()> {
    let plan = load_plan(request_path, policy_path)?;
    let receipt = molten::world_branch_authority::plan_receipt(&plan);
    let (receipt_ref, bytes) = molten::world_branch_authority::encode_receipt(&receipt)?;
    std::fs::write(out, bytes).map_err(molten::failures::Failure::from)?;
    println!("plan_ref={}", plan.plan_ref);
    println!("receipt_ref={receipt_ref}");
    println!("allowed={}", plan.allowed);
    println!("diagnostic={}", receipt.diagnostic);
    Ok(())
}

fn inspect_authority(request_path: &std::path::Path, policy_path: &std::path::Path) -> molten::failures::Result<()> {
    let plan = load_plan(request_path, policy_path)?;
    let receipt = molten::world_branch_authority::plan_receipt(&plan);
    println!("plan_ref={}", plan.plan_ref);
    println!("policy_ref={}", plan.policy_ref);
    println!("capability_ref={}", plan.capability_ref);
    println!("mode={}", plan.mode.map_or("none", molten_core::world_branch_authority::LineageMode::as_str));
    println!("allowed={}", plan.allowed);
    println!("diagnostic={}", receipt.diagnostic);
    println!("obligation_count={}", plan.obligations.len());
    println!("non_claim_count={}", plan.non_claims.len());
    Ok(())
}

struct DeniedCommandInput<'a> {
    request_path: &'a std::path::Path,
    policy_path: &'a std::path::Path,
    receipt_out: &'a std::path::Path,
    expected_mode: Option<molten_core::world_branch_authority::LineageMode>,
    missing_runtime_diagnostic: molten_core::world_branch_authority::LineageGovDiagnostic,
    operation: &'a str,
}

fn denied_runtime_command(input: DeniedCommandInput<'_>) -> molten::failures::Result<()> {
    let DeniedCommandInput {
        request_path,
        policy_path,
        receipt_out,
        expected_mode,
        missing_runtime_diagnostic,
        operation,
    } = input;
    let planned = load_plan(request_path, policy_path)?;
    let diagnostic = if planned.allowed && expected_mode.is_some_and(|expected| planned.mode != Some(expected)) {
        molten_core::world_branch_authority::LineageGovDiagnostic::ActionModeMismatch
    } else if planned.allowed {
        missing_runtime_diagnostic
    } else {
        planned.diagnostic
    };
    let denied = if planned.allowed {
        molten_core::world_branch_authority::deny_lineage_gov_plan(planned, diagnostic)
    } else {
        planned
    };
    let receipt = molten::world_branch_authority::plan_receipt(&denied);
    let (receipt_ref, bytes) = molten::world_branch_authority::encode_receipt(&receipt)?;
    debug_assert!(!denied.allowed, "denied runtime plan must not be allowed");
    debug_assert!(!receipt_ref.is_empty(), "denial receipt_ref must be non-empty");
    std::fs::write(receipt_out, bytes).map_err(molten::failures::Failure::from)?;
    println!("decision=denied");
    println!("receipt_ref={receipt_ref}");
    println!("diagnostic={}", receipt.diagnostic);
    Err(molten::failures::Failure::invalid_harness(format!(
        "world branch {operation} requires an admitted runtime adapter"
    )))
}

fn load_plan(
    request_path: &std::path::Path,
    policy_path: &std::path::Path,
) -> molten::failures::Result<molten_core::world_branch_authority::LineageGovPlan> {
    let request_bytes = read_bounded(request_path, MAXIMUM_OPERATOR_REQUEST_BYTES, "world branch authority request")?;
    let policy_bytes = read_bounded(policy_path, MAXIMUM_POLICY_BYTES, "world branch policy")?;
    let request = parse_request(&request_bytes)?;
    let policy = std::str::from_utf8(&policy_bytes)
        .map_err(|_| molten::failures::Failure::invalid_harness("world branch policy is not UTF-8"))?;
    let (facts, current) = request.into_facts()?;
    Ok(molten_core::world_branch_authority::plan_lineage_gov(policy, &facts, &current))
}

pub(super) fn parse_request(bytes: &[u8]) -> molten::failures::Result<OperatorRequest> {
    let request: OperatorRequest = serde_json::from_slice(bytes).map_err(|error| {
        molten::failures::Failure::invalid_harness(format!("invalid world authority request: {error}"))
    })?;
    if request.schema != OPERATOR_REQUEST_SCHEMA {
        return Err(molten::failures::Failure::invalid_harness("unsupported world authority request schema"));
    }
    Ok(request)
}

impl OperatorRequest {
    pub(super) fn into_facts(
        self,
    ) -> molten::failures::Result<(
        molten_core::world_branch_authority::LineageGovFacts,
        molten_core::world_branch_authority::CurrentGovernanceFacts,
    )> {
        Ok((
            molten_core::world_branch_authority::LineageGovFacts {
                capability_kind: capability_kind(&self.capability_kind)?,
                action: action_kind(&self.action)?,
                source_branch_ref: self.source_branch_ref,
                destination_branch_ref: self.destination_branch_ref,
                capability_ref: self.capability_ref,
                source_scope: self.source_scope.into_scope()?,
                destination_scope: self.destination_scope.into_scope()?,
                policy_generation: self.policy_generation,
                mapping_lossless: self.mapping_lossless,
            },
            molten_core::world_branch_authority::CurrentGovernanceFacts {
                observation_ref: self.current.observation_ref,
                policy_current: self.current.policy,
                capability_current: self.current.capability,
                revocation_current: self.current.revocation,
                replay_current: self.current.replay,
                scope_current: self.current.scope,
                ucan_verified: self.current.ucan_verified,
            },
        ))
    }
}

impl ScopeDto {
    fn into_scope(self) -> molten::failures::Result<molten_core::world_branch_authority::NormalizedCapabilityScope> {
        molten_core::world_branch_authority::NormalizedCapabilityScope::new(self.resource, self.abilities, self.limit)
            .map_err(|_| molten::failures::Failure::invalid_harness("world authority scope is invalid"))
    }
}
