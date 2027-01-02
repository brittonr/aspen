//! Startup admission of the signed runtime output: trust selection, retained inputs, executing
//! bytes, the declared runtime closure, gate cohorts and the Octet receipt.

pub(super) use super::nixadmit::*;

#[derive(serde::Deserialize)]
struct SchemaProbe {
    schema: String,
}

fn is_mantle_trust_v2(trust_bytes: &[u8]) -> bool {
    serde_json::from_slice::<SchemaProbe>(trust_bytes)
        .is_ok_and(|probe| probe.schema == super::crown::MANTLE_TRUST_SCHEMA)
}

pub(super) fn load_measured(
    root: &crate::node_state::DirectoryRoot,
    measurement: super::Measurement,
) -> crate::failures::Result<super::Accepted> {
    load_measured_with_v2_roots(root, measurement, None, &super::crown::types::LiveMantleFs)
}

struct RootTrustPresence {
    has_v2: bool,
    has_legacy_primary: bool,
    has_legacy_gen: bool,
}

fn probe_root_trust_presence(
    root: &crate::node_state::DirectoryRoot,
    current_bin_hash: Option<blake3::Hash>,
) -> crate::failures::Result<RootTrustPresence> {
    let v2_path = crate::node_state::RelativePath::parse(super::crown::SOURCE_GATE_TRUST_V2_FILE)?;
    let has_v2_primary = root.try_exists(&v2_path)?;
    let has_v2_gen = match current_bin_hash {
        Some(hash) => {
            let gen_v2_name = super::crown::admission::generation_keyed_trust_v2_filename(hash);
            root.try_exists(&crate::node_state::RelativePath::parse(&gen_v2_name)?)?
        }
        None => false,
    };
    let legacy_path = crate::node_state::RelativePath::parse(super::crown::SOURCE_GATE_TRUST_FILE)?;
    let has_legacy_primary = root.try_exists(&legacy_path)?;
    let has_legacy_gen = match current_bin_hash {
        Some(hash) => {
            let gen_name = super::crown::generation_keyed_trust_filename(hash);
            root.try_exists(&crate::node_state::RelativePath::parse(&gen_name)?)?
        }
        None => false,
    };
    debug_assert!(!has_v2_gen || current_bin_hash.is_some());
    debug_assert!(!has_legacy_gen || current_bin_hash.is_some());
    Ok(RootTrustPresence {
        has_v2: has_v2_primary || has_v2_gen,
        has_legacy_primary,
        has_legacy_gen,
    })
}

fn try_admit_v2_with_roots(
    root: &crate::node_state::DirectoryRoot,
    context: (Option<blake3::Hash>, super::Measurement, bool),
    injected_v2_roots: Option<&molten_authority_shell::noble_admit::PinnedTrustRootSet>,
    fs: &dyn super::crown::MantleFs,
) -> crate::failures::Result<Option<super::Accepted>> {
    let (current_bin_hash, measurement, has_legacy) = context;
    if let Some(pinned_roots) = injected_v2_roots {
        debug_assert!(injected_v2_roots.is_some());
        return super::crown::admission::admit_root_v2_with_generation_fallback(
            root,
            &super::crown::admission::V2FallbackContext {
                current_bin_hash,
                measurement,
                pinned_roots,
                legacy_rollback_keys: None,
            },
            fs,
        )
        .map(Some);
    }
    match super::crown::admission::load_compiled_pinned_trust_root_set() {
        Ok(compiled_roots) => super::crown::admission::admit_root_v2_with_generation_fallback(
            root,
            &super::crown::admission::V2FallbackContext {
                current_bin_hash,
                measurement,
                pinned_roots: &compiled_roots,
                legacy_rollback_keys: None,
            },
            fs,
        )
        .map(Some),
        Err(compiled_err) => {
            if !has_legacy {
                return Err(compiled_err);
            }
            debug_assert!(has_legacy);
            Ok(None)
        }
    }
}

pub(super) fn load_measured_with_v2_roots(
    root: &crate::node_state::DirectoryRoot,
    measurement: super::Measurement,
    injected_v2_roots: Option<&molten_authority_shell::noble_admit::PinnedTrustRootSet>,
    fs: &dyn super::crown::MantleFs,
) -> crate::failures::Result<super::Accepted> {
    let current_bin_hash = if matches!(measurement, super::Measurement::CurrentProcess) {
        Some(super::measure::executing_hash()?)
    } else {
        None
    };
    let presence = probe_root_trust_presence(root, current_bin_hash)?;
    if presence.has_v2
        && let Some(v2_accepted) = try_admit_v2_with_roots(
            root,
            (current_bin_hash, measurement, presence.has_legacy_primary || presence.has_legacy_gen),
            injected_v2_roots,
            fs,
        )?
    {
        return Ok(v2_accepted);
    }
    if !presence.has_legacy_primary {
        if presence.has_legacy_gen
            && let Some(current_hash) = current_bin_hash
        {
            let trusted_pubkeys = super::crown::load_operator_trusted_ed25519_public_keys()?;
            return super::crown::admission::admit_root_with_generation_fallback(
                root,
                Some(current_hash),
                measurement,
                &trusted_pubkeys,
                fs,
            );
        }
        return Err(super::invalid(format!(
            "missing {} and {}",
            super::crown::SOURCE_GATE_TRUST_V2_FILE,
            super::crown::SOURCE_GATE_TRUST_FILE
        )));
    }
    let legacy_path = crate::node_state::RelativePath::parse(super::crown::SOURCE_GATE_TRUST_FILE)?;
    let trust_bytes = root.read(&legacy_path, 16_384)?;
    debug_assert!(presence.has_legacy_primary);
    debug_assert!(trust_bytes.len() <= 16_384);
    if is_mantle_trust_v2(&trust_bytes) {
        if let Some(current_hash) = current_bin_hash {
            let trusted_pubkeys = super::crown::load_operator_trusted_ed25519_public_keys()?;
            return super::crown::admission::admit_root_with_generation_fallback(
                root,
                Some(current_hash),
                measurement,
                &trusted_pubkeys,
                fs,
            );
        }
        return super::crown::admission::admit_measured(&trust_bytes, measurement);
    }
    super::nixadmit::admit_legacy_nix_trust(root, &trust_bytes, measurement)
}
