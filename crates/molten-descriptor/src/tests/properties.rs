use super::support::*;
use super::*;

#[hegel::test(test_cases = 16)]
fn hegel_fingerprint_and_compatibility_invariants(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000));
    let shape = record("shape", vec![
        string("record"),
        string(format!("profile-{salt}")),
        sequence(vec![
            record("shape", vec![string("field"), string("name"), record("shape", vec![string("string")])]),
            record("shape", vec![string("field"), string("age"), record("shape", vec![string("u64")])]),
        ]),
    ]);
    let (_, _, first_fp) = structural_fingerprint(&shape).expect("first fp");
    let (_, _, second_fp) = structural_fingerprint(&shape).expect("second fp");
    assert_eq!(first_fp, second_fp);
    let expected = identity(IdentityFixture {
        mode: MODE_STRUCTURAL,
        label: &format!("expected-{salt}"),
        shape: &shape,
        brand_ref: None,
    });
    let actual = identity(IdentityFixture {
        mode: MODE_STRUCTURAL,
        label: &format!("actual-{salt}"),
        shape: &shape,
        brand_ref: None,
    });
    let compatibility = compatibility_decision_value(&CompatibilityInput {
        expected: expected.clone(),
        actual: actual.clone(),
        alias: None,
        migration_ref: None,
        policy_refs: vec![test_ref(&format!("policy-{salt}"))],
        evidence_refs: vec![test_ref(&format!("evidence-{salt}"))],
        deny_by_policy: false,
    })
    .expect("compatibility");
    let parsed = parse_admission(&compatibility).expect("parse compatibility");
    assert_eq!(parsed.decision, DECISION_STRUCTURAL_MATCH);
    assert!(
        admits_storage(&compatibility, SchemaComparison {
            expected_schema_ref: &expected.schema_ref,
            actual_schema_ref: &actual.schema_ref,
        })
        .expect("admits")
    );
    let denied = compatibility_decision_value(&CompatibilityInput {
        expected,
        actual,
        alias: None,
        migration_ref: None,
        policy_refs: vec![test_ref(&format!("policy-{salt}"))],
        evidence_refs: vec![test_ref(&format!("evidence-{salt}"))],
        deny_by_policy: true,
    })
    .expect("denied compatibility");
    assert_eq!(parse_admission(&denied).expect("parse denied").decision, DECISION_DENIED_BY_POLICY);
}
