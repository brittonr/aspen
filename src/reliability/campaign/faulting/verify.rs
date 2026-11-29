//! Post-phase cohort checks shared by the replay, membership-probe and runbook phases: every unit
//! active, one agreed Raft term on every endpoint, and a signed read answered on every endpoint.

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

/// Waits (within the profile's recovery timeout) for one agreed term, then reads every endpoint.
pub fn cohort(session: &super::effects::Session<'_>, label: &str) -> Cohort {
    let has_active_units =
        session.run_all(&super::actions::Action::ActivePid).iter().all(super::ports::Output::is_success);
    let mut agreed_term = None;
    session.wait_until(session.config().profile.recovery.timeout_ms, |session| {
        agreed_term = agreed(session);
        agreed_term.is_some()
    });
    let reads = session.config().hosts.iter().map(|host| read(session, label, &host.endpoint)).collect();
    Cohort {
        at_ns: session.now_ns(),
        units_active: has_active_units,
        agreed_term,
        reads,
    }
}

fn agreed(session: &super::effects::Session<'_>) -> Option<u64> {
    let terms: Vec<Option<u64>> =
        session.config().hosts.iter().map(|host| super::workload::term(session, &host.endpoint)).collect();
    let first = terms.first().copied().flatten()?;
    terms.iter().all(|term| *term == Some(first)).then_some(first)
}

fn read(session: &super::effects::Session<'_>, label: &str, endpoint: &str) -> Read {
    let profile = &session.config().profile;
    let body = serde_json::json!({"id":format!("{label}:read:{endpoint}"),"process":profile.clients[0],
        "object_key":profile.keys[0],"function":"read"});
    let request =
        super::workload::unsigned(session, crate::live_reliability::protocol::Phase::Invoke, endpoint, Some(body));
    let (_, response) = super::workload::exchange(session, &request, false);
    Read {
        endpoint: endpoint.into(),
        outcome: response.outcome,
        value: response.value,
    }
}

/// The preflight every phase shares: no residual fault table and every unit active.
pub fn preflight(session: &super::effects::Session<'_>) -> Result<(), super::Denial> {
    if !session.is_residual_free() {
        return Err(super::Denial::new("preflight-residual-fault-table"));
    }
    let outputs = session.run_all(&super::actions::Action::ActivePid);
    if !outputs.iter().all(super::ports::Output::is_success) {
        return Err(super::Denial::new("preflight-unit-inactive"));
    }
    Ok(())
}
