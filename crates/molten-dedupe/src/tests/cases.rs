use super::*;

pub(super) struct Case {
    pub(super) root: crate::test_support::ProcessWorkspace,
    pub(super) scope: String,
    pub(super) policy_refs: Vec<String>,
    pub(super) evidence_refs: Vec<String>,
    pub(super) payload_ref: String,
    pub(super) result_ref: String,
}

pub(super) struct Attempt {
    pub(super) sequence: u64,
    pub(super) payload_ref: String,
    pub(super) semantic_result_ref: Option<String>,
    pub(super) gap_policy: GapPolicy,
}

pub(super) fn services_scope() -> String {
    remote_topic_scope_ref(RemoteTopicScope {
        topic: "services",
        consumer_peer: "peer:b",
    })
    .expect("scope")
}

pub(super) fn negative_case() -> Case {
    Case {
        root: temp_dir("delivery-negative"),
        scope: services_scope(),
        policy_refs: vec![fake_ref("policy")],
        evidence_refs: vec![fake_ref("evidence")],
        payload_ref: fake_ref("payload"),
        result_ref: fake_ref("result"),
    }
}

pub(super) fn attempt(
    sequence: u64,
    payload_label: &str,
    result_label: Option<&str>,
    gap_policy: GapPolicy,
) -> Attempt {
    Attempt {
        sequence,
        payload_ref: fake_ref(payload_label),
        semantic_result_ref: result_label.map(fake_ref),
        gap_policy,
    }
}

pub(super) fn assert_first(case: &Case) {
    let first = check_case(
        case,
        Attempt {
            sequence: 1,
            payload_ref: case.payload_ref.clone(),
            semantic_result_ref: Some(case.result_ref.clone()),
            gap_policy: GapPolicy::Deny,
        },
        "first",
    );
    assert_eq!(first.receipt.decision, "first");
}

pub(super) fn assert_conflict(case: &Case) {
    let conflict = check_case(case, attempt(1, "changed-payload", Some("changed-result"), GapPolicy::Deny), "conflict");
    assert_eq!(conflict.receipt.decision, "conflict");
    assert!(!conflict.should_commit_side_effect);
}

pub(super) fn assert_denied(case: &Case, attempt: Attempt, decision: &str) {
    let denied = check_case(case, attempt, decision);
    assert_eq!(denied.receipt.decision, decision);
}

pub(super) fn check_case(case: &Case, attempt: Attempt, context: &str) -> Decision {
    check(CheckInput {
        root: &case.root,
        scope_profile: SCOPE_REMOTE_TOPIC,
        scope_ref: &case.scope,
        producer: "peer:a/producer",
        consumer: "peer:b",
        sequence: attempt.sequence,
        intent: "remote-dataspace-message",
        payload_ref: &attempt.payload_ref,
        policy_refs: &case.policy_refs,
        evidence_refs: &case.evidence_refs,
        semantic_result_ref: attempt.semantic_result_ref.as_deref(),
        gap_policy: attempt.gap_policy,
    })
    .expect(context)
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TraceStep {
    pub(super) producer: &'static str,
    pub(super) sequence: u64,
    pub(super) payload_label: &'static str,
    pub(super) evidence_label: &'static str,
    pub(super) gap_policy: GapPolicy,
    pub(super) expected_decision: &'static str,
    pub(super) should_commit_side_effect: bool,
}

impl TraceStep {
    pub(super) fn deny(sequence: u64, payload_label: &'static str) -> Self {
        Self {
            producer: "peer:a/producer",
            sequence,
            payload_label,
            evidence_label: "evidence-a",
            gap_policy: GapPolicy::Deny,
            expected_decision: "first",
            should_commit_side_effect: false,
        }
    }

    pub(super) fn producer(mut self, producer: &'static str) -> Self {
        self.producer = producer;
        self
    }

    pub(super) fn evidence(mut self, evidence_label: &'static str) -> Self {
        self.evidence_label = evidence_label;
        self
    }

    pub(super) fn retry(mut self) -> Self {
        self.gap_policy = GapPolicy::Retry;
        self
    }

    pub(super) fn expect_commit(mut self) -> Self {
        self.expected_decision = "first";
        self.should_commit_side_effect = true;
        self
    }

    pub(super) fn expect_suppress(mut self, decision: &'static str) -> Self {
        self.expected_decision = decision;
        self.should_commit_side_effect = false;
        self
    }
}

pub(super) struct OperationSpec<'a> {
    pub(super) scope: &'a str,
    pub(super) producer: &'a str,
    pub(super) sequence: u64,
    pub(super) payload_label: &'a str,
    pub(super) policy_refs: &'a [String],
}

pub(super) fn operation_for(spec: OperationSpec<'_>) -> OperationId {
    derive_operation_id(OperationIdInput {
        scope_ref: spec.scope.to_string(),
        producer: spec.producer.to_string(),
        consumer: "peer:b".to_string(),
        sequence: spec.sequence,
        intent: "remote-dataspace-assert".to_string(),
        payload_ref: fake_ref(spec.payload_label),
        policy_refs: spec.policy_refs.to_vec(),
    })
    .expect("operation id")
}

#[derive(Clone, Copy)]
pub(super) struct WindowBounds {
    pub(super) next_sequence: u64,
    pub(super) lowest_retained: u64,
}

pub(super) fn parsed_window(scope: &str, bounds: WindowBounds, retention_refs: &[String]) -> Window {
    parse_window(
        &window_value(WindowValueInput {
            scope_profile: SCOPE_REMOTE_TOPIC,
            scope_ref: scope,
            next_sequence: bounds.next_sequence,
            lowest_retained: bounds.lowest_retained,
            retention_refs,
        })
        .expect("window value"),
    )
    .expect("window")
}

#[derive(Clone, Copy)]
pub(super) struct EntryLabels<'a> {
    pub(super) receipt: &'a str,
    pub(super) semantic: &'a str,
}

pub(super) fn entry_for(operation: &OperationId, evidence_refs: &[String], labels: EntryLabels<'_>) -> DedupEntry {
    let semantic_result_ref = fake_ref(labels.semantic);
    let dedup_key = dedup_key_ref(operation).expect("dedup key");
    parse_dedup_entry(
        &dedup_entry_value(DedupEntryValueInput {
            dedup_key: &dedup_key,
            operation,
            semantic_result_ref: Some(&semantic_result_ref),
            first_receipt_ref: &fake_ref(labels.receipt),
            evidence_refs,
        })
        .expect("entry value"),
    )
    .expect("entry")
}

#[test]
fn hegel_like_no_global_sequence_invariant_for_independent_scopes() {
    for sequence in 1..8_u64 {
        let root = temp_dir("delivery-scopes");
        let left_scope = remote_topic_scope_ref(RemoteTopicScope {
            topic: "services",
            consumer_peer: "peer:left",
        })
        .expect("left scope");
        let right_scope = remote_topic_scope_ref(RemoteTopicScope {
            topic: "services",
            consumer_peer: "peer:right",
        })
        .expect("right scope");
        let policy_refs = vec![fake_ref("policy")];
        let evidence_refs = vec![fake_ref("evidence")];
        let left = check(CheckInput {
            root: &root,
            scope_profile: SCOPE_REMOTE_TOPIC,
            scope_ref: &left_scope,
            producer: "peer:a/producer",
            consumer: "peer:left",
            sequence,
            intent: "remote-dataspace-assert",
            payload_ref: &fake_ref("payload-left"),
            policy_refs: &policy_refs,
            evidence_refs: &evidence_refs,
            semantic_result_ref: Some(&fake_ref("left-result")),
            gap_policy: if sequence == 1 {
                GapPolicy::Deny
            } else {
                GapPolicy::Retry
            },
        })
        .expect("left delivery");
        let right = check(CheckInput {
            root: &root,
            scope_profile: SCOPE_REMOTE_TOPIC,
            scope_ref: &right_scope,
            producer: "peer:a/producer",
            consumer: "peer:right",
            sequence: 1,
            intent: "remote-dataspace-assert",
            payload_ref: &fake_ref("payload-right"),
            policy_refs: &policy_refs,
            evidence_refs: &evidence_refs,
            semantic_result_ref: Some(&fake_ref("right-result")),
            gap_policy: GapPolicy::Deny,
        })
        .expect("right delivery");
        assert_eq!(right.receipt.decision, "first");
        if sequence == 1 {
            assert_eq!(left.receipt.decision, "first");
        } else {
            assert_eq!(left.receipt.decision, "retry");
        }
    }
}

pub(super) fn fake_ref(label: &str) -> String {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("fake-ref", vec![
        molten_preserves_shell::string(label),
    ]))
    .expect("fake ref")
}

pub(super) fn temp_dir(name: &str) -> crate::test_support::ProcessWorkspace {
    crate::test_support::process_workspace(name).expect("create temp workspace")
}
