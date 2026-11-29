//! Canonical guest-execution receipt. It retains every admitted input so a later status readback
//! reruns the same pure admission instead of trusting the stored summary.

use preserves::ValueImpl as _;

const ABSENT_LABEL: &str = "absent";
const FIXED_FIELDS: usize = 9;
const RETAINED_FIELDS: usize = FIXED_FIELDS + super::INTERPRETED_ROLES.len() + 1;

fn summary(
    expected: &super::ExpectedGuestExecution,
    inputs: &super::GuestInputs,
    admitted: &super::Admitted,
) -> serde_json::Value {
    let bundle = &admitted.bundle;
    let signature_bound: Vec<_> = bundle
        .artifacts
        .iter()
        .filter(|artifact| !super::INTERPRETED_ROLES.contains(&artifact.role.as_str()))
        .map(|artifact| {
            serde_json::json!({
                "role": artifact.role, "name": artifact.name, "digest": artifact.digest, "bytes": artifact.bytes,
            })
        })
        .collect();
    let measured: Vec<&str> =
        super::INTERPRETED_ROLES.into_iter().filter(|role| inputs.members.contains_key(*role)).collect();
    serde_json::json!({
        "schema": super::GUEST_RECEIPT_SCHEMA,
        "evidence_class": "guest-execution", "claim": bundle.claim, "authority": false,
        "producer": expected.producer,
        "bundle_schema": bundle.schema, "signature_namespace": super::SIGNATURE_NAMESPACE,
        "campaign_id": expected.campaign_id, "key_class": super::EXPERIMENTAL_KEY_CLASS,
        "campaign_public_key": expected.campaign_public_key, "trust_ref": admitted.trust_ref,
        "expected_digest": super::identity::raw_digest(inputs.expected.as_bytes()),
        "bundle_digest": super::identity::raw_digest(inputs.bundle.as_bytes()),
        "execution_ref": bundle.execution_ref, "sources_ref": bundle.sources_ref,
        "cohort_ref": bundle.cohort_ref, "oracle_ref": bundle.oracle_ref, "history_ref": bundle.history_ref,
        "profile_ref": admitted.profile_ref, "workload_profile_ref": admitted.workload_profile_ref,
        "boundary_ref": bundle.boundary_ref, "closure": admitted.closure,
        "molten_measured_roles": measured, "signature_bound_artifacts": signature_bound,
        "observer": admitted.observer, "run": admitted.run, "faults": admitted.faults,
        "verdict": bundle.verdict, "violations": admitted.history.violations,
        "molten_projection_violations": admitted.molten_violations,
        "replay": admitted.replay,
        "status": super::replay::status(&bundle.verdict),
        "scope": "one bounded three-guest KVM campaign under disposable experimental trust; signature-bound artifacts are not re-measured by Molten",
        "producer_non_claims": bundle.non_claims,
        "non_claims": super::GUEST_RECEIPT_NON_CLAIMS,
    })
}

pub(super) fn encode(
    expected: &super::ExpectedGuestExecution,
    inputs: &super::GuestInputs,
    admitted: &super::Admitted,
) -> Result<super::ImportedGuest, super::ImportIssue> {
    let summary = crate::live_reliability::checker::canonical_value(&summary(expected, inputs, admitted))
        .map_err(|_| super::ImportIssue::Bounds)?;
    let value = crate::preserves_rail::record(super::GUEST_RECEIPT_RECORD_LABEL, vec![summary, retained(inputs)]);
    let packed = crate::codec::canonical_bytes(&value).map_err(|_| super::ImportIssue::Bounds)?;
    if u64::try_from(packed.len()).map_err(|_| super::ImportIssue::Bounds)? > super::MAX_GUEST_RECEIPT_BYTES {
        return Err(super::ImportIssue::Bounds);
    }
    crate::preserves_rail::packed_bounds::preflight(&packed, crate::preserves_rail::packed_bounds::MAX_VALUE_TOKENS)
        .map_err(|_| super::ImportIssue::Bounds)?;
    Ok(super::ImportedGuest {
        receipt_ref: crate::preserves_rail::content_ref_from_bytes(&packed),
        value,
        status: super::replay::status(&admitted.bundle.verdict).into(),
        verdict: admitted.bundle.verdict.clone(),
        replay_class: admitted.replay.class.clone(),
        execution_ref: admitted.bundle.execution_ref.clone(),
    })
}

fn optional(text: Option<&String>) -> preserves::IOValue {
    match text {
        Some(text) => crate::preserves_rail::string(text),
        None => crate::preserves_rail::record(ABSENT_LABEL, Vec::new()),
    }
}

fn retained(inputs: &super::GuestInputs) -> preserves::IOValue {
    let mut fields = Vec::with_capacity(RETAINED_FIELDS);
    for text in [
        &inputs.expected,
        &inputs.closure_manifest,
        &inputs.closure_signature,
        &inputs.closure_public_key,
        &inputs.trust,
        &inputs.trust_signature,
        &inputs.bundle,
        &inputs.bundle_signature,
        &inputs.sources,
    ] {
        fields.push(crate::preserves_rail::string(text));
    }
    for role in super::INTERPRETED_ROLES {
        fields.push(optional(inputs.members.get(role)));
    }
    fields.push(optional(inputs.replay_verdict.as_ref()));
    crate::preserves_rail::record(super::GUEST_INPUTS_RECORD_LABEL, fields)
}

/// Recover the retained inputs of a stored guest-execution receipt for revalidation.
pub fn retained_inputs(receipt: &preserves::IOValue) -> Result<super::GuestInputs, super::ImportIssue> {
    let fields = receipt
        .collect_simple_record(super::GUEST_RECEIPT_RECORD_LABEL, Some(2))
        .ok_or(super::ImportIssue::Receipt)?;
    let retained = fields[1]
        .collect_simple_record(super::GUEST_INPUTS_RECORD_LABEL, Some(RETAINED_FIELDS))
        .ok_or(super::ImportIssue::Receipt)?;
    let mut texts = Vec::with_capacity(RETAINED_FIELDS);
    for index in 0..RETAINED_FIELDS {
        let field = &retained[index];
        let text = match field.as_string() {
            Some(text) => Some(text.to_string()),
            None if field.collect_simple_record(ABSENT_LABEL, Some(0)).is_some() => None,
            None => return Err(super::ImportIssue::Receipt),
        };
        texts.push(text);
    }
    let mut texts = texts.into_iter();
    let mut required = || texts.next().flatten().ok_or(super::ImportIssue::Receipt);
    let mut inputs = super::GuestInputs {
        expected: required()?,
        closure_manifest: required()?,
        closure_signature: required()?,
        closure_public_key: required()?,
        trust: required()?,
        trust_signature: required()?,
        bundle: required()?,
        bundle_signature: required()?,
        sources: required()?,
        members: std::collections::BTreeMap::new(),
        replay_verdict: None,
    };
    for role in super::INTERPRETED_ROLES {
        if let Some(text) = texts.next().ok_or(super::ImportIssue::Receipt)? {
            inputs.members.insert(role.to_owned(), text);
        }
    }
    inputs.replay_verdict = texts.next().ok_or(super::ImportIssue::Receipt)?;
    Ok(inputs)
}
