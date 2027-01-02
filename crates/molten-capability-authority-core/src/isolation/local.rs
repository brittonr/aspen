//! Verified dev-ephemeral trust anchor with private fields and exclusive CA minting.
// r[impl molten.authority.trust_domain_isolation]

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Inputs validated by [`DevEphemeralCa::verify_and_mint`] before minting a [`DevTrustAnchor`].
pub struct DevEphemeralAnchorInput<'a> {
    pub cluster_id: &'a str,
    pub state_root_ref: &'a str,
    pub keyring_ref: &'a str,
    pub listener_addr: &'a str,
    pub ca_key_ref: &'a str,
}

/// Verified dev-ephemeral trust anchor with private fields and a private constructor.
///
/// Direct struct-literal construction outside this module fails at compile time:
/// ```compile_fail,E0451
/// use molten_capability_authority_core::isolation::DevTrustAnchor;
/// let _ = DevTrustAnchor {
///     cluster_id: String::from("dev-a"),
///     state_root_ref: String::new(),
///     keyring_ref: String::new(),
///     listener_addr: String::from("127.0.0.1:9001"),
///     ca_key_ref: String::new(),
///     anchor_ref: String::new(),
/// };
/// ```
///
/// `DevTrustAnchor` cannot be converted into [`ProductionTrustAnchor`]:
/// ```compile_fail,E0308
/// use molten_capability_authority_core::isolation::{DevTrustAnchor, ProductionTrustAnchor};
/// fn illegal_convert(dev: DevTrustAnchor) -> ProductionTrustAnchor {
///     ProductionTrustAnchor::from(dev)
/// }
/// ```
// r[verify molten.authority.trust_domain_isolation]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevTrustAnchor {
    cluster_id: String,
    state_root_ref: String,
    keyring_ref: String,
    listener_addr: String,
    ca_key_ref: String,
    anchor_ref: String,
}

/// Exclusive verified constructor namespace for [`DevTrustAnchor`].
pub struct DevEphemeralCa;

impl DevEphemeralCa {
    /// Validate isolated dev state root, isolated keyring, loopback-only listener, and CA key ref
    /// before minting a [`DevTrustAnchor`].
    pub fn verify_and_mint(
        input: &DevEphemeralAnchorInput<'_>,
    ) -> core::result::Result<DevTrustAnchor, TrustDomainDenial> {
        codec::validate_cluster_slug(input.cluster_id)?;
        codec::validate_canonical_ref(input.state_root_ref, crate::wire::FieldLabel("state_root_ref"))?;
        codec::validate_canonical_ref(input.keyring_ref, crate::wire::FieldLabel("keyring_ref"))?;
        codec::validate_canonical_ref(input.ca_key_ref, crate::wire::FieldLabel("ca_key_ref"))?;
        if input.state_root_ref == input.keyring_ref {
            return Err(TrustDomainDenial::IsolatedDevStorageRequired);
        }
        codec::validate_dev_loopback_listener(input.listener_addr)?;

        let anchor_ref = codec::compute_anchor_ref(DEV_TRUST_WIRE_DOMAIN, &[
            input.cluster_id,
            input.state_root_ref,
            input.keyring_ref,
            input.listener_addr,
            input.ca_key_ref,
        ]);
        Ok(DevTrustAnchor::new(input, anchor_ref))
    }
}

impl DevTrustAnchor {
    fn new(input: &DevEphemeralAnchorInput<'_>, anchor_ref: String) -> Self {
        Self {
            cluster_id: String::from(input.cluster_id),
            state_root_ref: String::from(input.state_root_ref),
            keyring_ref: String::from(input.keyring_ref),
            listener_addr: String::from(input.listener_addr),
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
    pub fn state_root_ref(&self) -> &str {
        &self.state_root_ref
    }

    #[must_use]
    pub fn keyring_ref(&self) -> &str {
        &self.keyring_ref
    }

    #[must_use]
    pub fn listener_addr(&self) -> &str {
        &self.listener_addr
    }

    #[must_use]
    pub fn anchor_ref(&self) -> &str {
        &self.anchor_ref
    }

    #[must_use]
    pub const fn wire_domain(&self) -> &'static str {
        DEV_TRUST_WIRE_DOMAIN
    }

    /// Issue an authenticated dev-ephemeral wire token prefixed with [`DEV_TRUST_WIRE_PREFIX`].
    pub fn issue_wire_token(
        &self,
        input: &TrustTokenIssueInput<'_>,
    ) -> core::result::Result<String, TrustDomainDenial> {
        gate::validate_issue_input(input)?;
        let digest_blake3 = codec::compute_wire_mac(&codec::WireMacInputs {
            wire_domain: DEV_TRUST_WIRE_DOMAIN,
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
            wire_prefix: DEV_TRUST_WIRE_PREFIX,
            cluster_id: &self.cluster_id,
            expires_at_secs: input.expires_at_secs,
            nonce_ref: input.nonce_ref,
            digest_blake3: &digest_blake3,
        }))
    }
}
