//! Canonical refs of task, cutover and rollback receipts for each decision the pre-extraction root
//! reached (`molten` commit 493563368). Denials bind the state snapshot refs the capture recorded.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use std::collections::*;

use molten_preserves_core::build::*;

use crate::migrations::tests::fixtures::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A pass binds no snapshot.
const NO_SNAPSHOT: &str = "";

fn surfaces_plan() -> UpgradePlan {
    let expected = "blake3:f55a4371c874a1ef7f2dc2d920d0c449a805d3881f1e308f62b84571e4f907fd";
    pinned_plan(&plan_input(surface_tasks(), vec![old()]), PlanPin {
        validation_ref: PARITY_VALIDATION_REF,
        expected_ref: expected,
    })
}

#[test]
fn passing_task_and_cutover_receipts_keep_their_canonical_refs() {
    let plan = surfaces_plan();
    let decided_refs = [
        ("artifact", "blake3:576e94384b1a988d4d5e8fcd0dcf5b44c06659b27a7a538af8b288f88753044e"),
        ("schema", "blake3:27e50ec1a217433410f85b6d1a8f72c319920a080877da9b044580971f027861"),
        ("policy", "blake3:d59681c2f25fda792aa8583c53de5513c29552be424ae56b873a4bbe4924259b"),
        ("bridge", "blake3:dcde51e25a4d67d95194f552dc6ad01ecc59c0c1f8492e2653031f2c500b0221"),
        ("docs", "blake3:2fc36e9ccfe975966aa631ba79612ce5c7e6c0c5b3fadbb0dfe8a9d38953ab2e"),
        ("transcript", "blake3:1c5285f493d9b9679016f9d0e36e16a7f5f8a643f9d5002e20f8163501c29aa3"),
    ];
    for (task_id, expected) in decided_refs {
        let receipt_ref = task_receipt_ref(
            &plan,
            ReceiptTaskContext {
                task_id,
                snapshot_ref: NO_SNAPSHOT,
            },
            decided(&plan, task_id),
        );
        assert_eq!((task_id, receipt_ref), (task_id, expected.to_string()));
    }
    let cutover = &plan.tasks[6];
    let completed = ["artifact", "schema", "policy", "bridge", "docs", "transcript"];
    let mut completion = Completed(completed.into_iter().collect());
    let readiness = crate::migrations::evaluate_cutover_readiness(&plan, cutover, &mut completion).expect("readiness");
    let expected = "blake3:5d8bdbcdce8088d5e0995a66af57bc9fafa0b0a1373b45b1611898aab3962264";
    assert_eq!(
        task_receipt_ref(
            &plan,
            ReceiptTaskContext {
                task_id: "cutover",
                snapshot_ref: NO_SNAPSHOT
            },
            readiness
        ),
        expected
    );
}

#[test]
fn rollback_receipts_and_pointer_keep_their_canonical_refs() {
    let plan = surfaces_plan();
    let expected = [
        ("artifact", "blake3:c147dba7b3c9f86d9b54a9ded38776558cc3e4263384786696074edcb5e58a0c", false),
        ("bridge", "blake3:06edd0100fb44707d4ac487c7023a00205afd8a135916fa72c9f4831fdb06848", false),
        ("transcript", "blake3:6c6d548970b682d863ca5e4f4fc9fd714e04cb1316beb99bf0f481c7b1541f12", false),
        ("cutover", "blake3:b3c833b3c7134d245fccabe9f71365e6a865946b6b45986bc3cc2a32296d52e3", true),
    ];
    for (task_id, receipt_ref, has_pointer) in expected {
        let task = plan.task(task_id).expect("task");
        let reversal = crate::migrations::rollback_decision(&plan.plan_ref, task).expect("rollback");
        let receipt = crate::migrations::rollback_receipt_value(&plan, task, &reversal.outcome).expect("receipt");
        assert_eq!(
            (task_id, canonical_hash(&receipt), reversal.pointer.is_some()),
            (task_id, receipt_ref.to_string(), has_pointer)
        );
    }
    let cutover = &plan.tasks[6];
    let pointer = crate::migrations::rollback_decision(&plan.plan_ref, cutover)
        .expect("rollback")
        .pointer
        .expect("pointer");
    assert_eq!(canonical_hash(&pointer), "blake3:1bdf5335886e25ddb3dddca03dcf4f0f88a396adc4e912fdbafbf2f4b96e2185");
}

/// `(case, task, plan ref, receipt ref, state snapshot ref)` for each task kind's denial.
fn denial_cases() -> [(&'static str, crate::migrations::UpgradeTaskInput, &'static str, &'static str, &'static str); 6]
{
    let raw: [(&str, &str, (Option<String>, Option<String>), &[&str], &str, &str, &str); 6] = [
        (
            "transcript",
            "transcript-rerun",
            (None, None),
            &[],
            "blake3:739b63986cfd86ecc19bf672c34f927683f62cf1d7a47446ee8c865f89ce2a16",
            "blake3:7acc191ec1f41dea7315259ecb31f707a4b1cea3772b081fef0ca619446e5503",
            "blake3:9f9ac67120501ea6f26aa7648af36e68c7106bdc6a2f2bfd1524c73c66af1d7f",
        ),
        (
            "storage",
            "migrate-storage",
            both(),
            &["storage-policy"],
            "blake3:358c27865f122e234b65edb2e78d18e9182ec49e68c4bdf3175c3ef629129d54",
            "blake3:156b938321c5b97a21d31787fb102542d8196d68d1d9bb99a0c862c77bc01777",
            "blake3:9bf716cd29982692b24ddd6e825526ad8cb3be6bba4237f6d661dd0b59ddf63d",
        ),
        (
            "artifact",
            "replace-artifact",
            both(),
            &[],
            "blake3:249b07e8cd856a3064a3a3ffd77664324926b617da4b3ab408a29ed8a611fea5",
            "blake3:a17e7958ad9e8b4d41b07cc5f8f9e2ed29118183870a3da06226bba9c1fbe5e5",
            "blake3:77ccf6c7ed750ee99d7b9d433cb1bb0750cac5b26a4168f1b52ee594793af327",
        ),
        (
            "bridge",
            "install-protocol-bridge",
            both(),
            &[],
            "blake3:b5edd886afdc50335d8edb49691937d7c704c05d87f90c6aa4986fdef363f19a",
            "blake3:55b54e9be0bed4cd7aaeadad640deb2c60768594c3fa818e50f0129c7cbaa752",
            "blake3:a53800d50af4b419670aa1feb3a980ca7340222cfa23352a2f04407e352476b3",
        ),
        (
            "handler",
            "update-handler-policy",
            both(),
            &[],
            "blake3:31ffebf73573104e7dab4d59f8f4c18b60f89e1077186f8e43a3c6c851a0c83d",
            "blake3:00a4e42b2401df4bbc4ab08916aa1674e141c72e68010bc692052944c01c0388",
            "blake3:4abaf021637d409ba2a64a5e44ca4472f6b1ac5f2dbf64d965308b8203c84351",
        ),
        (
            "cleanup",
            "cleanup",
            (Some(old()), None),
            &[],
            "blake3:9f78a2ee6da0416d3ce7ca870654e1731ef0fc80929d20fd818106db05b5a651",
            "blake3:9e3c20ed39d96e84de515b80e01f42d84725b4dfd3bab9a428294fa404c00985",
            "blake3:529be954a0e12e6f37a4bacb794d6a5163b2d3be49339288c616c75e8d62fa4d",
        ),
    ];
    assert_eq!(raw.len(), 6);
    assert!(raw.iter().all(|(task_id, ..)| !task_id.is_empty()));
    raw.map(|(task_id, kind, refs, pre, plan_ref, receipt_ref, snap)| {
        (task_id, task(TaskSpec { task_id, kind }, refs, pre, &[]), plan_ref, receipt_ref, snap)
    })
}

#[test]
fn task_denial_receipts_keep_their_canonical_refs() {
    for (case, task_input, plan_ref, receipt_ref, snapshot_ref) in denial_cases() {
        let plan = pinned_plan(&plan_input(vec![task_input], vec![old()]), PlanPin {
            validation_ref: PARITY_VALIDATION_REF,
            expected_ref: plan_ref,
        });
        let task = &plan.tasks[0];
        let outcome = match crate::migrations::resolve_task(task).expect("resolve") {
            crate::migrations::TaskResolution::Decided(outcome) => outcome,
            crate::migrations::TaskResolution::Cleanup => {
                crate::migrations::cleanup_evidence_denial(task).expect("denial")
            }
            other => panic!("{case}: unexpected {other:?}"),
        };
        assert_eq!(
            (
                case,
                task_receipt_ref(
                    &plan,
                    ReceiptTaskContext {
                        task_id: case,
                        snapshot_ref
                    },
                    outcome
                )
            ),
            (case, receipt_ref.to_string())
        );
    }
}

#[test]
fn cleanup_held_by_the_store_denies_with_the_admission_receipt() {
    let tasks = vec![task(
        TaskSpec {
            task_id: "cleanup-held",
            kind: "cleanup",
        },
        (Some(old()), None),
        &["retention"],
        &["impact"],
    )];
    let plan_ref = "blake3:701812129956493a927576dec899ef44b2f285e48f0eb610cdb4f94d930cd4bd";
    let plan = pinned_plan(&plan_input(tasks, vec![old()]), PlanPin {
        validation_ref: PARITY_VALIDATION_REF,
        expected_ref: plan_ref,
    });
    let task = &plan.tasks[0];
    assert_eq!(crate::migrations::cleanup_evidence_denial(task), None);
    let target = crate::migrations::cleanup_target(task);
    let holders = [
        format!("upgrade plan retains {target}"),
        format!("upgrade receipt retains {target}"),
    ];
    let admission_ref = canonical_hash(&crate::migrations::cleanup_receipt_value(target, &holders).expect("admission"));
    assert_eq!(admission_ref, "blake3:f817d67a24f4a91f38190d0285f88237f2122853872d7e5c54229263a7311a35");
    let outcome = crate::migrations::cleanup_outcome(crate::migrations::CleanupAdmission::Denied, &admission_ref);
    let snapshot_ref = "blake3:db84085bec96c1ddbc75f79259f7ea9c181882098365e9cdbad6d1d7d3915244";
    let expected = "blake3:513db0bf251b07aea790f206ffc7c1263d558a7dc7555474e45415c344207c01";
    assert_eq!(
        task_receipt_ref(
            &plan,
            ReceiptTaskContext {
                task_id: "cleanup-held",
                snapshot_ref
            },
            outcome
        ),
        expected
    );
}

fn transcript_and_cutover() -> Vec<crate::migrations::UpgradeTaskInput> {
    [
        ("transcript", "transcript-rerun", (None, None), &["replay-pass"][..]),
        ("cutover", "cutover", both(), &[]),
    ]
    .into_iter()
    .map(|(task_id, kind, refs, pre)| task(TaskSpec { task_id, kind }, refs, pre, &[]))
    .collect()
}

#[test]
fn cutover_denials_keep_their_canonical_refs() {
    let ctx = |task_id, snapshot_ref| ReceiptTaskContext { task_id, snapshot_ref };
    let prior_plan_ref = "blake3:ea49f00d2cc5bea27d4d279763f0ca7390d9f988c1ff9c437e6c542010e42e4d";
    let plan = pinned_plan(&plan_input(transcript_and_cutover(), vec![old()]), PlanPin {
        validation_ref: PARITY_VALIDATION_REF,
        expected_ref: prior_plan_ref,
    });
    let mut nothing_done = Completed(BTreeSet::new());
    let prior = crate::migrations::first_incomplete_prior_task(&plan, "cutover", &mut nothing_done).expect("order");
    let outcome = crate::migrations::prior_cutover_outcome(&plan.tasks[1], &prior.expect("transcript pending"));
    let snapshot_ref = "blake3:0e689d026df1c7f25ed7721468a95d55e639262fd02aa3dec4caa7df7e92e393";
    let expected = "blake3:b3eb5cf0e337ff6d3aabe8eb329936360b46873be6404a1b26bc28ed7d418fba";
    assert_eq!(task_receipt_ref(&plan, ctx("cutover", snapshot_ref), outcome), expected);

    let readiness_plan_ref = "blake3:32153d4d9ea8dca0bac1a6c095021d3e8c5e6abdf7a571748a112b3a17d70403";
    let plan = pinned_plan(&plan_input(transcript_and_cutover(), Vec::new()), PlanPin {
        validation_ref: PARITY_VALIDATION_REF,
        expected_ref: readiness_plan_ref,
    });
    let transcript_ref = task_receipt_ref(&plan, ctx("transcript", NO_SNAPSHOT), decided(&plan, "transcript"));
    assert_eq!(transcript_ref, "blake3:572499a22ed26742586e0c9c4eda0ca7c5f7909655ff10bd7f132fae51fd0fbf");
    let mut transcript_done = Completed(["transcript"].into_iter().collect());
    let readiness =
        crate::migrations::evaluate_cutover_readiness(&plan, &plan.tasks[1], &mut transcript_done).expect("ready");
    assert_eq!(readiness.diagnostics, ["cutover requires rollback strategy refs"]);
    let snapshot_ref = "blake3:82399f23bb8ac80b44a4d240ddc1cdff384a8c28cf2a54271af7e2c6e624f5e9";
    let expected = "blake3:b29e5b4cd1f952a12a7884c83d9d78830952e8bfc23e8afa4f37e99dc24e2fba";
    assert_eq!(task_receipt_ref(&plan, ctx("cutover", snapshot_ref), readiness), expected);
}
