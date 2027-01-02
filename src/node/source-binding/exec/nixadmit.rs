//! Legacy Nix store output admission, retained closure verification, and validation receipts.

use super::store::Store;

/// Bound for one retained policy, profile or runtime-closure file.
const RETAINED_MAX_BYTES: u64 = 16_777_216;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(in super::super) enum StoreMode {
    /// Use `--store daemon` when the Nix daemon socket exists; otherwise fall back to
    /// `--store local?read-only=true` with `read-only-local-store` for read-only verification.
    #[default]
    Auto,
    /// Strictly require the Nix daemon (`--store daemon`).
    Daemon,
    /// Strictly use the daemon-free read-only local store (`--store local?read-only=true`).
    ReadOnlyLocal,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Trust {
    pub(super) schema: String,
    pub(super) nix: std::path::PathBuf,
    pub(super) output: std::path::PathBuf,
    pub(super) public_key: String,
    pub(super) selection: molten_core::startup_binding::Selection,
    #[serde(default)]
    pub(super) store_mode: StoreMode,
}

impl Trust {
    pub(super) fn verifier(&self) -> super::process::Verifier<'_> {
        super::process::Verifier {
            nix: &self.nix,
            public_key: &self.public_key,
            store_mode: self.store_mode,
            daemon_socket: std::path::Path::new(super::process::DEFAULT_DAEMON_SOCKET),
        }
    }
}

/// Only one exact immutable store output can carry a binding or an attestation.
pub(in super::super) fn validate_output_path(output: &std::path::Path) -> crate::failures::Result<()> {
    if !output.to_str().is_some_and(molten_core::store_path::is_canonical_store_root_entry) {
        return Err(super::invalid(
            "source binding must name one exact immutable store output (/mantle/store or /nix/store)",
        ));
    }
    Ok(())
}

/// One independently selected full public key, never a list or a bare key name.
pub(in super::super) fn validate_public_key(public_key: &str) -> crate::failures::Result<()> {
    if public_key.split_whitespace().count() != 1 || !public_key.contains(':') {
        return Err(super::invalid("source trust requires one independently selected full public key"));
    }
    Ok(())
}

pub(super) fn admit_legacy_nix_trust(
    root: &crate::node_state::DirectoryRoot,
    trust_bytes: &[u8],
    measurement: super::Measurement,
) -> crate::failures::Result<super::Accepted> {
    let trust: super::Trust = serde_json::from_slice(trust_bytes)
        .map_err(|error| super::invalid(format!("source trust selection: {error}")))?;
    validate_trust(&trust)?;
    let store = trust.verifier();
    let output = store.open(&trust.output)?;
    let (binding, binding_ref, profile) = read_retained(&output)?;
    let (artifacts, gate_bytes) = measure_artifacts(&output)?;
    // A node-root cache is not a trust source. Reauthenticate both producer and executing bytes
    // on every start; only the runtime closure's NAR measurement may be cached.
    // r[impl molten.startup_binding.guest_admission]
    let executing_ref = match measurement {
        super::Measurement::CurrentProcess => super::measure::executing_ref()?,
        super::Measurement::SelectedOutput => super::measure::selected_executable_ref(&output)?,
    };
    let output_closure = store.authenticate(&trust.output)?;
    molten_core::startup_binding::admit(&binding, &trust.selection, &molten_core::startup_binding::Observation {
        binding_ref: &binding_ref,
        executing_ref: &executing_ref,
        authenticated_output: true,
        artifacts: &artifacts,
    })
    .map_err(|issue| super::invalid(format!("source binding admission denied: {issue:?}")))?;
    let measured = runtime_closure(&output, &trust.output, profile, &output_closure)?;
    let closure_key = super::closure_cache::key(&output, &trust, profile, super::closure_cache::KeyRefs {
        binding_ref: &binding_ref,
        executing_ref: &executing_ref,
    })?;
    if !super::closure_cache::is_valid(root, &closure_key) {
        super::closure::measure(&store, &measured)?;
        super::closure_cache::record(root, &closure_key);
    }
    let gate_text = std::str::from_utf8(&gate_bytes)
        .map_err(|error| super::invalid(format!("produced gate receipt is not UTF-8: {error}")))?;
    let gate_value = crate::codec::parse_text(gate_text)?;
    let gate_ref = crate::quality::verify_produced_lint_receipt(&gate_value)?;
    debug_assert!(!binding_ref.is_empty());
    debug_assert!(!gate_ref.is_empty());
    accepted(&binding, AcceptedRefs { binding_ref, gate_ref }, gate_value, &executing_ref)
}

/// Parses `binding.json`, selects the closure its producer profile declares, and checks the
/// retained policy, profile and closure bytes against the binding.
pub(super) fn read_retained(
    output: &cap_std::fs::Dir,
) -> crate::failures::Result<(
    molten_core::startup_binding::Binding,
    String,
    &'static molten_core::startup_binding::closure::Profile,
)> {
    let bytes = super::measure::read(output, "binding.json", 65_536)?;
    let binding: molten_core::startup_binding::Binding =
        serde_json::from_slice(&bytes).map_err(|error| super::invalid(format!("source binding: {error}")))?;
    let profile = molten_core::startup_binding::closure::declared(&binding.producer_profile)
        .ok_or_else(|| super::invalid("source binding admission denied: UnsupportedProducer"))?;
    for (path, expected) in [
        ("policy", binding.policy_ref.as_str()),
        ("profile", binding.profile_ref.as_str()),
        (profile.file, binding.dependencies_ref.as_str()),
    ] {
        let retained = super::measure::read(output, path, RETAINED_MAX_BYTES)?;
        if crate::codec::content_ref_from_bytes(&retained) != expected {
            return Err(super::invalid(format!("source binding retained {path} identity mismatch")));
        }
    }
    Ok((binding, crate::codec::content_ref_from_bytes(&bytes), profile))
}

/// The declared closure, checked against its graphs and against the output's signed Nix closure:
/// a reference to an unlisted path, a derivation or the attestation is refused.
// r[impl molten.startup_binding.runtime_closure]
pub(super) fn runtime_closure(
    output: &cap_std::fs::Dir,
    output_path: &std::path::Path,
    profile: &molten_core::startup_binding::closure::Profile,
    output_closure: &[String],
) -> crate::failures::Result<molten_core::startup_binding::closure::Closure> {
    let measured = super::closure::read(output, profile)?;
    molten_core::startup_binding::closure::validate_output_closure(
        &measured,
        &output_path.to_string_lossy(),
        output_closure,
    )
    .map_err(|issue| super::invalid(format!("signed output closure differs from its runtime listing: {issue:?}")))?;
    Ok(measured)
}

fn validate_trust(trust: &super::Trust) -> crate::failures::Result<()> {
    if trust.schema != "molten-node-source-trust-v1" || !trust.nix.is_absolute() {
        return Err(super::invalid("unsupported source trust or non-absolute verifier capability"));
    }
    super::validate_public_key(&trust.public_key)?;
    super::validate_output_path(&trust.output)
}

fn measure_artifacts(
    root: &cap_std::fs::Dir,
) -> crate::failures::Result<(Vec<molten_core::startup_binding::Artifact>, Vec<u8>)> {
    let primary = super::measure::cohort_ref(root, "primary")?;
    let library = super::measure::cohort_ref(root, "library")?;
    let gate = super::measure::read(root, "gate-receipt.preserves", 1_048_576)?;
    let remediation = super::measure::read(root, "remediation-plan.preserves", 1_048_576)?;
    let artifacts = vec![
        molten_core::startup_binding::Artifact {
            role: "primary-cohort".to_string(),
            content_ref: primary,
        },
        molten_core::startup_binding::Artifact {
            role: "library-cohort".to_string(),
            content_ref: library,
        },
        molten_core::startup_binding::Artifact {
            role: "gate-receipt".to_string(),
            content_ref: crate::codec::content_ref_from_bytes(&gate),
        },
        molten_core::startup_binding::Artifact {
            role: "remediation-receipt".to_string(),
            content_ref: crate::codec::content_ref_from_bytes(&remediation),
        },
    ];
    debug_assert_eq!(artifacts.len(), 4);
    debug_assert!(artifacts.iter().all(|artifact| !artifact.content_ref.is_empty()));
    Ok((artifacts, gate))
}

pub(super) struct AcceptedRefs {
    pub(super) binding_ref: String,
    pub(super) gate_ref: String,
}

/// The validation record names the producer profile and the attestation's `provenance_ref`, so
/// evidence can tell which provenance a runtime admission rests on without dereferencing the
/// binding.
// r[impl molten.startup_binding.validation_record]
pub(super) fn accepted(
    binding: &molten_core::startup_binding::Binding,
    refs: AcceptedRefs,
    gate_value: preserves::IOValue,
    executing_ref: &str,
) -> crate::failures::Result<super::Accepted> {
    let validation_value = crate::codec::record("node-source-binding-validation-v2", vec![
        crate::codec::string(&binding.schema),
        crate::codec::string(&binding.producer_profile),
        crate::codec::string(&refs.binding_ref),
        crate::codec::string(executing_ref),
        crate::codec::string(&refs.gate_ref),
        crate::codec::string(&binding.provenance_ref),
    ]);
    let validation_ref = crate::codec::canonical_hash(&validation_value)?;
    Ok(super::Accepted {
        binding_ref: refs.binding_ref,
        gate_ref: refs.gate_ref,
        gate_value,
        validation_ref,
        validation_value,
    })
}
