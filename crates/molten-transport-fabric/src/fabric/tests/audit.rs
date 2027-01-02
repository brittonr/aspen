//! Pure source-shape audit for maintained fabric boundaries.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundarySource<'a> {
    pub path: &'a str,
    pub text: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundaryIssue {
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
pub fn inspect_module_boundaries(files: &[BoundarySource<'_>]) -> Vec<BoundaryIssue> {
    files.iter().flat_map(inspect_file_boundaries).collect()
}

fn inspect_file_boundaries<'a>(file: &'a BoundarySource<'a>) -> impl Iterator<Item = BoundaryIssue> + 'a {
    let normalized = file.path.replace('\\', "/");
    let is_adapter = normalized.ends_with("/adapters.rs");
    let is_port = normalized.ends_with("/ports.rs");
    let is_pure_core = normalized.contains("crates/molten-core/") || normalized.contains("/core/");

    let adapter_owns_port = (is_adapter && file.text.contains("pub trait ")).then(|| BoundaryIssue::AdapterOwnsPort {
        path: normalized.clone(),
    });
    let raw_port_error = (is_port && has_raw_string_result(file.text)).then(|| BoundaryIssue::RawPortError {
        path: normalized.clone(),
    });
    let policy_duplicated = (is_adapter && file.text.contains("fn adapter_policy_decision")).then(|| {
        BoundaryIssue::PolicyDuplicatedInAdapter {
            path: normalized.clone(),
        }
    });
    let host_effects = is_pure_core.then(|| {
        let path = normalized.clone();
        HOST_EFFECT_TOKENS.iter().filter(move |token| file.text.contains(**token)).map(move |token| {
            BoundaryIssue::HostEffectInCore {
                path: path.clone(),
                token: (*token).to_string(),
            }
        })
    });
    let concrete_adapters = is_pure_core.then(move || {
        CONCRETE_ADAPTER_TOKENS.iter().filter(move |token| file.text.contains(**token)).map(move |token| {
            BoundaryIssue::ConcreteAdapterInCore {
                path: normalized.clone(),
                token: (*token).to_string(),
            }
        })
    });

    debug_assert!(!HOST_EFFECT_TOKENS.is_empty());
    debug_assert!(!CONCRETE_ADAPTER_TOKENS.is_empty());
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
            BoundarySource {
                path: "src/fabric_time/adapters.rs",
                text: "pub struct ClockMechanism; impl ClockPort for ClockMechanism {}",
            },
            BoundarySource {
                path: "src/fabric_time/ports.rs",
                text: "pub trait ClockPort { fn observe(&mut self) -> BoundaryResult<Tick>; }",
            },
            BoundarySource {
                path: "crates/molten-core/src/fabric_time/core.rs",
                text: "pub fn decide(observation: Tick) -> Plan { Plan::from(observation) }",
            },
        ];

        assert_eq!(inspect_module_boundaries(&files), Vec::new());
    }

    // r[verify molten.modularity.fabric_boundary.enforcement.adapter_trait]
    // r[verify molten.modularity.fabric_boundary.enforcement.raw_error]
    // r[verify molten.modularity.fabric_boundary.enforcement.construction]
    // r[verify molten.modularity.fabric_boundary.validation]
    #[test]
    fn negative_fixtures_report_each_forbidden_boundary() {
        let files = [
            BoundarySource {
                path: "src/fabric_time/adapters.rs",
                text: "pub trait ClockPort {}\nfn adapter_policy_decision() {}",
            },
            BoundarySource {
                path: "src/fabric_transport/ports.rs",
                text: "fn send() -> Result<Receipt, String>;",
            },
            BoundarySource {
                path: "crates/molten-core/src/fabric_time/core.rs",
                text: "let _ = std::fs::read(path); let _ = LiveClockAdapter::new(profile, 0);",
            },
        ];

        let issues = inspect_module_boundaries(&files);

        assert!(issues.iter().any(|issue| matches!(issue, BoundaryIssue::AdapterOwnsPort { .. })));
        assert!(issues.iter().any(|issue| matches!(issue, BoundaryIssue::RawPortError { .. })));
        assert!(issues.iter().any(|issue| matches!(issue, BoundaryIssue::HostEffectInCore { .. })));
        assert!(issues.iter().any(|issue| matches!(issue, BoundaryIssue::PolicyDuplicatedInAdapter { .. })));
        assert!(issues.iter().any(|issue| matches!(issue, BoundaryIssue::ConcreteAdapterInCore { .. })));
    }
}
