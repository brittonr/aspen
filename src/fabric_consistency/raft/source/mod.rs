//! The production-admission source of one live Raft service: the operator's environment
//! selection, the exported environment policy, and the environment declaration whose hash is the
//! policy's failure model. The committed policy alone admits, and only a node whose own startup
//! source binding is the one the policy names. A node without a selection has no source and keeps
//! the bound denial.
//!
//! State-root layout (installed by `nixosModules.molten-coordination`):
//! - `production-admission.json`: [`Selection`];
//! - `production-admission/policy.preserves`: the policy's canonical packed Preserves bytes;
//! - `production-admission/environment.json`: the declaration's `nickel export` JSON.

mod export;
mod pin;
mod scope;
#[cfg(test)]
pub(crate) mod tests;

mod facade {
    pub use super::export::production_policy_value;
    pub use super::pin::PIN_FILE;
    pub use super::pin::PersistedDecision;
    pub use super::pin::PinnedProductionAdmission;
    pub use super::pin::read_record;
    pub use super::scope::CohortMembership;
    pub use super::scope::DECLARATION_SCHEMA;
    pub use super::scope::DeclaredHost;
    pub use super::scope::EnvironmentDeclaration;
    pub use super::scope::parse_declaration;
}

pub use self::facade::*;

type Policy = molten_coordination_core::roster::ConsensusEngineProductionPolicy;

pub const SELECTION_SCHEMA: &str = "molten.production-admission-selection.v1";
pub const SELECTION_FILE: &str = "production-admission.json";
pub const POLICY_FILE: &str = "production-admission/policy.preserves";
pub const DECLARATION_FILE: &str = "production-admission/environment.json";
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
}

/// A verified source: the policy parses and the declaration's ref and scope check out for one
/// selected environment. Verification decides nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedAdmission {
    files: AdmissionFiles,
    policy: Policy,
    declaration: EnvironmentDeclaration,
}

impl VerifiedAdmission {
    /// Verify, in order: that the selection names a declared, non-reserved environment, the policy
    /// parse, the declaration ref against the policy's failure model, and that policy and
    /// declaration both name the selected environment.
    // r[impl molten.fabric_consistency.production_admission_decision]
    pub fn verify(files: AdmissionFiles) -> crate::failures::Result<Self> {
        if is_reserved_environment(&files.environment) {
            return Err(denied("the selection names a reserved scope, not a declared environment"));
        }
        let policy_bytes = hex::decode(&files.policy_hex).map_err(|_| denied("policy bytes are not hex"))?;
        let policy = molten_coordination_core::roster::parse_consensus_engine_production_policy(&canonical_value(
            &policy_bytes,
            "environment policy",
        )?)
        .map_err(crate::failures::Failure::from_kernel)?;
        let declaration = parse_declaration(&files.declaration)?;
        if declaration.declaration_ref != policy.failure_model_ref {
            return Err(denied("environment declaration does not hash to the policy failure model"));
        }
        let is_one_environment =
            policy.environment == files.environment && declaration.environment == files.environment;
        if !is_one_environment {
            return Err(denied("policy and declaration do not name the one selected environment"));
        }
        debug_assert_eq!(declaration.declaration_ref, policy.failure_model_ref);
        debug_assert_eq!(policy.environment, files.environment);
        Ok(Self {
            files,
            policy,
            declaration,
        })
    }

    /// The source a state root selects, verified; `None` without a selection. A selection whose
    /// files are missing or invalid is an error, never a denial.
    pub fn load(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<Option<Self>> {
        load_files(root)?.map(Self::verify).transpose()
    }

    /// The decision for the selected environment on the startup source binding `source_binding_ref`
    /// (the deciding node's own).
    pub fn decide(
        &self,
        source_binding_ref: &str,
    ) -> crate::failures::Result<molten_coordination_core::roster::ConsensusEngineProductionAdmissionDecision> {
        super::production_admission_decision_in(super::ProductionAdmissionInputs {
            environment: &self.files.environment,
            policy: &self.policy,
            source_binding_ref,
        })
    }

    pub fn environment(&self) -> &str {
        &self.files.environment
    }

    pub fn policy(&self) -> &Policy {
        &self.policy
    }

    pub fn declaration(&self) -> &EnvironmentDeclaration {
        &self.declaration
    }

    pub fn files(&self) -> &AdmissionFiles {
        &self.files
    }
}

/// Whether `environment` is empty or one of the reserved `production` and `model` scopes, which no
/// production-admission source may select or export; the kernel decision denies them too.
pub fn is_reserved_environment(environment: &str) -> bool {
    environment.is_empty()
        || [
            molten_coordination_core::roster::CONSENSUS_ENVIRONMENT_PRODUCTION,
            molten_coordination_core::roster::CONSENSUS_ENVIRONMENT_MODEL,
        ]
        .contains(&environment)
}

fn load_files(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<Option<AdmissionFiles>> {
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
    }))
}

fn json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> crate::failures::Result<T> {
    serde_json::from_slice(bytes).map_err(|error| denied(&error.to_string()))
}

/// Strictly canonical packed Preserves bytes as the kernel's value; any other encoding is refused.
pub fn canonical_value(
    bytes: &[u8],
    subject: &str,
) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    molten_preserves_core::reader::decode_canonical(bytes, &molten_preserves_core::reader::DecodeLimits::IN_MEMORY)
        .map_err(|_| denied(&format!("{subject} is not canonical packed Preserves")))
}

fn denied(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("production admission source denied: {message}"))
}
