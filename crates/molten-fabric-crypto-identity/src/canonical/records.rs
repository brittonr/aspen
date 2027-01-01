use super::*;

pub const FABRIC_CRYPTO_KEY_PORT_ID: &str = "molten.fabric.crypto-identity.keys";
pub const FABRIC_CRYPTO_SIGNATURE_PORT_ID: &str = "molten.fabric.crypto-identity.signatures";
pub const FABRIC_CRYPTO_PORT_VERSION: &str = "v1";

pub(super) const CRYPTO_PROFILE_RECORD: &str = "fabric-crypto-adapter-profile-v1";
pub(super) const CRYPTO_HANDLE_RECORD: &str = "fabric-crypto-key-handle-v1";
pub(super) const SIGNATURE_DOMAIN_RECORD: &str = "fabric-crypto-signature-domain-v1";
pub(super) const SIGNATURE_OUTCOME_RECORD: &str = "fabric-crypto-signature-outcome-v1";
pub(super) const VERIFICATION_OUTCOME_RECORD: &str = "fabric-crypto-verification-outcome-v1";
pub(super) const CRYPTO_STATUS_RECORD: &str = "fabric-crypto-status-v1";
pub(super) const CRYPTO_STATUS_HANDLE_RECORD: &str = "fabric-crypto-status-v2";
pub(super) const FABRIC_CRYPTO_PORT_COUNT: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub profile: CryptoAdapterProfile,
    pub admission_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainEnvelope {
    pub domain: SignatureDomain,
    pub domain_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyHandle {
    pub handle: OpaqueKeyHandle,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureOutcome {
    pub metadata: SignatureMetadata,
    pub signature: Vec<u8>,
    pub outcome_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationOutcome {
    pub decision: VerificationDecision,
    pub outcome_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReadback {
    pub status: RedactedAdapterStatus,
    pub status_ref: String,
    pub value: preserves::IOValue,
}

// r[impl molten.crypto_identity.adapter_contract]
// r[impl molten.crypto_identity.fixture_profile_boundary]
pub fn profile(profile: &CryptoAdapterProfile) -> molten_node_host::error::Result<Profile> {
    let issues = validate_crypto_profile(profile);
    if !issues.is_empty() {
        return Err(validation_error("crypto adapter profile", &issues));
    }
    let value = molten_preserves_shell::record(CRYPTO_PROFILE_RECORD, vec![
        molten_preserves_shell::string(CRYPTO_ADAPTER_PROFILE_SCHEMA),
        field("profile-id", molten_preserves_shell::string(&profile.profile_id)),
        field("declared-profile-ref", molten_preserves_shell::string(&profile.profile_ref)),
        field("class", molten_preserves_shell::string(profile.class.as_str())),
        field("algorithm", molten_preserves_shell::string(profile.algorithm.as_str())),
        field("backend-classes", strings_value(profile.backend_classes.iter().map(|backend| backend.as_str()))),
        field("allowed-purposes", strings_value(profile.allowed_purposes.iter().map(|purpose| purpose.as_str()))),
        field("entropy-profile-ref", optional_string(profile.entropy_profile_ref.as_deref())),
        field("domain-version", molten_preserves_shell::string(&profile.domain_version)),
        field(
            "allow-key-sharing",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(profile.allow_key_sharing)),
        ),
        field("sharing-policy-ref", optional_string(profile.sharing_policy_ref.as_deref())),
        field("max-signature-bytes", molten_preserves_shell::u64_value(profile.max_signature_bytes)),
        field("non-claims", strings_value(profile.non_claims.iter().map(|claim| claim.as_str()))),
        checks(&[
            "opaque-key-handles-only",
            "private-material-excluded",
            "purpose-and-domain-explicit",
            "fixture-production-boundary-explicit",
        ]),
    ]);
    let admission_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(Profile {
        profile: profile.clone(),
        admission_ref,
        value,
    })
}

// r[impl molten.crypto_identity.canonical_signature_binding]
// r[impl molten.crypto_identity.purpose_domain_separation]
pub fn signature_domain(
    profile: &Profile,
    domain: &SignatureDomain,
) -> molten_node_host::error::Result<DomainEnvelope> {
    let issues = validate_signature_domain(&profile.profile, domain);
    if !issues.is_empty() {
        return Err(validation_error("signature domain", &issues));
    }
    let value = molten_preserves_shell::record(SIGNATURE_DOMAIN_RECORD, vec![
        molten_preserves_shell::string(SIGNATURE_DOMAIN_SCHEMA),
        field("profile-admission-ref", molten_preserves_shell::string(&profile.admission_ref)),
        field("profile-ref", molten_preserves_shell::string(&profile.profile.profile_ref)),
        field("domain-id", molten_preserves_shell::string(&domain.domain_id)),
        field("domain-version", molten_preserves_shell::string(&domain.domain_version)),
        field("purpose", molten_preserves_shell::string(domain.purpose.as_str())),
        field("payload-schema", molten_preserves_shell::string(&domain.payload_schema)),
        field("canonical-payload-ref", molten_preserves_shell::string(&domain.payload_ref)),
        field("signer-public-ref", molten_preserves_shell::string(&domain.signer_public_ref)),
        field("verifier-context-ref", molten_preserves_shell::string(&domain.verifier_context_ref)),
        checks(&[
            "canonical-preserves-ref-bound",
            "rust-layout-excluded",
            "rendered-output-excluded",
            "transport-frame-excluded",
        ]),
    ]);
    let domain_ref = molten_preserves_shell::canonical_hash(&value)?;
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    Ok(DomainEnvelope {
        domain: domain.clone(),
        domain_ref,
        value,
        bytes,
    })
}

pub struct KeyHandleInput<'a> {
    pub profile: &'a Profile,
    pub purpose: KeyPurpose,
    pub generation: u64,
    pub public_key_ref: &'a str,
    pub backend_class: KeyBackendClass,
    pub backend_ref: &'a str,
    pub currentness: KeyCurrentness,
    pub currentness_evidence_ref: &'a str,
}

// r[impl molten.crypto_identity.adapter_contract]
pub fn key_handle(input: KeyHandleInput<'_>) -> molten_node_host::error::Result<KeyHandle> {
    let KeyHandleInput {
        profile,
        purpose,
        generation,
        public_key_ref,
        backend_class,
        backend_ref,
        currentness,
        currentness_evidence_ref,
    } = input;
    let value = molten_preserves_shell::record(CRYPTO_HANDLE_RECORD, vec![
        molten_preserves_shell::string(OPAQUE_KEY_HANDLE_SCHEMA),
        field("profile-ref", molten_preserves_shell::string(&profile.profile.profile_ref)),
        field("purpose", molten_preserves_shell::string(purpose.as_str())),
        field("generation", molten_preserves_shell::u64_value(generation)),
        field("public-key-ref", molten_preserves_shell::string(public_key_ref)),
        field("backend-class", molten_preserves_shell::string(backend_class.as_str())),
        field("backend-ref", molten_preserves_shell::string(backend_ref)),
        field("currentness", molten_preserves_shell::string(currentness.as_str())),
        field("currentness-evidence-ref", molten_preserves_shell::string(currentness_evidence_ref)),
        checks(&["opaque-handle", "private-material-excluded", "generation-fenced"]),
    ]);
    let handle_ref = molten_preserves_shell::canonical_hash(&value)?;
    let handle = OpaqueKeyHandle {
        schema: OPAQUE_KEY_HANDLE_SCHEMA.to_string(),
        handle_ref,
        profile_ref: profile.profile.profile_ref.clone(),
        purpose,
        generation,
        public_key_ref: public_key_ref.to_string(),
        backend_class,
        backend_ref: backend_ref.to_string(),
        currentness,
        currentness_evidence_ref: currentness_evidence_ref.to_string(),
        secret_material_exposed: false,
    };
    let request = SignRequest {
        operation_id: "handle-self-check".to_string(),
        profile_ref: handle.profile_ref.clone(),
        handle: handle.clone(),
        domain: SignatureDomain {
            schema: SIGNATURE_DOMAIN_SCHEMA.to_string(),
            domain_id: "handle-self-check".to_string(),
            domain_version: profile.profile.domain_version.clone(),
            purpose,
            payload_schema: "handle-self-check-v1".to_string(),
            payload_ref: currentness_evidence_ref.to_string(),
            signer_public_ref: public_key_ref.to_string(),
            verifier_context_ref: backend_ref.to_string(),
        },
        current_generation: generation,
        current_handle_ref: handle.handle_ref.clone(),
        policy_ref: currentness_evidence_ref.to_string(),
    };
    plan_sign(&profile.profile, &request).map_err(|issues| validation_error("canonical key handle", &issues))?;
    Ok(KeyHandle { handle, value })
}

// r[impl molten.crypto_identity.canonical_signature_binding]
pub fn signature_outcome(
    profile: &Profile,
    plan: &SignPlan,
    domain: &DomainEnvelope,
    signature: Vec<u8>,
) -> molten_node_host::error::Result<SignatureOutcome> {
    let signature_bytes = u64::try_from(signature.len())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("signature length does not fit u64"))?;
    if signature_bytes == 0 || signature_bytes > profile.profile.max_signature_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("signature length exceeds admitted profile"));
    }
    let signature_ref = molten_preserves_shell::content_ref_from_bytes(&signature);
    let metadata = SignatureMetadata {
        profile_ref: profile.profile.profile_ref.clone(),
        algorithm: profile.profile.algorithm,
        purpose: plan.purpose,
        generation: plan.generation,
        signer_public_ref: domain.domain.signer_public_ref.clone(),
        domain_ref: domain.domain_ref.clone(),
        payload_ref: domain.domain.payload_ref.clone(),
        verifier_context_ref: domain.domain.verifier_context_ref.clone(),
        signature_ref: signature_ref.clone(),
        signature_bytes,
    };
    let value = signature_value(&metadata, &signature);
    let outcome_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(SignatureOutcome {
        metadata,
        signature,
        outcome_ref,
        value,
    })
}

pub(crate) fn signature_value(metadata: &SignatureMetadata, signature: &[u8]) -> preserves::IOValue {
    molten_preserves_shell::record(SIGNATURE_OUTCOME_RECORD, vec![
        molten_preserves_shell::string(CRYPTO_OUTCOME_SCHEMA),
        field("profile-ref", molten_preserves_shell::string(&metadata.profile_ref)),
        field("algorithm", molten_preserves_shell::string(metadata.algorithm.as_str())),
        field("purpose", molten_preserves_shell::string(metadata.purpose.as_str())),
        field("generation", molten_preserves_shell::u64_value(metadata.generation)),
        field("signer-public-ref", molten_preserves_shell::string(&metadata.signer_public_ref)),
        field("domain-ref", molten_preserves_shell::string(&metadata.domain_ref)),
        field("payload-ref", molten_preserves_shell::string(&metadata.payload_ref)),
        field("verifier-context-ref", molten_preserves_shell::string(&metadata.verifier_context_ref)),
        field("signature-ref", molten_preserves_shell::string(&metadata.signature_ref)),
        field("signature-bytes", molten_preserves_shell::u64_value(metadata.signature_bytes)),
        field("signature", bytes_value(signature)),
        checks(&[
            "ed25519-signature-public",
            "private-material-excluded",
            "canonical-domain-signed",
        ]),
    ])
}

// r[impl molten.crypto_identity.canonical_signature_binding]
pub fn verification_outcome(decision: VerificationDecision) -> molten_node_host::error::Result<VerificationOutcome> {
    let value = molten_preserves_shell::record(VERIFICATION_OUTCOME_RECORD, vec![
        molten_preserves_shell::string(CRYPTO_OUTCOME_SCHEMA),
        field("decision", molten_preserves_shell::string(decision.kind.as_str())),
        field("profile-ref", molten_preserves_shell::string(&decision.profile_ref)),
        field("purpose", molten_preserves_shell::string(decision.purpose.as_str())),
        field("payload-ref", molten_preserves_shell::string(&decision.payload_ref)),
        field("signature-ref", molten_preserves_shell::string(&decision.signature_ref)),
        field("issues", strings_value(decision.issues.iter().map(|issue| issue_label(issue)))),
        checks(&[
            "cryptographic-outcome-supplied",
            "purpose-domain-and-payload-compared",
            "verification-grants-no-authority",
        ]),
    ]);
    let outcome_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(VerificationOutcome {
        decision,
        outcome_ref,
        value,
    })
}
