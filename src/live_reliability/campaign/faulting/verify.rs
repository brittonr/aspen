//! Post-phase cohort checks shared by the replay, membership-probe and runbook phases: every unit
//! active, one agreed Raft term and known leader on every endpoint, and a signed read answered on
//! every endpoint. The workload driver's readiness gate uses the same agreement.

/// One signed read through one endpoint after a phase.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Read {
    pub endpoint: String,
    pub outcome: crate::live_reliability::protocol::Outcome,
    pub value: serde_json::Value,
}

/// The cohort after a phase.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cohort {
    pub at_ns: u64,
    pub units_active: bool,
    pub agreed_term: Option<u64>,
    pub reads: Vec<Read>,
}

impl Cohort {
    /// Every unit active, one agreed term, and an `ok` read with one value on every endpoint.
    pub fn is_serving(&self, endpoints: &std::collections::BTreeSet<String>) -> bool {
        let read: std::collections::BTreeSet<&str> = self.reads.iter().map(|read| read.endpoint.as_str()).collect();
        let is_ok = self.reads.iter().all(|read| read.outcome == crate::live_reliability::protocol::Outcome::Ok);
        let is_agreed = self.reads.windows(2).all(|pair| pair[0].value == pair[1].value);
        self.units_active
            && self.agreed_term.is_some()
            && is_ok
            && is_agreed
            && read.len() == self.reads.len()
            && read.into_iter().eq(endpoints.iter().map(String::as_str))
    }
}

/// Waits (within the profile's recovery timeout) for one agreed term and leader, then reads every
/// endpoint.
pub fn cohort(session: &super::super::effects::Session<'_>, label: &str) -> Cohort {
    let has_active_units = session
        .run_all(&super::super::actions::Action::ActivePid)
        .iter()
        .all(super::super::ports::Output::is_success);
    let mut agreed_term = None;
    session.wait_until(session.config().profile.recovery.timeout_ms, |session| {
        agreed_term = agreed(session);
        agreed_term.is_some()
    });
    let reads: Vec<Read> = session
        .config()
        .hosts
        .iter()
        .map(|host| read(session, crate::codec::FieldLabel(label), &host.endpoint))
        .collect();
    debug_assert_eq!(reads.len(), session.config().hosts.len());
    debug_assert!(!label.is_empty());
    Cohort {
        at_ns: session.now_ns(),
        units_active: has_active_units,
        agreed_term,
        reads,
    }
}

fn agreed(session: &super::super::effects::Session<'_>) -> Option<u64> {
    agreement(session).map(|agreed| agreed.term)
}

/// The longest election the deployed cohort can run: `ELECTION_MAX_TICKS` (40) of its 100 ms tick.
/// A campaign selection carries no cohort tick, so the driver uses this bound.
pub const ELECTION_WINDOW_MS: u64 = 4_000;

/// One Raft term and one cohort member as leader, reported alike by every endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agreed {
    pub term: u64,
    pub leader: String,
}

/// The term and leader every endpoint reports to an unchallenged probe, when they all agree and the
/// leader is a cohort member; an agreed term without a known leader is no agreement.
// r[impl molten.testing.live_cohort_leader_stability]
pub fn agreement(session: &super::super::effects::Session<'_>) -> Option<Agreed> {
    let hosts = &session.config().hosts;
    let views: Vec<Option<(u64, Option<String>)>> =
        hosts.iter().map(|host| super::super::workload::probe_view(session, &host.endpoint)).collect();
    let (term, leader) = views.first().cloned().flatten()?;
    let leader = leader.filter(|leader| hosts.iter().any(|host| host.node == *leader))?;
    let is_agreed = views
        .iter()
        .all(|view| view.as_ref().is_some_and(|(t, l)| *t == term && l.as_ref() == Some(&leader)));
    is_agreed.then_some(Agreed { term, leader })
}

/// The span one agreement must hold before a campaign is ready: the fault's stable-membership span,
/// and never less than one maximal election.
pub fn stable_window_ms(fault: &crate::live_reliability::fault::Profile) -> u64 {
    fault.stable_membership_ms.max(ELECTION_WINDOW_MS)
}

/// Consecutive probe rounds under one agreement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Streak {
    pub agreed: Agreed,
    pub since_ns: u64,
    pub count: u32,
}

impl Streak {
    /// The streak after an agreed round at `at_ns`: continued under the same term and leader, and
    /// restarted by any change of either.
    pub fn extend(previous: Option<Self>, agreed: Agreed, at_ns: u64) -> Self {
        if let Some(streak) = previous
            && streak.agreed == agreed
        {
            return Self {
                count: streak.count.saturating_add(1),
                ..streak
            };
        }
        Self {
            agreed,
            since_ns: at_ns,
            count: 1,
        }
    }

    /// At least `threshold.observations` rounds spanning at least `threshold.window_ns` by
    /// `threshold.at_ns`.
    pub fn is_ready(&self, threshold: ReadinessThreshold) -> bool {
        self.count >= threshold.observations && threshold.at_ns.saturating_sub(self.since_ns) >= threshold.window_ns
    }
}

#[derive(Clone, Copy)]
pub struct ReadinessThreshold {
    pub observations: u32,
    pub window_ns: u64,
    pub at_ns: u64,
}

fn read(session: &super::super::effects::Session<'_>, label: crate::codec::FieldLabel<'_>, endpoint: &str) -> Read {
    let profile = &session.config().profile;
    let body = serde_json::json!({"id":format!("{}:read:{endpoint}", label.0),"process":profile.clients[0],
        "object_key":profile.keys[0],"function":"read"});
    let request = super::super::workload::unsigned(
        session,
        crate::live_reliability::protocol::Phase::Invoke,
        endpoint,
        Some(body),
    );
    let (_, response) =
        super::super::workload::exchange(session, &request, super::super::workload::ExchangeAccess::ReadOnly);
    Read {
        endpoint: endpoint.into(),
        outcome: response.outcome,
        value: response.value,
    }
}

/// The preflight every phase shares: no residual fault table and every unit active.
pub fn preflight(session: &super::super::effects::Session<'_>) -> Result<(), super::super::Denial> {
    if !session.is_residual_free() {
        return Err(super::super::Denial::new("preflight-residual-fault-table"));
    }
    let outputs = session.run_all(&super::super::actions::Action::ActivePid);
    if !outputs.iter().all(super::super::ports::Output::is_success) {
        return Err(super::super::Denial::new("preflight-unit-inactive"));
    }
    Ok(())
}
