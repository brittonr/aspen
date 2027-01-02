//! Native product producers. Each fixed scenario drives the actual runtime path
//! of one reviewed capability (Redb store, live bounded process, Iroh peer
//! process, world stores, live Raft replica processes) and reduces what it
//! observed to a deterministic canonical observation: invariant checks plus the
//! canonical runtime receipts the runtime itself emitted. Scratch paths, process
//! ids, ports, wall-clock time and elected leader identities never enter it, so
//! an independent re-execution by the admitted binary reproduces the same bytes.

mod control_plane;
mod durable;
mod effect;
pub(super) mod peer;
mod transport;
mod world;

pub use peer::Launcher;
use preserves::ValueImpl as _;

const MAX_CHECKS: usize = 64;
const MAX_RUNTIME_VALUES: usize = 64;
/// The shell production qualification runs its live process effect through.
const PRODUCTION_EFFECT_SHELL: &str = "/bin/sh";

/// The executables product producers start, supplied by their caller.
#[derive(Debug, Clone)]
pub struct Programs {
    /// How a producer starts distinct-process peers of itself.
    pub peer: Launcher,
    /// The shell the effect-uncertainty producer runs through the live bounded-process adapter. The
    /// adapter measures it and starts it through the measured handle path, which becomes its
    /// `argv[0]`, so it must not be a multicall binary that selects its behavior from that name.
    pub effect_shell: std::path::PathBuf,
}

impl Programs {
    /// Peers of the executing binary and the host `/bin/sh`, as production qualification runs them.
    pub fn current() -> crate::failures::Result<Self> {
        Ok(Self {
            peer: Launcher::current()?,
            effect_shell: std::path::PathBuf::from(PRODUCTION_EFFECT_SHELL),
        })
    }

    /// Peers through the unit-test harness and a non-multicall shell resolved by test setup.
    #[cfg(test)]
    pub(crate) fn test_harness() -> Self {
        Self {
            peer: Launcher::test_harness(),
            effect_shell: crate::system_extension::tests::interpreter::non_multicall_shell(),
        }
    }
}

/// Invariant outcomes and canonical runtime receipts observed during one run.
#[derive(Debug, Default)]
pub(super) struct Evidence {
    checks: Vec<(&'static str, bool)>,
    runtime: Vec<preserves::IOValue>,
}

impl Evidence {
    pub(super) fn check(&mut self, name: &'static str, held: bool) {
        self.checks.push((name, held));
    }

    pub(super) fn runtime(&mut self, value: preserves::IOValue) {
        self.runtime.push(value);
    }
}

/// The fixed, subject-independent plan a product scenario executes.
pub(super) fn plan(scenario: super::Scenario) -> preserves::IOValue {
    let definition = scenario.definition();
    crate::codec::record("capability-product-plan-v1", vec![
        crate::codec::string(super::model::PRODUCT_PLAN_SCHEMA),
        crate::codec::string(definition.id),
        crate::codec::string(definition.capability.id),
        crate::codec::string(definition.family),
        crate::codec::string(definition.requirement),
        crate::codec::string(definition.coverage_kind),
        crate::codec::string(definition.capability.execution_profile),
        crate::codec::string(environment_id(definition.capability.environment)),
    ])
}

/// Execute the actual runtime path. An error is a canonical failure, never a pass.
pub(super) fn execute(scenario: super::Scenario, programs: &Programs) -> crate::failures::Result<preserves::IOValue> {
    let evidence = run(scenario, programs)?;
    observation(scenario, &evidence)
}

/// Dispatch one scenario to the native producer of its reviewed capability.
fn run(scenario: super::Scenario, programs: &Programs) -> crate::failures::Result<Evidence> {
    let capability = scenario.definition().capability;
    if capability == super::model::DURABLE_STATE_RECOVERY {
        return durable::run(scenario);
    }
    if capability == super::model::EFFECT_UNCERTAINTY {
        return effect::run(scenario, &programs.effect_shell);
    }
    if capability == super::model::CROSS_PROCESS_TRANSPORT {
        return transport::run(scenario, &programs.peer);
    }
    if capability == super::model::WORLD_REPLAY_PROMOTION_RESTORE {
        return world::run(scenario);
    }
    if capability == super::model::CONTROL_PLANE_FAILOVER {
        return control_plane::run(scenario, &programs.peer);
    }
    Err(super::invalid("scenario has no native product producer"))
}

pub(super) fn observation(
    scenario: super::Scenario,
    evidence: &Evidence,
) -> crate::failures::Result<preserves::IOValue> {
    if evidence.checks.is_empty() || evidence.runtime.is_empty() {
        return Err(super::invalid("product producer observed no invariant or runtime receipt"));
    }
    if evidence.checks.len() > MAX_CHECKS || evidence.runtime.len() > MAX_RUNTIME_VALUES {
        return Err(super::invalid("product observation exceeds its fixed bound"));
    }
    let mut names = std::collections::BTreeSet::new();
    if evidence.checks.iter().any(|(name, _)| !names.insert(*name)) {
        return Err(super::invalid("product observation repeats an invariant check"));
    }
    let definition = scenario.definition();
    debug_assert_eq!(names.len(), evidence.checks.len());
    debug_assert!(!evidence.runtime.is_empty());
    Ok(crate::codec::record("capability-product-observation-v1", vec![
        crate::codec::string(super::model::PRODUCT_OBSERVATION_SCHEMA),
        crate::codec::string(definition.id),
        crate::codec::string(definition.requirement),
        crate::codec::string(definition.coverage_kind),
        crate::codec::sequence(
            evidence
                .checks
                .iter()
                .map(|(name, held)| {
                    crate::codec::record("check", vec![
                        crate::codec::string(name),
                        crate::codec::bool_value(crate::codec::BooleanAtom::from(*held)),
                    ])
                })
                .collect(),
        ),
        crate::codec::sequence(evidence.runtime.clone()),
    ]))
}

/// Structural readback of a product observation: exact scenario, requirement and
/// polarity binding and every recorded invariant held. Identity with an actual
/// run is checked separately against the admitted binary's re-execution.
pub(super) fn verify_observation(scenario: super::Scenario, value: &preserves::IOValue) -> crate::failures::Result<()> {
    let fields = value
        .collect_simple_record("capability-product-observation-v1", Some(6))
        .ok_or_else(|| super::invalid("expected native product observation"))?;
    let definition = scenario.definition();
    let is_scenario_match = super::text(&fields[0])? == super::model::PRODUCT_OBSERVATION_SCHEMA
        && super::text(&fields[1])? == definition.id;
    if !is_scenario_match {
        return Err(super::invalid("product observation scenario/requirement/coverage mismatch"));
    }
    let is_coverage_match =
        super::text(&fields[2])? == definition.requirement && super::text(&fields[3])? == definition.coverage_kind;
    if !is_coverage_match {
        return Err(super::invalid("product observation scenario/requirement/coverage mismatch"));
    }
    let checks = fields[4].collect_sequence().ok_or_else(|| super::invalid("product checks must be a sequence"))?;
    let runtime = fields[5].collect_sequence().ok_or_else(|| super::invalid("product runtime must be a sequence"))?;
    let has_bounded_checks = !checks.is_empty() && checks.len() <= MAX_CHECKS;
    let has_bounded_runtime = !runtime.is_empty() && runtime.len() <= MAX_RUNTIME_VALUES;
    if !has_bounded_checks || !has_bounded_runtime {
        return Err(super::invalid("product observation lacks bounded checks or runtime receipts"));
    }
    let mut names = std::collections::BTreeSet::new();
    for check in checks.iter() {
        let pair = check
            .collect_simple_record("check", Some(2))
            .ok_or_else(|| super::invalid("malformed product invariant check"))?;
        let name = super::text(&pair[0])?;
        if !names.insert(name) {
            return Err(super::invalid("product observation repeats an invariant check"));
        }
        if pair[1].as_boolean() != Some(true) {
            return Err(super::invalid("product invariant did not hold"));
        }
    }
    debug_assert_eq!(names.len(), checks.len());
    debug_assert!(runtime.len() <= MAX_RUNTIME_VALUES);
    Ok(())
}

pub(super) fn environment_id(environment: super::Environment) -> &'static str {
    match environment {
        super::Environment::Simulation => "simulation",
        super::Environment::SameProcess => "same-process",
        super::Environment::DistinctProcess => "distinct-process",
        super::Environment::NixosVm => "nixos-vm",
        super::Environment::CrossHost => "cross-host",
    }
}

/// Canonical class of a runtime error for deterministic observations. Messages
/// carry scratch paths or adapter text and are never part of an observation.
pub(super) fn error_class(error: &crate::failures::Failure) -> preserves::IOValue {
    let class = match error {
        crate::failures::Failure::Io(_) => "io",
        crate::failures::Failure::NodeStateWriteOpenDenied { .. } => "node-state-write-open-denied",
        crate::failures::Failure::NodeStatusHealthOpenDenied { .. } => "node-status-health-open-denied",
        crate::failures::Failure::Preserves(_) => "preserves",
        crate::failures::Failure::InvalidHarness(_) => "invalid-harness",
        crate::failures::Failure::HarnessDivergence(_) => "harness-divergence",
        crate::failures::Failure::Classified { class, .. } => class.code(),
    };
    crate::codec::record("runtime-error-class-v1", vec![crate::codec::string(class)])
}

pub(super) fn scratch(label: &str) -> crate::failures::Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix(&format!("aspen-qualification-{label}-"))
        .tempdir()
        .map_err(crate::failures::Failure::from)
}
