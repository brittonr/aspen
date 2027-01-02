pub(super) use molten::world_head::WorldHeadConflictPort;
pub(super) use molten::world_head::WorldHeadStatePort;
use serde::Deserialize;
use serde::Serialize;

use super::*;

pub(super) const HEX_CHARACTERS_PER_BYTE: usize = 2;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub enum WorldHeadCommand {
    Plan {
        #[arg(long)]
        branch: String,
        #[arg(long, default_value = "local")]
        branch_class: String,
        #[arg(long)]
        expected_head: Option<String>,
        #[arg(long)]
        successor_head: String,
        #[arg(long)]
        expected_generation: u64,
        #[arg(long)]
        successor_generation: u64,
        #[arg(long)]
        purpose: String,
        #[arg(long)]
        policy_ref: String,
        #[arg(long = "source-head")]
        source_heads: Vec<String>,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    Sign {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        claim: std::path::PathBuf,
        #[arg(long, default_value = "maintainer")]
        role: String,
        #[arg(long)]
        profile_ref: String,
        #[arg(long)]
        entropy_profile_ref: String,
        #[arg(long)]
        backend_ref: String,
        #[arg(long, default_value = "molten")]
        producer_id: String,
        #[arg(long)]
        allow_key_generation: bool,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    Inspect {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        branch: String,
    },
    Advance {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        claim: std::path::PathBuf,
        #[arg(long)]
        signature: std::path::PathBuf,
    },
    Conflicts {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        branch: String,
        #[arg(long)]
        out_dir: Option<std::path::PathBuf>,
    },
    Reconcile {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        branch: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SignatureDocument {
    pub(super) producer_id: String,
    pub(super) key_id: String,
    pub(super) public_key_hex: String,
    pub(super) signature_hex: String,
    pub(super) key_generation: u64,
    pub(super) role: String,
    pub(super) authority_admitted: bool,
}

pub fn run_world_head_command(command: WorldHeadCommand) -> molten::failures::Result<()> {
    match command {
        WorldHeadCommand::Plan {
            branch,
            branch_class,
            expected_head,
            successor_head,
            expected_generation,
            successor_generation,
            purpose,
            policy_ref,
            source_heads,
            out,
        } => plan(PlanInput {
            branch,
            branch_class,
            expected_head,
            successor_head,
            expected_generation,
            successor_generation,
            purpose,
            policy_ref,
            source_heads,
            out,
        }),
        WorldHeadCommand::Sign {
            state_root,
            claim,
            role,
            profile_ref,
            entropy_profile_ref,
            backend_ref,
            producer_id,
            allow_key_generation,
            out,
        } => sign(SignInput {
            state_root,
            claim,
            role,
            profile_ref,
            entropy_profile_ref,
            backend_ref,
            producer_id,
            allow_key_generation,
            out,
        }),
        WorldHeadCommand::Inspect { state_root, branch } => inspect(&state_root, &branch),
        WorldHeadCommand::Advance {
            state_root,
            claim,
            signature,
        } => apply_step(&state_root, &claim, &signature),
        WorldHeadCommand::Conflicts {
            state_root,
            branch,
            out_dir,
        } => conflicts(&state_root, &branch, out_dir.as_deref()),
        WorldHeadCommand::Reconcile { state_root, branch } => reconcile(&state_root, &branch),
    }
}

struct PlanInput {
    branch: String,
    branch_class: String,
    expected_head: Option<String>,
    successor_head: String,
    expected_generation: u64,
    successor_generation: u64,
    purpose: String,
    policy_ref: String,
    source_heads: Vec<String>,
    out: std::path::PathBuf,
}

fn plan(input: PlanInput) -> molten::failures::Result<()> {
    let claim = molten_core::world_head::TipClaim {
        branch_id: molten_core::world_head::TipBranchId::new(input.branch).map_err(head_reference_error)?,
        branch_class: molten_core::world_head::TipBranchClass::parse(&input.branch_class)
            .map_err(head_reference_error)?,
        expected_head: input
            .expected_head
            .map(molten_core::world_commit::WorldCommitRef::new)
            .transpose()
            .map_err(commit_reference_error)?,
        successor_head: molten_core::world_commit::WorldCommitRef::new(input.successor_head)
            .map_err(commit_reference_error)?,
        expected_generation: input.expected_generation,
        successor_generation: input.successor_generation,
        purpose: molten_core::world_head::TipPurpose::parse(&input.purpose).map_err(head_reference_error)?,
        policy_ref: molten_core::world_head::WorldHeadPolicyRef::new(input.policy_ref).map_err(head_reference_error)?,
        source_heads: input
            .source_heads
            .into_iter()
            .map(molten_core::world_commit::WorldCommitRef::new)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(commit_reference_error)?,
    };
    let canonical = molten::world_head::canonical_tip_claim(&claim)?;
    debug_assert!(!canonical.bytes.is_empty(), "canonical tip claim bytes must be non-empty");
    debug_assert!(!claim.branch_id.as_str().is_empty(), "planned tip claim branch_id must be non-empty");
    std::fs::write(&input.out, &canonical.bytes)?;
    println!("claim_ref={}", canonical.claim_ref);
    println!("claim_out={}", input.out.display());
    println!("mutation=not-performed");
    Ok(())
}

struct SignInput {
    state_root: std::path::PathBuf,
    claim: std::path::PathBuf,
    role: String,
    profile_ref: String,
    entropy_profile_ref: String,
    backend_ref: String,
    producer_id: String,
    allow_key_generation: bool,
    out: std::path::PathBuf,
}

fn sign(input: SignInput) -> molten::failures::Result<()> {
    let claim_bytes = std::fs::read(&input.claim)?;
    let claim = molten::world_head::parse_canonical_tip_claim(&claim_bytes)?;
    let role = molten_core::world_head::TipSignerRole::parse(&input.role).map_err(head_reference_error)?;
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(&input.state_root)?;
    let secrets = root.namespace(molten_node_host::node_state::NamespaceKind::Secrets)?;
    let mut signer = molten::world_head::LocalTipSignerAdapter::new(&secrets, molten::world_head::SignerIdentity {
        profile_ref: input.profile_ref,
        entropy_profile_ref: input.entropy_profile_ref,
        backend_ref: input.backend_ref,
        producer_id: input.producer_id,
        allow_generation: input.allow_key_generation,
    })?;
    let (_, carrier, statement_ref) = molten::world_head::sign_tip_claim(&mut signer, &claim.claim, role)?;
    let document = SignatureDocument {
        producer_id: carrier.producer_id,
        key_id: carrier.key_id,
        public_key_hex: bytes_to_hex(&carrier.public_key_bytes),
        signature_hex: bytes_to_hex(&carrier.signature_bytes),
        key_generation: carrier.key_generation,
        role: role.as_str().to_string(),
        authority_admitted: false,
    };
    let output = serde_json::to_vec_pretty(&document).map_err(|error| {
        molten::failures::Failure::invalid_harness(format!("serialize world-head signature: {error}"))
    })?;
    debug_assert!(!document.signature_hex.is_empty(), "tip signature hex must be non-empty");
    debug_assert!(!output.is_empty(), "serialized signature document must be non-empty");
    std::fs::write(&input.out, output)?;
    println!("claim_ref={}", claim.claim_ref);
    println!("statement_ref={statement_ref}");
    println!("signature_out={}", input.out.display());
    println!("authorization=not-granted");
    Ok(())
}

pub(super) fn inspect(state_root: &std::path::Path, branch: &str) -> molten::failures::Result<()> {
    let branch = molten_core::world_head::TipBranchId::new(branch).map_err(head_reference_error)?;
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
    let store = molten::world_head::LocalTipLedger::open(&storage)?;
    let state = store
        .read_head(&branch)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("read world head: {error}")))?;
    debug_assert!(!branch.as_str().is_empty(), "inspected branch id must be non-empty");
    debug_assert!(!state_root.as_os_str().is_empty(), "state_root path must be non-empty");
    if let Some(state) = state {
        println!("branch={}", state.branch_id);
        println!("class={}", state.branch_class.as_str());
        println!("head={}", state.head);
        println!("generation={}", state.generation);
        println!("policy_ref={}", state.policy_ref);
    } else {
        println!("branch={branch}");
        println!("state=absent");
    }
    Ok(())
}
