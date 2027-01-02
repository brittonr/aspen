use std::str::FromStr;

mod operational;

pub use operational::DetachedSigningAttestation;
pub use operational::build_detached_signing_attestation;
pub use operational::read_receipt;
pub use operational::receipt_path;
pub use operational::replay_detached_signing_attestation;
pub use operational::validate_detached_signing_attestation;
pub use operational::write_receipt;

const HEX_DIGIT_COUNT: usize = 16;
const HEX_DIGITS: &[u8; HEX_DIGIT_COUNT] = b"0123456789abcdef";
const BITS_PER_NIBBLE: u32 = 4;
const LOW_NIBBLE_MASK: u8 = 0x0f;
const HEX_CHARS_PER_BYTE: usize = 2;

#[derive(Debug, Clone, Copy)]
pub struct ShellInput<'a> {
    pub statement: molten_core::fabric_crypto_identity::ArtifactAuthStatementInput<'a>,
    pub handle: &'a molten_core::fabric_crypto_identity::OpaqueKeyHandle,
    pub signing_policy_ref: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedStatement {
    pub statement_ref: String,
    pub public_key: String,
    pub public_key_ref: String,
    pub signature_ref: String,
    pub signature_hex: String,
    pub signature_bytes: Vec<u8>,
}

#[cfg(test)]
impl SignedStatement {
    pub(crate) fn replace_signature_bytes_for_test(&mut self, signature_bytes: Vec<u8>) {
        self.signature_ref = molten_preserves_shell::content_ref_from_bytes(&signature_bytes);
        self.signature_hex = bytes_to_lower_hex(&signature_bytes);
        self.signature_bytes = signature_bytes;
    }

    pub(crate) fn replace_public_key_for_test(&mut self, public_key: iroh::PublicKey) {
        self.public_key_ref = molten_preserves_shell::content_ref_from_bytes(public_key.as_bytes());
        self.public_key = public_key.to_string();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellReport {
    pub statement_ref: String,
    pub public_key_ref: String,
    pub signature_ref: String,
    pub signature_hex: String,
    pub cryptographic_failure_code: Option<String>,
    pub dual_run: molten_core::fabric_crypto_identity::ArtifactAuthReport,
}

// r[impl molten.artifact_auth_shell.exact_verification]
// r[impl molten.artifact_auth_shell.evidence]
pub fn sign_for_dual_run(
    adapter: &super::IrohEd25519<'_>,
    input: &ShellInput<'_>,
) -> molten_node_host::error::Result<SignedStatement> {
    admit_signing_input(input)?;
    let statement = map_statement(&input.statement)?;
    let signed = adapter.sign_artifact_auth_statement(input.handle, &statement, input.signing_policy_ref)?;
    let public_key = iroh::PublicKey::from_str(&signed.public_key).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("artifact-auth signer returned a malformed public key")
    })?;
    let statement_bytes = artifact_auth_core::canonical_statement_bytes(&statement).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("artifact-auth statement is not canonicalizable")
    })?;
    let result = SignedStatement {
        statement_ref: molten_preserves_shell::content_ref_from_bytes(&statement_bytes),
        public_key: signed.public_key,
        public_key_ref: molten_preserves_shell::content_ref_from_bytes(public_key.as_bytes()),
        signature_ref: molten_preserves_shell::content_ref_from_bytes(&signed.signature_bytes),
        signature_hex: bytes_to_lower_hex(&signed.signature_bytes),
        signature_bytes: signed.signature_bytes,
    };
    debug_assert_eq!(result.signature_bytes.len(), artifact_auth_ed25519::ED25519_SIGNATURE_BYTES);
    debug_assert_eq!(result.signature_hex.len(), result.signature_bytes.len().saturating_mul(HEX_CHARS_PER_BYTE));
    Ok(result)
}

// r[impl molten.artifact_auth_shell.exact_verification]
// r[impl molten.artifact_auth_shell.evidence]
// r[impl molten.artifact_auth_shell.authority]
pub fn evaluate_detached_shell_dual_run(
    input: &molten_core::fabric_crypto_identity::ArtifactAuthStatementInput<'_>,
    signed: &SignedStatement,
) -> molten_node_host::error::Result<ShellReport> {
    let statement = map_statement(input)?;
    let statement_bytes = artifact_auth_core::canonical_statement_bytes(&statement).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("artifact-auth statement is not canonicalizable")
    })?;
    require_carrier(CarrierDigestCheck {
        label: "statement",
        observed: &signed.statement_ref,
        expected: &molten_preserves_shell::content_ref_from_bytes(&statement_bytes),
    })?;
    let public_key = iroh::PublicKey::from_str(&signed.public_key).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("artifact-auth carrier public key is malformed")
    })?;
    require_carrier(CarrierDigestCheck {
        label: "public key",
        observed: &signed.public_key_ref,
        expected: &molten_preserves_shell::content_ref_from_bytes(public_key.as_bytes()),
    })?;
    require_carrier(CarrierDigestCheck {
        label: "signature",
        observed: &signed.signature_ref,
        expected: &molten_preserves_shell::content_ref_from_bytes(&signed.signature_bytes),
    })?;
    require_carrier(CarrierDigestCheck {
        label: "signature hex",
        observed: &signed.signature_hex,
        expected: &bytes_to_lower_hex(&signed.signature_bytes),
    })?;
    let cryptographic =
        artifact_auth_ed25519::verify_statement(&statement, public_key.as_bytes(), &signed.signature_bytes);
    let cryptographic_failure_code = cryptographic.failure_code.clone();
    let dual_run = molten_core::fabric_crypto_identity::evaluate_artifact_auth_dual_run(
        &molten_core::fabric_crypto_identity::ArtifactAuthObservation {
            profile: input.profile,
            request: input.request,
            producer_id: input.producer_id,
            key_id: input.key_id,
            currentness_ref: input.currentness_ref,
            standalone_cryptographic: cryptographic,
        },
    );
    let result = ShellReport {
        statement_ref: signed.statement_ref.clone(),
        public_key_ref: signed.public_key_ref.clone(),
        signature_ref: signed.signature_ref.clone(),
        signature_hex: signed.signature_hex.clone(),
        cryptographic_failure_code,
        dual_run,
    };
    debug_assert!(result.dual_run.compatibility.legacy_authoritative);
    debug_assert!(!result.dual_run.compatibility.standalone_authority_admitted);
    Ok(result)
}

fn admit_signing_input(input: &ShellInput<'_>) -> molten_node_host::error::Result<()> {
    let request = input.statement.request;
    let legacy = molten_core::fabric_crypto_identity::evaluate_verification(input.statement.profile, request);
    if legacy.kind != molten_core::fabric_crypto_identity::VerificationDecisionKind::Accept {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth signing requires an accepted legacy observation",
        ));
    }
    if request.signer_generation != input.handle.generation || request.observed.generation != input.handle.generation {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth signing generation does not match the current handle",
        ));
    }
    if request.signer_currentness != input.handle.currentness || !input.handle.currentness.permits_signing() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth signing currentness does not permit the current handle",
        ));
    }
    if input.statement.currentness_ref != input.handle.currentness_evidence_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth signing currentness evidence does not match the current handle",
        ));
    }
    debug_assert_eq!(request.signer_generation, input.handle.generation);
    debug_assert_eq!(request.signer_currentness, input.handle.currentness);
    Ok(())
}

fn map_statement(
    input: &molten_core::fabric_crypto_identity::ArtifactAuthStatementInput<'_>,
) -> molten_node_host::error::Result<artifact_auth_core::ArtifactStatement> {
    molten_core::fabric_crypto_identity::map_artifact_auth_statement(input).map_err(|issues| {
        molten_node_host::error::Failure::invalid_harness(format!(
            "artifact-auth statement mapping failed: {}",
            issues.join(",")
        ))
    })
}

struct CarrierDigestCheck<'a> {
    label: &'a str,
    observed: &'a str,
    expected: &'a str,
}

fn require_carrier(check: CarrierDigestCheck<'_>) -> molten_node_host::error::Result<()> {
    if check.observed != check.expected {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "artifact-auth carrier {} identity mismatch",
            check.label
        )));
    }
    Ok(())
}

fn bytes_to_lower_hex(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len().saturating_mul(HEX_CHARS_PER_BYTE));
    for byte in bytes {
        let high = usize::from(byte >> BITS_PER_NIBBLE);
        let low = usize::from(byte & LOW_NIBBLE_MASK);
        encoded.push(char::from(HEX_DIGITS[high]));
        encoded.push(char::from(HEX_DIGITS[low]));
    }
    debug_assert_eq!(encoded.len(), bytes.len().saturating_mul(HEX_CHARS_PER_BYTE));
    encoded
}
