//! Effect-profile replay bindings: the manifest, handler profile, and profile admission a replay,
//! transcript, cache, job, or remote execution subject was produced under.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::read::*;
use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const EFFECT_PROFILE_REPLAY_BINDING_SCHEMA: &str = "molten.effects.profile-replay-binding.v1";
const EFFECT_PROFILE_REPLAY_BINDING_FIELD_COUNT: u64 = 11;

// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn bind_effect_profile_evidence(input: EffectProfileReplayBindingInput) -> Result<EffectProfileReplayBinding> {
    validate_effect_profile_integration_kind(&input.integration_kind)?;
    require_ref(&input.subject_ref, crate::wire::FieldLabel("effect profile binding subject ref"))?;
    require_ref(&input.effect_manifest_ref, crate::wire::FieldLabel("effect profile binding manifest ref"))?;
    require_ref(&input.handler_profile_ref, crate::wire::FieldLabel("effect profile binding handler profile ref"))?;
    require_ref(&input.profile_admission_ref, crate::wire::FieldLabel("effect profile binding admission ref"))?;
    let expected_manifest_ref = input.expected_manifest_ref.as_deref();
    require_optional_ref(expected_manifest_ref, "effect profile binding expected manifest ref")?;
    let expected_profile_ref = input.expected_handler_profile_ref.as_deref();
    require_optional_ref(expected_profile_ref, "effect profile binding expected handler profile ref")?;
    require_optional_ref(input.compatibility_ref.as_deref(), "effect profile binding compatibility ref")?;
    validate_refs(&input.evidence_refs, "effect profile binding evidence ref")?;
    let diagnostics = effect_profile_replay_binding_diagnostics(&input);
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let binding = EffectProfileReplayBinding {
        binding_ref: String::new(),
        decision: String::from(decision),
        integration_kind: input.integration_kind,
        subject_ref: input.subject_ref,
        effect_manifest_ref: input.effect_manifest_ref,
        handler_profile_ref: input.handler_profile_ref,
        profile_admission_ref: input.profile_admission_ref,
        compatibility_ref: input.compatibility_ref,
        diagnostics,
        evidence_refs: input.evidence_refs,
        checks: Vec::from(EFFECT_PROFILE_REPLAY_BINDING_CHECKS.map(String::from)),
        value: (),
    };
    let value = effect_profile_binding_value(&binding)?;
    let mut binding = binding.try_map_value(|()| Ok::<_, KernelError>(value))?;
    binding.binding_ref = canonical_hash(&binding.value);
    debug_assert!(!binding.binding_ref.is_empty());
    debug_assert_eq!(binding.decision == "pass", binding.diagnostics.is_empty());
    Ok(binding)
}

pub fn parse_effect_profile_binding(value: &PackedValue) -> Result<EffectProfileReplayBinding> {
    let fields = fields(value, "effect-profile-replay-binding-v1", EFFECT_PROFILE_REPLAY_BINDING_FIELD_COUNT)?;
    let schema_field = "effect profile replay binding schema";
    require_supported_schema(&fields[0], EFFECT_PROFILE_REPLAY_BINDING_SCHEMA, crate::wire::FieldLabel(schema_field))?;
    let decision =
        record_text(&fields[1], crate::wire::RecordTag("decision"), "effect profile replay binding decision")?;
    validate_decision(&decision)?;
    let checks = passed_checks(&fields[10])?;
    require_checks(&checks, &["effect-manifest-ref-bound"], "effect profile replay binding")?;
    debug_assert_eq!(fields.len() as u64, EFFECT_PROFILE_REPLAY_BINDING_FIELD_COUNT);
    debug_assert!(!decision.is_empty());
    Ok(EffectProfileReplayBinding {
        binding_ref: canonical_hash(value),
        decision,
        integration_kind: record_text(
            &fields[2],
            crate::wire::RecordTag("integration"),
            "effect profile integration kind",
        )?,
        subject_ref: record_ref(&fields[3], crate::wire::RecordTag("subject"), "effect profile binding subject ref")?,
        effect_manifest_ref: record_ref(
            &fields[4],
            crate::wire::RecordTag("effect-manifest"),
            "effect profile binding manifest ref",
        )?,
        handler_profile_ref: record_ref(
            &fields[5],
            crate::wire::RecordTag("handler-profile"),
            "effect profile binding profile ref",
        )?,
        profile_admission_ref: record_ref(
            &fields[6],
            crate::wire::RecordTag("profile-admission"),
            "effect profile binding admission ref",
        )?,
        compatibility_ref: record_optional_ref(&fields[7], "compatibility")?,
        diagnostics: record_texts(&fields[8], "diagnostics")?,
        evidence_refs: record_refs(&fields[9], "evidence")?,
        checks,
        value: value.clone(),
    })
}

/// The binding record of `binding`, its `value` and `binding_ref` aside.
fn effect_profile_binding_value<V>(binding: &EffectProfileReplayBinding<V>) -> Result<PackedValue> {
    validate_decision(&binding.decision)?;
    validate_effect_profile_integration_kind(&binding.integration_kind)?;
    require_ref(&binding.subject_ref, crate::wire::FieldLabel("effect profile replay subject ref"))?;
    require_ref(&binding.effect_manifest_ref, crate::wire::FieldLabel("effect profile replay manifest ref"))?;
    require_ref(&binding.handler_profile_ref, crate::wire::FieldLabel("effect profile replay handler profile ref"))?;
    require_ref(&binding.profile_admission_ref, crate::wire::FieldLabel("effect profile replay admission ref"))?;
    require_optional_ref(binding.compatibility_ref.as_deref(), "effect profile replay compatibility ref")?;
    validate_refs(&binding.evidence_refs, "effect profile replay evidence ref")?;
    debug_assert!(!binding.decision.is_empty());
    debug_assert!(!binding.subject_ref.is_empty());
    Ok(record("effect-profile-replay-binding-v1", vec![
        string(EFFECT_PROFILE_REPLAY_BINDING_SCHEMA),
        text_field(crate::wire::RecordTag("decision"), &binding.decision),
        text_field(crate::wire::RecordTag("integration"), &binding.integration_kind),
        text_field(crate::wire::RecordTag("subject"), &binding.subject_ref),
        text_field(crate::wire::RecordTag("effect-manifest"), &binding.effect_manifest_ref),
        text_field(crate::wire::RecordTag("handler-profile"), &binding.handler_profile_ref),
        text_field(crate::wire::RecordTag("profile-admission"), &binding.profile_admission_ref),
        record("compatibility", vec![optional_ref_value(binding.compatibility_ref.as_deref())]),
        strings_field("diagnostics", &binding.diagnostics),
        strings_field("evidence", &binding.evidence_refs),
        passing_checks(&EFFECT_PROFILE_REPLAY_BINDING_CHECKS),
    ]))
}
