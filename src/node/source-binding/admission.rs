//! Startup admission of the signed runtime output: trust selection, retained inputs, executing
//! bytes, the declared runtime closure, gate cohorts and the Octet receipt.

use super::store::Store;

/// Bound for one retained policy, profile or runtime-closure file.
const RETAINED_MAX_BYTES: u64 = 16_777_216;

#[derive(serde::Deserialize)]
struct SchemaProbe {
    schema: String,
}

fn is_mantle_trust_v2(trust_bytes: &[u8]) -> bool {
    serde_json::from_slice::<SchemaProbe>(trust_bytes)
        .is_ok_and(|probe| probe.schema == super::mantle::MANTLE_TRUST_SCHEMA)
}

pub(super) fn load_measured(
    root: &crate::node_state::DirectoryRoot,
    measurement: super::Measurement,
) -> crate::failures::Result<super::Accepted> {
    load_measured_with_v2_roots(root, measurement, None, &super::mantle::types::LiveMantleFs)
}

pub(super) fn load_measured_with_v2_roots(
    root: &crate::node_state::DirectoryRoot,
    measurement: super::Measurement,
    injected_v2_roots: Option<&molten_authority_shell::noble_admit::PinnedTrustRootSet>,
    fs: &dyn super::mantle::MantleFs,
) -> crate::failures::Result<super::Accepted> {
    let current_bin_hash = if matches!(measurement, super::Measurement::CurrentProcess) {
        Some(super::measure::executing_hash()?)
    } else {
        None
    };

    // Prefer canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust.v2.preserves`
    // (and generation-keyed `source-gate-trust.<prefix16>.v2.preserves` on CurrentProcess rollback)
    // verified strictly through `noble-admit-core` + `&PinnedTrustRootSet` without requiring legacy
    // JSON pubkey env/files.
    let v2_path = crate::node_state::RelativePath::parse(super::mantle::SOURCE_GATE_TRUST_V2_FILE)?;
    let has_v2_primary = root.try_exists(&v2_path)?;
    let has_v2_gen = match current_bin_hash {
        Some(hash) => {
            let gen_v2_name = super::mantle::admission::generation_keyed_trust_v2_filename(hash);
            let gen_v2_path = crate::node_state::RelativePath::parse(&gen_v2_name)?;
            root.try_exists(&gen_v2_path)?
        }
        None => false,
    };

    let legacy_path = crate::node_state::RelativePath::parse(super::mantle::SOURCE_GATE_TRUST_FILE)?;
    let has_legacy_primary = root.try_exists(&legacy_path)?;
    let has_legacy_gen = match current_bin_hash {
        Some(hash) => {
            let gen_name = super::mantle::generation_keyed_trust_filename(hash);
            let gen_path = crate::node_state::RelativePath::parse(&gen_name)?;
            root.try_exists(&gen_path)?
        }
        None => false,
    };

    if has_v2_primary || has_v2_gen {
        if let Some(pinned_roots) = injected_v2_roots {
            return super::mantle::admission::admit_root_v2_with_generation_fallback(
                root,
                &super::mantle::admission::V2FallbackContext {
                    current_bin_hash,
                    measurement,
                    pinned_roots,
                    legacy_rollback_keys: None,
                },
                fs,
            );
        }
        match super::mantle::admission::load_compiled_pinned_trust_root_set() {
            Ok(compiled_roots) => {
                return super::mantle::admission::admit_root_v2_with_generation_fallback(
                    root,
                    &super::mantle::admission::V2FallbackContext {
                        current_bin_hash,
                        measurement,
                        pinned_roots: &compiled_roots,
                        legacy_rollback_keys: None,
                    },
                    fs,
                );
            }
            Err(compiled_err) => {
                // If no legacy `.json` rollback file exists alongside `.v2.preserves`, fail closed
                // with the exact compiled-anchor-unavailable error instead of misreporting a missing
                // legacy JSON file.
                if !has_legacy_primary && !has_legacy_gen {
                    return Err(compiled_err);
                }
            }
        }
    }

    if !has_legacy_primary {
        if has_legacy_gen && let Some(current_hash) = current_bin_hash {
            let trusted_pubkeys = super::mantle::load_operator_trusted_ed25519_public_keys()?;
            return super::mantle::admission::admit_root_with_generation_fallback(
                root,
                Some(current_hash),
                measurement,
                &trusted_pubkeys,
                fs,
            );
        }
        return Err(super::invalid(format!(
            "missing {} and {}",
            super::mantle::SOURCE_GATE_TRUST_V2_FILE,
            super::mantle::SOURCE_GATE_TRUST_FILE
        )));
    }
    let trust_bytes = root.read(&legacy_path, 16_384)?;
    if is_mantle_trust_v2(&trust_bytes) {
        // Legacy Mantle v2 JSON fallback requires pinned operator Ed25519 trust roots outside
        // `source-gate-trust.json` and full `.npkg v3` bundle verification inside `fleet_tcb_ca_dir`.
        // On CurrentProcess startup, if `source-gate-trust.json` belongs to another generation (e.g.
        // after rolling back to `$PREV_GEN`), fall back to `source-gate-trust.<b3_prefix16>.json`.
        if let Some(current_hash) = current_bin_hash {
            let trusted_pubkeys = super::mantle::load_operator_trusted_ed25519_public_keys()?;
            return super::mantle::admission::admit_root_with_generation_fallback(
                root,
                Some(current_hash),
                measurement,
                &trusted_pubkeys,
                fs,
            );
        }
        return super::mantle::admission::admit_measured(&trust_bytes, measurement);
    }
    let trust: super::Trust = serde_json::from_slice(&trust_bytes)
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
    let closure_key = super::closure_cache::key(&output, &trust, profile, &binding_ref, &executing_ref)?;
    if !super::closure_cache::is_valid(root, &closure_key) {
        super::closure::measure(&store, &measured)?;
        super::closure_cache::record(root, &closure_key);
    }
    let gate_text = std::str::from_utf8(&gate_bytes)
        .map_err(|error| super::invalid(format!("produced gate receipt is not UTF-8: {error}")))?;
    let gate_value = crate::codec::parse_text(gate_text)?;
    let gate_ref = crate::quality::validate_produced_octet_gate_receipt(&gate_value)?;
    accepted(&binding, binding_ref, gate_ref, gate_value, &executing_ref)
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
    let mut artifacts = Vec::with_capacity(molten_core::startup_binding::REQUIRED_ROLES.len());
    for (role, directory) in [("primary-cohort", "primary"), ("library-cohort", "library")] {
        artifacts.push(molten_core::startup_binding::Artifact {
            role: role.to_string(),
            content_ref: super::measure::cohort_ref(root, directory)?,
        });
    }
    let gate = super::measure::read(root, "gate-receipt.preserves", 1_048_576)?;
    let remediation = super::measure::read(root, "remediation-plan.preserves", 1_048_576)?;
    for (role, bytes) in [("gate-receipt", &gate), ("remediation-receipt", &remediation)] {
        artifacts.push(molten_core::startup_binding::Artifact {
            role: role.to_string(),
            content_ref: crate::codec::content_ref_from_bytes(bytes),
        });
    }
    Ok((artifacts, gate))
}

/// The validation record names the producer profile and the attestation's `provenance_ref`, so
/// evidence can tell which provenance a runtime admission rests on without dereferencing the
/// binding.
// r[impl molten.startup_binding.validation_record]
pub(super) fn accepted(
    binding: &molten_core::startup_binding::Binding,
    binding_ref: String,
    gate_ref: String,
    gate_value: preserves::IOValue,
    executing_ref: &str,
) -> crate::failures::Result<super::Accepted> {
    let validation_value = crate::codec::record("node-source-binding-validation-v2", vec![
        crate::codec::string(&binding.schema),
        crate::codec::string(&binding.producer_profile),
        crate::codec::string(&binding_ref),
        crate::codec::string(executing_ref),
        crate::codec::string(&gate_ref),
        crate::codec::string(&binding.provenance_ref),
    ]);
    let validation_ref = crate::codec::canonical_hash(&validation_value)?;
    Ok(super::Accepted {
        binding_ref,
        gate_ref,
        gate_value,
        validation_ref,
        validation_value,
    })
}
