//! Recovery samples read under request refs that no other recovery round or sample of the host
//! uses.

fn sample_ref(round: u64, sample: u32) -> String {
    let request = crate::live_reliability::protocol::Request {
        schema: crate::live_reliability::protocol::SCHEMA.into(),
        phase: crate::live_reliability::protocol::Phase::Recover,
        run_id: "readref-run".into(),
        endpoint: "127.0.0.1:7500".into(),
        operation: Some(super::super::super::recovery::sample_operation(super::super::super::recovery::SampleTarget {
            round,
            sample,
            process: "client",
            object_key: "registry",
        })),
        deadline_ms: 1_000,
        profile: None,
        authorization: None,
        probe: None,
    };
    super::request_ref(&request).expect("sample request ref")
}

// r[verify molten.consensus.reliability_recovery_read_refs]
#[test]
fn each_recovery_round_samples_under_refs_no_other_round_or_sample_uses() {
    let refs: std::collections::BTreeSet<String> =
        (0..3).flat_map(|round| (0..3).map(move |sample| sample_ref(round, sample))).collect();
    assert_eq!(refs.len(), 9, "three rounds of three samples take nine distinct refs");
}
