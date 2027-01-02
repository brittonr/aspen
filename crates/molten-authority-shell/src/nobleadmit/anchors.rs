use super::*;

/// Canonical filename for `kamacite-preserves-packed-canonical-v2` `source-gate-trust` envelopes.
pub const SOURCE_GATE_TRUST_V2_FILE: &str = "source-gate-trust.v2.preserves";

/// Compile-time TCB Ed25519 trust anchor entry bound strictly to `'static` key bytes.
///
/// Requiring `&'static [u8; 32]` guarantees runtime or deserialized payload buffers cannot be
/// inserted into a compiled trust anchor table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompiledTrustAnchor {
    pub label: &'static str,
    pub ed25519_public_key: &'static [u8; 32],
}

/// Companion generation-keyed `source-gate-trust.<molten_b3_prefix16>.v2.preserves` filename so
/// upgrading `molten` and rolling back to `$PREV_GEN` can coexist cleanly in the same state root.
pub fn generation_keyed_source_gate_trust_v2_filename(
    molten_bin_blake3: &molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
) -> String {
    format!("source-gate-trust.{}.v2.preserves", &molten_bin_blake3.as_hex()[..16])
}

/// Builds a bounded [`PinnedTrustRootSet`] strictly from compile-time `'static`
/// [`CompiledTrustAnchor`] entries, failing closed when `anchors` is empty or exceeds
/// [`MAX_PINNED_TRUST_ROOTS`].
pub fn build_compiled_pinned_trust_root_set(
    anchors: &[CompiledTrustAnchor],
) -> core::result::Result<PinnedTrustRootSet, NobleAdmitError> {
    if anchors.is_empty() {
        return Err(NobleAdmitError::EmptyPinnedRootSet);
    }
    if anchors.len() > MAX_PINNED_TRUST_ROOTS {
        let max_roots = u64::try_from(MAX_PINNED_TRUST_ROOTS).unwrap_or(64);
        return Err(NobleAdmitError::PinnedRootSetTooLarge { max_roots });
    }
    let mut roots = Vec::with_capacity(anchors.len());
    for anchor in anchors {
        roots.push(PinnedTrustRoot::from_compiled_anchor(anchor.label, anchor.ed25519_public_key)?);
    }
    PinnedTrustRootSet::from_pinned_roots(roots)
}

/// Builds a bounded [`PinnedTrustRootSet`] from compile-time [`CompiledTrustAnchor`] parents plus
/// optional canonical store-anchor delegation envelopes cryptographically verified under those
/// compiled parents via Ed25519 `verify_strict`.
pub fn build_pinned_trust_root_set_with_attested_stores(
    compiled_anchors: &[CompiledTrustAnchor],
    attested_store_envelopes: &[&[u8]],
) -> core::result::Result<PinnedTrustRootSet, NobleAdmitError> {
    let compiled_set = build_compiled_pinned_trust_root_set(compiled_anchors)?;
    let total = compiled_set.roots().len().saturating_add(attested_store_envelopes.len());
    if total > MAX_PINNED_TRUST_ROOTS {
        let max_roots = u64::try_from(MAX_PINNED_TRUST_ROOTS).unwrap_or(64);
        return Err(NobleAdmitError::PinnedRootSetTooLarge { max_roots });
    }
    let mut roots = Vec::with_capacity(total);
    roots.extend_from_slice(compiled_set.roots());
    for &envelope_bytes in attested_store_envelopes {
        let mut verified_child: Option<PinnedTrustRoot> = None;
        let mut last_error: Option<NobleAdmitError> = None;
        for parent in compiled_set.roots() {
            match verify_attested_store_root_ed25519(parent, envelope_bytes) {
                Ok(child) => {
                    verified_child = Some(child);
                    break;
                }
                Err(error) => {
                    last_error = Some(error);
                }
            }
        }
        let Some(child) = verified_child else {
            return Err(last_error.unwrap_or(NobleAdmitError::EmptyPinnedRootSet));
        };
        roots.push(child);
    }
    debug_assert_eq!(roots.len(), total);
    debug_assert!(roots.len() <= MAX_PINNED_TRUST_ROOTS);
    PinnedTrustRootSet::from_pinned_roots(roots)
}
