//! Effect binding receipts and request admission, and handler-profile admission receipts.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::read::*;
use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const HANDLER_PROFILE_ADMISSION_RECEIPT_SCHEMA: &str = "molten.effects.handler-profile-admission-receipt.v1";
const HANDLER_PROFILE_ADMISSION_RECEIPT_FIELD_COUNT: u64 = 12;

// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn effect_binding_receipt_value(input: &EffectBindingReceiptInput) -> Result<PackedValue> {
    validate_decision(&input.decision)?;
    require_ref(&input.manifest_ref, crate::wire::FieldLabel("effect binding manifest ref"))?;
    require_ref(&input.handler_profile_ref, crate::wire::FieldLabel("effect binding profile ref"))?;
    require_ref(&input.request_ref, crate::wire::FieldLabel("effect binding request ref"))?;
    validate_effect_id(&input.effect_id)?;
    validate_operation(&input.operation)?;
    validate_handler_profile(&input.handler_profile)?;
    validate_refs(&input.evidence_refs, "effect binding evidence ref")?;
    debug_assert!(!input.decision.is_empty());
    debug_assert!(!input.effect_id.is_empty());
    Ok(record("effect-binding-receipt-v1", vec![
        string(EFFECT_BINDING_RECEIPT_SCHEMA),
        text_field(crate::wire::RecordTag("decision"), &input.decision),
        text_field(crate::wire::RecordTag("manifest"), &input.manifest_ref),
        record("handler-profile", vec![string(&input.handler_profile_ref), string(&input.handler_profile)]),
        text_field(crate::wire::RecordTag("request"), &input.request_ref),
        record("effect", vec![string(&input.effect_id), string(&input.operation)]),
        strings_field("diagnostics", &input.diagnostics),
        strings_field("evidence", &input.evidence_refs),
        passing_checks(&[
            "effect-manifest-bound",
            "handler-profile-bound",
            "deny-undeclared-effects",
            "content-addressing-is-not-authority",
        ]),
    ]))
}

pub fn parse_effect_binding_receipt(value: &PackedValue) -> Result<EffectBindingReceipt> {
    let fields = fields(value, "effect-binding-receipt-v1", 9)?;
    require_supported_schema(
        &fields[0],
        EFFECT_BINDING_RECEIPT_SCHEMA,
        crate::wire::FieldLabel("effect binding receipt schema"),
    )?;
    let decision = record_text(&fields[1], crate::wire::RecordTag("decision"), "effect binding decision")?;
    validate_decision(&decision)?;
    let handler_profile = super::read::fields(&fields[3], "handler-profile", 2)?;
    let effect = super::read::fields(&fields[5], "effect", 2)?;
    let effect_id = required_text(&effect[0], "effect binding effect id")?;
    let operation = required_text(&effect[1], "effect binding operation")?;
    validate_effect_id(&effect_id)?;
    validate_operation(&operation)?;
    let profile = required_text(&handler_profile[1], "effect binding handler profile")?;
    validate_handler_profile(&profile)?;
    let checks = passed_checks(&fields[8])?;
    require_checks(&checks, &["deny-undeclared-effects"], "effect binding receipt")?;
    debug_assert_eq!(fields.len(), 9);
    debug_assert!(!decision.is_empty());
    Ok(EffectBindingReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        manifest_ref: record_ref(&fields[2], crate::wire::RecordTag("manifest"), "effect binding manifest ref")?,
        handler_profile_ref: required_ref(&handler_profile[0], "effect binding handler profile ref")?,
        request_ref: record_ref(&fields[4], crate::wire::RecordTag("request"), "effect binding request ref")?,
        effect_id,
        operation,
        handler_profile: profile,
        diagnostics: record_texts(&fields[6], "diagnostics")?,
        evidence_refs: record_refs(&fields[7], "evidence")?,
        checks,
        value: value.clone(),
    })
}

/// Binds an effect request to the artifact's manifest and the admitted handler profile; the
/// receipt denies with every mismatch it finds.
pub fn admit_effect_request(
    manifest_value: &PackedValue,
    handler_profile_value: &PackedValue,
    request_value: &PackedValue,
    evidence_refs: &[String],
) -> Result<EffectBindingReceipt> {
    let manifest = parse_effect_manifest(manifest_value)?;
    let handler_profile = parse_handler_profile(handler_profile_value)?;
    let request = parse_effect_request(request_value)?;
    let mut diagnostics = Vec::new();
    if request.artifact_ref != manifest.artifact_ref {
        diagnostics.push(String::from("request artifact does not match manifest artifact"));
    }
    if request.handler_profile != handler_profile.profile {
        diagnostics.push(String::from("request handler profile does not match admitted profile"));
    }
    match declared_effect_for_request(&manifest, &request) {
        Some(effect) => diagnostics.extend(missing_grant_diagnostics(effect, &request)),
        None => diagnostics.push(String::from("effect id or operation is not declared by artifact manifest")),
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!manifest.manifest_ref.is_empty());
    let receipt_value = effect_binding_receipt_value(&EffectBindingReceiptInput {
        decision: String::from(decision),
        manifest_ref: manifest.manifest_ref,
        handler_profile_ref: handler_profile.profile_ref,
        request_ref: request.request_ref,
        effect_id: request.effect_id,
        operation: request.operation,
        handler_profile: request.handler_profile,
        diagnostics,
        evidence_refs: evidence_refs.to_vec(),
    })?;
    parse_effect_binding_receipt(&receipt_value)
}

/// Admits a handler profile for an artifact manifest against the caller's current policy and
/// capability context; the receipt denies with every stale or unsupported binding it finds.
pub fn admit_handler_profile_for_manifest(
    input: HandlerProfileAdmissionInput,
) -> Result<HandlerProfileAdmissionReceipt> {
    let manifest = parse_effect_manifest(&input.manifest)?;
    let profile = parse_handler_profile(&input.handler_profile)?;
    validate_declared_effects(&input.supported_effects)?;
    validate_effect_determinism_class(&input.determinism_class)?;
    validate_effect_replay_class(&input.replay_class)?;
    require_ref(&input.current_policy_ref, crate::wire::FieldLabel("handler profile admission current policy ref"))?;
    require_ref(
        &input.current_capability_context_ref,
        crate::wire::FieldLabel("handler profile admission current capability context ref"),
    )?;
    validate_refs(&input.evidence_refs, "handler profile admission evidence ref")?;
    let diagnostics = handler_profile_admission_diagnostics(&manifest, &profile, HandlerProfileCurrentness {
        supported_effects: &input.supported_effects,
        current_policy_ref: &input.current_policy_ref,
        current_capability_context_ref: &input.current_capability_context_ref,
        evidence_refs: &input.evidence_refs,
    });
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt = HandlerProfileAdmissionReceipt {
        receipt_ref: String::new(),
        decision: String::from(decision),
        manifest_ref: manifest.manifest_ref,
        handler_profile_ref: profile.profile_ref,
        handler_profile: profile.profile,
        supported_effect_count: input.supported_effects.len(),
        determinism_class: input.determinism_class,
        replay_class: input.replay_class,
        policy_ref: input.current_policy_ref,
        capability_context_ref: input.current_capability_context_ref,
        resource_refs: profile.resource_refs,
        diagnostics,
        evidence_refs: input.evidence_refs,
        checks: Vec::from(HANDLER_PROFILE_ADMISSION_CHECKS.map(String::from)),
        value: (),
    };
    let value = handler_profile_admission_receipt_value(&receipt, &input.supported_effects)?;
    let mut receipt = receipt.try_map_value(|()| Ok::<_, KernelError>(value))?;
    receipt.receipt_ref = canonical_hash(&receipt.value);
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert_eq!(receipt.decision == "pass", receipt.diagnostics.is_empty());
    Ok(receipt)
}

pub fn parse_handler_profile_admission_receipt(value: &PackedValue) -> Result<HandlerProfileAdmissionReceipt> {
    let fields = fields(value, "handler-profile-admission-receipt-v1", HANDLER_PROFILE_ADMISSION_RECEIPT_FIELD_COUNT)?;
    let schema_field = "handler profile admission receipt schema";
    require_supported_schema(
        &fields[0],
        HANDLER_PROFILE_ADMISSION_RECEIPT_SCHEMA,
        crate::wire::FieldLabel(schema_field),
    )?;
    let decision = record_text(&fields[1], crate::wire::RecordTag("decision"), "handler profile admission decision")?;
    validate_decision(&decision)?;
    let profile = super::read::fields(&fields[3], "handler-profile", 2)?;
    let policy = super::read::fields(&fields[7], "policy", 2)?;
    let checks = passed_checks(&fields[11])?;
    require_checks(&checks, &["handler-profile-admission-receipt"], "handler profile admission receipt")?;
    debug_assert_eq!(fields.len() as u64, HANDLER_PROFILE_ADMISSION_RECEIPT_FIELD_COUNT);
    debug_assert!(!decision.is_empty());
    Ok(HandlerProfileAdmissionReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        manifest_ref: record_ref(
            &fields[2],
            crate::wire::RecordTag("manifest"),
            "handler profile admission manifest ref",
        )?,
        handler_profile_ref: required_ref(&profile[0], "handler profile admission profile ref")?,
        handler_profile: required_text(&profile[1], "handler profile admission profile")?,
        supported_effect_count: supported_effect_count(&fields[4])?,
        determinism_class: record_text(
            &fields[5],
            crate::wire::RecordTag("determinism"),
            "handler profile determinism class",
        )?,
        replay_class: record_text(&fields[6], crate::wire::RecordTag("replay"), "handler profile replay class")?,
        policy_ref: required_ref(&policy[0], "handler profile admission policy ref")?,
        capability_context_ref: required_ref(&policy[1], "handler profile admission capability context ref")?,
        resource_refs: record_refs(&fields[8], "resources")?,
        diagnostics: record_texts(&fields[9], "diagnostics")?,
        evidence_refs: record_refs(&fields[10], "evidence")?,
        checks,
        value: value.clone(),
    })
}

/// The receipt record of `receipt` (its `value` and `receipt_ref` aside) and the supported effects.
fn handler_profile_admission_receipt_value<V>(
    receipt: &HandlerProfileAdmissionReceipt<V>,
    supported_effects: &[DeclaredEffect],
) -> Result<PackedValue> {
    validate_decision(&receipt.decision)?;
    require_ref(&receipt.manifest_ref, crate::wire::FieldLabel("handler profile admission manifest ref"))?;
    require_ref(&receipt.handler_profile_ref, crate::wire::FieldLabel("handler profile admission profile ref"))?;
    validate_handler_profile(&receipt.handler_profile)?;
    validate_declared_effects(supported_effects)?;
    validate_effect_determinism_class(&receipt.determinism_class)?;
    validate_effect_replay_class(&receipt.replay_class)?;
    require_ref(&receipt.policy_ref, crate::wire::FieldLabel("handler profile admission policy ref"))?;
    require_ref(
        &receipt.capability_context_ref,
        crate::wire::FieldLabel("handler profile admission capability context ref"),
    )?;
    validate_refs(&receipt.resource_refs, "handler profile admission resource ref")?;
    validate_refs(&receipt.evidence_refs, "handler profile admission evidence ref")?;
    debug_assert!(!receipt.decision.is_empty());
    debug_assert!(!receipt.handler_profile.is_empty());
    Ok(record("handler-profile-admission-receipt-v1", vec![
        string(HANDLER_PROFILE_ADMISSION_RECEIPT_SCHEMA),
        text_field(crate::wire::RecordTag("decision"), &receipt.decision),
        text_field(crate::wire::RecordTag("manifest"), &receipt.manifest_ref),
        record("handler-profile", vec![string(&receipt.handler_profile_ref), string(&receipt.handler_profile)]),
        record("supported-effects", vec![sequence(supported_effects.iter().map(declared_effect_value).collect())]),
        text_field(crate::wire::RecordTag("determinism"), &receipt.determinism_class),
        text_field(crate::wire::RecordTag("replay"), &receipt.replay_class),
        record("policy", vec![string(&receipt.policy_ref), string(&receipt.capability_context_ref)]),
        strings_field("resources", &receipt.resource_refs),
        strings_field("diagnostics", &receipt.diagnostics),
        strings_field("evidence", &receipt.evidence_refs),
        passing_checks(&HANDLER_PROFILE_ADMISSION_CHECKS),
    ]))
}

/// The number of `<declared-effect ...>` records in `<supported-effects [...]>`.
fn supported_effect_count(value: &PackedValue) -> Result<usize> {
    let record = fields(value, "supported-effects", 1)?;
    let entries = molten_preserves_core::view::required_sequence_field(&record[0], "supported effects")?;
    entries.iter().try_for_each(|effect| declared_effect_fields(effect).map(|_| ()))?;
    Ok(entries.len())
}
