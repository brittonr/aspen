//! Byte parity with the pre-extraction shell: the refs below were produced by the `IOValue`
//! implementation at `054b09732` for the same inputs, so the kernel's canonical values and every
//! diagnostic they embed are unchanged.

use super::*;

fn choice_manifest() -> Value {
    protocol_manifest_value(&ExchangeManifestInput {
        protocol_id: "proto:baseline-choice".to_string(),
        roles: vec!["client".to_string(), "server".to_string()],
        labels: vec!["left".to_string(), "right".to_string()],
        payloads: vec![PayloadInput {
            tag: "left".to_string(),
            schema_ref: test_ref("left-schema"),
        }],
        global: protocol_global_choice_value(&ChoiceInput {
            decider: "client".to_string(),
            branches: vec![
                BranchInput {
                    label: "left".to_string(),
                    steps: vec![CommInput {
                        from_role: "client".to_string(),
                        to_role: "server".to_string(),
                        label: "left".to_string(),
                        payload_tag: "left".to_string(),
                    }],
                },
                BranchInput {
                    label: "right".to_string(),
                    steps: Vec::new(),
                },
            ],
        })
        .expect("choice"),
        policy_refs: vec![test_ref("policy")],
        capability_refs: vec![test_ref("capability")],
        resource_refs: vec![test_ref("resource")],
    })
    .expect("choice manifest")
}

fn loop_manifest() -> Value {
    protocol_manifest_value(&ExchangeManifestInput {
        protocol_id: "proto:baseline-loop".to_string(),
        roles: vec!["client".to_string()],
        labels: vec!["loop".to_string()],
        payloads: vec![PayloadInput {
            tag: "loop".to_string(),
            schema_ref: test_ref("loop-schema"),
        }],
        global: protocol_global_script_value(&[CommInput {
            from_role: "client".to_string(),
            to_role: "client".to_string(),
            label: "loop".to_string(),
            payload_tag: "loop".to_string(),
        }])
        .expect("loop"),
        policy_refs: vec![test_ref("policy")],
        capability_refs: vec![test_ref("capability")],
        resource_refs: vec![test_ref("resource")],
    })
    .expect("loop manifest")
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn request_response_refs_match_the_pre_extraction_shell() {
    let lifecycle = request_response_lifecycle().expect("lifecycle");
    let hash = molten_preserves_core::build::canonical_hash;
    assert_eq!(
        hash(&lifecycle.manifest_value),
        "blake3:5478dc89c346382139b3ae18ac517d56c306c2acc89143ff00c931aea2496eaf"
    );
    assert_eq!(
        lifecycle.install.receipt_ref,
        "blake3:029dc9d37dd76f62d250a330d7e6a8265c4ad02a9550833ea2398a9bf6a37803"
    );
    let operation_refs = lifecycle.operations.iter().map(|op| op.receipt.receipt_ref.as_str()).collect::<Vec<_>>();
    assert_eq!(operation_refs, [
        "blake3:37f798942f671bf5db7f96e55cf3626803921bcaa397b82fa7771f345a150902",
        "blake3:6e9f433636adec18aa7c7bbf3feb17a26ecf5cdfeba6951308dd863c25555f6a",
        "blake3:399779385cc1a1d86df821c08b8e4d0677618cba51468299398574f1c1e05217",
        "blake3:80fa95c32b83b07397654313ee47d571c4f6eae5e7b246c91dc30125fcf72ae6",
    ]);
    let gate = gate_protocol_session_lifecycle(gate_input(&lifecycle)).expect("gate");
    assert_eq!(gate.receipt_ref, "blake3:f52e1ee6f368303e60994d762bc99e89ec63e5dcef59b280cdf47ddfe11560b1");
    let mut missing = gate_input(&lifecycle);
    missing.next_states.pop();
    missing.messages.clear();
    let denied = gate_protocol_session_lifecycle(missing).expect("denied gate");
    assert_eq!(denied.decision, "deny");
    assert_eq!(denied.receipt_ref, "blake3:fc1929d6b5295b55895cb43dd149e34b21bab0c9ab08a781e3d92fd5b2dcb4d8");
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn denied_installs_and_facade_records_match_the_pre_extraction_shell() {
    let choice = install_protocol_manifest_value(&choice_manifest()).expect("choice install");
    assert_eq!(choice.decision, "deny");
    assert_eq!(choice.receipt_ref, "blake3:f65729fc1321a6e871c4e3a6ff1500c3279cd4a466b73355c1e608510a024139");
    let looping = install_protocol_manifest_value(&loop_manifest()).expect("loop install");
    assert_eq!(looping.decision, "deny");
    assert_eq!(looping.receipt_ref, "blake3:a56e184a2abaf8e84c005b62d81bca90879b8120ed7ad92667ca6132181ff94f");
    let lifecycle = request_response_lifecycle().expect("lifecycle");
    let facade = generate_protocol_facade_receipt(FacadeGenerationInput {
        install_receipt: lifecycle.install.value.clone(),
        generator_ref: test_ref("facade-generator"),
        artifact_ref: test_ref("facade-artifact"),
    })
    .expect("facade");
    assert_eq!(facade.receipt_ref, "blake3:a6358863395ddc383f6a4914d1cb0af5aa96b9efa308f392caac4d1d258a3b24");
    let transition = evaluate_protocol_facade_transition(FacadeStepInput {
        operation: "send".to_string(),
        state: lifecycle.initial_states[0].value.clone(),
        peer: Some("server".to_string()),
        label: "response".to_string(),
        payload_tag: Some("response".to_string()),
        body_or_ref: Some(string("bad")),
        message: None,
        authority_refs: auth(),
        resource_refs: resources(),
        evidence_refs: Vec::new(),
    })
    .expect("facade transition");
    assert_eq!(
        molten_preserves_core::build::canonical_hash(&transition.value),
        "blake3:ff746cbf60d0c5e583acac878fc79579ac0bf2530531bdfa80066167d4405af0"
    );
}

// r[verify molten.runtime_patterns.sans_io_transition_outputs]
#[test]
fn sans_io_records_match_the_pre_extraction_shell() {
    let sans = crate::sans_io_protocol_core::Input {
        state: crate::sans_io_protocol_core::State {
            protocol_id: "baseline".to_string(),
            phase: "active".to_string(),
            state_ref: test_ref("before"),
            sequence: 1,
        },
        event: crate::sans_io_protocol_core::Event {
            event_kind: "message".to_string(),
            message_ref: test_ref("message"),
            freshness_ref: test_ref("fresh"),
            sequence: 2,
            requires_authority: true,
            requires_policy: true,
            requires_replay: false,
            malformed: false,
        },
        facts: crate::sans_io_protocol_core::Facts {
            limit_profile_ref: test_ref("limits"),
            authority_refs: auth(),
            policy_refs: vec![test_ref("policy")],
            replay_refs: Vec::new(),
            resource_refs: resources(),
            effect_response_refs: Vec::new(),
        },
    };
    let decided = crate::sans_io_protocol_core::evaluate_transition(&sans).expect("transition");
    assert_eq!(decided.transition_ref, "blake3:9b235f94d213b6d7a507ea836396ed3e05498c211f193831af3d99b955c69903");
    let drained =
        crate::sans_io_protocol_core::drain_shell_outputs_after_gates(&crate::sans_io_protocol_core::ShellDrainInput {
            transition: decided.clone(),
            transport_admission_refs: vec![test_ref("transport")],
            authority_admission_refs: Vec::new(),
            policy_admission_refs: Vec::new(),
            resource_admission_refs: resources(),
            replay_admission_refs: Vec::new(),
            speculative_mutation_observed: false,
        })
        .expect("drain");
    assert_eq!(drained.decision_ref, "blake3:712f38e704051b474edcfe60151d333564db060abff5bc6c7fdf090b60a6bccf");
    let replay = crate::sans_io_protocol_core::replay_fixture_value(&sans, &decided, &drained).expect("replay");
    assert_eq!(
        molten_preserves_core::build::canonical_hash(&replay),
        "blake3:6f22a9ff6a0849ef490fe692f4567325fe7991c38db2998ac349e18f0ccc80b6"
    );
}
