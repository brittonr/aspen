//! Negative placement and membership probes on real hosts. Every declared probe must be denied
//! with its expected diagnostic, and the cohort must keep serving afterwards:
//! - `non-member-grant`: authority derivation for a node id outside the static membership;
//! - `substituted-membership`: startup or provisioning under a substituted membership;
//! - `foreign-teardown`: a member's own signed teardown replayed to another member.

pub const SCHEMA: &str = "molten.live-cohort-membership-transcript.v1";
const MAX_SCRIPT_BYTES: usize = 4_096;
const MAX_CAPTURE_BYTES: usize = 65_536;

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
    NonMemberGrant,
    SubstitutedMembership,
    ForeignTeardown,
}

const REQUIRED: [Kind; 3] = [Kind::NonMemberGrant, Kind::SubstitutedMembership, Kind::ForeignTeardown];

/// One declared probe. A `foreign-teardown` names the member whose teardown is signed (`host`) and
/// the member it is sent to (`target`); the other kinds run `script` as root on `host`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    pub id: String,
    pub kind: Kind,
    pub host: String,
    pub target: Option<String>,
    pub script: Option<String>,
    /// A substring the denial must carry.
    pub expect: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observed {
    pub probe: Probe,
    pub at_ns: u64,
    pub exit: Option<i32>,
    pub output: String,
    pub response: Option<crate::live_reliability::protocol::Response>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transcript {
    pub schema: String,
    pub run_id: String,
    pub probes: Vec<Observed>,
    pub after: super::super::verify::Cohort,
}

pub fn admit(admitted: &super::super::config::Admitted, probes: &[Probe]) -> Result<(), super::super::Denial> {
    let deny = |reason: &str| Err(super::super::Denial::new(format!("membership-probe:{reason}")));
    let ids: std::collections::BTreeSet<&str> = probes.iter().map(|probe| probe.id.as_str()).collect();
    if ids.len() != probes.len() || probes.len() > 32 {
        return deny("ids");
    }
    let kinds: std::collections::BTreeSet<Kind> = probes.iter().map(|probe| probe.kind).collect();
    if !REQUIRED.iter().all(|kind| kinds.contains(kind)) {
        return deny("kinds-incomplete");
    }
    for probe in probes {
        if !is_admitted(admitted, probe) {
            return deny(&format!("probe-{}", probe.id));
        }
    }
    Ok(())
}

fn is_admitted(admitted: &super::super::config::Admitted, probe: &Probe) -> bool {
    let is_named = super::super::tokens::is_name(&probe.id) && (1..=256).contains(&probe.expect.len());
    let is_member = |node: &str| admitted.host(node).is_some();
    let is_shaped = match (probe.kind, &probe.target, &probe.script) {
        (Kind::ForeignTeardown, Some(target), None) => is_member(target) && *target != probe.host,
        (Kind::ForeignTeardown, _, _) => false,
        (_, None, Some(script)) => !script.is_empty() && script.len() <= MAX_SCRIPT_BYTES && !script.contains('\0'),
        _ => false,
    };
    is_named && is_member(&probe.host) && is_shaped
}

// r[impl molten.testing.live_cohort_campaign]
pub fn run(session: &super::super::effects::Session<'_>) -> Result<Transcript, super::super::Denial> {
    let admitted = session.admitted;
    let super::super::config::Scenario::MembershipProbes { probes } = &admitted.config.scenario else {
        return Err(super::super::Denial::new("scenario-is-not-membership-probes"));
    };
    super::super::verify::preflight(session)?;
    let observed = probes.iter().map(|probe| observe(session, probe)).collect::<Result<Vec<_>, _>>()?;
    Ok(Transcript {
        schema: SCHEMA.into(),
        run_id: admitted.config.run_id.clone(),
        probes: observed,
        after: super::super::verify::cohort(session, "membership-after"),
    })
}

fn observe(session: &super::super::effects::Session<'_>, probe: &Probe) -> Result<Observed, super::super::Denial> {
    let host = session
        .admitted
        .host(&probe.host)
        .ok_or_else(|| super::super::Denial::new("membership-probe-host"))?;
    let mut observed = Observed {
        probe: probe.clone(),
        at_ns: session.now_ns(),
        exit: None,
        output: String::new(),
        response: None,
    };
    match (&probe.target, &probe.script) {
        (Some(target), _) => {
            let target =
                session.admitted.host(target).ok_or_else(|| super::super::Denial::new("membership-probe-target"))?;
            let request = super::super::workload::unsigned(
                session,
                crate::live_reliability::protocol::Phase::Teardown,
                &host.endpoint,
                None,
            );
            let signed = session
                .ports
                .client
                .sign(&request, 0)
                .map_err(|error| super::super::Denial::new(format!("sign:{error}")))?;
            observed.response = Some(session.ports.client.send(&signed, &target.endpoint));
        }
        (None, Some(script)) => {
            let output = session.run(host, &super::super::actions::Action::Script { script: script.clone() });
            observed.exit = Some(output.exit);
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            text.truncate(text.floor_char_boundary(MAX_CAPTURE_BYTES));
            observed.output = text;
        }
        (None, None) => return Err(super::super::Denial::new("membership-probe-shape")),
    }
    debug_assert!(observed.response.is_some() || observed.exit.is_some());
    debug_assert!(observed.output.len() <= MAX_CAPTURE_BYTES);
    Ok(observed)
}

/// Every required kind ran, every probe was denied with its expected diagnostic, and the cohort
/// kept serving.
// r[impl molten.testing.live_cohort_campaign]
pub fn validate(
    transcript: &Transcript,
    endpoints: &std::collections::BTreeSet<String>,
) -> Result<(), super::super::Denial> {
    let deny = |reason: String| Err(super::super::Denial::new(format!("membership-probe:{reason}")));
    if transcript.schema != SCHEMA {
        return deny("schema".into());
    }
    let kinds: std::collections::BTreeSet<Kind> = transcript.probes.iter().map(|o| o.probe.kind).collect();
    if !REQUIRED.iter().all(|kind| kinds.contains(kind)) {
        return deny("kinds-incomplete".into());
    }
    if let Some(admitted) = transcript.probes.iter().find(|observed| !is_denied(observed)) {
        return deny(format!("{}-not-denied", admitted.probe.id));
    }
    if !transcript.after.is_serving(endpoints) {
        return deny("cohort-not-serving-after".into());
    }
    Ok(())
}

fn is_denied(observed: &Observed) -> bool {
    let expect = observed.probe.expect.as_str();
    match (&observed.response, observed.exit) {
        (Some(response), None) => {
            response.outcome == crate::live_reliability::protocol::Outcome::Fail
                && response.pre_effect_denial
                && response.diagnostic.as_deref().is_some_and(|text| text.contains(expect))
        }
        (None, Some(exit)) => exit != 0 && observed.output.contains(expect),
        _ => false,
    }
}
