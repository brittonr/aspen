//! Handoff bundle, verification, promotion, and demotion receipt refs.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use crate::peering::tests::*;
use crate::peering::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Receipt ref, decision, and diagnostics of an evidence receipt.
type ReceiptPins<'a> = (&'a str, &'a str, &'a [&'a str]);

struct ObservedReceipt<'a> {
    value: &'a PackedValue,
    receipt_ref: &'a str,
    decision: &'a str,
    diagnostics: &'a [String],
}

fn assert_receipt(actual: ObservedReceipt<'_>, expected: ReceiptPins<'_>) {
    assert_eq!(canonical_hash(actual.value), actual.receipt_ref);
    let diagnostics = actual.diagnostics.iter().map(String::as_str).collect::<Vec<_>>();
    assert_eq!((actual.receipt_ref, actual.decision, diagnostics), (expected.0, expected.1, expected.2.to_vec()));
}

#[test]
fn handoff_receipts_match_the_shell() {
    assert_eq!(
        canonical_hash(&peer_bundle_value(&bundle())),
        "blake3:398264fcb0c6bc7a1edefe5877980f271729d9183402af1192a24c515181071f"
    );
    let pass = verify_peer(&verify_input()).expect("pass");
    assert_receipt(
        ObservedReceipt {
            value: &pass.value,
            receipt_ref: &pass.receipt_ref,
            decision: &pass.decision,
            diagnostics: &pass.diagnostics,
        },
        ("blake3:d522fb4920c8d81ae956623dbb7618a61247d43ef0c638fb477de44e453e0317", "pass", &[]),
    );
    let mut deny = verify_input();
    deny.bundle.members[1].name = "ticket".to_string();
    deny.bundle.members[0].scope = "wrong".to_string();
    deny.expected_peer_ref = ref_for("other");
    deny.expected_scope = "other".to_string();
    deny.at_tick = 6;
    deny.required_member_names.push("resource".to_string());
    let deny = verify_peer(&deny).expect("deny");
    assert_receipt(
        ObservedReceipt {
            value: &deny.value,
            receipt_ref: &deny.receipt_ref,
            decision: &deny.decision,
            diagnostics: &deny.diagnostics,
        },
        ("blake3:668f7eeb41b619865512231f1be7254959737690e4b0eca2a6089fbf93b413c2", "deny", &[
            "wrong peer binding",
            "wrong scope binding",
            "stale handoff ticket",
            "member ticket wrong scope",
            "duplicate member ticket",
            "missing bundle member authority",
            "missing bundle member resource",
        ]),
    );
}

#[test]
fn handoff_authority_denials_match_the_shell() {
    let bundle_ref = ref_for("bundle");
    let denial = as_authority_denial(BundleDenialRequest {
        bundle_ref: &bundle_ref,
        operation: "retention-delete",
    })
    .expect("denial");
    assert_receipt(
        ObservedReceipt {
            value: &denial.value,
            receipt_ref: &denial.receipt_ref,
            decision: &denial.decision,
            diagnostics: &denial.diagnostics,
        },
        ("blake3:79489d40e19ce35365a54e91b62bb7de786874f13a0b237823c20464c83df0d3", "deny", &[
            "handoff bundle blake3:dc5f1668dfd379c3d48199154e16a695a224140a0706f4379b2863098d99c152 is not authority, \
           provenance, source-gate, retention, execution, or resource trust for retention-delete",
        ]),
    );
    let mut bad = verify_input();
    bad.bundle.members[0].member_ref = "bad".to_string();
    let error = verify_peer(&bad).expect_err("member ref");
    assert_eq!(error.failure_text(), "invalid harness artifact: content ref must start with blake3:, got bad");
    let error = as_authority_denial(BundleDenialRequest {
        bundle_ref: "blake3:",
        operation: "op",
    })
    .expect_err("bundle ref");
    assert_eq!(
        error.failure_text(),
        "invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:"
    );
}

#[test]
fn promotion_receipts_match_the_shell() {
    let pass = preflight_peer(&request(vec!["node.publisher".to_string(), "node.reader".to_string()])).expect("pass");
    assert_receipt(
        ObservedReceipt {
            value: &pass.value,
            receipt_ref: &pass.receipt_ref,
            decision: &pass.decision,
            diagnostics: &pass.diagnostics,
        },
        ("blake3:8b575651d193c4dfec351e4978bfe37db3d9c5a4e014eaa80a678086a947bc8a", "pass", &[]),
    );
    assert_eq!(pass.admitted_roles, vec!["node.publisher".to_string(), "node.reader".to_string()]);
    let mut deny = request(vec!["raft-voter".to_string(), "publisher".to_string()]);
    deny.issuer_ref = deny.target_peer_ref.clone();
    deny.promotion_authority_refs.clear();
    deny.policy_refs.clear();
    deny.resource_refs.clear();
    deny.approval_refs.clear();
    deny.revocation_refs = vec![deny.issuer_ref.clone()];
    deny.at_tick = 5;
    let deny = preflight_peer(&deny).expect("deny");
    assert_receipt(
        ObservedReceipt {
            value: &deny.value,
            receipt_ref: &deny.receipt_ref,
            decision: &deny.decision,
            diagnostics: &deny.diagnostics,
        },
        ("blake3:94be5453f57d70ad02f501423f5f4d60e41e216ecefa1f7d887675327f9f0d1c", "deny", &[
            "self-promotion denied",
            "missing promotion authority",
            "missing promotion policy",
            "missing promotion resource",
            "stale promotion grant",
            "revoked promotion issuer",
            "Raft role raft-voter requires separate membership admission",
            "requested role raft-voter outside scope node",
            "missing approval subscriber-write-upgrade",
            "requested role publisher outside scope node",
        ]),
    );
    let mut global = request(vec!["linearizable-reader".to_string(), "other.role".to_string()]);
    global.scope = "global".to_string();
    let global = preflight_peer(&global).expect("global");
    assert_receipt(
        ObservedReceipt {
            value: &global.value,
            receipt_ref: &global.receipt_ref,
            decision: &global.decision,
            diagnostics: &global.diagnostics,
        },
        ("blake3:52370d7ee64ada5dae84cc35fdd8398771e710169ccbeda548bc4ee5728f388a", "deny", &[
            "Raft role linearizable-reader requires separate membership admission",
        ]),
    );
}

#[test]
fn demotion_receipts_match_the_shell() {
    let input = request(vec!["node.publisher".to_string(), "node.reader".to_string()]);
    let pass = demote_peer(&input, vec!["subscriber".to_string()]).expect("pass");
    assert_receipt(
        ObservedReceipt {
            value: &pass.value,
            receipt_ref: &pass.receipt_ref,
            decision: &pass.decision,
            diagnostics: &pass.diagnostics,
        },
        ("blake3:5e7e9375e11fe23db82073318248897b34f3efb57a0ee4756b31265ba613d583", "pass", &[]),
    );
    let deny = demote_peer(&input, vec!["node.reader".to_string()]).expect("deny");
    assert_receipt(
        ObservedReceipt {
            value: &deny.value,
            receipt_ref: &deny.receipt_ref,
            decision: &deny.decision,
            diagnostics: &deny.diagnostics,
        },
        ("blake3:9a0be970d24de1c12955b01f52e90e89dbb8f4e73e8d08448164b2726f379115", "deny", &[
            "demotion retained a requested revoked role",
        ]),
    );
    assert_eq!(deny.admitted_roles, vec!["node.reader".to_string()]);
}

fn bundle() -> PeerBundle {
    let member = |name: &str| PeerMember {
        name: name.to_string(),
        member_ref: ref_for(name),
        scope: "node-control".to_string(),
    };
    PeerBundle {
        peer_ref: ref_for("peer"),
        node_ref: ref_for("node"),
        topic: "node-control".to_string(),
        scope: "node-control".to_string(),
        expires_at_tick: 5,
        members: vec![member("ticket"), member("authority")],
        authority_refs: vec![ref_for("authority")],
        policy_refs: vec![ref_for("policy")],
        resource_refs: vec![ref_for("resource")],
    }
}

fn verify_input() -> PeerVerifyInput {
    PeerVerifyInput {
        bundle: bundle(),
        expected_peer_ref: ref_for("peer"),
        expected_scope: "node-control".to_string(),
        at_tick: 5,
        required_member_names: vec!["ticket".to_string(), "authority".to_string()],
    }
}

fn request(requested_roles: Vec<String>) -> PeerRequest {
    PeerRequest {
        issuer_ref: ref_for("issuer"),
        target_peer_ref: ref_for("peer"),
        target_session_ref: ref_for("session"),
        current_roles: vec!["subscriber".to_string()],
        requested_roles,
        scope: "node".to_string(),
        promotion_authority_refs: vec![ref_for("authority")],
        approval_refs: vec!["subscriber-write-upgrade".to_string()],
        policy_refs: vec![ref_for("policy")],
        resource_refs: vec![ref_for("resource")],
        revocation_refs: Vec::new(),
        expires_at_tick: 4,
        at_tick: 4,
    }
}
