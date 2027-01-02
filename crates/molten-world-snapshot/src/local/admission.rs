// pqc-interop-quarantine: world-snapshot v1 Ed25519 admission verification interop pending
// ML-DSA-87 snapshot v2 migration

use ed25519_dalek::Signer;
use ed25519_dalek::Verifier;
use serde::Deserialize;
use serde::Serialize;

const ADMISSION_SCHEMA: &str = "molten.runtime-spine-admission.v2";

/// Independently provisioned live local authority, never read from the bundle.
/// Updating revocation/generation requires replacing this complete document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalCurrentAdmission {
    pub policy_ref: String,
    pub capability_ref: String,
    pub revocation_ref: String,
    pub resource_ref: String,
    pub adapter_ref: String,
    pub generation: u64,
    pub allowed: bool,
    pub expires_unix_seconds: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SignedAdmission {
    schema: String,
    descriptor_ref: String,
    profile_ref: String,
    cohort_ref: String,
    destination_ref: String,
    current: LocalCurrentAdmission,
    signature: String,
}

pub struct LocalAdmissionInput<'a> {
    pub signer: &'a ed25519_dalek::SigningKey,
    pub descriptor_ref: &'a str,
    pub profile_ref: &'a str,
    pub cohort_ref: &'a str,
    pub destination_ref: &'a str,
    pub current: LocalCurrentAdmission,
}

pub fn sign_local_admission(input: LocalAdmissionInput<'_>) -> molten_node_host::error::Result<Vec<u8>> {
    let mut grant = SignedAdmission {
        schema: ADMISSION_SCHEMA.to_string(),
        descriptor_ref: input.descriptor_ref.to_string(),
        profile_ref: input.profile_ref.to_string(),
        cohort_ref: input.cohort_ref.to_string(),
        destination_ref: input.destination_ref.to_string(),
        current: input.current,
        signature: String::new(),
    };
    grant.signature = hex::encode(input.signer.sign(&message(&grant)?).to_bytes());
    serde_json::to_vec(&grant).map_err(admission_error)
}

impl super::local::EmbeddedLogicalCheckpoint {
    pub(super) fn admitted(
        &self,
        descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
        descriptor_ref: &str,
    ) -> molten_node_host::error::Result<super::CheckpointAdmissionObservation> {
        if super::local::destination_identity(&self.root)? != self.destination_ref {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "destination node identity/configuration changed",
            ));
        }
        let storage = self.root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
        let grant: SignedAdmission = serde_json::from_slice(
            &storage
                .read(&molten_node_host::node_state::RelativePath::parse("world-snapshot/admission.json")?, 16_384)?,
        )
        .map_err(admission_error)?;
        let current: LocalCurrentAdmission = serde_json::from_slice(
            &storage
                .read(&molten_node_host::node_state::RelativePath::parse("world-snapshot/current.json")?, 16_384)?,
        )
        .map_err(admission_error)?;
        let now = molten_world_witness::WallClock::unix_seconds(&mut molten_world_witness::live_clock()?)?;
        let is_destination_match = grant.schema == ADMISSION_SCHEMA && grant.destination_ref == self.destination_ref;
        let is_descriptor_match = grant.descriptor_ref == descriptor_ref
            && grant.profile_ref == descriptor.profile_ref.as_str()
            && grant.cohort_ref == descriptor.cohort.cohort_ref.as_str();
        let is_grant_match = is_destination_match && is_descriptor_match && grant.current == current;
        let is_live = current.allowed && current.generation > 0 && current.expires_unix_seconds > now;
        if !is_grant_match || !is_live {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "snapshot current policy/capability/revocation/resource/generation/adapter admission denied or drifted",
            ));
        }
        let message = message(&grant)?;
        let signature = hex::decode(&grant.signature).map_err(admission_error)?;
        let signature = ed25519_dalek::Signature::from_slice(&signature).map_err(admission_error)?;
        self.trusted_signer.verify(&message, &signature).map_err(admission_error)?;
        let admission_ref = molten_preserves_shell::content_ref_from_bytes(&message);
        debug_assert!(is_grant_match && is_live);
        debug_assert!(!admission_ref.is_empty());
        Ok(super::CheckpointAdmissionObservation {
            admission_ref,
            descriptor_ref: grant.descriptor_ref,
            profile_ref: grant.profile_ref,
            cohort_ref: grant.cohort_ref,
            generation: current.generation,
            allowed: true,
        })
    }

    pub(super) fn current_policy_ref(&self) -> molten_node_host::error::Result<String> {
        let storage = self.root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
        let current: LocalCurrentAdmission = serde_json::from_slice(
            &storage
                .read(&molten_node_host::node_state::RelativePath::parse("world-snapshot/current.json")?, 16_384)?,
        )
        .map_err(admission_error)?;
        Ok(current.policy_ref)
    }
}

fn message(grant: &SignedAdmission) -> molten_node_host::error::Result<Vec<u8>> {
    let current = &grant.current;
    let references = [
        &grant.descriptor_ref,
        &grant.profile_ref,
        &grant.cohort_ref,
        &grant.destination_ref,
        &current.policy_ref,
        &current.capability_ref,
        &current.revocation_ref,
        &current.resource_ref,
        &current.adapter_ref,
    ];
    for reference in references {
        molten_preserves_shell::validate_content_ref(reference)?;
    }
    debug_assert_eq!(references.len(), 9);
    debug_assert!(!grant.schema.is_empty());
    molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record("runtime-spine-admission-v2", vec![
        molten_preserves_shell::string(&grant.schema),
        molten_preserves_shell::sequence(references.into_iter().map(molten_preserves_shell::string).collect()),
        molten_preserves_shell::u64_value(current.generation),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(current.allowed)),
        molten_preserves_shell::u64_value(current.expires_unix_seconds),
    ]))
}

fn admission_error(error: impl std::fmt::Display) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("local runtime admission: {error}"))
}
