//! Binds the job kernel's ports to the shell.
//!
//! - [`Trellis`] answers topological order and dependency readiness with Trellis's Verus-verified
//!   `topo_sort`, `is_topo_order`, `all_deps_satisfied`, and `unsatisfied_count`. The kernel
//!   re-checks every order with `is_topo_order` before using it; this adapter only converts index
//!   widths. An index that does not fit the host width is refused as a cyclic or unordered graph.
//! - [`SelectedRegistry`] admits selected-sequence graphs with the registry included in the
//!   `workload` scope (`selected/registry.rs`, `selected/registry/admission.rs`), whose source text
//!   is the selected stage signature.
//! - [`ValueOrder`] names a refused value's first ambient token with the shell's `IOValue` walk,
//!   which visits set elements and dictionary entries in Preserves value order, as the shell did
//!   before the kernel existed.

type KernelResult<T> = molten_job_dag_core::denial::Result<T>;

/// The Trellis binding of [`molten_job_dag_core::ordering::DependencyOracle`].
pub(in super::super) struct Trellis;

fn host_edges(edges: &[(u64, u64)]) -> Option<Vec<(usize, usize)>> {
    edges
        .iter()
        .map(|(from, to)| Some((usize::try_from(*from).ok()?, usize::try_from(*to).ok()?)))
        .collect()
}

fn host_indices(indices: &[u64]) -> Option<Vec<usize>> {
    indices.iter().map(|index| usize::try_from(*index).ok()).collect()
}

fn kernel_indices(indices: Vec<usize>) -> Option<Vec<u64>> {
    indices.into_iter().map(|index| u64::try_from(index).ok()).collect()
}

impl molten_job_dag_core::ordering::DependencyOracle for Trellis {
    fn topological_order(&self, edges: &[(u64, u64)], node_count: u64) -> Option<Vec<u64>> {
        let edges = host_edges(edges)?;
        let node_count = usize::try_from(node_count).ok()?;
        kernel_indices(trellis::topo_sort::topo_sort(&edges, node_count)?)
    }

    fn is_topological_order(&self, edges: &[(u64, u64)], node_count: u64, order: &[u64]) -> bool {
        let Some(edges) = host_edges(edges) else {
            return false;
        };
        let Some(order) = host_indices(order) else {
            return false;
        };
        usize::try_from(node_count).is_ok_and(|count| trellis::topo_sort::is_topo_order(&edges, count, &order))
    }

    fn deps_satisfied(&self, deps: &[u64], completed: &[u64]) -> bool {
        trellis::job_dag::all_deps_satisfied(deps, completed)
    }

    fn unsatisfied_count(&self, deps: &[u64], completed: &[u64]) -> u64 {
        trellis::job_dag::unsatisfied_count(deps, completed)
    }
}

/// The shell registry binding of [`molten_job_dag_core::graph::SequenceAdmission`].
pub(in super::super) struct SelectedRegistry;

fn shell_node(node: &molten_job_dag_core::graph::StageNode) -> super::super::Result<super::super::JobNode> {
    node.clone().map_values(&mut |config| super::super::bridge::convert::shell(config))
}

fn admit_selected(input: molten_job_dag_core::graph::SequenceAdmissionInput<'_>) -> super::super::Result<()> {
    let nodes = input.nodes.iter().map(shell_node).collect::<super::super::Result<Vec<_>>>()?;
    super::super::selected_registry::admission::validate_selected_graph(&nodes, input.edges, input.output_roots)?;
    let nodes_field = super::super::bridge::convert::shell(input.nodes_field.clone())?;
    super::super::selected_registry::admission::validate_selected_port_metadata(&nodes_field)
}

impl molten_job_dag_core::graph::SequenceAdmission for SelectedRegistry {
    fn admit(&self, input: molten_job_dag_core::graph::SequenceAdmissionInput<'_>) -> KernelResult<()> {
        admit_selected(input).map_err(super::super::bridge::convert::refusal)
    }
}

/// The `IOValue` binding of [`molten_job_dag_core::graph::AmbientTokenOrder`].
pub(in super::super) struct ValueOrder;

fn first_ambient_token(value: &molten_preserves_core::model::PackedValue) -> super::super::Result<Option<String>> {
    let value = super::super::bridge::convert::shell(value.clone())?;
    Ok(crate::codec::find_ambient_job_token(&value)?.map(|marker| marker.token))
}

impl molten_job_dag_core::graph::AmbientTokenOrder for ValueOrder {
    fn first_ambient_token(&self, value: &molten_preserves_core::model::PackedValue) -> KernelResult<Option<String>> {
        first_ambient_token(value).map_err(super::super::bridge::convert::refusal)
    }
}
