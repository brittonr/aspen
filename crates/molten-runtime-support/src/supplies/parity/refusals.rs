//! Kernel refusals cross the shell boundary as `Failure::InvalidHarness` with the exact text the
//! root module produced before extraction.

#![cfg(test)]

use super::*;

fn record_with_resource_ref(resource_ref: &str, generation: u64) -> ResourceRecord {
    ResourceRecord {
        resource_type: "molten.test.service.v1".to_string(),
        resource_ref: resource_ref.to_string(),
        scope_ref: ref_for("scope"),
        name: "my-service".to_string(),
        generation,
        desired_ref: ref_for("desired"),
        observed_ref: None,
        metadata: ResourceMetadata {
            labels: std::collections::BTreeMap::new(),
            annotations: std::collections::BTreeMap::new(),
            owner_refs: Vec::new(),
            finalizers: Vec::new(),
            evidence_refs: Vec::new(),
        },
        evidence_refs: Vec::new(),
    }
}

fn invalid_harness_text(failure: &molten_node_host::error::Failure) -> String {
    let molten_node_host::error::Failure::InvalidHarness(message) = failure else {
        panic!("expected an invalid-harness failure, got {failure:?}");
    };
    message.clone()
}

#[test]
fn content_ref_refusal_keeps_the_nested_failure_text() {
    let error = validate_resource_record(&record_with_resource_ref("not-a-ref", 1)).expect_err("bad ref");
    assert_eq!(
        invalid_harness_text(&error),
        "expected canonical content ref for resource ref, got not-a-ref: invalid harness artifact: content ref must \
         start with blake3:, got not-a-ref"
    );
    let admitted = record_with_resource_ref(&ref_for("resource"), 1);
    assert_eq!(validate_resource_record(&admitted).expect("admitted record"), admitted);
    let zero = validate_resource_record(&record_with_resource_ref(&ref_for("resource"), 0)).expect_err("zero");
    assert_eq!(zero.to_string(), "invalid harness artifact: resource generation must be at least 1");
}

#[test]
fn bridged_grant_denials_keep_the_preserves_text() {
    let wrong_label = io_record("resource-grant-v2", Vec::new());
    let packed = molten_preserves_shell::packed_from_iovalue(&wrong_label).expect("bridge");
    let error = parse_resource_grant(&packed).expect_err("wrong label");
    assert_eq!(invalid_harness_text(&error), "expected <resource-grant-v1 ...>");
    for out_of_range in [
        molten_preserves_shell::packed_from_iovalue(&IoValue::new(-5_i64)),
        molten_preserves_shell::packed_from_iovalue(&IoValue::new(u128::MAX)),
        // 2^128, wider than every native integer: the big-integer rendering path.
        Ok(PackedValue::SignedInteger(
            molten_preserves_core::model::signed::PackedInteger::from_be_bytes(&[
                1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ])
            .expect("minimal 2^128"),
        )),
    ] {
        let amount = out_of_range.expect("bridge integer");
        let oracle = molten_preserves_shell::iovalue_from_packed(&amount).expect("bridge back");
        let range_error = oracle.as_u64().expect("an integer").expect_err("outside u64");
        let mut grant = resource_grant_value(&ResourceGrantInput {
            subject_ref: ref_for("subject"),
            scope: "scope".to_string(),
            kind: KIND_TURNS.to_string(),
            amount: 1,
            rate: None,
            window: None,
            not_before: None,
            expires_at: None,
            parent_ref: None,
            revocation_refs: Vec::new(),
            policy_refs: Vec::new(),
            evidence_refs: Vec::new(),
        })
        .expect("grant");
        let PackedValue::Record(fields) = &mut grant else {
            panic!("a grant is a record");
        };
        fields.fields[4] = molten_preserves_core::build::record("amount", vec![amount]);
        let error = parse_resource_grant(&grant).expect_err("amount outside u64");
        assert_eq!(invalid_harness_text(&error), format!("u64 out of range for amount: {range_error}"));
    }
}

#[test]
fn stage_and_limit_denials_keep_their_text() {
    let stage = plan_job_stages(&[(" ", 1)], 1).expect_err("empty stage");
    assert_eq!(invalid_harness_text(&stage), "job stage must not be empty");
    assert_eq!(plan_job_stages(&[("a", 1), ("b", 1)], 1).expect("plan"), ["place:a:1", "defer:b:1"]);
    let mut profile = default_runtime_limit_profile();
    profile.profile_source_ref = Some("x".to_string());
    let error = admit_runtime_limits(RuntimeLimitAdmissionInput {
        profile: &profile,
        hard_caps: &default_runtime_limit_hard_caps(),
        overrides: &RuntimeLimitOverrides::default(),
        allow_widening_overrides: false,
    })
    .expect_err("non-canonical source ref");
    assert_eq!(invalid_harness_text(&error), "content ref must start with blake3:, got x");
}

#[test]
fn identity_and_scoped_name_denials_cross_as_invalid_harness() {
    let identity = |scoped_name: &str| ResourceIdentity {
        resource_type: "molten.test.service.v1".to_string(),
        scope_ref: ref_for("scope"),
        scoped_name: scoped_name.to_string(),
    };
    validate_resource_identity(&identity("my-service")).expect("valid identity");
    let error = validate_resource_identity(&identity("Bad")).expect_err("uppercase name");
    assert_eq!(invalid_harness_text(&error), "scoped name contains invalid characters: Bad");
    validate_scoped_name("my-service").expect("valid scoped name");
    let error = validate_scoped_name(" ").expect_err("empty name");
    assert_eq!(invalid_harness_text(&error), "scoped name must not be empty");
}
