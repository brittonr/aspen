//! Provenance field validation: canonical refs, ref bounds, trust states, profiles, build params.

use super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.runtime_spine.canonical_content_refs.migration]
pub(super) fn validate_ref(value: &str, context: &str) -> Result<()> {
    crate::refs::validate_content_ref(value).map_err(|error| {
        EvidenceError::invalid(format!("invalid {context}: expected canonical content ref: {}", error.nested()))
    })
}

pub(super) fn validate_refs(refs: &[String], context: &str) -> Result<()> {
    ensure_ref_bound(refs.len(), super::MAX_PROVENANCE_REFS, context)?;
    refs.iter().try_for_each(|reference| validate_ref(reference, context))
}

/// `too many {context}: {len} > {max}` past the bound.
pub(super) fn ensure_ref_bound(len: usize, max: usize, context: &str) -> Result<()> {
    if len <= max {
        Ok(())
    } else {
        Err(EvidenceError::invalid(format!("too many {context}: {len} > {max}")))
    }
}

pub(super) fn validate_trust_state(trust_state: &str) -> Result<()> {
    if matches!(
        trust_state,
        super::TRUST_STATE_UNKNOWN
            | super::TRUST_STATE_SOURCE_KNOWN
            | super::TRUST_STATE_BUILDER_ATTESTED
            | super::TRUST_STATE_REVIEWED
            | super::TRUST_STATE_REPRODUCIBLE_VERIFIED
            | super::TRUST_STATE_SANDBOX_ONLY
            | super::TRUST_STATE_POLICY_TRUSTED
            | super::TRUST_STATE_DENIED
    ) {
        Ok(())
    } else {
        Err(EvidenceError::invalid(format!("invalid provenance trust state `{trust_state}`")))
    }
}

pub(super) fn validate_profile(profile: &str) -> Result<()> {
    if matches!(profile, super::PROFILE_NODE_CONTROL | super::PROFILE_LOCAL_TEST) {
        Ok(())
    } else {
        Err(EvidenceError::invalid(format!("invalid provenance evaluation profile `{profile}`")))
    }
}

pub(super) fn validate_build_params(params: &[BuildParam]) -> Result<()> {
    ensure_ref_bound(params.len(), super::MAX_BUILD_PARAMS, "provenance build params")?;
    for param in params {
        validate_build_param_token(&param.key, "provenance build param key")?;
        validate_build_param_token(&param.value, "provenance build param value")?;
    }
    Ok(())
}

fn validate_build_param_token(value: &str, context: &str) -> Result<()> {
    if value.is_empty() {
        return Err(EvidenceError::invalid(format!("{context} must not be empty")));
    }
    if value.len() > super::MAX_BUILD_PARAM_BYTES {
        return Err(EvidenceError::invalid(format!(
            "{context} is too long: {} > {}",
            value.len(),
            super::MAX_BUILD_PARAM_BYTES
        )));
    }
    if value.contains('\n') || value.contains('\r') {
        return Err(EvidenceError::invalid(format!("{context} must not contain newlines")));
    }
    Ok(())
}
