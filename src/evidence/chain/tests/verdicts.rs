//! Byte parity of the kernel's chain verify receipts and fork evidence with the values the shell
//! built with the rail's `IOValue` builders before the extraction. Each `rail_*` builder
//! transcribes the shell encoder at `bf7851dcd`.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::parity::*;
use super::*;

/// The check decision the kernel's `diagnose` module returned at `bf7851dcd`.
fn check_decision(diagnostics: &[ChainDiagnostic], failing_kinds: &[&str]) -> &'static str {
    let has_failure = diagnostics.iter().any(|diagnostic| failing_kinds.contains(&diagnostic.kind.as_str()));
    if has_failure { "fail" } else { "pass" }
}

fn fork_decision(diagnostics: &[ChainDiagnostic], fork_policy: ChainForkPolicy) -> &'static str {
    let has_fork = diagnostics
        .iter()
        .any(|diagnostic| matches!(diagnostic.kind.as_str(), "fork" | "sequence-conflict"));
    match (has_fork, fork_policy) {
        (false, _) => "pass",
        (true, ChainForkPolicy::RejectUnexpectedForks) => "fail",
        (true, ChainForkPolicy::RetainForkEvidence) => "retained",
    }
}

fn rail_verify_checks(diagnostics: &[ChainDiagnostic], fork_policy: ChainForkPolicy) -> Vec<IoValue> {
    let check =
        |label: &str, kinds: &[&str]| record("check", vec![string(label), string(check_decision(diagnostics, kinds))]);
    vec![
        check("no-gap-segment", &["gap", "genesis-invalid", "append-invalid", "cycle"]),
        record("check", vec![
            string("no-fork-policy"),
            string(fork_decision(diagnostics, fork_policy)),
        ]),
        check("payload-availability", &["missing-payload"]),
        check("anchor-descent", &["missing-anchor", "anchor-chain-mismatch", "anchor-descent"]),
        check("expected-head", &["missing-head", "head-chain-mismatch", "stale-head"]),
    ]
}

fn rail_verify_receipt(input: &ChainVerifyReceiptPolicyValueInput<'_>) -> IoValue {
    let receipt = input.receipt;
    debug_assert!(!receipt.decision.is_empty());
    debug_assert!(matches!(receipt.decision, "pass" | "fail"));
    let diagnostic = |diagnostic: &ChainDiagnostic| {
        record("diagnostic", vec![
            string(&diagnostic.kind),
            string(&diagnostic.detail),
            refs(&diagnostic.refs),
        ])
    };
    record("chain-verify-receipt-v1", vec![
        string(crate::codec::EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA),
        record("decision", vec![string(receipt.decision)]),
        chain_record(receipt.chain),
        record("anchor", vec![optional_ref(receipt.anchor_ref)]),
        record("expected-head", vec![optional_ref(receipt.expected_head)]),
        record("discovered-heads", vec![refs(receipt.discovered_heads)]),
        record("verified-links", vec![refs(receipt.verified_links)]),
        record("payloads", vec![refs(receipt.payload_refs)]),
        record("predicates", vec![refs(input.predicate_receipt_refs)]),
        record("diagnostics", vec![sequence(receipt.diagnostics.iter().map(diagnostic).collect())]),
        record("checks", vec![sequence(rail_verify_checks(receipt.diagnostics, input.fork_policy))]),
    ])
}

#[test]
fn chain_verify_receipt_bytes_match_the_rail_encoding() {
    let chain = scope();
    let (heads, links, payloads) = (vec![reference("head")], vec![reference("link")], vec![reference("payload")]);
    let diagnostics = [
        ChainDiagnostic::new("gap", "sequence gap", vec![reference("link")]),
        ChainDiagnostic::new("fork", "two heads", heads.clone()),
        ChainDiagnostic::new("missing-payload", "payload unavailable", payloads.clone()),
        ChainDiagnostic::new("stale-head", "head moved", Vec::new()),
    ];
    let receipt = |diagnostics| ChainVerifyReceiptValueInput {
        decision: "fail",
        chain: &chain,
        anchor_ref: Some("blake3:anchor"),
        expected_head: None,
        discovered_heads: &heads,
        verified_links: &links,
        payload_refs: &payloads,
        diagnostics,
    };
    let predicates = vec![reference("predicate")];
    for (diagnostics, fork_policy) in [
        (&diagnostics[..], ChainForkPolicy::RejectUnexpectedForks),
        (&diagnostics[..], ChainForkPolicy::RetainForkEvidence),
        (&[][..], ChainForkPolicy::RetainForkEvidence),
    ] {
        let input = ChainVerifyReceiptPolicyValueInput {
            receipt: receipt(diagnostics),
            predicate_receipt_refs: &predicates,
            fork_policy,
        };
        let kernel = super::super::chain_verify_receipt_value_with_policy(&input).expect("verify receipt");
        assert_same_bytes(&kernel, &rail_verify_receipt(&input));
    }
    let kernel = super::super::chain_verify_receipt_value(&receipt(&diagnostics[..])).expect("verify receipt");
    assert_same_bytes(
        &kernel,
        &rail_verify_receipt(&ChainVerifyReceiptPolicyValueInput {
            receipt: receipt(&diagnostics[..]),
            predicate_receipt_refs: &[],
            fork_policy: ChainForkPolicy::RejectUnexpectedForks,
        }),
    );
}

#[test]
fn chain_fork_evidence_bytes_match_the_rail_encoding() {
    let chain = scope();
    let children = vec![reference("child-a"), reference("child-b")];
    let parent = reference("parent");
    for (fork_policy, profile, decision) in [
        (ChainForkPolicy::RejectUnexpectedForks, "reject-unexpected-forks", "reject"),
        (ChainForkPolicy::RetainForkEvidence, "retain-fork-evidence", "retain"),
    ] {
        let input = ChainForkRecordValueInput {
            chain: &chain,
            parent_ref: Some(&parent),
            child_refs: &children,
            selected_head: None,
            fork_policy,
        };
        let kernel = super::super::chain_fork_record_value(&input).expect("fork evidence");
        let rail = record("chain-fork-evidence-v1", vec![
            string(crate::codec::EVIDENCE_CHAIN_FORK_EVIDENCE_SCHEMA),
            chain_record(&chain),
            record("parent", vec![optional_ref(Some(&parent))]),
            record("children", vec![refs(&children)]),
            record("selected-head", vec![optional_ref(None)]),
            record("profile", vec![string(profile)]),
            record("decision", vec![string(decision)]),
            record("checks", vec![sequence(vec![
                pass("fork-detected"),
                pass("fork-policy-profile"),
                pass("diagnostic-retention"),
            ])]),
        ]);
        assert_same_bytes(&kernel, &rail);
        assert_eq!(parse_chain_fork_record(&kernel).expect("parse").evidence_ref, canonical_hash(&rail).expect("ref"));
    }
}
