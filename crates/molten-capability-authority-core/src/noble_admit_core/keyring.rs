//! Non-deserializable [`PinnedTrustRoot`] and [`PinnedTrustRootSet`] trust anchors.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]

use super::check::TrustSignatureVerifier;

/// Domain tag for computing canonical 64-hex [`PinnedTrustRoot`] fingerprints.
pub const PINNED_ROOT_FINGERPRINT_DOMAIN: &str = "aspen.noble-admit.pinned-trust-root.v1";
/// Maximum number of pinned trust roots permitted in a [`PinnedTrustRootSet`].
pub const MAX_PINNED_TRUST_ROOTS: usize = 64;

/// Provenance of a [`PinnedTrustRoot`] anchor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrustAnchorOrigin {
    /// Compiled directly into the TCB binary (`from_compiled_anchor` from `&'static [u8; 32]`).
    CompiledAnchor,
    /// Delegated from an audited store attestation cryptographically verified under a
    /// [`TrustAnchorOrigin::CompiledAnchor`] parent (never raw trust-on-file).
    AttestedStore {
        parent_root_fingerprint: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
        attestation_envelope_digest: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
    },
}

/// Externally pinned TCB trust root for `source-gate-trust` verification.
///
/// Security invariants:
/// - `molten-capability-authority-core` intentionally has no `serde` dependency; if `serde` is ever
///   added to this crate, `PinnedTrustRoot` MUST NEVER implement or derive `serde::Deserialize`
///   (and must retain a `compile_fail` guard).
/// - [`Self::from_compiled_anchor`] requires `&'static [u8; 32]` so runtime or deserialized payload
///   buffers cannot be wrapped as a compiled anchor.
///
/// ```compile_fail
/// use molten_capability_authority_core::noble_admit_core::PinnedTrustRoot;
///
/// fn try_deserialize_untrusted<T: core::str::FromStr>(raw: &str) -> Result<T, T::Err> {
///     raw.parse()
/// }
///
/// let _ = try_deserialize_untrusted::<PinnedTrustRoot>("untrusted-payload");
/// ```
///
/// ```compile_fail
/// use molten_capability_authority_core::noble_admit_core::PinnedTrustRoot;
/// use molten_preserves_core::model::PackedValue;
///
/// fn try_decode_from_preserves<T: TryFrom<PackedValue>>(value: PackedValue) -> Result<T, T::Error> {
///     T::try_from(value)
/// }
///
/// let _ = try_decode_from_preserves::<PinnedTrustRoot>(PackedValue::string("untrusted"));
/// ```
///
/// ```compile_fail
/// use molten_capability_authority_core::noble_admit_core::PinnedTrustRoot;
///
/// fn try_wrap_runtime_payload_key(untrusted_pubkey: [u8; 32]) {
///     let _ = PinnedTrustRoot::from_compiled_anchor("forged", &untrusted_pubkey);
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedTrustRoot {
    anchor_label: alloc::string::String,
    public_key_bytes: [u8; 32],
    fingerprint: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
    origin: TrustAnchorOrigin,
}

impl PinnedTrustRoot {
    /// Constructs a [`PinnedTrustRoot`] bound to a compile-time `'static` TCB trust anchor.
    ///
    /// Requiring `&'static [u8; 32]` prevents callers from wrapping stack/heap bytes extracted from
    /// an untrusted payload. Rejects empty labels and all-zero keys fail-closed.
    pub fn from_compiled_anchor(
        anchor_label: &'static str,
        public_key_bytes: &'static [u8; 32],
    ) -> Result<Self, super::fault::NobleAdmitError> {
        validate_anchor_label(anchor_label)?;
        validate_nonzero_key(public_key_bytes)?;
        let fingerprint = fingerprint_public_key(public_key_bytes);
        Ok(Self {
            anchor_label: alloc::string::String::from(anchor_label),
            public_key_bytes: *public_key_bytes,
            fingerprint,
            origin: TrustAnchorOrigin::CompiledAnchor,
        })
    }

    /// Constructs an attested-store [`PinnedTrustRoot`] only when `attestation_envelope_bytes` is
    /// a valid canonical `kamacite-preserves-packed-canonical-v2` delegation envelope
    /// cryptographically verified with an asymmetric signature scheme under `compiled_parent`
    /// (whose origin MUST be [`TrustAnchorOrigin::CompiledAnchor`]).
    ///
    /// This prevents trust-on-file regressions and symmetric MAC forgery: no unauthenticated file
    /// on disk and no non-asymmetric verifier can construct a [`PinnedTrustRoot`].
    pub fn from_attested_store(
        compiled_parent: &Self,
        attestation_envelope_bytes: &[u8],
        verifier: &impl TrustSignatureVerifier,
    ) -> Result<Self, super::fault::NobleAdmitError> {
        if !verifier.scheme().is_asymmetric() {
            return Err(super::fault::NobleAdmitError::NonAsymmetricSchemeDenied);
        }
        if compiled_parent.origin != TrustAnchorOrigin::CompiledAnchor {
            return Err(super::fault::NobleAdmitError::ParentAnchorNotCompiled);
        }
        let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
            attestation_envelope_bytes,
            molten_preserves_core::kamacite_v2::EnvelopeScope {
                schema_id: super::wire::STORE_ATTESTATION_ENVELOPE_SCHEMA,
                domain_tag: super::wire::STORE_ATTESTATION_ENVELOPE_DOMAIN,
            },
            &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
        )?;
        let claims = super::wire::StoreAnchorAttestationClaims::from_packed(envelope.payload())?;
        if !compiled_parent.matches_public_key(&claims.parent_signer_pubkey) {
            return Err(super::fault::NobleAdmitError::UntrustedSignerRootMismatch {
                expected_root_fingerprint: alloc::string::String::from(compiled_parent.fingerprint_hex()),
                claimed_signer_fingerprint: alloc::string::String::from(
                    fingerprint_public_key(&claims.parent_signer_pubkey).as_hex(),
                ),
            });
        }
        let signing_message = claims.canonical_signing_bytes();
        verifier.verify_against_pinned_root(compiled_parent, &signing_message, &claims.signature)?;

        validate_anchor_label(&claims.store_anchor_label)?;
        validate_nonzero_key(&claims.attested_public_key_bytes)?;
        let fingerprint = fingerprint_public_key(&claims.attested_public_key_bytes);
        debug_assert_eq!(compiled_parent.origin, TrustAnchorOrigin::CompiledAnchor);
        debug_assert!(!claims.store_anchor_label.is_empty());
        Ok(Self {
            anchor_label: claims.store_anchor_label,
            public_key_bytes: claims.attested_public_key_bytes,
            fingerprint,
            origin: TrustAnchorOrigin::AttestedStore {
                parent_root_fingerprint: compiled_parent.fingerprint.clone(),
                attestation_envelope_digest: envelope.envelope_digest().clone(),
            },
        })
    }

    pub fn anchor_label(&self) -> &str {
        &self.anchor_label
    }

    pub fn public_key_bytes(&self) -> &[u8; 32] {
        &self.public_key_bytes
    }

    pub fn fingerprint(&self) -> &molten_preserves_core::kamacite_v2::CanonicalBlake3Hex {
        &self.fingerprint
    }

    pub fn fingerprint_hex(&self) -> &str {
        self.fingerprint.as_hex()
    }

    pub fn origin(&self) -> &TrustAnchorOrigin {
        &self.origin
    }

    /// Constant-time public-key equality check against `candidate`.
    pub fn matches_public_key(&self, candidate: &[u8; 32]) -> bool {
        molten_preserves_core::kamacite_v2::constant_time_eq(&self.public_key_bytes, candidate)
    }
}

/// Non-empty, bounded set of externally pinned [`PinnedTrustRoot`] anchors (non-deserializable).
///
/// Security invariants:
/// - `PinnedTrustRootSet` intentionally does NOT implement `serde::Deserialize`, `FromStr`, or
///   `TryFrom<PackedValue>` and can ONLY be constructed from externally pinned [`PinnedTrustRoot`]
///   instances.
///
/// ```compile_fail
/// use molten_capability_authority_core::noble_admit_core::PinnedTrustRootSet;
///
/// fn try_parse_set<T: core::str::FromStr>(raw: &str) -> Result<T, T::Err> {
///     raw.parse()
/// }
///
/// let _ = try_parse_set::<PinnedTrustRootSet>("untrusted-root-set");
/// ```
///
/// ```compile_fail
/// use molten_capability_authority_core::noble_admit_core::PinnedTrustRootSet;
/// use molten_preserves_core::model::PackedValue;
///
/// fn try_decode_set<T: TryFrom<PackedValue>>(value: PackedValue) -> Result<T, T::Error> {
///     T::try_from(value)
/// }
///
/// let _ = try_decode_set::<PinnedTrustRootSet>(PackedValue::string("untrusted-root-set"));
/// ```
///
/// ```compile_fail
/// use molten_capability_authority_core::noble_admit_core::PinnedTrustRootSet;
///
/// fn try_build_from_raw_bytes(untrusted_keys: Vec<[u8; 32]>) {
///     let _ = PinnedTrustRootSet::from_pinned_roots(untrusted_keys);
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedTrustRootSet {
    roots: alloc::vec::Vec<PinnedTrustRoot>,
}

impl PinnedTrustRootSet {
    /// Builds a validated pinned root set from externally constructed [`PinnedTrustRoot`]s.
    pub fn from_pinned_roots(roots: alloc::vec::Vec<PinnedTrustRoot>) -> Result<Self, super::fault::NobleAdmitError> {
        if roots.is_empty() {
            return Err(super::fault::NobleAdmitError::EmptyPinnedRootSet);
        }
        if roots.len() > MAX_PINNED_TRUST_ROOTS {
            let max_roots = u64::try_from(MAX_PINNED_TRUST_ROOTS).unwrap_or(64);
            return Err(super::fault::NobleAdmitError::PinnedRootSetTooLarge { max_roots });
        }
        Ok(Self { roots })
    }

    /// Constant-time lookup returning the pinned [`PinnedTrustRoot`] matching `claimed_pubkey`.
    ///
    /// Always returns the pinned root instance (never the untrusted input slice).
    pub fn find_matching_root(&self, claimed_pubkey: &[u8; 32]) -> Option<&PinnedTrustRoot> {
        let mut matched: Option<&PinnedTrustRoot> = None;
        for root in &self.roots {
            if root.matches_public_key(claimed_pubkey) {
                matched = Some(root);
            }
        }
        matched
    }

    pub fn roots(&self) -> &[PinnedTrustRoot] {
        &self.roots
    }
}

pub(super) fn fingerprint_public_key(
    public_key_bytes: &[u8; 32],
) -> molten_preserves_core::kamacite_v2::CanonicalBlake3Hex {
    molten_preserves_core::kamacite_v2::domain_blake3_hex(PINNED_ROOT_FINGERPRINT_DOMAIN, public_key_bytes)
}

fn validate_anchor_label(label: &str) -> Result<(), super::fault::NobleAdmitError> {
    if label.trim().is_empty() || label.bytes().any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f) {
        return Err(super::fault::NobleAdmitError::InvalidTrustAnchor(
            "anchor_label must be non-empty printable UTF-8",
        ));
    }
    Ok(())
}

fn validate_nonzero_key(key: &[u8; 32]) -> Result<(), super::fault::NobleAdmitError> {
    let mut or_all = 0_u8;
    for &byte in key {
        or_all |= byte;
    }
    if or_all == 0 {
        return Err(super::fault::NobleAdmitError::InvalidTrustAnchor("public_key_bytes must not be all-zero"));
    }
    Ok(())
}
