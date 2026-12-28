use super::*;

mod admission;
mod core;
mod currentness;
mod hot_reload;
mod nonce_state_view;
mod properties;

/// Admission with caller-held principal and current keys, independent of the context's fields.
fn admit_as(
    context_value: &IoValue,
    expected_principal_ref: &str,
    current_key_refs: &[String],
    requested_capability: &str,
    requested_scope: &str,
    logical_time: u64,
    revocation_values: &[IoValue],
) -> Result<Admission> {
    admit_authority(AuthorityAdmissionInput {
        context_value,
        expected_principal_ref,
        requested_capability,
        requested_scope,
        logical_time,
        minimum_epoch: molten_capability_authority_core::delegation::AUTHORITY_DEFAULT_GRANT_EPOCH,
        current_key_refs,
        revocation_values,
    })
}

/// Admission whose caller observes the shared test key `ref_for("key")` as current.
fn admit_with_key(
    context_value: &IoValue,
    expected_principal_ref: &str,
    requested_capability: &str,
    requested_scope: &str,
    logical_time: u64,
    revocation_values: &[IoValue],
) -> Result<Admission> {
    let current_key_refs = [ref_for("key")];
    admit_as(
        context_value,
        expected_principal_ref,
        &current_key_refs,
        requested_capability,
        requested_scope,
        logical_time,
        revocation_values,
    )
}

fn scoped_context(subject: &str, key_refs: &[String], not_before: Option<u64>, expires_at: Option<u64>) -> IoValue {
    context_value(ContextValueInput {
        subject_ref: subject,
        capabilities: &[Capability {
            capability: "read".to_string(),
            scope: "catalog:public".to_string(),
            attenuation: "scoped".to_string(),
        }],
        delegation_refs: &[],
        not_before,
        expires_at,
        revocation_refs: &[],
        key_refs,
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("context")
}

fn receipt_diagnostics(admission: &Admission) -> String {
    molten_preserves_shell::to_text(&admission.receipt.value).expect("receipt text")
}

fn ref_for(label: &str) -> String {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("authority-test-ref", vec![
        molten_preserves_shell::string(label),
    ]))
    .expect("test ref")
}
