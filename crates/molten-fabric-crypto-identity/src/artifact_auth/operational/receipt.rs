use super::*;

pub(super) const BLAKE3_HEX_CHARS: usize = 64;
const OPERATIONAL_RECEIPT_SCHEMA: &str = "molten-artifact-auth-operational-receipt-v1";
const OPERATIONAL_RECEIPT_CONSUMER: &str = "molten";
const OPERATIONAL_RECEIPT_DIR: &str = "artifact-auth";
const OPERATIONAL_RECEIPT_EXTENSION: &str = "json";
const OPERATIONAL_RECEIPT_NON_CLAIM: &str = "persisted replay proves exact standalone bytes and local capability-file key state only; it does not grant membership, capability, federation, transport, storage, lifecycle, signing-policy, release, or runtime authority";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachedSigningAttestation {
    pub schema: String,
    pub consumer: String,
    pub statement_ref: String,
    pub public_key_ref: String,
    pub signature_ref: String,
    pub signing_policy_ref: String,
    pub key_handle_ref: String,
    pub key_purpose: String,
    pub key_generation: u64,
    pub currentness_ref: String,
    pub signed: SignedStatement,
    pub standalone_passed: bool,
    pub compatibility_case_explained: bool,
    pub legacy_authoritative: bool,
    pub standalone_authority_admitted: bool,
    pub rollback_available: bool,
    pub non_claim: String,
    pub receipt_blake3: String,
}

#[derive(serde::Serialize)]
struct DetachedSigningMaterial<'a> {
    schema: &'a str,
    consumer: &'a str,
    statement_ref: &'a str,
    public_key_ref: &'a str,
    signature_ref: &'a str,
    signing_policy_ref: &'a str,
    key_handle_ref: &'a str,
    key_purpose: &'a str,
    key_generation: u64,
    currentness_ref: &'a str,
    signed: &'a SignedStatement,
    standalone_passed: bool,
    compatibility_case_explained: bool,
    legacy_authoritative: bool,
    standalone_authority_admitted: bool,
    rollback_available: bool,
    non_claim: &'a str,
}

// r[impl molten.artifact_auth_operational_receipt.identity]
pub fn build_detached_signing_attestation(
    input: &ShellInput<'_>,
    signed: &SignedStatement,
    report: &ShellReport,
) -> molten_node_host::error::Result<DetachedSigningAttestation> {
    let is_standalone_passed = report.dual_run.standalone.as_ref().is_some_and(|decision| decision.passed);
    let compatibility = &report.dual_run.compatibility;
    if report.cryptographic_failure_code.is_some() || !is_standalone_passed || !compatibility.case_explained {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipt requires passing explained standalone evidence",
        ));
    }
    let is_carrier_ref_match =
        report.statement_ref == signed.statement_ref && report.public_key_ref == signed.public_key_ref;
    let is_signature_match =
        report.signature_ref == signed.signature_ref && report.signature_hex == signed.signature_hex;
    if !is_carrier_ref_match || !is_signature_match {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipt shell carrier drift",
        ));
    }
    let mut receipt = DetachedSigningAttestation {
        schema: OPERATIONAL_RECEIPT_SCHEMA.to_string(),
        consumer: OPERATIONAL_RECEIPT_CONSUMER.to_string(),
        statement_ref: signed.statement_ref.clone(),
        public_key_ref: signed.public_key_ref.clone(),
        signature_ref: signed.signature_ref.clone(),
        signing_policy_ref: input.signing_policy_ref.to_string(),
        key_handle_ref: input.handle.handle_ref.clone(),
        key_purpose: input.handle.purpose.as_str().to_string(),
        key_generation: input.handle.generation,
        currentness_ref: input.handle.currentness_evidence_ref.clone(),
        signed: signed.clone(),
        standalone_passed: is_standalone_passed,
        compatibility_case_explained: compatibility.case_explained,
        legacy_authoritative: compatibility.legacy_authoritative,
        standalone_authority_admitted: compatibility.standalone_authority_admitted,
        rollback_available: compatibility.rollback_available,
        non_claim: OPERATIONAL_RECEIPT_NON_CLAIM.to_string(),
        receipt_blake3: String::new(),
    };
    receipt.receipt_blake3 = compute_attestation_digest(&receipt)?;
    validate_detached_signing_attestation(&receipt)?;
    debug_assert!(receipt.legacy_authoritative);
    debug_assert!(!receipt.standalone_authority_admitted);
    Ok(receipt)
}

// r[impl molten.artifact_auth_operational_receipt.identity]
pub fn validate_detached_signing_attestation(
    receipt: &DetachedSigningAttestation,
) -> molten_node_host::error::Result<()> {
    if receipt.schema != OPERATIONAL_RECEIPT_SCHEMA || receipt.consumer != OPERATIONAL_RECEIPT_CONSUMER {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipt schema or consumer mismatch",
        ));
    }
    if receipt.key_generation == 0 || receipt.key_purpose.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipt key state is invalid",
        ));
    }
    for (label, value) in [
        ("statement", receipt.statement_ref.as_str()),
        ("public key", receipt.public_key_ref.as_str()),
        ("signature", receipt.signature_ref.as_str()),
        ("signing policy", receipt.signing_policy_ref.as_str()),
        ("key handle", receipt.key_handle_ref.as_str()),
        ("currentness", receipt.currentness_ref.as_str()),
        ("receipt", receipt.receipt_blake3.as_str()),
    ] {
        require_blake3_ref(LabeledRef { label, value })?;
    }
    if receipt.statement_ref != receipt.signed.statement_ref
        || receipt.public_key_ref != receipt.signed.public_key_ref
        || receipt.signature_ref != receipt.signed.signature_ref
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipt carrier refs drifted",
        ));
    }
    let public_key = iroh::PublicKey::from_str(&receipt.signed.public_key).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("artifact-auth operational receipt public key is malformed")
    })?;
    let pk_ref = molten_preserves_shell::content_ref_from_bytes(public_key.as_bytes());
    let sig_ref = molten_preserves_shell::content_ref_from_bytes(&receipt.signed.signature_bytes);
    let sig_hex = bytes_to_lower_hex(&receipt.signed.signature_bytes);
    for (label, observed, expected) in [
        ("public key", receipt.signed.public_key_ref.as_str(), pk_ref.as_str()),
        ("signature", receipt.signed.signature_ref.as_str(), sig_ref.as_str()),
        ("signature hex", receipt.signed.signature_hex.as_str(), sig_hex.as_str()),
    ] {
        require_carrier(CarrierDigestCheck {
            label,
            observed,
            expected,
        })?;
    }
    let has_valid_authority =
        receipt.standalone_passed && receipt.compatibility_case_explained && receipt.legacy_authoritative;
    let has_valid_boundary = !receipt.standalone_authority_admitted
        && receipt.rollback_available
        && receipt.non_claim == OPERATIONAL_RECEIPT_NON_CLAIM;
    if !has_valid_authority || !has_valid_boundary {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipt authority boundary drifted",
        ));
    }
    require_carrier(CarrierDigestCheck {
        label: "receipt",
        observed: &receipt.receipt_blake3,
        expected: &compute_attestation_digest(receipt)?,
    })?;
    debug_assert_eq!(receipt.schema, OPERATIONAL_RECEIPT_SCHEMA);
    debug_assert!(receipt.legacy_authoritative && !receipt.standalone_authority_admitted);
    Ok(())
}

// r[impl molten.artifact_auth_operational_receipt.persistence]
pub fn receipt_path(
    statement_ref: &str,
) -> molten_node_host::error::Result<molten_node_host::node_state::RelativePath> {
    require_blake3_ref(LabeledRef {
        label: "statement",
        value: statement_ref,
    })?;
    let digest = statement_ref.strip_prefix("blake3:").ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness("artifact-auth statement ref prefix is invalid")
    })?;
    molten_node_host::node_state::RelativePath::parse(&format!(
        "{OPERATIONAL_RECEIPT_DIR}/{digest}.{OPERATIONAL_RECEIPT_EXTENSION}"
    ))
}

// r[impl molten.artifact_auth_operational_receipt.persistence]
pub fn write_receipt(
    namespace: &molten_node_host::node_state::Scope,
    receipt: &DetachedSigningAttestation,
) -> molten_node_host::error::Result<molten_node_host::node_state::RelativePath> {
    require_receipts_namespace(namespace)?;
    validate_detached_signing_attestation(receipt)?;
    let directory = molten_node_host::node_state::RelativePath::parse(OPERATIONAL_RECEIPT_DIR)?;
    let path = receipt_path(&receipt.statement_ref)?;
    namespace.create_dir_all(&directory)?;
    if namespace.try_exists(&path)? {
        let existing = read_receipt(namespace, &path)?;
        if existing != *receipt {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "artifact-auth operational receipt replacement denied",
            ));
        }
        return Ok(path);
    }
    let bytes = serde_json::to_vec(receipt).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!(
            "artifact-auth receipt serialization failed: {error}"
        ))
    })?;
    namespace.write(&path, &bytes)?;
    let reopened = read_receipt(namespace, &path)?;
    if reopened != *receipt {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipt write verification failed",
        ));
    }
    debug_assert!(!bytes.is_empty());
    debug_assert_eq!(reopened, *receipt);
    Ok(path)
}

// r[impl molten.artifact_auth_operational_receipt.persistence]
pub fn read_receipt(
    namespace: &molten_node_host::node_state::Scope,
    path: &molten_node_host::node_state::RelativePath,
) -> molten_node_host::error::Result<DetachedSigningAttestation> {
    require_receipts_namespace(namespace)?;
    let bytes = namespace.read(path, molten_node_host::node_state::MAX_NODE_STATE_FILE_BYTES)?;
    let receipt = serde_json::from_slice::<DetachedSigningAttestation>(&bytes).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("artifact-auth receipt parsing failed: {error}"))
    })?;
    validate_detached_signing_attestation(&receipt)?;
    Ok(receipt)
}

// r[impl molten.artifact_auth_operational_receipt.replay]
pub fn replay_detached_signing_attestation(
    adapter: &crate::IrohEd25519<'_>,
    namespace: &molten_node_host::node_state::Scope,
    path: &molten_node_host::node_state::RelativePath,
    input: &ShellInput<'_>,
) -> molten_node_host::error::Result<ShellReport> {
    let receipt = read_receipt(namespace, path)?;
    let current = adapter.resolve_or_generate(
        input.handle.purpose,
        input.signing_policy_ref,
        crate::FirstBootKeyGeneration::Disabled,
    )?;
    let handle = &current.handle.handle;
    let is_match = handle.handle_ref == receipt.key_handle_ref
        && handle.generation == receipt.key_generation
        && handle.currentness_evidence_ref == receipt.currentness_ref
        && handle == input.handle
        && receipt.signing_policy_ref == input.signing_policy_ref;
    if !is_match {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipt current key state drifted",
        ));
    }
    let report = evaluate_detached_shell_dual_run(&input.statement, &receipt.signed)?;
    if build_detached_signing_attestation(input, &receipt.signed, &report)? != receipt {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipt replay drifted",
        ));
    }
    debug_assert!(report.dual_run.compatibility.legacy_authoritative);
    debug_assert!(!report.dual_run.compatibility.standalone_authority_admitted);
    Ok(report)
}

fn compute_attestation_digest(receipt: &DetachedSigningAttestation) -> molten_node_host::error::Result<String> {
    let material = DetachedSigningMaterial {
        schema: &receipt.schema,
        consumer: &receipt.consumer,
        statement_ref: &receipt.statement_ref,
        public_key_ref: &receipt.public_key_ref,
        signature_ref: &receipt.signature_ref,
        signing_policy_ref: &receipt.signing_policy_ref,
        key_handle_ref: &receipt.key_handle_ref,
        key_purpose: &receipt.key_purpose,
        key_generation: receipt.key_generation,
        currentness_ref: &receipt.currentness_ref,
        signed: &receipt.signed,
        standalone_passed: receipt.standalone_passed,
        compatibility_case_explained: receipt.compatibility_case_explained,
        legacy_authoritative: receipt.legacy_authoritative,
        standalone_authority_admitted: receipt.standalone_authority_admitted,
        rollback_available: receipt.rollback_available,
        non_claim: &receipt.non_claim,
    };
    let bytes = serde_json::to_vec(&material)
        .map_err(|e| molten_node_host::error::Failure::invalid_harness(format!("receipt hash: {e}")))?;
    let digest = molten_preserves_shell::content_ref_from_bytes(&bytes);
    debug_assert!(!bytes.is_empty() && digest.starts_with("blake3:"));
    debug_assert!(digest.len() > 7);
    Ok(digest)
}
