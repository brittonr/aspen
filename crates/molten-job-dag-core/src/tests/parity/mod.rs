//! Parity pins against the pre-extraction root job DAG (`6c0716b44`, root test
//! `job_dag_parity_capture`, kept with its output and regeneration command in
//! `.cairn/archive/2026-11-29-extract-no-std-retention-evidence-job-and-catalog-kernels/evidence/
//! job-dag-parity-capture/`): every pure row of that capture is rebuilt here from the
//! same fixed inputs with the kernel's public builders and must yield the same canonical
//! `blake3:` ref (or, for order/chain rows, the same listing).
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

mod delegates;
mod fixtures;
mod ledgers;
mod offloads;
mod pins;
mod shapes;

use fixtures::*;
use molten_preserves_core::build::*;

use super::*;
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
        let mut order = Vec::with_capacity(usize::try_from(node_count).ok()?);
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
        debug_assert!(u64::try_from(order.len()).ok() <= Some(node_count));
        debug_assert!(ready.is_empty());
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
fn pin(row: molten_preserves_core::view::FieldLabel<'_>, actual: &str) {
    let row = row.as_str();
    assert_eq!(actual, expected(row), "parity row {row}");
}

std::thread_local! {
    /// The pins this thread's rows looked up, for `every_pin_is_unique_and_used_by_a_row`.
    static LOOKED_UP: core::cell::RefCell<alloc::collections::BTreeSet<&'static str>> =
        const { core::cell::RefCell::new(alloc::collections::BTreeSet::new()) };
}

/// The base capture's value for `row`.
fn expected(row: &str) -> &'static str {
    let pinned = pins::CAPTURED.iter().find(|(name, _)| *name == row);
    let &(name, value) = pinned.unwrap_or_else(|| panic!("no parity pin for row {row}"));
    LOOKED_UP.with(|looked_up| looked_up.borrow_mut().insert(name));
    value
}

/// Every parity row test. A row test missing here leaves its pins unused and fails the check.
const ROW_TESTS: [fn(); 15] = [
    shapes::nodes_edges_and_dags_match_base,
    shapes::output_requests_match_base,
    shapes::plans_profiles_fusion_and_order_match_base,
    shapes::requests_match_base,
    shapes::content_refs_and_submission_match_base,
    shapes::builtin_operations_and_local_refs_match_base,
    ledgers::workflow_receipts_match_base,
    ledgers::deny_and_analysis_receipts_match_base,
    ledgers::admission_and_execution_receipts_match_base,
    ledgers::admission_plan_records_match_base,
    ledgers::blob_ref_statuses_and_receipts_match_base,
    ledgers::sync_loopback_receipts_match_base,
    delegates::worker_records_match_base,
    delegates::worker_schedule_and_replay_match_base,
    offloads::remote_execution_records_match_base,
];

/// Every base-capture pin is unique and some row looks it up, so a pin no row checks cannot sit
/// unnoticed in `pins`.
#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
fn every_pin_is_unique_and_used_by_a_row() {
    let names = pins::CAPTURED.iter().map(|(name, _)| *name).collect::<alloc::collections::BTreeSet<_>>();
    assert_eq!(names.len(), pins::CAPTURED.len(), "duplicate parity pin rows");
    LOOKED_UP.with(|looked_up| looked_up.borrow_mut().clear());
    for row_test in ROW_TESTS {
        row_test();
    }
    let looked_up = LOOKED_UP.with(|looked_up| looked_up.borrow().clone());
    let unused = names.difference(&looked_up).collect::<Vec<_>>();
    assert!(unused.is_empty(), "parity pins no row looks up: {unused:?}");
}
