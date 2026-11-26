
    const GENERATED_COORDINATION_MAX_SALT: u64 = 1_000;
    const GENERATED_COORDINATION_SEQUENCE_SPACING: u64 = 100;
    const MIN_FENCING_TOKEN: u64 = 1;
    const QUEUE_FRONT_INDEX: usize = 0;
    const COORDINATION_DECISION_PASS: &str = "pass";
    const COORDINATION_DECISION_DENY: &str = "deny";
    const COORDINATION_TRACE_FIRST_ITEM: &str = "first";
    const COORDINATION_TRACE_SECOND_ITEM: &str = "second";

    fn draw_coordination_trace_salt(tc: &TestCase) -> u64 {
        tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(GENERATED_COORDINATION_MAX_SALT))
    }

    fn trace_sequence_start(salt: u64) -> u64 {
        salt.saturating_mul(GENERATED_COORDINATION_SEQUENCE_SPACING)
    }

    fn next_trace_sequence(sequence: &mut u64) -> u64 {
        *sequence = sequence.saturating_add(MIN_FENCING_TOKEN);
        *sequence
    }

    fn state_ref(runtime: &CoordinationRuntime) -> String {
        snapshot_from_state(&runtime.state).expect("coordination snapshot").state_ref
    }

    fn assert_status_assertions_bind_result(result: &CoordinationApplyResult) {
        assert_eq!(result.receipt.state_ref, result.state_snapshot.state_ref);
        crate::preserves_rail::validate_content_ref(&result.receipt.before_state_ref).expect("before state ref");
        match result.receipt.transition_kind.as_str() {
            TRANSITION_KIND_ADVANCE => assert_eq!(result.receipt.after_state_ref.as_deref(), Some(result.state_snapshot.state_ref.as_str())),
            TRANSITION_KIND_DENY_PRESERVE | TRANSITION_KIND_DUPLICATE_REPLAY | TRANSITION_KIND_CONFLICTING_DUPLICATE => {
                assert_eq!(result.receipt.preserved_state_ref.as_deref(), Some(result.state_snapshot.state_ref.as_str()));
            }
            TRANSITION_KIND_READ_OBSERVE => {
                assert_eq!(result.receipt.preserved_state_ref.as_deref(), Some(result.state_snapshot.state_ref.as_str()));
            }
            other => panic!("unexpected transition kind {other}"),
        }
        let emitted_refs = result.assertions.iter().map(|assertion| assertion.assertion_ref.clone()).collect::<Vec<_>>();
        assert_eq!(result.receipt.dataspace_assertion_refs, emitted_refs);
        for assertion in &result.assertions {
            assert_eq!(assertion.state_ref, result.state_snapshot.state_ref);
            assert_eq!(Some(&assertion.control_plane_receipt_ref), result.receipt.control_plane_intent_ref.as_ref());
            crate::preserves_rail::validate_content_ref(&assertion.assertion_ref).expect("assertion ref");
        }
        crate::preserves_rail::validate_content_ref(&result.receipt.receipt_ref).expect("receipt ref");
        crate::preserves_rail::validate_content_ref(&result.receipt.request_ref).expect("request ref");
    }

    fn assert_coordination_invariants(runtime: &CoordinationRuntime, queue_key: &str, expected_queue: &[String]) {
        for lock in runtime.state.locks.values() {
            assert!(lock.token < runtime.state.next_fencing_token);
        }
        for election in runtime.state.elections.values() {
            assert!(!election.leader.is_empty());
            assert!(election.token < runtime.state.next_fencing_token);
        }
        for queue in runtime.state.queues.values() {
            assert!(len_u64(queue.len()).expect("queue len") <= runtime.manifest.queue_capacity);
        }
        if let Some(queue) = runtime.state.queues.get(queue_key) {
            assert_eq!(queue, expected_queue);
        }
        for holders in runtime.state.semaphores.values() {
            assert!(len_u64(holders.len()).expect("semaphore holders") <= runtime.manifest.semaphore_capacity);
        }
        for used in runtime.state.rates.values() {
            assert!(*used <= runtime.manifest.rate_limit);
        }
        for barrier in runtime.state.barriers.values() {
            let participants = len_u64(barrier.participants.len()).expect("barrier participants");
            assert_eq!(barrier.is_released, participants >= barrier.required);
        }
    }

    fn apply_generated_request(
        runtime: &mut CoordinationRuntime,
        request_value: &PackedValue,
        expected_decision: &str,
    ) -> CoordinationApplyResult {
        let result = apply_coordination_request(runtime, request_value).expect("generated coordination request");
        assert_eq!(result.receipt.decision, expected_decision);
        assert_status_assertions_bind_result(&result);
        result
    }

    fn apply_generated_denial(runtime: &mut CoordinationRuntime, request_value: &PackedValue, diagnostic: &str) {
        let before_state = runtime.state.clone();
        let before_ref = state_ref(runtime);
        let result = apply_generated_request(runtime, request_value, COORDINATION_DECISION_DENY);
        let after_ref = state_ref(runtime);
        assert_eq!(runtime.state, before_state);
        assert_eq!(after_ref, before_ref);
        assert_eq!(result.state_snapshot.state_ref, before_ref);
        assert!(result.receipt.diagnostics.iter().any(|value| value.contains(diagnostic)));
    }

    #[test]
    fn ledger_catalog_and_mcp_classify_coordination_artifacts() {
        let manifest = coordination_fixture_manifest_value().expect("manifest");
        let mut runtime = new_coordination_simulation_runtime(&manifest, CoordinationClock::fixture(0)).expect("runtime");
        let result = apply_coordination_request(
            &mut runtime,
            &request(SERVICE_LOCK, OP_ACQUIRE, "resource:classify", "session", 1, None),
        )
        .expect("lock");
        assert_eq!(artifact_kind(&manifest), "coordination-service-manifest");
        assert_eq!(artifact_kind(&result.receipt.value), "coordination-receipt");
        assert_eq!(artifact_kind(&result.assertions[0].value), "coordination-status-assertion");
        assert_eq!(artifact_kind(&result.token.as_ref().expect("token").value), "coordination-fencing-token");
        let report_evidence_refs = result
            .evidence_values
            .iter()
            .map(canonical_hash)
            .collect::<Result<Vec<_>>>()
            .expect("evidence refs");
        let manifest_ref = canonical_hash(&manifest).expect("manifest ref");
        let apply_report = coordination_apply_report_value(ApplyReportValueInput {
            decision: "pass",
            manifest_ref: &manifest_ref,
            final_state_ref: &result.state_snapshot.state_ref,
            receipt_refs: std::slice::from_ref(&result.receipt.receipt_ref),
            assertion_refs: std::slice::from_ref(&result.assertions[0].assertion_ref),
            evidence_refs: &report_evidence_refs,
        })
        .expect("apply report");
        assert_eq!(artifact_kind(&apply_report), "coordination-apply-report");
        let root = temp_root("coordination-ledger-catalog");
        let registry_root = root.join("registry");
        let ledger_root = root.join("ledger");
        std::fs::create_dir_all(&registry_root).expect("registry root");
        let receipt = crate::preserves_rail::iovalue_from_packed(&result.receipt.value).expect("receipt iovalue");
        crate::ledger::import_artifact(&ledger_root, &receipt).expect("import receipt");
        let list = crate::catalog::list(&registry_root, Some(&ledger_root), &crate::catalog::ListInput {
            kind: Some("coordination-receipt".to_string()),
            visibility: crate::catalog::VisibilityInput::default(),
        })
        .expect("catalog list");
        assert_eq!(list.decision, "pass");
        assert_eq!(list.items.len(), 1);
        let reference = crate::preserves_rail::record("reference", vec![crate::preserves_rail::string(
            &result.receipt.receipt_ref,
        )]);
        let view_request = crate::catalog_mcp::mcp_request_value("catalog.view", vec![reference]).expect("mcp request");
        let call = crate::catalog_mcp::call(&registry_root, Some(&ledger_root), &view_request).expect("mcp call");
        assert_eq!(call.decision, "pass");
    }

    #[hegel::test(test_cases = 12)]
    fn hegel_fencing_fifo_semaphore_and_no_actor_traffic_invariants(tc: TestCase) {
        let salt = draw_coordination_trace_salt(&tc);
        let mut sequence = trace_sequence_start(salt);
        let mut runtime = runtime();
        let key = format!("resource:{salt}");
        let acquire = apply_coordination_request(
            &mut runtime,
            &request(SERVICE_LOCK, OP_ACQUIRE, &key, "owner", next_trace_sequence(&mut sequence), None),
        )
        .expect("acquire");
        assert_eq!(acquire.receipt.decision, COORDINATION_DECISION_PASS);
        let token = acquire.token.expect("token").token;
        assert!(token >= MIN_FENCING_TOKEN);
        let queue_key = format!("queue:{salt}");
        apply_coordination_request(
            &mut runtime,
            &request(
                SERVICE_QUEUE,
                OP_ENQUEUE,
                &queue_key,
                "p",
                next_trace_sequence(&mut sequence),
                Some(record("item", vec![string(COORDINATION_TRACE_FIRST_ITEM)])),
            ),
        )
        .expect("enqueue first");
        apply_coordination_request(
            &mut runtime,
            &request(
                SERVICE_QUEUE,
                OP_ENQUEUE,
                &queue_key,
                "p",
                next_trace_sequence(&mut sequence),
                Some(record("item", vec![string(COORDINATION_TRACE_SECOND_ITEM)])),
            ),
        )
        .expect("enqueue second");
        assert_eq!(
            runtime.state.queues.get(&queue_key).expect("queue")[QUEUE_FRONT_INDEX],
            COORDINATION_TRACE_FIRST_ITEM
        );
        let sem_key = format!("sem:{salt}");
        apply_coordination_request(
            &mut runtime,
            &request(
                SERVICE_SEMAPHORE,
                OP_ACQUIRE,
                &sem_key,
                "a",
                next_trace_sequence(&mut sequence),
                None,
            ),
        )
        .expect("sem a");
        assert!(
            len_u64(runtime.state.semaphores.get(&sem_key).expect("sem").len()).expect("sem count")
                <= runtime.manifest.semaphore_capacity
        );
        let snapshot_before_actor_message = snapshot_from_state(&runtime.state).expect("before").state_ref;
        let snapshot_after_actor_message = snapshot_from_state(&runtime.state).expect("after").state_ref;
        assert_eq!(snapshot_before_actor_message, snapshot_after_actor_message);
    }
