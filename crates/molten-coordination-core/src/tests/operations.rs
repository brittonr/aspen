//! Control-command scopes and operation ids: deterministic derivation and the delivery denials.

fn input(sequence: u64) -> crate::dedup::OperationIdInput {
    crate::dedup::OperationIdInput {
        scope_ref: crate::dedup::control_command_scope_ref(&crate::scripted::fixture_ref("group"), "session")
            .expect("scope"),
        producer: "session".to_owned(),
        consumer: "coordination:lock:key".to_owned(),
        sequence,
        intent: "lock:acquire".to_owned(),
        payload_ref: crate::scripted::fixture_ref("payload"),
        policy_refs: vec![crate::scripted::fixture_ref("policy")],
    }
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn operation_ids_are_deterministic_and_bound_to_scope_and_sequence() {
    let group = crate::scripted::fixture_ref("group");
    let scope = crate::dedup::control_command_scope_ref(&group, "session").expect("scope");
    assert_eq!(
        scope,
        crate::dedup::scope_ref(crate::dedup::SCOPE_CONTROL_COMMAND, &format!("{group}:session")).expect("scope ref")
    );
    assert_ne!(scope, crate::dedup::control_command_scope_ref(&group, "other").expect("other scope"));
    let first = crate::dedup::derive_operation_id(input(1)).expect("operation id");
    assert_eq!(first, crate::dedup::derive_operation_id(input(1)).expect("same operation id"));
    assert_ne!(
        first.operation_ref,
        crate::dedup::derive_operation_id(input(2)).expect("next operation id").operation_ref
    );
    assert_eq!(first.operation_ref, crate::values::canonical_hash(&first.value));
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn malformed_scopes_names_and_refs_are_denied_with_the_delivery_messages() {
    let unknown = crate::dedup::scope_ref("global", "anything").expect_err("unknown profile");
    assert_eq!(unknown.to_string(), "unsupported delivery scope profile global");
    let blank = crate::dedup::control_command_scope_ref(&crate::scripted::fixture_ref("group"), "").map(|_| ());
    assert!(blank.is_ok(), "the scope name still carries the group ref");
    let producer = crate::dedup::derive_operation_id(crate::dedup::OperationIdInput {
        producer: " ".to_owned(),
        ..input(1)
    })
    .expect_err("blank producer");
    assert_eq!(producer.to_string(), "invalid delivery operation producer \" \"");
    let payload = crate::dedup::derive_operation_id(crate::dedup::OperationIdInput {
        payload_ref: "blake3:00".to_owned(),
        ..input(1)
    })
    .expect_err("short payload ref");
    assert!(payload.to_string().starts_with(
        "unsupported delivery operation payload ref blake3:00; expected canonical content ref: invalid harness artifact: content ref must be"
    ));
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn policy_ref_lists_past_the_bound_are_denied_with_the_delivery_bound_text() {
    let at_bound = crate::dedup::OperationIdInput {
        policy_refs: vec![crate::scripted::fixture_ref("policy"); 4096],
        ..input(1)
    };
    assert!(crate::dedup::derive_operation_id(at_bound).is_ok());
    let past_bound = crate::dedup::OperationIdInput {
        policy_refs: vec![crate::scripted::fixture_ref("policy"); 4097],
        ..input(1)
    };
    let error = crate::dedup::derive_operation_id(past_bound).expect_err("too many policy refs");
    assert_eq!(error.to_string(), "delivery operation policy ref count 4097 exceeds bound 4096");
}
