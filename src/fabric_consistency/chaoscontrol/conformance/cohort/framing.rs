//! Line-framed guest output: one `molten-guest-v1 <json>` record per stdout line. The wrapper
//! relays observation envelopes through the ChaosControl SDK; the VMM binds `scheduler_ref`.

pub const GUEST_RECORD_PREFIX: &str = "molten-guest-v1 ";
pub const MAX_GUEST_RECORD_BYTES: usize = 65_536;
/// One ChaosControl hypercall page carries a serialized envelope; a larger one counts as dropped.
pub const MAX_GUEST_ENVELOPE_BYTES: usize = 4_000;
/// Exit statuses of one guest node run.
pub const GUEST_EXIT_COMPLETE: i32 = 0;
pub const GUEST_EXIT_REJECTED: i32 = 2;
pub const GUEST_EXIT_INCOMPLETE: i32 = 3;
pub const GUEST_EXIT_FAILED: i32 = 4;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "record", rename_all = "kebab-case", deny_unknown_fields)]
pub enum GuestRecord {
    /// Bound and admitted, before any peer ingress.
    Ready {
        node_id: String,
        guest_id: u32,
        mode: String,
        input_ref: String,
        endpoint_ref: String,
        workload_profile_ref: String,
        profile: chaoscontrol_smr::observation::ProtocolProfile,
    },
    /// Recover mode only: the reopened local state, emitted before peer ingress.
    Reopen {
        recovery_ref: Option<String>,
        term: u64,
        commit_index: u64,
        last_applied: u64,
        is_rejoining: bool,
    },
    Leader {
        term: u64,
    },
    /// A send round lost envelopes: observed transport loss, never fault attribution.
    TransportLoss {
        term: u64,
        failures: u64,
    },
    Observation {
        envelope: chaoscontrol_smr::observation::ProtocolObservation,
        apply: super::super::wire::ApplyBinding,
    },
    Read {
        request_ref: String,
        term: u64,
    },
    /// Recover mode: this participant advanced past its reopen term as a voter.
    Horizon {
        reopen_term: u64,
        term: u64,
    },
    Terminal {
        status: String,
        exported: u64,
        dropped: u64,
        /// Events the Raft kernel denied (for example stale timers or superseded-term frames).
        denied: u64,
        term: u64,
        commit_index: u64,
        last_applied: u64,
        role: String,
        /// `clean`, or `failed` when ingress shutdown or listener drain failed (exit 4).
        listener_cleanup: String,
        /// Peer sessions that ingress shutdown cancelled mid-exchange and retired so the listener
        /// could drain. Nonzero means peers vanished or stalled mid-exchange; no event came from
        /// them.
        abandoned_sessions: u64,
    },
}

fn deny(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("guest record: {message}"))
}

/// Frame one record as a single bounded output line (without the trailing newline).
pub fn encode_record(record: &GuestRecord) -> crate::failures::Result<String> {
    if let GuestRecord::Observation { envelope, .. } = record {
        let envelope_bytes = serde_json::to_vec(envelope).map_err(|error| deny(&error.to_string()))?;
        if envelope_bytes.len() > MAX_GUEST_ENVELOPE_BYTES {
            return Err(deny("observation envelope exceeds one hypercall page"));
        }
    }
    let json = serde_json::to_string(record).map_err(|error| deny(&error.to_string()))?;
    if json.len() + GUEST_RECORD_PREFIX.len() > MAX_GUEST_RECORD_BYTES {
        return Err(deny("record exceeds its line bound"));
    }
    Ok(format!("{GUEST_RECORD_PREFIX}{json}"))
}

/// Parse one output line; `None` for lines that are not guest records (for example libtest's own).
pub fn decode_record(line: &str) -> crate::failures::Result<Option<GuestRecord>> {
    let Some(json) = line.strip_prefix(GUEST_RECORD_PREFIX) else {
        return Ok(None);
    };
    if line.len() > MAX_GUEST_RECORD_BYTES {
        return Err(deny("record exceeds its line bound"));
    }
    serde_json::from_str(json).map(Some).map_err(|error| deny(&error.to_string()))
}

/// Check one emitted observation against the cohort input as the intake will: the envelope's
/// participant is this guest's, its sequence equals the chain event, and every other field passes
/// the pinned wire validation once the VMM-owned scheduler binding is supplied.
pub fn validate_guest_observation(
    input: &super::GuestInput,
    group_ref: &str,
    scheduler_ref: &str,
    record: &GuestRecord,
) -> crate::failures::Result<()> {
    let GuestRecord::Observation { envelope, apply } = record else {
        return Err(deny("not an observation record"));
    };
    if !envelope.scheduler_ref.is_empty() {
        return Err(deny("the guest must leave scheduler_ref for the VMM to bind"));
    }
    if envelope.source_sequence != apply.chain.event_sequence {
        return Err(deny("envelope sequence differs from its chain event"));
    }
    let plan = chaoscontrol_smr::admit_profile(&input.workload).map_err(|error| deny(&error.to_string()))?;
    let mut bound = envelope.clone();
    bound.scheduler_ref = scheduler_ref.to_string();
    let observation = super::super::wire::BoundObservation {
        envelope: bound,
        apply: apply.clone(),
    };
    super::super::wire::validate(&input.protocol, &plan, group_ref, &observation)
        .map_err(|issue| deny(&format!("wire validation: {issue}")))
}
