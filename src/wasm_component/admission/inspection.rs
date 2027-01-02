const WASM_PAGE_BYTES: u64 = 65_536;

#[derive(Debug, Clone, PartialEq, Eq)]
struct ObservedResources {
    memory: super::GrowthFacts,
    table: super::GrowthFacts,
    instances: u64,
    memories: u64,
    tables: u64,
}

pub(crate) fn verify_artifact_facts(bytes: &[u8], expected: &super::ArtifactFacts) -> super::super::model::Result<()> {
    validate_feature_cohort(bytes)?;
    let observed = inspect_resources(bytes)?;
    if observed.memory != expected.memory {
        return Err(super::super::model::Denial::new(
            "component memory declaration differs from admitted materialization facts",
        ));
    }
    if observed.table != expected.table {
        return Err(super::super::model::Denial::new(
            "component table declaration differs from admitted materialization facts",
        ));
    }
    if observed.instances != expected.instances {
        return Err(super::super::model::Denial::new(
            "component instance count differs from admitted materialization facts",
        ));
    }
    if observed.memories != expected.memories {
        return Err(super::super::model::Denial::new(
            "component memory count differs from admitted materialization facts",
        ));
    }
    if observed.tables != expected.tables {
        return Err(super::super::model::Denial::new(
            "component table count differs from admitted materialization facts",
        ));
    }
    debug_assert_eq!(observed.memory, expected.memory);
    debug_assert_eq!(observed.instances, expected.instances);
    Ok(())
}

fn validate_feature_cohort(bytes: &[u8]) -> super::super::model::Result<()> {
    let features = wasmparser::WasmFeatures::WASM1
        | wasmparser::WasmFeatures::REFERENCE_TYPES
        | wasmparser::WasmFeatures::MULTI_VALUE
        | wasmparser::WasmFeatures::BULK_MEMORY
        | wasmparser::WasmFeatures::SIMD
        | wasmparser::WasmFeatures::COMPONENT_MODEL;
    wasmparser::Validator::new_with_features(features).validate_all(bytes).map_err(|error| {
        super::super::model::Denial::classified(
            super::super::model::DenialClass::ProfileDenial,
            format!("component feature-cohort validation failed: {error}"),
        )
    })?;
    Ok(())
}

fn inspect_resources(bytes: &[u8]) -> super::super::model::Result<ObservedResources> {
    let mut observed = ObservedResources {
        memory: empty_growth(),
        table: empty_growth(),
        instances: 0,
        memories: 0,
        tables: 0,
    };
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        match payload.map_err(parse_denial)? {
            wasmparser::Payload::ImportSection(section) => inspect_imports(section, &mut observed)?,
            wasmparser::Payload::MemorySection(section) => {
                for memory in section {
                    observe_memory(memory.map_err(parse_denial)?, &mut observed)?;
                }
            }
            wasmparser::Payload::TableSection(section) => {
                for table in section {
                    observe_table(table.map_err(parse_denial)?.ty, &mut observed)?;
                }
            }
            wasmparser::Payload::InstanceSection(section) => {
                observed.instances = checked_add("core instance", CountAdd {
                    current: observed.instances,
                    delta: u64::from(section.count()),
                })?;
            }
            wasmparser::Payload::ComponentInstanceSection(section) => {
                observed.instances = checked_add("component instance", CountAdd {
                    current: observed.instances,
                    delta: u64::from(section.count()),
                })?;
            }
            other => drop(other),
        }
    }
    debug_assert_eq!(observed.memory.maximum, Some(observed.memory.initial));
    debug_assert_eq!(observed.table.maximum, Some(observed.table.initial));
    Ok(observed)
}

fn inspect_imports(
    section: wasmparser::ImportSectionReader<'_>,
    observed: &mut ObservedResources,
) -> super::super::model::Result<()> {
    for import in section {
        match import.map_err(parse_denial)?.ty {
            wasmparser::TypeRef::Memory(memory) => observe_memory(memory, observed)?,
            wasmparser::TypeRef::Table(table) => observe_table(table, observed)?,
            wasmparser::TypeRef::Func(_) | wasmparser::TypeRef::Global(_) | wasmparser::TypeRef::Tag(_) => {}
        }
    }
    Ok(())
}

fn observe_memory(memory: wasmparser::MemoryType, observed: &mut ObservedResources) -> super::super::model::Result<()> {
    if memory.memory64 || memory.shared || memory.page_size_log2.is_some() {
        return Err(super::super::model::Denial::new(
            "component memory uses a disabled memory64, shared, or custom-page-size feature",
        ));
    }
    if memory.maximum != Some(memory.initial) {
        return Err(super::super::model::Denial::new("component memory declaration permits nondeterministic growth"));
    }
    let initial = memory
        .initial
        .checked_mul(WASM_PAGE_BYTES)
        .ok_or_else(|| super::super::model::Denial::new("component memory byte bound overflowed"))?;
    observed.memory.initial = observed.memory.initial.max(initial);
    observed.memory.maximum = Some(observed.memory.initial);
    observed.memories = checked_add("memory", CountAdd {
        current: observed.memories,
        delta: 1,
    })?;
    debug_assert_eq!(observed.memory.maximum, Some(observed.memory.initial));
    debug_assert!(observed.memories > 0);
    Ok(())
}

fn observe_table(table: wasmparser::TableType, observed: &mut ObservedResources) -> super::super::model::Result<()> {
    if table.table64 || table.shared {
        return Err(super::super::model::Denial::new(
            "component table uses a disabled table64 or shared-table feature",
        ));
    }
    if table.maximum != Some(table.initial) {
        return Err(super::super::model::Denial::new("component table declaration permits nondeterministic growth"));
    }
    observed.table.initial = observed.table.initial.max(table.initial);
    observed.table.maximum = Some(observed.table.initial);
    observed.tables = checked_add("table", CountAdd {
        current: observed.tables,
        delta: 1,
    })?;
    Ok(())
}

struct CountAdd {
    current: u64,
    delta: u64,
}

fn checked_add(label: &str, add: CountAdd) -> super::super::model::Result<u64> {
    add.current
        .checked_add(add.delta)
        .ok_or_else(|| super::super::model::Denial::new(format!("component {label} count overflowed")))
}

fn empty_growth() -> super::GrowthFacts {
    super::GrowthFacts {
        initial: 0,
        maximum: Some(0),
        strategy: super::super::model::GrowthStrategy::Fixed,
    }
}

fn parse_denial(error: wasmparser::BinaryReaderError) -> super::super::model::Denial {
    super::super::model::Denial::classified(
        super::super::model::DenialClass::ResourceDenial,
        format!("component resource inspection failed: {error}"),
    )
}
