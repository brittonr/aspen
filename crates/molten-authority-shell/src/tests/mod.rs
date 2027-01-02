use super::*;

mod admission;
mod core;
mod currentness;
mod hotreload;
mod noncestate;
mod properties;

#[derive(Clone, Copy)]
struct TestAdmit<'a> {
    context_value: &'a IoValue,
    expected_principal_ref: &'a str,
    requested_capability: &'a str,
    requested_scope: &'a str,
    logical_time: u64,
    revocation_values: &'a [IoValue],
}

impl<'a> TestAdmit<'a> {
    fn for_principal(context_value: &'a IoValue, expected_principal_ref: &'a str) -> Self {
        Self {
            context_value,
            expected_principal_ref,
            requested_capability: "read",
            requested_scope: "catalog:public",
            logical_time: 1,
            revocation_values: &[],
        }
    }

    fn capability(mut self, requested_capability: &'a str) -> Self {
        self.requested_capability = requested_capability;
        self
    }

    fn scope(mut self, requested_scope: &'a str) -> Self {
        self.requested_scope = requested_scope;
        self
    }

    fn at(mut self, logical_time: u64) -> Self {
        self.logical_time = logical_time;
        self
    }

    fn with_revocations(mut self, revocation_values: &'a [IoValue]) -> Self {
        self.revocation_values = revocation_values;
        self
    }
}

/// Admission with caller-held principal and current keys, independent of the context's fields.
fn admit_as(current_key_refs: &[String], req: TestAdmit<'_>) -> Result<Admission> {
    admit_context(ContextAdmissionInput {
        context_value: req.context_value,
        expected_principal_ref: req.expected_principal_ref,
        requested_capability: req.requested_capability,
        requested_scope: req.requested_scope,
        logical_time: req.logical_time,
        minimum_epoch: molten_capability_authority_core::delegation::AUTHORITY_DEFAULT_GRANT_EPOCH,
        current_key_refs,
        revocation_values: req.revocation_values,
    })
}

/// Admission whose caller observes the shared test key `ref_for("key")` as current.
fn admit_with_key(req: TestAdmit<'_>) -> Result<Admission> {
    let current_key_refs = [ref_for("key")];
    admit_as(&current_key_refs, req)
}

fn scoped_context(subject: &str, key_refs: &[String], not_before: Option<u64>, expires_at: Option<u64>) -> IoValue {
    context_value(ContextValueInput {
        subject_ref: subject,
        capabilities: &[Grant {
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
