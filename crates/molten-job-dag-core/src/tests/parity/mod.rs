//! Parity pins against the pre-extraction root job DAG (`6c0716b44`, root test
//! `job_dag_parity_capture`): every pure row of that capture is rebuilt here from the same fixed
//! inputs with the kernel's public builders and must yield the same canonical `blake3:` ref (or,
//! for order/chain rows, the same listing).
//!
//! Pinned: nodes, edges, the v1 and sum graphs and their job refs, output requests (explicit and
//! default), plan/profile/fusion records and Trellis-style order and dependency indices for the v1
//! and sum graphs and the explicit request, sync/admission/execution requests, content refs, the
//! blob-ref submission, builtin stage operations, `local_ref`, job/analysis/admission/execution
//! receipts (including the missing-admission deny), stage verdicts and the admission plan record,
//! blob-ref status and receipts, loopback sync receipts, the worker request, assignment, status,
//! result, receipt, schedule receipt and replay reports, and the remote-execution descriptor,
//! request, closure plans and admission receipts.
//!
//! Skipped as shell-only: selected-sequence rows (their stage signatures hash the shell
//! registry's source text), `run.*` and `memo_key.*` plus `job_tool_ref` (stage execution and the
//! eval cache), `loopback.*` (registry, provenance, authority and octet-gate state), and the
//! `worker_delivery.*` remote-dataspace envelope refs (entered below only as the literal
//! `DeliveryBinding` the worker records bind).
// r[verify molten.job_dag.no_std_job_dag_kernel]

mod asks;
mod delegates;
mod fixtures;
mod ledgers;
mod offloads;
mod shapes;

use fixtures::*;
use molten_preserves_core::build::*;

use crate::delegation::*;
use crate::estimates::*;
use crate::graph::*;
use crate::intake::*;
use crate::offload::*;
use crate::ordering::*;
use crate::outcomes::*;

type Packed = molten_preserves_core::model::PackedValue;

/// Test-only dependency oracle: Kahn's algorithm that always takes the smallest ready index, with
/// readiness by membership. The `molten` shell binds the kernel port to Trellis's verified
/// functions instead; on the captured graphs every topological order is unique, so both agree.
struct KahnOracle;

impl DependencyOracle for KahnOracle {
    fn topological_order(&self, edges: &[(u64, u64)], node_count: u64) -> Option<Vec<u64>> {
        let mut indegree = std::collections::BTreeMap::new();
        for &(_, to) in edges {
            *indegree.entry(to).or_insert(0_u64) += 1;
        }
        let mut ready = (0..node_count)
            .filter(|node| !indegree.contains_key(node))
            .collect::<std::collections::BTreeSet<_>>();
        let mut order = Vec::new();
        while let Some(next) = ready.pop_first() {
            order.push(next);
            for &(_, to) in edges.iter().filter(|(from, _)| *from == next) {
                let remaining = indegree.get_mut(&to)?;
                *remaining -= 1;
                if *remaining == 0 {
                    ready.insert(to);
                }
            }
        }
        (u64::try_from(order.len()).ok() == Some(node_count)).then_some(order)
    }

    fn is_topological_order(&self, edges: &[(u64, u64)], node_count: u64, order: &[u64]) -> bool {
        let mut position = std::collections::BTreeMap::new();
        for (index, &node) in order.iter().enumerate() {
            if node >= node_count || position.insert(node, index).is_some() {
                return false;
            }
        }
        let is_complete = u64::try_from(order.len()).ok() == Some(node_count);
        is_complete && edges.iter().all(|(from, to)| position.get(from) < position.get(to))
    }

    fn deps_satisfied(&self, deps: &[u64], completed: &[u64]) -> bool {
        deps.iter().all(|dep| completed.contains(dep))
    }

    fn unsatisfied_count(&self, deps: &[u64], completed: &[u64]) -> u64 {
        deps.iter().filter(|dep| !completed.contains(dep)).count() as u64
    }
}

/// Assert that `actual` equals the base capture's pin for `row`.
fn pin(row: &str, actual: &str) {
    assert_eq!(actual, expected(row), "parity row {row}");
}

/// The base capture's value for `row`.
fn expected(row: &str) -> &'static str {
    match row {
        "node.source" => "blake3:d431758d755328e3f0a7d09bae79b54b67f63a1840fae4ffb4e0efa5a8a010e4",
        "node.map_wrap" => "blake3:28929219725fa3f4c6fd4683ffd5a6c2b3060349c7ad44a336ad4c3f6e5a806c",
        "node.filter_match_record" => "blake3:bb4c9a5ef26afb7fb0c1113074030906a492893c868139d2aec385df8c0bd0f1",
        "node.reduce_sum_u64" => "blake3:c75f59b2af10bc9bad106429e04a33c44dba4af86f7e8bc0d98164ee6e9dc695",
        "node.materialize_inline" => "blake3:498fb57311c155f6499fead25319c402e65305379a5443b4810525de320122c5",
        "node.annotated_identity" => "blake3:3dadcd9c091d9ceb01aaa8d0fc5fdb0be52b7055cfa531105a0324494b0ff48d",
        "edge.stream" => "blake3:8942b6d29dd935110876f2ce52ca28ef2d4602343f2b7c330f670e5bf2e06ad7",
        "edge.typed_ref_partitioned" => "blake3:e9824d2b01fab969a9e48896335a565e17cbf706b581914afa08745a7a896d11",
        "edge.content_ref_single" => "blake3:f0575ba3f0968ce9812b17cdd57eb0c401d10ca20a100b95b9d11c490427b4a6",
        "dag.v1.value" => "blake3:e99b985f947152de7630c322874730d9829a0a9e07e3e75f21e33b83ace58af8",
        "dag.v1.job_ref" => "blake3:e99b985f947152de7630c322874730d9829a0a9e07e3e75f21e33b83ace58af8",
        "dag.sum.value" => "blake3:08f6635fabdb3ac06b625af5861560044816afe10a0f67a3b3e5ce9c448889e3",
        "dag.sum.job_ref" => "blake3:08f6635fabdb3ac06b625af5861560044816afe10a0f67a3b3e5ce9c448889e3",
        "output_request.v1.explicit" => "blake3:3cfe55ce9594301b827313276067cf1eb706445026c9408690d2e8ccf6cf388c",
        "output_request.v1.default.request_ref" => {
            "blake3:e90962e52c2b370a4d13015eb000e9e4453c03e1ec8b9c391c630eaa8798c703"
        }
        "output_request.sum.default.request_ref" => {
            "blake3:17fb3d2bafe3c636fdbe7432cb3c24878759a9a70d873e7e4a60b0349eb5ceda"
        }
        "plan.v1.plan_ref" => "blake3:5218afdaed044e04e8760bac0cfea8316f0e140f4660efdf7a31a84761d2b658",
        "plan.v1.receipt" => "blake3:f0c07dcc1292bbd35fd05ca0ec5d2b96e8b4059e0a3ffbf552ce29061bad4268",
        "plan.v1.stage_order" => "[source,map,filter,out]",
        "profile.v1.profile_ref" => "blake3:0c883b4a11abca278ce3fec18799404e4769acaa494afec488e1ee515e8333db",
        "profile.v1.receipt" => "blake3:559070ec819fb97798c0611495ce78698195696dbeed9c606fcd561e36e0be13",
        "fusion.v1.fusion_ref" => "blake3:e32abeb8e7de7fdcb4d0ccd1dcadeb72d2e41fdaa52b5d81fad8862506544570",
        "fusion.v1.receipt" => "blake3:0520aa6af7f534fdfa2b756cbda2a50db48f99d7b761201b0c323d92f391fe3e",
        "fusion.v1.chains" => "[map>filter]",
        "trellis.v1.order_ids" => "[source,map,filter,out]",
        "trellis.v1.dependency_indices" => "[filter:1,map:3,out:0,source:]",
        "plan.sum.plan_ref" => "blake3:c1c794d6584869fc4c0e60ffedc599e6170ade0d0e47575868bf9f7b8fa12e0b",
        "plan.sum.receipt" => "blake3:b5cb4571c90d7094719812bdbead54126f2c7f60666b053551210d6eb3bc2815",
        "plan.sum.stage_order" => "[source,sum,out]",
        "profile.sum.profile_ref" => "blake3:979e52b774c8f022a9dd0283861a33787a814b8ea9ff347f3d2375cfce58db5a",
        "profile.sum.receipt" => "blake3:6086f27db0a538dbd895efbd20a9649b8e23be96a914ce4976d74bbe2403088e",
        "fusion.sum.fusion_ref" => "blake3:746d1c85c49d44a8f097cfa1b8e0ef658161cfccd59442d93de58755baa6eadf",
        "fusion.sum.receipt" => "blake3:b3127339d26603f512226b4b8fc143e63e64d4d207f52192378d17a03e36c127",
        "fusion.sum.chains" => "[]",
        "trellis.sum.order_ids" => "[source,sum,out]",
        "trellis.sum.dependency_indices" => "[out:2,source:,sum:1]",
        "plan.v1.explicit_request.plan_ref" => {
            "blake3:5bc0e2981ee8df75f98b653a324b7e28186516a5f322ba8bcd6c271763a0c8cc"
        }
        "plan.v1.explicit_request.receipt" => "blake3:9e30b4ceee24b86b89bb882dffc976a74758426a0c76a4af3704c0f08509e77d",
        "sync_request.value" => "blake3:4242c7eee5d75c08306c95068a56025848ec0b9ac73dce1432c6c7f4c2da8324",
        "sync_request.request_ref" => "blake3:4242c7eee5d75c08306c95068a56025848ec0b9ac73dce1432c6c7f4c2da8324",
        "admission_request.request_ref" => "blake3:8b7f2b7111a196373e791f4d3b1674b2b886441c9a60cf00b7cd97106da8cfb1",
        "execution_request.request_ref" => "blake3:abeec259df5e19454561b485566a8d1291f09ae3e4643f80f5664155cea6c4f7",
        "execution_request.value" => "blake3:abeec259df5e19454561b485566a8d1291f09ae3e4643f80f5664155cea6c4f7",
        "content_ref.executable" => "blake3:46c09947516755fc02b0ed540b0448fba2cab380e91fe4f9e6928db3dffeb9cd",
        "content_ref.input_with_schema" => "blake3:0f0b0f3ff788caa3937a3c839e6d9cc3f0d0cdf3addb17fc3ca9021f261e6708",
        "ref_submission.value" => "blake3:6d98cf9de54fc9c6c850519a74f1f999f39ad0db649061258c350c1fc71218f8",
        "ref_submission.submission_ref" => "blake3:6d98cf9de54fc9c6c850519a74f1f999f39ad0db649061258c350c1fc71218f8",
        "builtin_op.source" => "blake3:dd08d7a801d58cb35e234282231a208fb34ddf7955672ba2000e8149d60d42c6",
        "builtin_op.materialize" => "blake3:a16df81a5c18212a29ab214422a7710592faab6f86d22fc81969aa81b41819f0",
        "builtin_op.identity" => "blake3:666b8cb241367287832f60ee049ba9eb2cb7c8605f2ce3a3edb6fb14335e6df1",
        "builtin_op.wrap" => "blake3:19f453173f22bf360036aaf84c43b0105f9f8fb64dc1dec8b36d2923a5497a63",
        "builtin_op.tag-record" => "blake3:4d79948990c479cd113b0d4a958d5063e06a9311860e08549e8b27d3f132fe68",
        "builtin_op.project-field" => "blake3:f5e143bcb4cf06be9636c9e6abc0cb3b7ddc0393dc08259abee7b47521bf1dc2",
        "builtin_op.keep-all" => "blake3:6e7c9e68da645a6a8706f24cea21fa1f4d48183ee191bc841a5d65ae6d45d524",
        "builtin_op.drop-all" => "blake3:f301d1a8e1bda3f7713e5d56be7e2806a58bb80b9101232a9df97247eaf69fc2",
        "builtin_op.equals" => "blake3:db88457ff7d72f00543cdb88a0a5052b77cc6183154c6e5c1a41071f489c770f",
        "builtin_op.match-record" => "blake3:3178142b123f2233a2f5f1401ab3242e8ae3e77307561315322ed41bfe1f148a",
        "builtin_op.count" => "blake3:168736967c941851c377ee6361eef9d8e1e6efd9e0dbc24ac4f8686bf91e83bf",
        "builtin_op.sum-u64" => "blake3:a2f06d6fc46145a7571f441b651353c97697de353dffde888016fc8ab6b5e75e",
        "builtin_op.sum-integers" => "blake3:e42f2ef81c1320b73d4f0e7fd4fb87fd175efaa7cba9342bb0b3cfc9549e5050",
        "builtin_op.concat-lists" => "blake3:e03007cd830cd52687f9d80abbd54f5c9f1795afbc5bfee6be05c6845b0a6956",
        "local_ref.parity" => "blake3:8678a39d1ad0855cbf3e978cb46549ce58f83cbd6014bf3d187e95f87d273bd6",
        "job_receipt.run" => "blake3:875b42b747c5b92e76de349d58f051992dadb4cdd873369e00a68f433e367f34",
        "job_receipt.stage" => "blake3:64a170ba81fdac3357b4c6d3544c5e29082effe32e679071cf9677b2033cf0e6",
        "job_receipt.memo_hit" => "blake3:c9d9751ddd88df598a27c04b57f9e054f72eb06f4a38317bca7fcf60177e1568",
        "job_receipt.deny" => "blake3:fd57e7dd79ddae7259e3336dcfc077f7e21921c13fc9dd5aa9387ab98ef3c518",
        "analysis_receipt.plan" => "blake3:f5380394dd5c91e12100ca3de9e70f5fe1f7717699bca97e6655ea13f68b3dd2",
        "admission_receipt.receipt_ref" => "blake3:38249e37e86ca062ae06e45bf139668f7a5510b805dc19113c28ef507b31e17a",
        "execution_receipt.pass" => "blake3:4d6274004612ab1a2ad320e4fc34c984fb48caf10a55e308282d25b611fc474d",
        "execution_receipt.deny" => "blake3:06f39034f62d44820a6f9221f465c7cb09cb41e0b7ed7aaf05beaa652b85b78e",
        "execution_receipt.missing_admission" => {
            "blake3:4d1f04d44d3c518831e5f28d37d464268a78709135868872f7fcb2274c89ad98"
        }
        "admission.verdict_values" => "blake3:5df85884131b99c5794095a236c700e39c44e91a3375cab6ce32b6efd00def54",
        "admission.plan_record" => "blake3:fce21ebaaadf87f4e25ad575e0bc08c42ebccfef2c1cbae9e4003902f30952e1",
        "blob_status.queued" => "blake3:9e5e77dd5f48ce2c71015547661e00f936fd28858584f20f0f08aaae445b06d1",
        "blob_status.complete" => "blake3:ff971736a4899dbe3058a7f27611b46365fc8d29877ad5721ab155e44b3d4198",
        "blob_receipt.pass" => "blake3:66ca207e6688fb778fd890947d26e48466bf181964a086ec866a2ad3688f3b7b",
        "blob_receipt.deny" => "blake3:449a34c96d8121cf3b3be7a0f5a3b9bf850e66e1efd4d3314f2440226bea6cf9",
        "sync_loopback_receipt.pass" => "blake3:b051970069cccf2eae0f1127b1f1c9ed37f5447c3399e3e5aab8ecfaa0b1f2a9",
        "sync_loopback_receipt.deny" => "blake3:46081a2a58f7268258418b2a69184121ab2e49c6193db3b4631cbbcbc5096b05",
        "worker_request.request_ref" => "blake3:0f7a9060ee9fce5ba7c203b8c4f249aef4d15843b6cbd04e9ca7474601db9e35",
        "worker_assignment" => "blake3:71396aff57ff7eb469a612bf40e0c35e8264cc007c0f28c2c0db122f7e367120",
        "worker_status.received" => "blake3:620725581c1a46dbb068a3c96872f4bb5ca52a87cb06a5de81d3dedf453d7b1f",
        "worker_status.completed" => "blake3:58afddbc3bd872c89d3c50143cfe1e9b1fa4c024e7986d70283325e2bd9fdee6",
        "worker_result.result_ref" => "blake3:1632890f629c6ef6eb13f78c46a07a7a974f24a07a695083a3bd7799d3088d1f",
        "worker_receipt.pass" => "blake3:8acb8416895b43883aa2833f791915063fb11f54d545880a34b11c2dce819e5c",
        "worker_receipt.deny_no_request" => "blake3:f83c0feeb823707844a805a3c42e6609c03941f9672c2961d11677cc30dc7d75",
        "worker_schedule.receipt_ref" => "blake3:ef2df3eeab3dfb3194bbf05b18449afb05be60efb996bfaa283f75d12aa34439",
        "worker_replay.pass.pass" => "blake3:f7ac6a43c7b9e3227bb5ded5abd529fdda38e82f57225c19705acfe59c8e5c63",
        "worker_replay.reordered.deny" => "blake3:9878380226cdb5187d8e61e63d975304309e67fbf13c10089ab2de9a0c1c6784",
        "worker_replay.no_result.deny" => "blake3:bb4e60ff7aa9f295b8f224854c7487987e4da14aa80dc287c8ffb8b17329c1c1",
        "remote.descriptor" => "blake3:339671c6c4407397dfa88cdcacc340bd5906b5fdea0be2b30bb86eb0c8f97aa9",
        "remote.request" => "blake3:7e784543a2fecf8a96abac5ea54953e820af4c4a4f03204465da2cc52424324a",
        "remote.request.request_ref" => "blake3:7e784543a2fecf8a96abac5ea54953e820af4c4a4f03204465da2cc52424324a",
        "remote.plan.missing_dep.plan_ref" => "blake3:bf68d6ea9a1973cb82cffa309d551ac677f4b51b3bf2f3563fd80620b51e4bc8",
        "remote.plan.all_present.plan_ref" => "blake3:f5999382c2e2ebaed47b83965e51ce40536b194f528362cd821a8dae74f178fb",
        "remote.plan.sender_extra.plan_ref" => {
            "blake3:ee41df2c16fe1b75b35a7195174774fa183dba51013fff1122b39d0166d2fb32"
        }
        "remote.admission.pass.pass" => "blake3:513a595405c0bf63d83c2f2e8366abc769e6000f4ddc5b89ed3edcea07237f99",
        "remote.admission.unfetched.deny" => "blake3:e5689d2f333db50e96d6eaa2e0a2ac4c8a7367dcaae447fbd83ac3718dca5e28",
        _ => panic!("no parity pin for row {row}"),
    }
}
