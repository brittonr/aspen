use std::io::Read;

use molten_core::world_snapshot::*;

pub(super) fn measure_embedded_logical_group() -> molten_node_host::error::Result<CheckpointCohort> {
    let mut executable = std::fs::File::open("/proc/self/exe").map_err(molten_node_host::error::Failure::from)?;
    if executable.metadata().map_err(molten_node_host::error::Failure::from)?.len() > 2_147_483_648 {
        return Err(super::invalid("runtime executable exceeds measurement bound"));
    }
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0_u8; 65_536];
    let mut measured = 0_u64;
    loop {
        let count = executable.read(&mut buffer).map_err(molten_node_host::error::Failure::from)?;
        if count == 0 {
            break;
        }
        measured = measured
            .checked_add(count as u64)
            .ok_or_else(|| super::invalid("runtime executable measurement overflow"))?;
        if measured > 2_147_483_648 {
            return Err(super::invalid("runtime executable grew beyond measurement bound"));
        }
        hasher.update(&buffer[..count]);
    }
    let build = format!("blake3:{}", hasher.finalize().to_hex());
    let mut facts = Vec::with_capacity(LOGICAL_COHORT_FACTS.len());
    for kind in LOGICAL_COHORT_FACTS {
        let meaning = fact_meaning(*kind, build.as_str())?;
        let identity =
            molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("runtime-cohort-fact-v1", vec![
                molten_preserves_shell::string(kind.as_str()),
                molten_preserves_shell::string(meaning),
            ]))?;
        facts.push(CohortFact { kind: *kind, identity });
    }
    let cohort_ref =
        molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("runtime-cohort-v1", vec![
            molten_preserves_shell::sequence(
                facts
                    .iter()
                    .map(|f| {
                        molten_preserves_shell::record("fact", vec![
                            molten_preserves_shell::string(f.kind.as_str()),
                            molten_preserves_shell::string(&f.identity),
                        ])
                    })
                    .collect(),
            ),
        ]))?;
    let cohort_ref = molten_core::world_commit::SnapshotCohortRef::new(cohort_ref)
        .map_err(|e| super::invalid(format!("cohort: {e:?}")))?;
    debug_assert_eq!(facts.len(), LOGICAL_COHORT_FACTS.len());
    debug_assert!(measured <= 2_147_483_648);
    Ok(CheckpointCohort { cohort_ref, facts })
}

fn fact_meaning<'a>(kind: CohortFactKind, build: &'a str) -> molten_node_host::error::Result<&'a str> {
    match kind {
        CohortFactKind::RuntimeBuild => Ok(build),
        CohortFactKind::RuntimeAbi => Ok("runtime-snapshot-v1"),
        CohortFactKind::SchemaSet => Ok("runtime-spine-image-v1/closed-component-projections-v1"),
        CohortFactKind::HandlerSet => Ok("molten-runtime-state/committed-turn"),
        CohortFactKind::TaskModel => Ok("runtime-facets/committed-no-inflight-turn"),
        CohortFactKind::SchedulerProfile => Ok("runtime-state/ordered-pending-message-set"),
        CohortFactKind::TimeProfile => Ok("runtime-state/logical-u64"),
        CohortFactKind::EntropyProfile => Ok("runtime-state/xorshift64-star/noncryptographic"),
        CohortFactKind::EffectProfile => Ok("runtime-state/effect-sequence/unresolved-no-dispatch"),
        CohortFactKind::Architecture
        | CohortFactKind::KvmStateProfile
        | CohortFactKind::CpuFeatureInventory
        | CohortFactKind::VcpuTopology
        | CohortFactKind::DeviceInventory
        | CohortFactKind::MemoryFormat
        | CohortFactKind::DiskFormat
        | CohortFactKind::BackendProfile => Err(super::invalid("unsupported local runtime cohort fact")),
    }
}
