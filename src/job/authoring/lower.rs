use super::*;

pub(super) fn lower_job_graph_export(
    sources: LoweringSources<'_>,
    modules: &OrderedMap<String, String>,
) -> Result<LoweredNickelJob> {
    let dto = super::authoring_model::parse_graph_export(sources.export)?;
    let nodes = lower_graph_instances(&dto)?;
    let edges = lower_graph_connections(&dto)?;
    validate_graph_origins(&dto, modules)?;
    let value = stage_dag_value(DagValueInput {
        nodes,
        edges,
        output_roots: &dto.outputs,
        schema_refs: &[],
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })?;
    let dag = parse_job_dag_value(&value)?;
    let provenance = graph_lowering_provenance(sources, &dag, &dto.origins)?;
    debug_assert!(!dag.job_ref.is_empty());
    debug_assert_eq!(dag.nodes.len(), dto.instances.len());
    Ok(LoweredNickelJob {
        dag,
        provenance,
        origins: dto.origins,
    })
}

fn lower_graph_instances(dto: &super::authoring_model::JobGraphExport) -> Result<Vec<IoValue>> {
    let mut nodes = Vec::with_capacity(dto.instances.len());
    let mut instance_ids = OrderedSet::new();
    for instance in &dto.instances {
        ensure_count_at_most(instance.id.len(), CountLimit(128), "captured instance identifier")?;
        if !instance_ids.insert(instance.id.as_str()) {
            return Err(Failure::invalid_harness(format!("captured instance collision: {}", instance.id)));
        }
        ensure_count_at_most(instance.values.len(), CountLimit(MAX_JOB_STAGE_VALUES), "expanded instance values")?;
        if instance.operation != "source-u64" && !instance.values.is_empty() {
            return Err(Failure::invalid_harness("non-source captured instance has source values"));
        }
        nodes.push(stage_node_value(
            StageNodeIdentity {
                id: &instance.id,
                operation: &instance.operation,
            },
            crate::codec::sequence(instance.values.iter().copied().map(crate::codec::u64_value).collect()),
        )?);
    }
    debug_assert_eq!(nodes.len(), dto.instances.len());
    debug_assert_eq!(instance_ids.len(), nodes.len());
    Ok(nodes)
}

fn lower_graph_connections(dto: &super::authoring_model::JobGraphExport) -> Result<Vec<IoValue>> {
    let mut edges = Vec::with_capacity(dto.connections.len());
    for connection in &dto.connections {
        for item in [
            &connection.from.instance,
            &connection.from.port,
            &connection.to.instance,
            &connection.to.port,
        ] {
            ensure_count_at_most(item.len(), CountLimit(128), "captured handle identifier")?;
        }
        let schema = if connection.from.port == "done" {
            control_schema()?
        } else {
            sequence_schema()?
        };
        edges.push(job_edge_value(EdgeValueInput {
            from_node: &connection.from.instance,
            from_port: &connection.from.port,
            to_node: &connection.to.instance,
            to_port: &connection.to.port,
            schema_ref: Some(&schema),
            partitioning: "single",
            materialization: "stream",
        })?);
    }
    debug_assert_eq!(edges.len(), dto.connections.len());
    debug_assert!(edges.len() <= MAX_JOB_EDGES);
    Ok(edges)
}

fn validate_graph_origins(
    dto: &super::authoring_model::JobGraphExport,
    modules: &OrderedMap<String, String>,
) -> Result<()> {
    let instances: OrderedMap<_, _> = dto.instances.iter().map(|instance| (instance.id.as_str(), instance)).collect();
    let mut origin_ids = OrderedSet::new();
    for origin in &dto.origins {
        let instance = instances
            .get(origin.instance.as_str())
            .ok_or_else(|| Failure::invalid_harness("captured origin instance unavailable"))?;
        if !origin_ids.insert((origin.instance.as_str(), origin.port.as_deref())) {
            return Err(Failure::invalid_harness("captured origin has repeated instance/port"));
        }
        for item in [&origin.instance, &origin.template, &origin.module] {
            ensure_count_at_most(item.len(), CountLimit(128), "captured origin identifier")?;
            validate_node_id(item)?;
        }
        if origin.module != "main" && !modules.contains_key(&origin.module) {
            return Err(Failure::invalid_harness("captured origin module was not captured"));
        }
        if let Some(port) = &origin.port {
            let (inputs, outputs) = super::selected_registry::stage_ports(&instance.operation);
            if !inputs.contains(port) && !outputs.contains(port) {
                return Err(Failure::invalid_harness("captured origin port is not declared"));
            }
        }
    }
    debug_assert_eq!(origin_ids.len(), dto.origins.len());
    debug_assert!(origin_ids.len() <= MAX_JOB_NODES);
    Ok(())
}

pub(super) struct LoweringSources<'a> {
    pub(super) export: &'a str,
    pub(super) source: &'a str,
    pub(super) evaluator_ref: &'a str,
    pub(super) limiter_ref: &'a str,
}

fn graph_lowering_provenance(
    sources: LoweringSources<'_>,
    dag: &JobDag,
    origins: &[JobGraphOrigin],
) -> Result<IoValue> {
    let LoweringSources {
        export,
        source,
        evaluator_ref,
        limiter_ref,
    } = sources;
    let lowerer_ref =
        crate::codec::canonical_hash(&crate::codec::record("job-nickel-lowerer-v1", vec![crate::codec::string(
            concat!(
                include_str!("lower.rs"),
                include_str!("model.rs"),
                include_str!("inputs.rs"),
                include_str!("evaluate.rs"),
                include_str!("inputs/parameters.rs"),
                include_str!("inputs/literal.rs"),
                include_str!("../selected/registry.rs"),
                include_str!("../selected/registry/admission.rs"),
                include_str!("../selected/routing.rs")
            ),
        )]))?;
    let origins = serde_json::to_string(origins).map_err(|error| Failure::invalid_harness(error.to_string()))?;
    debug_assert!(!lowerer_ref.is_empty());
    debug_assert!(!dag.job_ref.is_empty());
    Ok(crate::codec::record("job-nickel-lowering-v1", vec![
        crate::codec::string("molten.job-nickel-lowering.v1"),
        crate::codec::string(SELECTED_SEQUENCE_PROFILE),
        crate::codec::string(crate::codec::canonical_hash(&crate::codec::string(source))?),
        crate::codec::string(crate::codec::canonical_hash(&crate::codec::string(export))?),
        crate::codec::string(evaluator_ref),
        crate::codec::string(limiter_ref),
        crate::codec::string(lowerer_ref),
        crate::codec::string(&dag.job_ref),
        crate::codec::string(origins),
        crate::codec::string(
            "bounded captured authoring; origins are author declarations; source locations unavailable; not execution authority",
        ),
    ]))
}
