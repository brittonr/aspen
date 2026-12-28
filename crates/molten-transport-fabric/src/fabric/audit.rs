//! Pure source-shape audit for maintained fabric boundaries.

#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        tigerstyle::bool_naming,
        reason = "the bounded architecture auditor reports source-path categories and established Rust file names"
    )
)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FabricSource<'a> {
    pub path: &'a str,
    pub text: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FabricBoundaryIssue {
    AdapterOwnsPort { path: String },
    RawPortError { path: String },
    HostEffectInCore { path: String, token: String },
    PolicyDuplicatedInAdapter { path: String },
    ConcreteAdapterInCore { path: String, token: String },
}

const HOST_EFFECT_TOKENS: &[&str] = &[
    "std::fs::",
    "std::env::",
    "std::process::",
    "SystemTime::now",
    "Instant::now",
    "std::thread::sleep",
    "iroh::Endpoint",
    "redb::Database",
];

const CONCRETE_ADAPTER_TOKENS: &[&str] = &[
    "LiveClockAdapter::new",
    "OperatingSystemEntropySource::default",
    "IrohTransportAdapter::new",
    "RedbDurableStateAdapter::",
];

// r[impl molten.modularity.fabric_boundary.enforcement]
// r[impl molten.modularity.fabric_boundary.composition]
// r[impl molten.modularity.fabric_boundary.enforcement.adapter_trait]
// r[impl molten.modularity.fabric_boundary.enforcement.raw_error]
// r[impl molten.modularity.fabric_boundary.enforcement.construction]
pub fn audit_fabric_boundaries(files: &[FabricSource<'_>]) -> Vec<FabricBoundaryIssue> {
    files.iter().flat_map(audit_file_boundaries).collect()
}

fn audit_file_boundaries<'a>(file: &'a FabricSource<'a>) -> impl Iterator<Item = FabricBoundaryIssue> + 'a {
    let normalized = file.path.replace('\\', "/");
    let adapter = normalized.ends_with("/adapters.rs");
    let port = normalized.ends_with("/ports.rs");
    let pure_core = normalized.contains("crates/molten-core/") || normalized.contains("/core/");

    let adapter_owns_port =
        (adapter && file.text.contains("pub trait ")).then(|| FabricBoundaryIssue::AdapterOwnsPort {
            path: normalized.clone(),
        });
    let raw_port_error = (port && has_raw_string_result(file.text)).then(|| FabricBoundaryIssue::RawPortError {
        path: normalized.clone(),
    });
    let policy_duplicated = (adapter && file.text.contains("fn adapter_policy_decision")).then(|| {
        FabricBoundaryIssue::PolicyDuplicatedInAdapter {
            path: normalized.clone(),
        }
    });
    let host_effects = pure_core.then(|| {
        let path = normalized.clone();
        HOST_EFFECT_TOKENS.iter().filter(move |token| file.text.contains(**token)).map(move |token| {
            FabricBoundaryIssue::HostEffectInCore {
                path: path.clone(),
                token: (*token).to_string(),
            }
        })
    });
    let concrete_adapters = pure_core.then(move || {
        CONCRETE_ADAPTER_TOKENS.iter().filter(move |token| file.text.contains(**token)).map(move |token| {
            FabricBoundaryIssue::ConcreteAdapterInCore {
                path: normalized.clone(),
                token: (*token).to_string(),
            }
        })
    });

    adapter_owns_port
        .into_iter()
        .chain(raw_port_error)
        .chain(policy_duplicated)
        .chain(host_effects.into_iter().flatten())
        .chain(concrete_adapters.into_iter().flatten())
}

fn has_raw_string_result(text: &str) -> bool {
    text.lines().any(|line| {
        let compact = line.split_whitespace().collect::<String>();
        compact.contains("Result<") && compact.contains(",String>")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // r[verify molten.modularity.fabric_boundary.validation]
    #[test]
    fn compliant_positive_fixtures_pass() {
        let files = [
            FabricSource {
                path: "src/fabric_time/adapters.rs",
                text: "pub struct ClockMechanism; impl ClockPort for ClockMechanism {}",
            },
            FabricSource {
                path: "src/fabric_time/ports.rs",
                text: "pub trait ClockPort { fn observe(&mut self) -> FabricPortResult<Tick>; }",
            },
            FabricSource {
                path: "crates/molten-core/src/fabric_time/core.rs",
                text: "pub fn decide(observation: Tick) -> Plan { Plan::from(observation) }",
            },
        ];

        assert_eq!(audit_fabric_boundaries(&files), Vec::new());
    }

    // r[verify molten.modularity.fabric_boundary.enforcement.adapter_trait]
    // r[verify molten.modularity.fabric_boundary.enforcement.raw_error]
    // r[verify molten.modularity.fabric_boundary.enforcement.construction]
    // r[verify molten.modularity.fabric_boundary.validation]
    #[test]
    fn negative_fixtures_report_each_forbidden_boundary() {
        let files = [
            FabricSource {
                path: "src/fabric_time/adapters.rs",
                text: "pub trait ClockPort {}\nfn adapter_policy_decision() {}",
            },
            FabricSource {
                path: "src/fabric_transport/ports.rs",
                text: "fn send() -> Result<Receipt, String>;",
            },
            FabricSource {
                path: "crates/molten-core/src/fabric_time/core.rs",
                text: "let _ = std::fs::read(path); let _ = LiveClockAdapter::new(profile, 0);",
            },
        ];

        let issues = audit_fabric_boundaries(&files);

        assert!(issues.iter().any(|issue| matches!(issue, FabricBoundaryIssue::AdapterOwnsPort { .. })));
        assert!(issues.iter().any(|issue| matches!(issue, FabricBoundaryIssue::RawPortError { .. })));
        assert!(issues.iter().any(|issue| matches!(issue, FabricBoundaryIssue::HostEffectInCore { .. })));
        assert!(issues.iter().any(|issue| matches!(issue, FabricBoundaryIssue::PolicyDuplicatedInAdapter { .. })));
        assert!(issues.iter().any(|issue| matches!(issue, FabricBoundaryIssue::ConcreteAdapterInCore { .. })));
    }
}
