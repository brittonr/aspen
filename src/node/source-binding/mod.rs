//! Capability-rooted normal-startup evidence. The trust file is operator authority, not evidence.
//!
//! A node admits the runtime output of `molten-nix-source-binding-v2` and measures only its
//! declared runtime closure. The build attestation is verified off-node by
//! [`verify_source_attestation`].
// r[impl molten.audit_f02.real_evidence]
// r[impl molten.startup_binding.refresh]

mod admission;
#[path = "approval/attestation.rs"]
mod attestation;
mod closure;
#[path = "closure-cache.rs"]
mod closure_cache;
mod measure;
mod process;
#[cfg(test)]
#[path = "tests/split-fixture.rs"]
mod split_fixture;
#[cfg(test)]
#[path = "tests/split-tests.rs"]
mod split_tests;
mod store;
#[cfg(test)]
#[path = "tests/tests.rs"]
pub(super) mod tests;

pub use attestation::AttestationInput;
pub use attestation::AttestationVerification;
pub use attestation::verify_source_attestation;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Trust {
    schema: String,
    nix: std::path::PathBuf,
    output: std::path::PathBuf,
    public_key: String,
    selection: molten_core::startup_binding::Selection,
}

impl Trust {
    fn verifier(&self) -> process::Verifier<'_> {
        process::Verifier {
            nix: &self.nix,
            public_key: &self.public_key,
        }
    }
}

/// Evidence from actual source admission, not an activation or authority credential.
pub struct GateValidation {
    pub binding_ref: String,
    pub validation_ref: String,
    pub validation_value: preserves::IOValue,
}

pub fn gate_validation_with_root(root: &crate::node_state::DirectoryRoot) -> crate::error::Result<GateValidation> {
    let source = load(root)?;
    Ok(GateValidation {
        binding_ref: source.binding_ref,
        validation_ref: source.validation_ref,
        validation_value: source.validation_value,
    })
}

/// Strict Octet gate content from the authenticated source binding of the executing candidate.
///
/// Constructed only by source-binding admission (or its `cfg(test)` fixture), so a caller cannot
/// pass a fabricated or caller-supplied gate receipt where authenticated source evidence is
/// required.
// r[impl molten.upgrades.authenticated_source_gate]
#[derive(Debug, Clone)]
pub struct AuthenticatedGate {
    binding_ref: String,
    gate_ref: String,
    gate_value: preserves::IOValue,
    validation_ref: String,
}

impl AuthenticatedGate {
    pub fn binding_ref(&self) -> &str {
        &self.binding_ref
    }

    pub fn gate_ref(&self) -> &str {
        &self.gate_ref
    }

    pub fn gate_value(&self) -> &preserves::IOValue {
        &self.gate_value
    }

    /// Ref of the `node-source-binding-validation-v2` record that admitted the binding.
    pub fn validation_ref(&self) -> &str {
        &self.validation_ref
    }

    fn from_accepted(source: Accepted) -> Self {
        Self {
            binding_ref: source.binding_ref,
            gate_ref: source.gate_ref,
            gate_value: source.gate_value,
            validation_ref: source.validation_ref,
        }
    }

    /// Test-only authenticated gate over the synthetic fixture receipt; no producer is
    /// authenticated.
    #[cfg(test)]
    pub(crate) fn fixture() -> crate::error::Result<Self> {
        tests::fixture().map(Self::from_accepted)
    }

    /// Test-only: replace the admitted gate content to exercise downstream re-validation.
    #[cfg(test)]
    pub(crate) fn with_gate_value_for_tests(mut self, gate_value: preserves::IOValue) -> crate::error::Result<Self> {
        self.gate_ref = crate::preserves_rail::canonical_hash(&gate_value)?;
        self.gate_value = gate_value;
        Ok(self)
    }
}

/// Loads `source-gate-trust.json` from `root` and runs the same authenticated admission as node
/// startup: producer output authentication, executing-binary measurement and produced-gate
/// validation.
pub fn authenticated_gate_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::error::Result<AuthenticatedGate> {
    load(root).map(AuthenticatedGate::from_accepted)
}

/// Authoring-only verification. This cannot construct a current-process startup token.
pub struct SelectedNodeOutputValidation {
    pub binding_ref: String,
    pub expected_startup_validation_ref: String,
    pub selected_output_validation_ref: String,
    pub selected_output_validation_value: preserves::IOValue,
}

pub fn verify_selected_node_output_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::error::Result<SelectedNodeOutputValidation> {
    let selected = admission::load_measured(root, Measurement::SelectedOutput)?;
    let value = crate::preserves_rail::record("node-selected-source-binding-validation-v1", vec![
        crate::preserves_rail::string("selected-output-only-no-current-process-admission"),
        crate::preserves_rail::string(&selected.binding_ref),
        crate::preserves_rail::string(&selected.validation_ref),
        crate::preserves_rail::string(&selected.gate_ref),
    ]);
    Ok(SelectedNodeOutputValidation {
        binding_ref: selected.binding_ref,
        expected_startup_validation_ref: selected.validation_ref,
        selected_output_validation_ref: crate::preserves_rail::canonical_hash(&value)?,
        selected_output_validation_value: value,
    })
}

enum Measurement {
    CurrentProcess,
    SelectedOutput,
}

pub(super) struct Accepted {
    pub(super) binding_ref: String,
    pub(super) gate_ref: String,
    pub(super) gate_value: preserves::IOValue,
    pub(super) validation_ref: String,
    pub(super) validation_value: preserves::IOValue,
}

/// Composes a pure runtime start only after the same authenticated source gate as the daemon.
pub fn start_runtime_with_root(
    root: &crate::node_state::DirectoryRoot,
    mut input: crate::node_runtime::NodeRuntimeStartInput,
) -> crate::error::Result<crate::node_runtime::NodeRuntimeStart> {
    let source = load(root)?;
    let gate = crate::kernel::ValidatedNodeSourceGate {
        binding_ref: source.binding_ref.clone(),
        gate_ref: source.gate_ref.clone(),
        validation_ref: source.validation_ref,
    };
    input.source_gate_receipt_refs = vec![source.gate_ref];
    input.source_gate_receipt_values = vec![source.gate_value];
    input.version_refs = vec![source.binding_ref];
    crate::node_runtime::start_node_runtime_with_source_gate(&input, &gate)
}

pub(super) fn load(root: &crate::node_state::DirectoryRoot) -> crate::error::Result<Accepted> {
    admission::load_measured(root, Measurement::CurrentProcess)
}

/// Only one exact immutable store output can carry a binding or an attestation.
fn validate_output_path(output: &std::path::Path) -> crate::error::Result<()> {
    if output.parent() != Some(std::path::Path::new("/nix/store")) {
        return Err(invalid("source binding must name one exact immutable Nix store output"));
    }
    Ok(())
}

/// One independently selected full public key, never a list or a bare key name.
fn validate_public_key(public_key: &str) -> crate::error::Result<()> {
    if public_key.split_whitespace().count() != 1 || !public_key.contains(':') {
        return Err(invalid("source trust requires one independently selected full public key"));
    }
    Ok(())
}

fn invalid(message: impl Into<String>) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(message)
}
