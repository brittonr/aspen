//! The output request a run or an analysis works under: the caller's request bound to the graph,
//! or the graph's inline default, with every requested root a node of the graph.

fn denied(error: molten_job_dag_core::denial::JobDagError) -> super::MoltenError {
    super::convert::denied(error)
}

/// The inline request over the graph's declared roots (or its sinks).
pub(super) fn default_output_request(dag: &super::JobDag) -> super::Result<super::JobOutputRequest> {
    let request = molten_job_dag_core::intake::default_output_request(dag).map_err(denied)?;
    request.map_values(&mut super::convert::shell)
}

/// The roots a request materializes; a selected-sequence request may not repeat a root.
pub(super) fn requested_output_roots(
    dag: &super::JobDag,
    request: &super::JobOutputRequest,
) -> super::Result<Vec<String>> {
    let roots = molten_job_dag_core::intake::requested_roots(dag, request).map_err(denied)?;
    super::validate_selected_output_roots(dag, &roots)?;
    Ok(roots)
}

fn validate_output_request_roots(dag: &super::JobDag, request: &super::JobOutputRequest) -> super::Result<()> {
    let roots = requested_output_roots(dag, request)?;
    molten_job_dag_core::intake::validate_root_nodes(dag, &roots).map_err(denied)
}

/// The caller's request bound to the graph, or its default; every requested root is a node.
pub(super) fn request_for_dag(
    dag: &super::JobDag,
    output_request: Option<&super::IoValue>,
) -> super::Result<super::JobOutputRequest> {
    let request = match output_request {
        Some(output_request) => super::parse_job_output_request_value(output_request, &dag.job_ref)?,
        None => default_output_request(dag)?,
    };
    validate_output_request_roots(dag, &request)?;
    Ok(request)
}
