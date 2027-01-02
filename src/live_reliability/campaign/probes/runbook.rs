//! Operator-recovery runbook recorder. The operator declares the runbook's steps (cold stop and
//! start of every member, daily grant renewal, rollback to the previous generation and forward);
//! the recorder runs each step's root actions, then checks that the cohort serves on every
//! endpoint, and keeps the whole transcript.

pub const SCHEMA: &str = "molten.live-cohort-runbook-transcript.v1";
const MAX_SCRIPT_BYTES: usize = 4_096;
/// A step action addressed to every member, in config order.
pub const ALL_HOSTS: &str = "all";

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    ColdRestart,
    GrantRenewal,
    Rollback,
    RollForward,
}

const REQUIRED: [Kind; 4] = [Kind::ColdRestart, Kind::GrantRenewal, Kind::Rollback, Kind::RollForward];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub kind: Kind,
    pub actions: Vec<StepAction>,
}

/// One root script on one member, or on every member with `host = "all"`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepAction {
    pub host: String,
    pub script: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Executed {
    pub host: String,
    pub command: String,
    pub at_ns: u64,
    pub exit: i32,
    pub stdout_b3: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recorded {
    pub id: String,
    pub kind: Kind,
    pub started_ns: u64,
    pub executed: Vec<Executed>,
    pub after: super::super::verify::Cohort,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transcript {
    pub schema: String,
    pub run_id: String,
    pub steps: Vec<Recorded>,
}

pub fn admit(admitted: &super::super::config::Admitted, steps: &[Step]) -> Result<(), super::super::Denial> {
    let deny = |reason: &str| Err(super::super::Denial::new(format!("runbook:{reason}")));
    let ids: std::collections::BTreeSet<&str> = steps.iter().map(|step| step.id.as_str()).collect();
    if ids.len() != steps.len() || steps.len() > 32 {
        return deny("ids");
    }
    let kinds: std::collections::BTreeSet<Kind> = steps.iter().map(|step| step.kind).collect();
    if !REQUIRED.iter().all(|kind| kinds.contains(kind)) {
        return deny("kinds-incomplete");
    }
    let is_action = |action: &StepAction| {
        (action.host == ALL_HOSTS || admitted.host(&action.host).is_some())
            && (1..=MAX_SCRIPT_BYTES).contains(&action.script.len())
            && !action.script.contains('\0')
    };
    let is_step = |step: &Step| {
        super::super::tokens::is_name(&step.id)
            && (1..=16).contains(&step.actions.len())
            && step.actions.iter().all(is_action)
    };
    match steps.iter().find(|step| !is_step(step)) {
        Some(step) => deny(&format!("step-{}", step.id)),
        None => {
            debug_assert!(steps.len() <= 32);
            debug_assert_eq!(ids.len(), steps.len());
            Ok(())
        }
    }
}

// r[impl molten.testing.live_cohort_campaign]
pub fn run(session: &super::super::effects::Session<'_>) -> Result<Transcript, super::super::Denial> {
    let admitted = session.admitted;
    let super::super::config::Scenario::OperatorRecovery { steps } = &admitted.config.scenario else {
        return Err(super::super::Denial::new("scenario-is-not-a-runbook"));
    };
    super::super::verify::preflight(session)?;
    let recorded = steps.iter().map(|step| record(session, step)).collect();
    Ok(Transcript {
        schema: SCHEMA.into(),
        run_id: admitted.config.run_id.clone(),
        steps: recorded,
    })
}

fn record(session: &super::super::effects::Session<'_>, step: &Step) -> Recorded {
    let started_ns = session.now_ns();
    let executed: Vec<Executed> = step
        .actions
        .iter()
        .flat_map(|action| {
            let hosts = session.config().hosts.iter();
            hosts.filter(move |host| action.host == ALL_HOSTS || host.node == action.host).map(move |host| {
                let at_ns = session.now_ns();
                let output = session.run(host, &super::super::actions::Action::Script {
                    script: action.script.clone(),
                });
                Executed {
                    host: host.node.clone(),
                    command: action.script.clone(),
                    at_ns,
                    exit: output.exit,
                    stdout_b3: super::super::digest(&output.stdout),
                }
            })
        })
        .collect();
    debug_assert!(!step.id.is_empty());
    debug_assert!(executed.iter().all(|item| item.at_ns >= started_ns));
    Recorded {
        id: step.id.clone(),
        kind: step.kind,
        started_ns,
        executed,
        after: super::super::verify::cohort(session, &format!("runbook-{}", step.id)),
    }
}

/// Every required step ran, every action succeeded, and the cohort served on every endpoint after
/// each step.
// r[impl molten.testing.live_cohort_campaign]
pub fn validate(
    transcript: &Transcript,
    endpoints: &std::collections::BTreeSet<String>,
) -> Result<(), super::super::Denial> {
    let deny = |reason: String| Err(super::super::Denial::new(format!("runbook:{reason}")));
    if transcript.schema != SCHEMA {
        return deny("schema".into());
    }
    let kinds: std::collections::BTreeSet<Kind> = transcript.steps.iter().map(|step| step.kind).collect();
    if !REQUIRED.iter().all(|kind| kinds.contains(kind)) {
        return deny("kinds-incomplete".into());
    }
    let is_ordered = transcript.steps.windows(2).all(|pair| pair[0].started_ns <= pair[1].started_ns);
    if !is_ordered {
        return deny("step-order".into());
    }
    for step in &transcript.steps {
        if step.executed.is_empty() || step.executed.iter().any(|executed| executed.exit != 0) {
            return deny(format!("{}-action-failed", step.id));
        }
        if !step.after.is_serving(endpoints) {
            return deny(format!("{}-cohort-not-serving", step.id));
        }
    }
    debug_assert_eq!(transcript.schema, SCHEMA);
    debug_assert!(transcript.steps.len() >= REQUIRED.len());
    Ok(())
}
