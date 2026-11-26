//! Control-command scopes and operation ids: deterministic derivation and the delivery denials.

fn input(sequence: u64) -> crate::operation_id::OperationIdInput {
    crate::operation_id::OperationIdInput {
        scope_ref: crate::operation_id::control_command_scope_ref(&crate::fixture::fixture_ref("group"), "session")
            .expect("scope"),
        producer: "session".to_owned(),
        consumer: "coordination:lock:key".to_owned(),
        sequence,
        intent: "lock:acquire".to_owned(),
        payload_ref: crate::fixture::fixture_ref("payload"),
        policy_refs: vec![crate::fixture::fixture_ref("policy")],
    }
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn operation_ids_are_deterministic_and_bound_to_scope_and_sequence() {
    let group = crate::fixture::fixture_ref("group");
    let scope = crate::operation_id::control_command_scope_ref(&group, "session").expect("scope");
    assert_eq!(
        scope,
        crate::operation_id::scope_ref(crate::operation_id::SCOPE_CONTROL_COMMAND, &format!("{group}:session"))
            .expect("scope ref")
    );
    assert_ne!(scope, crate::operation_id::control_command_scope_ref(&group, "other").expect("other scope"));
    let first = crate::operation_id::derive_operation_id(input(1)).expect("operation id");
    assert_eq!(first, crate::operation_id::derive_operation_id(input(1)).expect("same operation id"));
    assert_ne!(
        first.operation_ref,
        crate::operation_id::derive_operation_id(input(2)).expect("next operation id").operation_ref
    );
    assert_eq!(first.operation_ref, crate::values::canonical_hash(&first.value));
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn malformed_scopes_names_and_refs_are_denied_with_the_delivery_messages() {
    let unknown = crate::operation_id::scope_ref("global", "anything").expect_err("unknown profile");
    assert_eq!(unknown.to_string(), "unsupported delivery scope profile global");
    let blank = crate::operation_id::control_command_scope_ref(&crate::fixture::fixture_ref("group"), "").map(|_| ());
    assert!(blank.is_ok(), "the scope name still carries the group ref");
    let producer = crate::operation_id::derive_operation_id(crate::operation_id::OperationIdInput {
        producer: " ".to_owned(),
        ..input(1)
    })
    .expect_err("blank producer");
    assert_eq!(producer.to_string(), "invalid delivery operation producer \" \"");
    let payload = crate::operation_id::derive_operation_id(crate::operation_id::OperationIdInput {
        payload_ref: "blake3:00".to_owned(),
        ..input(1)
    })
    .expect_err("short payload ref");
    assert!(payload.to_string().starts_with(
        "unsupported delivery operation payload ref blake3:00; expected canonical content ref: invalid harness artifact: content ref must be"
    ));
}
