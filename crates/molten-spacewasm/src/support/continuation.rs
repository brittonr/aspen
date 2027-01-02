// r[impl molten.spacewasm_core.resume]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub actor: String,
    pub generation: u64,
    pub artifact: String,
    pub profile: String,
    pub input: String,
    pub authority: String,
    pub resource: String,
    pub effects: String,
}

impl Binding {
    pub fn identity(&self) -> Result<String, String> {
        if self.actor.is_empty()
            || self.actor.len() > 256
            || [
                &self.artifact,
                &self.profile,
                &self.input,
                &self.authority,
                &self.resource,
                &self.effects,
            ]
            .iter()
            .any(|value| {
                !value.strip_prefix("blake3:").is_some_and(|digest| {
                    digest.len() == 64
                        && digest.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                })
            })
        {
            return Err("invalid continuation reference domain".into());
        }
        let fields = vec![
            molten_preserves_shell::string(&self.actor),
            molten_preserves_shell::u64_value(self.generation),
            molten_preserves_shell::string(&self.artifact),
            molten_preserves_shell::string(&self.profile),
            molten_preserves_shell::string(&self.input),
            molten_preserves_shell::string(&self.authority),
            molten_preserves_shell::string(&self.resource),
            molten_preserves_shell::string(&self.effects),
        ];
        debug_assert!(!self.actor.is_empty() && self.actor.len() <= 256);
        debug_assert_eq!(fields.len(), 8);
        molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("spacewasm-continuation-v1", fields))
            .map_err(|error| error.to_string())
    }
}

pub trait CurrentAdmission {
    /// Resolve current generation, policy, resource and effect state, not a cached grant.
    fn current(&self) -> Result<Binding, String>;
}

pub struct ResumeContext {
    pub current: std::rc::Rc<dyn CurrentAdmission>,
    pub logical_turn: u64,
}

/// The requested runner grant is the smaller of the segment ceiling and the remaining turn work.
// r[impl molten.spacewasm_core.functional_core]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentPlan {
    logical_turn: u64,
    segment_ceiling: u64,
    total_ceiling: u64,
    prior_spent: u64,
    grant: u64,
}

/// Parameters defining a single SpaceWasm execution segment's fuel grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentPlanInput {
    pub logical_turn: u64,
    pub segment_ceiling: u64,
    pub total_ceiling: u64,
    pub prior_spent: u64,
}

impl SegmentPlan {
    pub fn new(input: SegmentPlanInput) -> Result<Self, Failure> {
        let SegmentPlanInput {
            logical_turn,
            segment_ceiling,
            total_ceiling,
            prior_spent,
        } = input;
        if segment_ceiling == 0 || segment_ceiling > total_ceiling || prior_spent > total_ceiling {
            return Err(Failure::Proof("invalid-segment-budget".into()));
        }
        let grant = segment_ceiling.min(total_ceiling.saturating_sub(prior_spent));
        if grant == 0 {
            return Err(Failure::TotalFuel);
        }
        debug_assert!(grant > 0 && grant <= segment_ceiling);
        debug_assert!(prior_spent.saturating_add(grant) <= total_ceiling);
        Ok(Self {
            logical_turn,
            segment_ceiling,
            total_ceiling,
            prior_spent,
            grant,
        })
    }

    pub fn grant(&self) -> u64 {
        self.grant
    }

    pub fn observe(self, consumed: u64, end: SegmentEnd) -> Result<SegmentObservation, Failure> {
        if consumed == 0 || consumed > self.grant || (end == SegmentEnd::OutOfFuel && consumed != self.grant) {
            return Err(Failure::Proof("segment-work-does-not-match-grant".into()));
        }
        Ok(SegmentObservation {
            plan: self,
            post_spent: self.prior_spent.saturating_add(consumed),
            end,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SegmentEnd {
    Finished,
    OutOfFuel,
    HostPause,
    Trap,
    HarnessFailure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentObservation {
    plan: SegmentPlan,
    post_spent: u64,
    end: SegmentEnd,
}

impl SegmentObservation {
    pub fn prior_spent(&self) -> u64 {
        self.plan.prior_spent
    }

    pub fn post_spent(&self) -> u64 {
        self.post_spent
    }

    pub(super) fn detail(&self) -> &'static str {
        match self.end {
            SegmentEnd::Finished => "finished",
            SegmentEnd::OutOfFuel => "out-of-fuel",
            SegmentEnd::HostPause => "host-pause",
            SegmentEnd::Trap => "deterministic-trap",
            SegmentEnd::HarnessFailure => "harness-failure",
        }
    }

    pub(super) fn value(&self) -> preserves::IOValue {
        molten_preserves_shell::record("spacewasm-segment-v1", vec![
            molten_preserves_shell::u64_value(self.plan.logical_turn),
            molten_preserves_shell::u64_value(self.plan.segment_ceiling),
            molten_preserves_shell::u64_value(self.plan.total_ceiling),
            molten_preserves_shell::u64_value(self.plan.grant),
            molten_preserves_shell::u64_value(self.plan.prior_spent),
            molten_preserves_shell::u64_value(self.post_spent),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Failure {
    Denied(String),
    Allocation(String),
    Memory,
    InvalidOutput,
    Stack,
    TotalFuel,
    Trap(String),
    Harness(String),
    Uncertain(String),
    Cancelled(String),
    Proof(String),
}

#[octet::sealed_enum]
pub enum Progress {
    Yield { host_pause: bool, continuation: String },
    Terminal(super::receipt::Observation),
    ProofFailed(Failure),
}

impl Failure {
    pub fn class(&self) -> &'static str {
        match self {
            Self::Denied(_) => "denied",
            Self::Allocation(_) => "allocation-exhausted",
            Self::Memory => "memory-bound",
            Self::InvalidOutput => "invalid-canonical-output",
            Self::Stack => "stack-bound",
            Self::TotalFuel => "total-instruction-bound",
            Self::Trap(_) => "deterministic-trap",
            Self::Harness(_) => "harness-failure",
            Self::Uncertain(_) => "effect-uncertain",
            Self::Cancelled(_) => "cancelled",
            Self::Proof(_) => "proof-failure",
        }
    }

    pub fn is_proof_error(&self) -> bool {
        matches!(self, Self::Harness(_) | Self::Proof(_))
    }

    pub fn retained_bytes(&self) -> u64 {
        match self {
            Self::Denied(reason)
            | Self::Allocation(reason)
            | Self::Trap(reason)
            | Self::Harness(reason)
            | Self::Uncertain(reason)
            | Self::Cancelled(reason)
            | Self::Proof(reason) => crate::usize_to_u64(reason.capacity()),
            Self::Memory | Self::InvalidOutput | Self::Stack | Self::TotalFuel => 0,
        }
    }

    pub fn value(&self) -> preserves::IOValue {
        let detail = match self {
            Self::Denied(reason)
            | Self::Allocation(reason)
            | Self::Trap(reason)
            | Self::Harness(reason)
            | Self::Uncertain(reason)
            | Self::Cancelled(reason)
            | Self::Proof(reason) => vec![molten_preserves_shell::string(reason)],
            Self::Memory | Self::InvalidOutput | Self::Stack | Self::TotalFuel => Vec::new(),
        };
        molten_preserves_shell::record("spacewasm-failure-v1", vec![
            molten_preserves_shell::string(self.class()),
            molten_preserves_shell::sequence(detail),
        ])
    }
}
