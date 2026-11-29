//! The production-admission source of one live Raft service: the operator's environment
//! selection, the exported environment policy, the environment declaration whose hash is the
//! policy's failure model, and the operator approval in an envelope signed by the operator key
//! pinned in-tree. A node without a selection has no source and keeps the bound denial.
//!
//! State-root layout (installed by `nixosModules.molten-coordination`):
//! - `production-admission.json`: [`Selection`];
//! - `production-admission/policy.preserves`: the policy's canonical packed Preserves bytes;
//! - `production-admission/environment.json`: the declaration's `nickel export` JSON;
//! - `production-admission/approval.json`: a [`SignedOperatorApproval`].

mod envelope;
mod export;
mod pin;
mod scope;
mod signer;
#[cfg(test)]
pub(crate) mod tests;

pub use envelope::SIGNED_APPROVAL_SCHEMA;
pub use envelope::SignedOperatorApproval;
pub use envelope::verify_signed_approval;
pub use export::production_policy_value;
pub use pin::PIN_FILE;
pub use pin::PinnedProductionAdmission;
pub use scope::CohortMembership;
pub use scope::DECLARATION_SCHEMA;
pub use scope::DeclaredHost;
pub use scope::EnvironmentDeclaration;
pub use scope::parse_declaration;
pub use signer::ApprovalOperator;
pub use signer::approval_operator_from_ncl;
pub use signer::pinned_approval_operator;

type Policy = molten_coordination_core::registry::ConsensusEngineProductionPolicy;
type Approval = molten_coordination_core::registry::ConsensusEngineOperatorApproval;

pub const SELECTION_SCHEMA: &str = "molten.production-admission-selection.v1";
pub const SELECTION_FILE: &str = "production-admission.json";
pub const POLICY_FILE: &str = "production-admission/policy.preserves";
pub const DECLARATION_FILE: &str = "production-admission/environment.json";
pub const APPROVAL_FILE: &str = "production-admission/approval.json";
const MAX_SOURCE_FILE_BYTES: u64 = 1024 * 1024;

/// The environment this node's operator selected for production admission.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub schema: String,
    pub environment: String,
}

/// The unverified source files, as installed or as an importer independently supplies them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdmissionFiles {
    pub environment: String,
    pub policy_hex: String,
    pub declaration: serde_json::Value,
    pub approval: SignedOperatorApproval,
}

/// A verified source: the approval's signature, the policy, and the declaration's ref and scope
/// all check out for one selected environment. Verification decides nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedAdmission {
    files: AdmissionFiles,
    policy: Policy,
    approval: Approval,
    declaration: EnvironmentDeclaration,
}

impl VerifiedAdmission {
    /// Verify, in order: the approval signature under `operator`, the approval and policy parses,
    /// the declaration ref against the policy's failure model, and that policy, approval and
    /// declaration all name the selected environment and window.
    // r[impl molten.fabric_consistency.production_admission_decision]
    pub fn verify(files: AdmissionFiles, operator: &ApprovalOperator) -> crate::error::Result<Self> {
        let approval = verify_signed_approval(&files.approval, operator)?;
        let policy_bytes = hex::decode(&files.policy_hex).map_err(|_| denied("policy bytes are not hex"))?;
        let policy = molten_coordination_core::registry::parse_consensus_engine_production_policy(&canonical_value(
            &policy_bytes,
            "environment policy",
        )?)
        .map_err(crate::error::Failure::from_kernel)?;
        let declaration = parse_declaration(&files.declaration)?;
        if declaration.declaration_ref != policy.failure_model_ref {
            return Err(denied("environment declaration does not hash to the policy failure model"));
        }
        let is_one_environment = [&policy.environment, &approval.environment, &declaration.environment]
            .iter()
            .all(|environment| **environment == files.environment);
        if !is_one_environment || policy.max_approval_seconds > declaration.approval_window_seconds {
            return Err(denied("policy, approval and declaration do not name one selected environment and window"));
        }
        Ok(Self {
            files,
            policy,
            approval,
            declaration,
        })
    }

    /// The source a state root selects, verified against `operator` (in production,
    /// [`pinned_approval_operator`]); `None` without a selection. A selection whose files are
    /// missing or invalid is an error, never a denial.
    pub fn load(
        root: &crate::node_state::DirectoryRoot,
        operator: &ApprovalOperator,
    ) -> crate::error::Result<Option<Self>> {
        let Some(files) = load_files(root)? else {
            return Ok(None);
        };
        Self::verify(files, operator).map(Some)
    }

    /// The decision for the selected environment at `evaluated_at` (Unix seconds).
    pub fn decide(
        &self,
        evaluated_at: u64,
    ) -> crate::error::Result<molten_coordination_core::registry::ConsensusEngineProductionAdmissionDecision> {
        super::production_admission_decision_in(super::ProductionAdmissionInputs {
            environment: &self.files.environment,
            policy: &self.policy,
            approval: &self.approval,
            evaluated_at,
        })
    }

    pub fn environment(&self) -> &str {
        &self.files.environment
    }

    pub fn approval(&self) -> &Approval {
        &self.approval
    }

    pub fn declaration(&self) -> &EnvironmentDeclaration {
        &self.declaration
    }

    pub fn files(&self) -> &AdmissionFiles {
        &self.files
    }
}

fn load_files(root: &crate::node_state::DirectoryRoot) -> crate::error::Result<Option<AdmissionFiles>> {
    let selection_path = crate::node_state::RelativePath::parse(SELECTION_FILE)?;
    if !root.try_exists(&selection_path)? {
        return Ok(None);
    }
    let selection: Selection = json(&root.read(&selection_path, MAX_SOURCE_FILE_BYTES)?)?;
    if selection.schema != SELECTION_SCHEMA {
        return Err(denied("production admission selection has another schema"));
    }
    let read = |path: &str| root.read(&crate::node_state::RelativePath::parse(path)?, MAX_SOURCE_FILE_BYTES);
    Ok(Some(AdmissionFiles {
        environment: selection.environment,
        policy_hex: hex::encode(read(POLICY_FILE)?),
        declaration: json(&read(DECLARATION_FILE)?)?,
        approval: json(&read(APPROVAL_FILE)?)?,
    }))
}

fn json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> crate::error::Result<T> {
    serde_json::from_slice(bytes).map_err(|error| denied(&error.to_string()))
}

/// Strictly canonical packed Preserves bytes as the kernel's value; any other encoding is refused.
pub(crate) fn canonical_value(
    bytes: &[u8],
    subject: &str,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_preserves_core::reader::decode_canonical(bytes, &molten_preserves_core::reader::DecodeLimits::IN_MEMORY)
        .map_err(|_| denied(&format!("{subject} is not canonical packed Preserves")))
}

fn denied(message: &str) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(format!("production admission source denied: {message}"))
}
