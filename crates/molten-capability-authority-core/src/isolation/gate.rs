//! Domain-isolated wire-token issuance and admission for [`DevTrustAnchor`] and
//! [`ProductionTrustAnchor`].
// r[impl molten.authority.trust_domain_isolation]

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Inputs for issuing a domain-separated wire token under an anchor.
pub struct TrustTokenIssueInput<'a> {
    pub subject_ref: &'a str,
    pub scope: &'a str,
    pub nonce_ref: &'a str,
    pub expires_at_secs: u64,
}

/// Caller-supplied expected bindings checked at wire-token admission time.
pub struct TrustAdmissionRequest<'a> {
    pub expected_subject_ref: &'a str,
    pub required_scope: &'a str,
    pub now_secs: u64,
}

/// Admission receipt emitted exclusively by [`admit_dev_wire_token`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevAdmissionReceipt {
    pub receipt_schema: &'static str,
    pub trust_label: &'static str,
    pub wire_domain: &'static str,
    pub cluster_id: String,
    pub anchor_ref: String,
    pub subject_ref: String,
    pub scope: String,
    pub nonce_ref: String,
    pub expires_at_secs: u64,
}

/// Admission receipt emitted exclusively by [`admit_production_wire_token`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionAdmissionReceipt {
    pub trust_label: &'static str,
    pub wire_domain: &'static str,
    pub cluster_id: String,
    pub source_binding_ref: String,
    pub committed_policy_ref: String,
    pub anchor_ref: String,
    pub subject_ref: String,
    pub scope: String,
    pub nonce_ref: String,
    pub expires_at_secs: u64,
}

struct AnchorVerifyContext<'a> {
    expected_domain: &'static str,
    expected_prefix: &'static str,
    expected_cluster_id: &'a str,
    anchor_ref: &'a str,
    ca_key_ref: &'a str,
}

/// Admit a wire token against a verified [`ProductionTrustAnchor`].
///
/// Passing a [`DevTrustAnchor`] to production admission fails at compile time:
/// ```compile_fail,E0308
/// use molten_capability_authority_core::isolation::{
///     DevTrustAnchor, TrustAdmissionRequest, admit_production_wire_token,
/// };
/// fn cross_domain_compile_fail(dev: &DevTrustAnchor, token: &str, req: &TrustAdmissionRequest<'_>) {
///     let _ = admit_production_wire_token(dev, token, req);
/// }
/// ```
// r[verify molten.authority.trust_domain_isolation]
pub fn admit_production_wire_token(
    anchor: &ProductionTrustAnchor,
    wire_token: &str,
    request: &TrustAdmissionRequest<'_>,
) -> core::result::Result<ProductionAdmissionReceipt, TrustDomainDenial> {
    let parsed = verify_domain_wire_token(
        wire_token,
        &AnchorVerifyContext {
            expected_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
            expected_prefix: PRODUCTION_TRUST_WIRE_PREFIX,
            expected_cluster_id: anchor.cluster_id(),
            anchor_ref: anchor.anchor_ref(),
            ca_key_ref: anchor.ca_key_ref_internal(),
        },
        request,
    )?;
    debug_assert_eq!(parsed.cluster_id, anchor.cluster_id());
    debug_assert!(parsed.expires_at_secs > request.now_secs);
    Ok(ProductionAdmissionReceipt {
        trust_label: PRODUCTION_RECEIPT_TRUST_LABEL,
        wire_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
        cluster_id: String::from(anchor.cluster_id()),
        source_binding_ref: String::from(anchor.source_binding_ref()),
        committed_policy_ref: String::from(anchor.committed_policy_ref()),
        anchor_ref: String::from(anchor.anchor_ref()),
        subject_ref: String::from(request.expected_subject_ref),
        scope: String::from(request.required_scope),
        nonce_ref: String::from(parsed.nonce_ref),
        expires_at_secs: parsed.expires_at_secs,
    })
}

/// Admit a wire token against a verified [`DevTrustAnchor`].
///
/// Passing a [`ProductionTrustAnchor`] to dev-ephemeral admission fails at compile time:
/// ```compile_fail,E0308
/// use molten_capability_authority_core::isolation::{
///     ProductionTrustAnchor, TrustAdmissionRequest, admit_dev_wire_token,
/// };
/// fn cross_domain_compile_fail(prod: &ProductionTrustAnchor, token: &str, req: &TrustAdmissionRequest<'_>) {
///     let _ = admit_dev_wire_token(prod, token, req);
/// }
/// ```
// r[verify molten.authority.trust_domain_isolation]
pub fn admit_dev_wire_token(
    anchor: &DevTrustAnchor,
    wire_token: &str,
    request: &TrustAdmissionRequest<'_>,
) -> core::result::Result<DevAdmissionReceipt, TrustDomainDenial> {
    let parsed = verify_domain_wire_token(
        wire_token,
        &AnchorVerifyContext {
            expected_domain: DEV_TRUST_WIRE_DOMAIN,
            expected_prefix: DEV_TRUST_WIRE_PREFIX,
            expected_cluster_id: anchor.cluster_id(),
            anchor_ref: anchor.anchor_ref(),
            ca_key_ref: anchor.ca_key_ref_internal(),
        },
        request,
    )?;
    debug_assert_eq!(parsed.cluster_id, anchor.cluster_id());
    debug_assert!(parsed.expires_at_secs > request.now_secs);
    Ok(DevAdmissionReceipt {
        receipt_schema: DEV_EPHEMERAL_RECEIPT_SCHEMA,
        trust_label: DEV_RECEIPT_TRUST_LABEL,
        wire_domain: DEV_TRUST_WIRE_DOMAIN,
        cluster_id: String::from(anchor.cluster_id()),
        anchor_ref: String::from(anchor.anchor_ref()),
        subject_ref: String::from(request.expected_subject_ref),
        scope: String::from(request.required_scope),
        nonce_ref: String::from(parsed.nonce_ref),
        expires_at_secs: parsed.expires_at_secs,
    })
}

pub(super) fn validate_issue_input(input: &TrustTokenIssueInput<'_>) -> core::result::Result<(), TrustDomainDenial> {
    codec::validate_canonical_ref(input.subject_ref, crate::wire::FieldLabel("subject_ref"))?;
    codec::validate_scope(input.scope)?;
    codec::validate_canonical_ref(input.nonce_ref, crate::wire::FieldLabel("nonce_ref"))?;
    if input.expires_at_secs == 0 {
        return Err(TrustDomainDenial::InvalidField("expires_at_secs must be > 0"));
    }
    Ok(())
}

fn verify_domain_wire_token<'a>(
    wire_token: &'a str,
    context: &AnchorVerifyContext<'_>,
    request: &TrustAdmissionRequest<'_>,
) -> core::result::Result<codec::ParsedWireToken<'a>, TrustDomainDenial> {
    codec::validate_canonical_ref(request.expected_subject_ref, crate::wire::FieldLabel("expected_subject_ref"))?;
    codec::validate_scope(request.required_scope)?;
    let parsed = codec::parse_wire_token(wire_token, codec::WireTokenExpectation {
        domain: context.expected_domain,
        prefix: context.expected_prefix,
    })?;
    if parsed.cluster_id != context.expected_cluster_id {
        return Err(TrustDomainDenial::CrossClusterWireToken {
            expected_cluster_id: String::from(context.expected_cluster_id),
            actual_cluster_id: String::from(parsed.cluster_id),
        });
    }
    if request.now_secs >= parsed.expires_at_secs {
        return Err(TrustDomainDenial::TokenExpired {
            expired_at_secs: parsed.expires_at_secs,
            now_secs: request.now_secs,
        });
    }
    let expected_mac = codec::compute_wire_mac(&codec::WireMacInputs {
        wire_domain: context.expected_domain,
        cluster_id: context.expected_cluster_id,
        anchor_ref: context.anchor_ref,
        ca_key_ref: context.ca_key_ref,
        subject_ref: request.expected_subject_ref,
        scope: request.required_scope,
        nonce_ref: parsed.nonce_ref,
        expires_at_secs: parsed.expires_at_secs,
    });
    if !crate::wire::constant_time_eq_str(crate::wire::TextPair {
        left: parsed.digest_blake3,
        right: &expected_mac,
    }) {
        return Err(TrustDomainDenial::DigestVerificationFailed);
    }
    debug_assert_eq!(parsed.cluster_id, context.expected_cluster_id);
    debug_assert!(request.now_secs < parsed.expires_at_secs);
    Ok(parsed)
}
