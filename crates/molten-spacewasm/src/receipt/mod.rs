#[cfg(test)]
mod tests;
mod types;

pub use self::types::Output;
pub use self::types::Resource;
pub use self::types::Terminal;

// r[impl molten.spacewasm_core.receipts]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hostcall {
    pub name: String,
    pub request: String,
    pub response: Response,
    pub authority: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Response {
    Returned(String),
    Failed(super::continuation::Failure),
}
impl Response {
    pub fn value(&self) -> preserves::IOValue {
        match self {
            Self::Returned(reference) => {
                molten_preserves_shell::record("reply-returned", vec![molten_preserves_shell::string(reference)])
            }
            Self::Failed(failure) => molten_preserves_shell::record("reply-failed", vec![failure.value()]),
        }
    }
    pub fn capacity(&self) -> u64 {
        match self {
            Self::Returned(reference) => crate::usize_to_u64(reference.capacity()),
            Self::Failed(failure) => failure.retained_bytes(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    pub terminal: Terminal,
    pub output: Output,
    pub hostcalls: Vec<Hostcall>,
    pub resource_class: String,
    pub final_state: String,
}

impl Observation {
    pub fn value(&self) -> preserves::IOValue {
        molten_preserves_shell::record("spacewasm-observation-v1", vec![
            self.terminal.value(),
            self.output.value(),
            molten_preserves_shell::sequence(
                self.hostcalls
                    .iter()
                    .map(|call| {
                        molten_preserves_shell::record("hostcall", vec![
                            molten_preserves_shell::string(&call.name),
                            molten_preserves_shell::string(&call.request),
                            call.response.value(),
                            molten_preserves_shell::string(&call.authority),
                        ])
                    })
                    .collect(),
            ),
            molten_preserves_shell::string(&self.resource_class),
            molten_preserves_shell::string(&self.final_state),
        ])
    }

    pub fn identity(&self) -> Result<String, String> {
        molten_preserves_shell::canonical_hash(&self.value()).map_err(|error| error.to_string())
    }

    pub fn validate(&self) -> Result<(), String> {
        molten_preserves_shell::validate_content_ref(&self.final_state).map_err(|e| e.to_string())?;
        if let Terminal::Failed(failure) = &self.terminal {
            if failure.is_proof_error() {
                return Err("harness/proof failure is not replay agreement".into());
            }
            if self.resource_class != failure.class() {
                return Err("terminal resource classification mismatch".into());
            }
        } else if !matches!(self.output, Output::Canonical(_)) || self.resource_class != "within-exact-profile" {
            return Err("successful terminal requires canonical output and admitted resources".into());
        }
        let is_malformed = self.terminal == Terminal::Failed(super::continuation::Failure::InvalidOutput);
        if is_malformed != matches!(self.output, Output::Rejected { .. }) {
            return Err("malformed-output terminal must retain the actual rejected bytes".into());
        }
        for (index, call) in self.hostcalls.iter().enumerate() {
            let is_last = index.saturating_add(1) == self.hostcalls.len();
            validate_hostcall(call, is_last, &self.terminal)?;
        }
        match &self.output {
            Output::Absent => {}
            Output::Canonical(bytes) => {
                molten_preserves_shell::parse_canonical_bytes(bytes).map_err(|e| e.to_string())?;
            }
            Output::Rejected { bytes, issue } => {
                if issue.is_empty() || molten_preserves_shell::parse_canonical_bytes(bytes).is_ok() {
                    return Err("rejected output is not an actual canonical validation failure".into());
                }
            }
        }
        debug_assert!(!self.final_state.is_empty());
        debug_assert!(!self.resource_class.is_empty());
        Ok(())
    }
}

fn validate_hostcall(call: &Hostcall, is_last: bool, terminal: &Terminal) -> Result<(), String> {
    if !matches!(call.name.as_str(), "assert" | "send") {
        return Err("unknown terminal hostcall".into());
    }
    molten_preserves_shell::validate_content_ref(&call.request).map_err(|e| e.to_string())?;
    molten_preserves_shell::validate_content_ref(&call.authority).map_err(|e| e.to_string())?;
    match &call.response {
        Response::Returned(reference) => {
            molten_preserves_shell::validate_content_ref(reference).map_err(|e| e.to_string())?;
        }
        Response::Failed(error) => {
            if !is_last || *terminal != Terminal::Failed(error.clone()) {
                return Err("failed dispatch must be the exact terminal cause and last call".into());
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Event {
    pub(super) kind: EventKind,
    pub binding: String,
    pub sequence: u64,
    pub resource: Resource,
}

#[derive(Clone, Debug)]
#[octet::sealed_enum]
pub(super) enum EventKind {
    Segment(super::continuation::SegmentObservation),
    Lifecycle { phase: &'static str, detail: String },
}

impl Event {
    pub fn phase(&self) -> &'static str {
        match &self.kind {
            EventKind::Segment(_) => "segment",
            EventKind::Lifecycle { phase, .. } => phase,
        }
    }

    pub fn detail(&self) -> &str {
        match &self.kind {
            EventKind::Segment(segment) => segment.detail(),
            EventKind::Lifecycle { detail, .. } => detail,
        }
    }

    pub fn segment(&self) -> Option<&super::continuation::SegmentObservation> {
        match &self.kind {
            EventKind::Segment(segment) => Some(segment),
            EventKind::Lifecycle { .. } => None,
        }
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.binding.capacity().saturating_add(match &self.kind {
            EventKind::Segment(_) => 0,
            EventKind::Lifecycle { detail, .. } => detail.capacity(),
        })
    }

    pub fn value(&self) -> preserves::IOValue {
        molten_preserves_shell::record("spacewasm-event-v2", vec![
            molten_preserves_shell::string(self.phase()),
            molten_preserves_shell::string(&self.binding),
            molten_preserves_shell::u64_value(self.sequence),
            molten_preserves_shell::sequence(self.segment().map(|segment| vec![segment.value()]).unwrap_or_default()),
            molten_preserves_shell::string(self.detail()),
            self.resource.value(),
        ])
    }
}

pub(super) fn validate_events(events: &[Event], binding: &str) -> Result<(), String> {
    let mut spent = 0;
    for (index, event) in events.iter().enumerate() {
        if event.binding != binding || event.sequence != index as u64 {
            return Err("execution events lack exact binding or sequence".into());
        }
        if let Some(segment) = event.segment() {
            if segment.prior_spent() != spent {
                return Err("segment prior work does not match execution trace".into());
            }
            spent = segment.post_spent();
        }
        if event.resource.instruction_bound != spent {
            return Err("resource work does not match executed segments".into());
        }
    }
    Ok(())
}

pub fn replay(expected: &Observation, actual: &Observation) -> Result<String, String> {
    expected.validate()?;
    actual.validate()?;
    let class = if expected == actual { "match" } else { "mismatch" };
    let value = molten_preserves_shell::record("spacewasm-replay-v1", vec![
        molten_preserves_shell::string(class),
        molten_preserves_shell::string(expected.identity()?),
        molten_preserves_shell::string(actual.identity()?),
        molten_preserves_shell::string("experimental-not-release-evidence"),
    ]);
    let identity = molten_preserves_shell::canonical_hash(&value).map_err(|error| error.to_string())?;
    if expected == actual {
        Ok(identity)
    } else {
        Err(identity)
    }
}
