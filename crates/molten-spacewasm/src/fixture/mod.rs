mod evaluate;
mod ledger;

pub use self::ledger::*;

pub const NAMES: [&str; 8] = [
    "molten-abi-roundtrip",
    "molten-abi-hostcall",
    "molten-abi-invalid-pointer",
    "molten-abi-invalid-output",
    "molten-abi-memory-limit",
    "molten-abi-stack-limit",
    "molten-abi-trap",
    "molten-abi-out-of-fuel",
];

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[octet::sealed_enum]
pub enum Scenario {
    Standard,
    StaleGeneration,
    HostPause,
    HostTrap { reason: String },
    HostUncertain { reason: String },
    Cancel { after_segments: usize, reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpectedOutput {
    Absent,
    Canonical(Vec<u8>),
    Rejected(Vec<u8>),
}

/// Expectations are supplied alongside exact verified fixture artifacts, not inferred
/// from a filename or manufactured by substituting a different module.
pub struct Expectation {
    pub scenario: Scenario,
    pub output: ExpectedOutput,
    pub hostcalls: Vec<super::receipt::Hostcall>,
}

pub struct Request<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
    pub start: super::engine::Start,
    pub contexts: &'a [super::continuation::ResumeContext],
    pub expected: Expectation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Outcome {
    Finished,
    Failed(super::continuation::Failure),
    ProofFailed(super::continuation::Failure),
    ScheduleExhausted,
}

pub struct Report {
    pub name: String,
    pub scenario: Scenario,
    pub binding: super::continuation::Binding,
    pub evidence: String,
    pub outcome: Outcome,
    pub observation: Option<super::receipt::Observation>,
    pub events: Vec<super::receipt::Event>,
    pub host_pauses: usize,
    pub host_dispatches: usize,
    pub stale_generation_observed: bool,
    pub cleanup: bool,
    pub passed: bool,
    pub blockers: Vec<String>,
}

fn validate_request(request: &Request<'_>) -> Result<(), String> {
    if !NAMES.contains(&request.name) {
        return Err("unknown exact Mantle fixture family member".into());
    }
    if request.start.plan.fixture_name() != request.name {
        return Err("verified bundle member does not bind the requested fixture name".into());
    }
    if request.name == "molten-abi-memory-limit" {
        return Err("memory-limit fixture requires admission_denial with a one-page profile".into());
    }
    if matches!(request.name, "molten-abi-roundtrip" | "molten-abi-hostcall")
        && matches!(request.expected.scenario, Scenario::Standard | Scenario::HostPause)
        && !matches!(&request.expected.output, ExpectedOutput::Canonical(bytes) if bytes == &request.start.input)
    {
        return Err("Mantle positive fixtures require exact canonical input/output equality".into());
    }
    molten_preserves_shell::parse_canonical_bytes(&request.start.input).map_err(|error| error.to_string())?;
    Ok(())
}

fn drive_engine(
    mut engine: super::engine::Engine,
    contexts: &[super::continuation::ResumeContext],
    scenario: &Scenario,
    report: &mut Report,
) {
    for (segments, context) in contexts.iter().enumerate() {
        if *scenario == Scenario::StaleGeneration {
            report.stale_generation_observed |= context.current.current().is_ok_and(|binding| {
                binding.actor == report.binding.actor && binding.generation != report.binding.generation
            });
        }
        let progress = match scenario {
            Scenario::Cancel { after_segments, reason } if segments == *after_segments => {
                engine.cancel(context, reason.clone())
            }
            _ => engine.resume(context),
        };
        match progress {
            super::continuation::Progress::Yield { host_pause, .. } => {
                report.host_pauses = report.host_pauses.saturating_add(usize::from(host_pause));
            }
            super::continuation::Progress::Terminal(observation) => {
                report.outcome = match &observation.terminal {
                    super::receipt::Terminal::Finished => Outcome::Finished,
                    super::receipt::Terminal::Failed(error) => Outcome::Failed(error.clone()),
                };
                report.observation = Some(observation);
                break;
            }
            super::continuation::Progress::ProofFailed(error) => {
                report.outcome = Outcome::ProofFailed(error);
                break;
            }
        }
    }
    report.events = engine.cleanup();
    debug_assert!(!report.events.is_empty());
    debug_assert!(report.observation.is_some() || !matches!(report.outcome, Outcome::Finished));
}

/// Every context resolves live admission, and every host interaction uses Start's
/// supplied HostPort. This diagnostic runner supplies neither authority nor replies.
// r[impl molten.spacewasm_core.fixtures]
pub fn run(mut request: Request<'_>) -> Result<Report, String> {
    validate_request(&request)?;
    let dispatches = std::rc::Rc::new(std::cell::Cell::new(0));
    request.start.host = std::rc::Rc::new(ObservedHost {
        inner: request.start.host,
        dispatches: dispatches.clone(),
    });
    let binding = request.start.binding.clone();
    let evidence = request.start.plan.evidence_ref().to_owned();
    let mut report = Report {
        name: request.name.into(),
        scenario: request.expected.scenario.clone(),
        binding,
        evidence,
        outcome: Outcome::ScheduleExhausted,
        observation: None,
        events: Vec::new(),
        host_pauses: 0,
        cleanup: false,
        passed: false,
        blockers: Vec::new(),
        host_dispatches: 0,
        stale_generation_observed: false,
    };
    match super::engine::Engine::start(request.bytes, request.start) {
        Err(error) => {
            report.outcome = if error.is_proof_error() {
                Outcome::ProofFailed(error)
            } else {
                Outcome::Failed(error)
            }
        }
        Ok(engine) => drive_engine(engine, request.contexts, &request.expected.scenario, &mut report),
    }
    report.host_dispatches = dispatches.get();
    report.cleanup = super::allocation::Budget::enter(0).is_ok();
    evaluate::assess(&mut report, &request.expected);
    debug_assert_eq!(report.passed, report.blockers.is_empty());
    debug_assert_eq!(report.name, request.name);
    Ok(report)
}

struct ObservedHost {
    inner: std::rc::Rc<dyn super::host::HostPort>,
    dispatches: std::rc::Rc<std::cell::Cell<usize>>,
}

impl super::host::HostPort for ObservedHost {
    fn dispatch(
        &self,
        binding: &super::continuation::Binding,
        name: &str,
        bytes: &[u8],
    ) -> Result<super::host::Reply, super::continuation::Failure> {
        self.dispatches.set(self.dispatches.get().saturating_add(1));
        self.inner.dispatch(binding, name, bytes)
    }
}
