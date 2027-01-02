//! Verified production trust anchor with private fields and exclusive source-gate loader minting.
// r[impl molten.authority.trust_domain_isolation]

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Inputs validated by [`ProductionTrustLoader::verify_and_mint`] before minting a
/// [`ProductionTrustAnchor`].
pub struct ProductionAnchorInput<'a> {
    pub cluster_id: &'a str,
    pub source_binding_ref: &'a str,
    pub committed_policy_ref: &'a str,
    pub trust_bundle_ref: &'a str,
    pub ca_key_ref: &'a str,
    pub is_signed_source_verified: bool,
}

/// Verified production trust anchor with private fields and a private constructor.
///
/// Direct struct-literal construction outside this module fails at compile time:
/// ```compile_fail,E0451
/// use molten_capability_authority_core::isolation::ProductionTrustAnchor;
/// let _ = ProductionTrustAnchor {
///     cluster_id: String::from("prod-a"),
///     source_binding_ref: String::new(),
///     committed_policy_ref: String::new(),
///     trust_bundle_ref: String::new(),
///     ca_key_ref: String::new(),
///     anchor_ref: String::new(),
/// };
/// ```
///
/// `ProductionTrustAnchor` cannot be converted into [`DevTrustAnchor`]:
/// ```compile_fail,E0308
/// use molten_capability_authority_core::isolation::{DevTrustAnchor, ProductionTrustAnchor};
/// fn illegal_convert(prod: ProductionTrustAnchor) -> DevTrustAnchor {
///     DevTrustAnchor::from(prod)
/// }
/// ```
// r[verify molten.authority.trust_domain_isolation]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionTrustAnchor {
    cluster_id: String,
    source_binding_ref: String,
    committed_policy_ref: String,
    trust_bundle_ref: String,
    ca_key_ref: String,
    anchor_ref: String,
}

/// Exclusive verified constructor namespace for [`ProductionTrustAnchor`].
pub struct ProductionTrustLoader;

impl ProductionTrustLoader {
    /// Validate signed source-gate verification, committed policy, trust bundle, and CA key ref
    /// before minting a [`ProductionTrustAnchor`].
    pub fn verify_and_mint(
        input: &ProductionAnchorInput<'_>,
    ) -> core::result::Result<ProductionTrustAnchor, TrustDomainDenial> {
        if !input.is_signed_source_verified {
            return Err(TrustDomainDenial::UnsignedProductionSourceRejected);
        }
        codec::validate_cluster_slug(input.cluster_id)?;
        codec::validate_canonical_ref(input.source_binding_ref, crate::wire::FieldLabel("source_binding_ref"))?;
        codec::validate_canonical_ref(input.committed_policy_ref, crate::wire::FieldLabel("committed_policy_ref"))?;
        codec::validate_canonical_ref(input.trust_bundle_ref, crate::wire::FieldLabel("trust_bundle_ref"))?;
        codec::validate_canonical_ref(input.ca_key_ref, crate::wire::FieldLabel("ca_key_ref"))?;

        let anchor_ref = codec::compute_anchor_ref(PRODUCTION_TRUST_WIRE_DOMAIN, &[
            input.cluster_id,
            input.source_binding_ref,
            input.committed_policy_ref,
            input.trust_bundle_ref,
            input.ca_key_ref,
        ]);
        Ok(ProductionTrustAnchor::new(input, anchor_ref))
    }
}

impl ProductionTrustAnchor {
    fn new(input: &ProductionAnchorInput<'_>, anchor_ref: String) -> Self {
        Self {
            cluster_id: String::from(input.cluster_id),
            source_binding_ref: String::from(input.source_binding_ref),
            committed_policy_ref: String::from(input.committed_policy_ref),
            trust_bundle_ref: String::from(input.trust_bundle_ref),
            ca_key_ref: String::from(input.ca_key_ref),
            anchor_ref,
        }
    }

    pub(super) fn ca_key_ref_internal(&self) -> &str {
        &self.ca_key_ref
    }

    #[must_use]
    pub fn cluster_id(&self) -> &str {
        &self.cluster_id
    }

    #[must_use]
    pub fn source_binding_ref(&self) -> &str {
        &self.source_binding_ref
    }

    #[must_use]
    pub fn committed_policy_ref(&self) -> &str {
        &self.committed_policy_ref
    }

    #[must_use]
    pub fn trust_bundle_ref(&self) -> &str {
        &self.trust_bundle_ref
    }

    #[must_use]
    pub fn anchor_ref(&self) -> &str {
        &self.anchor_ref
    }

    #[must_use]
    pub const fn wire_domain(&self) -> &'static str {
        PRODUCTION_TRUST_WIRE_DOMAIN
    }

    /// Issue an authenticated production wire token prefixed with [`PRODUCTION_TRUST_WIRE_PREFIX`].
    pub fn issue_wire_token(
        &self,
        input: &TrustTokenIssueInput<'_>,
    ) -> core::result::Result<String, TrustDomainDenial> {
        gate::validate_issue_input(input)?;
        let digest_blake3 = codec::compute_wire_mac(&codec::WireMacInputs {
            wire_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
            cluster_id: &self.cluster_id,
            anchor_ref: &self.anchor_ref,
            ca_key_ref: &self.ca_key_ref,
            subject_ref: input.subject_ref,
            scope: input.scope,
            nonce_ref: input.nonce_ref,
            expires_at_secs: input.expires_at_secs,
        });
        debug_assert!(input.expires_at_secs > 0);
        debug_assert!(!digest_blake3.is_empty());
        Ok(codec::encode_wire_token(&codec::EncodeWireTokenInput {
            wire_prefix: PRODUCTION_TRUST_WIRE_PREFIX,
            cluster_id: &self.cluster_id,
            expires_at_secs: input.expires_at_secs,
            nonce_ref: input.nonce_ref,
            digest_blake3: &digest_blake3,
        }))
    }
}
