//! Grant, consumption, receipt, scheduler, and runtime-limit encodings against their oracles.

use super::*;

fn grant_input(amount: u64, expires_at: Option<u64>, parent_ref: Option<String>) -> ResourceGrantInput {
    ResourceGrantInput {
        subject_ref: ref_for("subject"),
        scope: "scope".to_string(),
        kind: KIND_EFFECT_CALLS.to_string(),
        amount,
        rate: Some(amount),
        window: None,
        not_before: None,
        expires_at,
        parent_ref,
        revocation_refs: vec![ref_for("revocation")],
        policy_refs: vec![ref_for("policy")],
        evidence_refs: vec![ref_for("evidence")],
    }
}

fn grant_oracle(input: &ResourceGrantInput) -> IoValue {
    io_record("resource-grant-v1", vec![
        io_string(molten_preserves_shell::RESOURCE_GRANT_SCHEMA),
        io_record("subject", vec![io_string(&input.subject_ref)]),
        io_record("scope", vec![io_string(&input.scope)]),
        io_record("kind", vec![io_string(&input.kind)]),
        io_record("amount", vec![io_u64(input.amount)]),
        io_record("rate", vec![io_optional_u64(input.rate)]),
        io_record("window", vec![io_optional_u64(input.window)]),
        io_record("validity", vec![io_optional_u64(input.not_before), io_optional_u64(input.expires_at)]),
        io_record("parent", vec![io_optional_ref(input.parent_ref.as_deref())]),
        io_record("revocations", vec![io_strings(&input.revocation_refs)]),
        io_record("policy", vec![io_strings(&input.policy_refs)]),
        io_record("evidence", vec![io_strings(&input.evidence_refs)]),
        io_checks(&[
            "resource-grant-not-data-authority",
            "bounded-resource",
            "policy-bound-grant",
        ]),
    ])
}

fn receipt_oracle(input: &ReceiptValueInput<'_>) -> IoValue {
    io_record("resource-receipt-v1", vec![
        io_string(molten_preserves_shell::RESOURCE_RECEIPT_SCHEMA),
        io_record("operation", vec![io_string(input.operation)]),
        io_record("decision", vec![io_string(input.decision)]),
        io_record("grant", vec![io_string(input.grant_ref)]),
        io_record("kind", vec![io_string(input.kind)]),
        io_record("requested", vec![io_u64(input.requested)]),
        io_record("consumed", vec![io_u64(input.consumed)]),
        io_record("remaining", vec![io_u64(input.remaining)]),
        io_record("consumption", vec![io_optional_ref(input.consumption_ref)]),
        io_record("diagnostics", vec![io_sequence(input.diagnostics.iter().map(io_string).collect())]),
        io_checks(&[
            "deterministic-backpressure",
            "no-silent-drop",
            "resource-grant-not-authority",
            "supervisor-signal-on-deny",
        ]),
    ])
}

// Grants, their consumptions, and consume receipts keep the pre-extraction bytes and identities
// for drawn amounts, expiries, parents, and requests.
#[hegel::test(test_cases = 32)]
fn hegel_grant_and_consumption_bytes_match_the_iovalue_oracle(tc: hegel::TestCase) {
    let amount = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(u64::MAX));
    let expires_at = tc.draw(hegel::generators::optional(hegel::generators::integers::<u64>()));
    let has_parent = tc.draw(hegel::generators::booleans());
    let input = grant_input(amount, expires_at, has_parent.then(|| ref_for("parent")));
    let grant_value = resource_grant_value(&input).expect("grant");
    assert_same_bytes(&grant_value, &grant_oracle(&input));
    let grant = parse_resource_grant(&grant_value).expect("parse grant");
    assert_eq!(grant.grant_ref, molten_preserves_shell::canonical_hash(&grant_oracle(&input)).expect("oracle ref"));
    let sequence = tc.draw(hegel::generators::integers::<u64>());
    let consumption_oracle = io_record("resource-consumption-v1", vec![
        io_string(molten_preserves_shell::RESOURCE_CONSUMPTION_SCHEMA),
        io_record("grant", vec![io_string(&grant.grant_ref)]),
        io_record("kind", vec![io_string(&grant.kind)]),
        io_record("amount", vec![io_u64(amount)]),
        io_record("sequence", vec![io_u64(sequence)]),
        io_checks(&["deterministic-consumption", "no-silent-drop"]),
    ]);
    assert_same_bytes(
        &resource_consumption_value(&grant, ConsumptionValueInput {
            amount,
            sequence_number: sequence,
        }),
        &consumption_oracle,
    );
    let consumption_ref = molten_preserves_shell::canonical_hash(&consumption_oracle).expect("consumption ref");
    let receipt = ReceiptValueInput {
        operation: "consume",
        decision: "pass",
        grant_ref: &grant.grant_ref,
        kind: &grant.kind,
        requested: amount,
        consumed: amount,
        remaining: 0,
        diagnostics: &["admitted"],
        consumption_ref: Some(&consumption_ref),
    };
    assert_same_bytes(&resource_receipt_value(&receipt), &receipt_oracle(&receipt));
}

#[test]
fn mailbox_receipt_and_scheduler_bytes_match_the_iovalue_oracle() {
    let message = ref_for("message");
    let mailbox = apply_mailbox_backpressure(&[], &message, 1).expect("mailbox");
    let receipt = ReceiptValueInput {
        operation: "mailbox-enqueue",
        decision: "pass",
        grant_ref: "mailbox",
        kind: KIND_MAILBOX_SLOTS,
        requested: 1,
        consumed: 1,
        remaining: 0,
        diagnostics: &["queued"],
        consumption_ref: None,
    };
    assert_same_bytes(&mailbox.receipt_value, &receipt_oracle(&receipt));
    let task = |actor: &str, priority: u64| SchedulerTask {
        actor: actor.to_string(),
        priority,
        sequence: priority,
        budget_class: "normal".to_string(),
    };
    let schedule = deterministic_schedule(&[task("b", 1), task("a", 0)], 1).expect("schedule");
    let scheduled = |actor: &str, priority: u64| {
        io_record("scheduled", vec![
            io_string(actor),
            io_u64(priority),
            io_u64(priority),
            io_string("normal"),
        ])
    };
    let oracle = io_record("resource-scheduler-v1", vec![
        io_string(molten_preserves_shell::RESOURCE_SCHEDULER_SCHEMA),
        io_record("policy", vec![io_string("deterministic-round-robin")]),
        io_record("order", vec![io_sequence(vec![scheduled("a", 0), scheduled("b", 1)])]),
        io_checks(&["os-timing-independent", "deterministic-fairness"]),
    ]);
    assert_same_bytes(&schedule, &oracle);
}

#[test]
fn limit_profile_admission_bytes_and_profile_identity_match_the_iovalue_oracle() {
    let profile = default_runtime_limit_profile();
    let admission = admit_limit_profile(RuntimeLimitAdmissionInput {
        profile: &profile,
        hard_caps: &default_runtime_limit_hard_caps(),
        overrides: &RuntimeLimitOverrides::default(),
        allow_widening_overrides: false,
    })
    .expect("limit admission");
    let limits = [
        ("service-tick-ms", profile.service_tick_ms),
        ("queue-depth", profile.queue_depth),
        ("live-send-attempts", profile.live_send_attempts),
        ("live-join-timeout-ms", profile.live_join_timeout_ms),
        ("live-listener-timeout-ms", profile.live_listener_timeout_ms),
        ("frame-bytes", profile.frame_bytes),
        ("session-bytes", profile.session_bytes),
        ("chunk-bytes", profile.chunk_bytes),
        ("retention-scan-items", profile.retention_scan_items),
        ("harness-steps", profile.harness_steps),
    ];
    let limit_records = || limits.iter().map(|(label, value)| io_record(label, vec![io_u64(*value)]));
    let mut profile_fields = vec![
        io_string(RUNTIME_LIMIT_PROFILE_SCHEMA),
        io_record("name", vec![io_string(&profile.profile_name)]),
        io_record("tier", vec![io_string(&profile.profile_tier)]),
        io_record("source", vec![io_optional_ref(None)]),
    ];
    profile_fields.extend(limit_records());
    profile_fields.push(io_checks(&[
        "compiled-hard-caps-preserved",
        "units-declared",
        "evidence-only-no-authority",
    ]));
    let profile_oracle = io_record("runtime-limit-profile-v1", profile_fields);
    assert_eq!(admission.profile_ref, molten_preserves_shell::canonical_hash(&profile_oracle).expect("profile ref"));
    let admission_oracle = io_record("runtime-limit-admission-v1", vec![
        io_string(RUNTIME_LIMIT_ADMISSION_SCHEMA),
        io_record("decision", vec![io_string("pass")]),
        io_record("profile-ref", vec![io_string(&admission.profile_ref)]),
        io_record("effective-limits", limit_records().collect()),
        io_record("diagnostics", vec![io_sequence(Vec::new())]),
        io_record("default-budget-caveat", vec![io_string("present")]),
        io_checks(&[
            "pure-limit-admission",
            "hard-cap-bounded",
            "effective-limits-receipted",
            "no-authority-grant",
        ]),
    ]);
    assert_same_bytes(&admission.value, &admission_oracle);
}
