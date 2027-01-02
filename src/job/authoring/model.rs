use super::*;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JobGraphExport {
    pub(super) profile: String,
    pub(super) instances: Vec<JobGraphInstance>,
    pub(super) connections: Vec<JobGraphConnection>,
    pub(super) outputs: Vec<String>,
    pub(super) origins: Vec<JobGraphOrigin>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JobGraphInstance {
    pub(super) id: String,
    pub(super) operation: String,
    pub(super) values: Vec<u64>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JobGraphConnection {
    pub(super) from: JobGraphHandle,
    pub(super) to: JobGraphHandle,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JobGraphHandle {
    pub(super) instance: String,
    pub(super) port: String,
}

pub(super) fn parse_graph_export(export: &str) -> Result<JobGraphExport> {
    ensure_count_at_most(
        export.len(),
        CountLimit(super::authoring_inputs::MAX_JOB_AUTHORING_BYTES),
        "job graph export bytes",
    )?;
    let mut dto: JobGraphExport = serde_json::from_str(export).map_err(|_| {
        Failure::invalid_harness("captured graph export violates closed DTO; origin unavailable before decoding")
    })?;
    if dto.profile != SELECTED_SEQUENCE_PROFILE {
        return Err(Failure::invalid_harness("unsupported captured JobDag profile"));
    }
    ensure_count_at_most(dto.instances.len(), CountLimit(MAX_JOB_NODES), "expanded graph instances")?;
    ensure_count_at_most(dto.connections.len(), CountLimit(MAX_JOB_EDGES), "expanded graph connections")?;
    ensure_count_at_most(dto.outputs.len(), CountLimit(MAX_JOB_ROOTS), "expanded graph outputs")?;
    ensure_count_at_most(dto.origins.len(), CountLimit(MAX_JOB_NODES), "expanded graph origins")?;
    dto.instances.sort_by(|left, right| left.id.cmp(&right.id));
    dto.connections.sort_by(|left, right| {
        (&left.to.instance, &left.to.port, &left.from.instance, &left.from.port).cmp(&(
            &right.to.instance,
            &right.to.port,
            &right.from.instance,
            &right.from.port,
        ))
    });
    for root in &dto.outputs {
        ensure_count_at_most(root.len(), CountLimit(128), "captured output identifier")?;
    }
    debug_assert_eq!(dto.profile, SELECTED_SEQUENCE_PROFILE);
    debug_assert!(dto.instances.len() <= MAX_JOB_NODES);
    Ok(dto)
}
