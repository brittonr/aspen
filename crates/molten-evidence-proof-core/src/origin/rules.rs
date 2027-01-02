//! Provenance field validation: canonical refs, ref bounds, trust states, profiles, build params.

use super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Count bound check for provenance collections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RefBound<'a> {
    pub(super) len: usize,
    pub(super) max: usize,
    pub(super) context: &'a str,
}

// r[impl molten.runtime_spine.canonical_content_refs.migration]
pub(super) fn validate_ref(value: &str, context: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    crate::refs::validate_content_ref(value).map_err(|error| {
        KernelError::invalid(format!(
            "invalid {}: expected canonical content ref: {}",
            context.as_str(),
            error.nested()
        ))
    })
}

pub(super) fn validate_refs(refs: &[String], context: &str) -> Result<()> {
    ensure_ref_bound(RefBound {
        len: refs.len(),
        max: super::MAX_PROVENANCE_REFS,
        context,
    })?;
    refs.iter()
        .try_for_each(|reference| validate_ref(reference, molten_preserves_core::view::FieldLabel(context)))
}

/// `too many {context}: {len} > {max}` past the bound.
pub(super) fn ensure_ref_bound(bound: RefBound<'_>) -> Result<()> {
    if bound.len <= bound.max {
        Ok(())
    } else {
        Err(KernelError::invalid(format!("too many {}: {} > {}", bound.context, bound.len, bound.max)))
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
        Err(KernelError::invalid(format!("invalid provenance trust state `{trust_state}`")))
    }
}

pub(super) fn validate_profile(profile: &str) -> Result<()> {
    if matches!(profile, super::PROFILE_NODE_CONTROL | super::PROFILE_LOCAL_TEST) {
        Ok(())
    } else {
        Err(KernelError::invalid(format!("invalid provenance evaluation profile `{profile}`")))
    }
}

pub(super) fn validate_build_params(params: &[BuildParam]) -> Result<()> {
    ensure_ref_bound(RefBound {
        len: params.len(),
        max: super::MAX_BUILD_PARAMS,
        context: "provenance build params",
    })?;
    for param in params {
        validate_build_param_token(&param.key, molten_preserves_core::view::FieldLabel("provenance build param key"))?;
        validate_build_param_token(
            &param.value,
            molten_preserves_core::view::FieldLabel("provenance build param value"),
        )?;
    }
    Ok(())
}

fn validate_build_param_token(value: &str, context: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    if value.is_empty() {
        return Err(KernelError::invalid(format!("{} must not be empty", context.as_str())));
    }
    if value.len() > super::MAX_BUILD_PARAM_BYTES {
        return Err(KernelError::invalid(format!(
            "{} is too long: {} > {}",
            context.as_str(),
            value.len(),
            super::MAX_BUILD_PARAM_BYTES
        )));
    }
    if value.contains('\n') || value.contains('\r') {
        return Err(KernelError::invalid(format!("{} must not contain newlines", context.as_str())));
    }
    Ok(())
}
