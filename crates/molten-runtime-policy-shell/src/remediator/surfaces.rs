mod cli;

use super::*;

pub(super) fn insert_source_path_bounded(values: &mut std::collections::BTreeSet<String>, value: String) -> Result<()> {
    if !values.contains(&value) && values.len() >= MAX_SOURCE_INVENTORY_PATHS {
        return Err(Failure::invalid_harness("source inventory exceeds path bound"));
    }
    values.insert(value);
    Ok(())
}

pub(super) fn surface_inventory_values(metrics: &RunMetrics) -> Vec<IoValue> {
    critical_surface_definitions()
        .iter()
        .map(|surface| surface_inventory_value(surface, metrics))
        .collect()
}

pub(super) fn surface_inventory_value(surface: &SurfaceDefinition, metrics: &RunMetrics) -> IoValue {
    let mut by_lint = Map::new();
    let mut total = 0u64;
    for finding in &metrics.findings {
        if surface.files.iter().any(|path| surface_covers(SurfaceEntry(path), &finding.file)) {
            total = total.saturating_add(finding.count);
            increment_count(&mut by_lint, &finding.lint, finding.count);
        }
    }
    let critical = critical_count(&by_lint);
    debug_assert!(!surface.name.is_empty());
    debug_assert!(critical <= total);
    record("surface", vec![
        record("name", vec![string(surface.name)]),
        record("files", vec![sequence(surface.files.iter().map(string).collect())]),
        record("reason", vec![string(surface.reason)]),
        record("findings", vec![u64_value(total)]),
        record("critical-findings", vec![u64_value(critical)]),
        record("by-lint", vec![sequence(metric_values(&sorted_metric_entries(
            by_lint,
            MAX_METRIC_ROWS,
        )))]),
    ])
}

#[derive(Clone, Copy)]
pub(super) struct SurfaceEntry<'a>(pub(super) &'a str);

/// A surface entry ending in `/` covers every file below that directory; other entries match
/// exactly.
pub(super) fn surface_covers(entry: SurfaceEntry<'_>, file: &str) -> bool {
    file == entry.0 || (entry.0.ends_with('/') && file.starts_with(entry.0))
}

pub(super) const SURFACES: &[SurfaceDefinition] = &[
    SurfaceDefinition {
        name: "source-gate-and-admission",
        files: &[
            "src/octet/gate.rs",
            "src/node/runtime.rs",
            "src/job/dag.rs",
            "src/upgrades/mod.rs",
        ],
        reason: "strict source-gate, startup, job admission, and upgrade evidence paths must fail closed",
    },
    SurfaceDefinition {
        name: "harness-and-gates",
        files: &[
            "src/harness/gate.rs",
            "src/harness/schema.rs",
            "src/harness/schema/",
            "src/harness/runner.rs",
            "src/nixos/vm.rs",
            "src/nixos/tests.rs",
        ],
        reason: "deterministic test evidence and gate receipts are release-blocking",
    },
    SurfaceDefinition {
        name: "node-runtime-startup",
        files: &[
            "src/node/runtime.rs",
            "src/node/identity.rs",
            "crates/molten-runtime-support/src/supplies/mod.rs",
        ],
        reason: "node startup binds identity, resources, adapters, and source gates before side effects",
    },
    SurfaceDefinition {
        name: "job-execution",
        files: &[
            "src/job/dag.rs",
            "crates/molten-artifacts/src/lib.rs",
            "crates/molten-cells/src/lib.rs",
            "src/memo/mod.rs",
        ],
        reason: "local and remote job execution must preserve artifact and storage evidence",
    },
    SurfaceDefinition {
        name: "ledger-and-evidence",
        files: &[
            "src/ledger/mod.rs",
            "crates/molten-evidence-cluster-shell/src/proofs/mod.rs",
            "src/evidence/chain.rs",
        ],
        reason: "ledger imports and chain receipts are the evidence substrate",
    },
    SurfaceDefinition {
        name: "adapter-boundaries",
        files: &[
            "src/harness/wasm/executor.rs",
            "src/harness/steel/executor.rs",
            "crates/molten-actions/src/lib.rs",
            "src/remote/dataspace.rs",
            "crates/molten-engine-shell/src/envelope/mod.rs",
            "crates/molten-engine-shell/src/envelope/tests.rs",
        ],
        reason: "executor and remote boundaries must deny ambient authority before side effects",
    },
    SurfaceDefinition {
        name: "redaction-and-export",
        files: &[
            "src/inventory/mod.rs",
            "src/inventory_api/mod.rs",
            "src/narratives/mod.rs",
            "src/harness/repro.rs",
        ],
        reason: "rendering and export paths must not leak confidential evidence",
    },
    SurfaceDefinition {
        name: "cli-artifact-output",
        files: cli::CLI_ARTIFACT_OUTPUT_FILES,
        reason: "the CLI is the imperative shell that materializes canonical artifacts",
    },
];

pub(super) fn critical_surface_definitions() -> Vec<SurfaceDefinition> {
    SURFACES.to_vec()
}
