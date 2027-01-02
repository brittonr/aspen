//! Canonical refs of plans, tasks, compatibility windows, name pointers and session, pointer and
//! cleanup receipts, as the pre-extraction root built them (`molten` commit 493563368).
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::build::*;

use crate::migrations::tests::fixtures::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const SURFACES_PLAN_REF: &str = "blake3:f55a4371c874a1ef7f2dc2d920d0c449a805d3881f1e308f62b84571e4f907fd";

const TASK_VALUE_REFS: [(&str, &str); 7] = [
    ("artifact", "blake3:8f143f1aa1516271076b5afff3f1c4d6a8dada7973069eaab8ee87a48f2ca09f"),
    ("schema", "blake3:5202a11286b3a65b801d9f80384a27ad3cc274fbbd6860367e443913a8cc6622"),
    ("policy", "blake3:29aa56d8e9f20316b69a206ac3bc4fb3fb9bd2c9f62f63cab000c4e3d5d8fdad"),
    ("bridge", "blake3:6e329a2051ef25604eadf2f4f92f2a9d80dcfaccad461482f0715f1bc31456bd"),
    ("docs", "blake3:7078b7c126a7ae3693a467613d98497ac0de67e79b2da1f989d8adf7f32c8a99"),
    ("transcript", "blake3:2638b41c4febe1c806c918a12d72d1eadd846f99dadf4d51b91a7296f49b98a7"),
    ("cutover", "blake3:85e9cc8a7794364bbdec0f9e00420894257b42c50cd4e0e44dc7d997c0b762b8"),
];

#[test]
fn task_values_keep_their_canonical_refs() {
    for (task, (task_id, expected)) in surface_tasks().iter().zip(TASK_VALUE_REFS) {
        let value = crate::migrations::upgrade_task_value(task).expect("task value");
        assert_eq!((task_id, canonical_hash(&value)), (task.task_id.as_str(), expected.to_string()));
    }
}

#[test]
fn compatibility_window_keeps_its_canonical_ref() {
    let input = plan_input(surface_tasks(), vec![old()]);
    let value = crate::migrations::compatibility_window_value(&input.compatibility).expect("window");
    assert_eq!(canonical_hash(&value), "blake3:1d7a59474de0862d40038881cb960ae885794df20f526a735b48861d22927a2a");
}

#[test]
fn plan_value_keeps_its_canonical_ref_and_binds_the_source_gate_validation() {
    let plan = pinned_plan(&plan_input(surface_tasks(), vec![old()]), PlanPin {
        validation_ref: PARITY_VALIDATION_REF,
        expected_ref: SURFACES_PLAN_REF,
    });
    assert_eq!(plan.evidence_refs, vec![test_ref("review-evidence"), PARITY_VALIDATION_REF.to_string()]);
    assert_eq!(plan.compatibility.expires_at, Some(64));
    let receipt = crate::migrations::session_receipt_value(&plan).expect("session receipt");
    assert_eq!(canonical_hash(&receipt), "blake3:9883d3faeb85c0041f8a2b14fba9f5713d05160fccfb46ffcaf449fb75f9daf8");
}

#[test]
fn name_move_plan_keeps_its_canonical_ref() {
    let input = NameMovePlanInput {
        session_id: "parity-upgrade".to_string(),
        name: "parity/name".to_string(),
        from_ref: old(),
        to_ref: new(),
        initiator_ref: test_ref("initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![test_ref("transcript-pass")],
        source_gate_receipt_values: vec![gate_receipt()],
    };
    crate::migrations::validate_name_move(&input).expect("name move admitted");
    let plan_input = crate::migrations::name_move_plan_input(&input, vec![old()]);
    let expected = "blake3:fbc5d64b5c51531e31b25f18b343e7029fbe7ac31c241eee12aa2dec77771b68";
    let plan = pinned_plan(&plan_input, PlanPin {
        validation_ref: PARITY_VALIDATION_REF,
        expected_ref: expected,
    });
    let task_ids: Vec<&str> = plan.tasks.iter().map(|task| task.task_id.as_str()).collect();
    assert_eq!(task_ids, ["compatibility-alias", "transcript-gate", "move-name", "cutover"]);
}

#[test]
fn name_pointer_and_its_receipts_keep_their_canonical_refs() {
    let first_receipt = crate::migrations::name_pointer_receipt_value(&old()).expect("first receipt");
    let first_receipt_ref = canonical_hash(&first_receipt);
    assert_eq!(first_receipt_ref, "blake3:87b9c9f6ee59c7a60537cc120ca0cdf9005fc6b92cdd2852374721deaff86b0d");
    let first = pointer(PointerRefs {
        artifact_ref: &old(),
        previous_ref: None,
        receipt_ref: &first_receipt_ref,
    });
    assert_eq!(canonical_hash(&first), "blake3:c80a74e49cbb9d02764f4d7d3147bffe3c92ed9ee4d37b2c9350ad1eed9ac38f");
    let second_receipt_ref = canonical_hash(&crate::migrations::name_pointer_receipt_value(&new()).expect("second"));
    assert_eq!(second_receipt_ref, "blake3:ad0e394af27da5cb09b66d0106032a3eed19b3b225a8a41e2aa83b2bcd470709");
    let second = pointer(PointerRefs {
        artifact_ref: &new(),
        previous_ref: Some(&old()),
        receipt_ref: &second_receipt_ref,
    });
    assert_eq!(canonical_hash(&second), "blake3:6859ba7aa38689a05b6b9eaffe71fc8327f088e7af0c4453c5e7476f29f848fc");
    let parsed = crate::migrations::parse_name_pointer(&second).expect("parse pointer");
    assert_eq!((parsed.artifact_ref, parsed.previous_ref), (new(), Some(old())));
}

struct PointerRefs<'a> {
    artifact_ref: &'a str,
    previous_ref: Option<&'a str>,
    receipt_ref: &'a str,
}

fn pointer(refs: PointerRefs<'_>) -> molten_preserves_core::model::PackedValue {
    crate::migrations::name_pointer_value(&NamePointerInput {
        name: "parity/name",
        pointer_kind: "name",
        artifact_ref: refs.artifact_ref,
        previous_ref: refs.previous_ref,
        receipt_ref: refs.receipt_ref,
    })
    .expect("pointer value")
}

#[test]
fn cleanup_receipts_keep_their_canonical_refs() {
    let pass = crate::migrations::cleanup_receipt_value(&old(), &[]).expect("cleanup pass");
    assert_eq!(canonical_hash(&pass), "blake3:d00640a4659ca012f7e068cfaad45c74b7dfc9e3f17551e29b9f33c1d27c4621");
    let holders = [
        format!("name pointer parity/name retains {}", old()),
        format!("upgrade receipt retains {}", old()),
    ];
    let deny = crate::migrations::cleanup_receipt_value(&old(), &holders).expect("cleanup deny");
    assert_eq!(canonical_hash(&deny), "blake3:e7f15c7783738a04ee071054a5e59fc0fc4f111fd97c1bb5c7054684dec54c76");
    let receipt = crate::migrations::parse_upgrade_receipt(&deny).expect("parse cleanup receipt");
    assert_eq!((receipt.operation.as_str(), receipt.decision.as_str()), ("cleanup", "deny"));
}
