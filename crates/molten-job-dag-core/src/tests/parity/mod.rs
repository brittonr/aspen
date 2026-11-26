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
mod pins;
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
    let pinned = pins::CAPTURED.iter().find(|(name, _)| *name == row);
    pinned.map(|(_, value)| *value).unwrap_or_else(|| panic!("no parity pin for row {row}"))
}
