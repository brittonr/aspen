//! Retention class profiles: the age window, deletion authority, and capabilities of a class.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassProfileInput {
    pub class_name: String,
    pub minimum_age_seconds: u64,
    pub maximum_age_seconds: Option<u64>,
    pub deletion_authority_ref: String,
    pub policy_refs: Vec<String>,
    pub has_secret_redaction_hook: bool,
    pub has_remote_gc_plan: bool,
    pub can_compact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassProfile {
    pub profile_ref: String,
    pub class_name: String,
    pub minimum_age_seconds: u64,
    pub maximum_age_seconds: Option<u64>,
    pub deletion_authority_ref: String,
    pub policy_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

fn invalid(message: &str) -> crate::failure::KernelError {
    crate::failure::KernelError::invalid_harness(message)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn class_profile_value(input: &ClassProfileInput) -> crate::failure::Result<PackedValue> {
    validate_profile_input(input)?;
    let diagnostics = profile_diagnostics(input)?;
    debug_assert!(!input.policy_refs.is_empty());
    debug_assert!(input.maximum_age_seconds.is_none_or(|max| max >= input.minimum_age_seconds));
    Ok(molten_preserves_core::build::record("retention-class-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_CLASS_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), &input.class_name),
        tagged("minimum-age-seconds", molten_preserves_core::build::u64_value(input.minimum_age_seconds)),
        tagged("maximum-age-seconds", optional_u64_value(input.maximum_age_seconds)),
        tagged_text(molten_preserves_core::view::FieldLabel("deletion-authority"), &input.deletion_authority_ref),
        tagged_texts("policy", &input.policy_refs),
        tagged(
            "capabilities",
            molten_preserves_core::build::sequence(vec![
                tagged_text(
                    molten_preserves_core::view::FieldLabel("secret-redaction-hook"),
                    pass_or_deny(input.has_secret_redaction_hook),
                ),
                tagged_text(
                    molten_preserves_core::view::FieldLabel("remote-gc-plan"),
                    pass_or_deny(input.has_remote_gc_plan),
                ),
                tagged_text(molten_preserves_core::view::FieldLabel("compaction"), pass_or_deny(input.can_compact)),
            ]),
        ),
        tagged_texts("diagnostics", &diagnostics),
        crate::codec::shapes::checks_value(&[
            ("class-known", "pass"),
            ("policy-bound", "pass"),
            ("mutable-name-not-gc-proof", "pass"),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_class_profile(value: &PackedValue) -> crate::failure::Result<ClassProfile> {
    let message = "expected <retention-class-v1 ...>";
    let [
        schema,
        class,
        minimum,
        maximum,
        authority,
        policy,
        _capabilities,
        diagnostics,
        checks,
    ] = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-class-v1"), 9, message)?
    else {
        return Err(invalid(message));
    };
    require_schema(
        schema,
        molten_preserves_core::schema::RETENTION_CLASS_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention class schema"),
    )?;
    let class_name = record_string(class, "class")?;
    let minimum_age_seconds = record_u64(minimum, "minimum-age-seconds")?;
    let maximum_age_seconds = record_optional_u64(maximum, "maximum-age-seconds")?;
    let deletion_authority_ref = record_ref(authority, "deletion-authority")?;
    let policy_refs = record_ref_sequence(policy, "policy")?;
    let diagnostics = record_string_sequence(diagnostics, "diagnostics")?;
    validate_class(&class_name)?;
    require_check(
        &parse_checks(checks)?,
        "mutable-name-not-gc-proof",
        molten_preserves_core::view::FieldLabel("retention class profile"),
    )?;
    debug_assert!(!class_name.is_empty());
    debug_assert!(!deletion_authority_ref.is_empty());
    Ok(ClassProfile {
        profile_ref: molten_preserves_core::build::canonical_hash(value),
        class_name,
        minimum_age_seconds,
        maximum_age_seconds,
        deletion_authority_ref,
        policy_refs,
        diagnostics,
        value: value.clone(),
    })
}

fn profile_diagnostics(input: &ClassProfileInput) -> crate::failure::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    if input.class_name == CLASS_PRIVATE_SECRET_REF && !input.has_secret_redaction_hook {
        push_note(&mut diagnostics, "private-secret-redaction-hook-missing", "retention diagnostics")?;
    }
    if !input.has_remote_gc_plan {
        push_note(&mut diagnostics, "remote-gc-plan-not-declared", "retention diagnostics")?;
    }
    Ok(diagnostics)
}

fn validate_profile_input(input: &ClassProfileInput) -> crate::failure::Result<()> {
    validate_class(&input.class_name)?;
    require_ref(
        &input.deletion_authority_ref,
        molten_preserves_core::view::FieldLabel("retention deletion authority ref"),
    )?;
    validate_refs(&input.policy_refs, "retention class policy ref")?;
    if input.policy_refs.is_empty() {
        return Err(invalid("retention class profile requires policy refs"));
    }
    if input.maximum_age_seconds.is_some_and(|maximum| maximum < input.minimum_age_seconds) {
        return Err(invalid("retention maximum age cannot be below minimum age"));
    }
    Ok(())
}
