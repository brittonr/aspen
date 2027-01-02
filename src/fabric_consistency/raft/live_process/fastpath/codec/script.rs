//! Child run configuration and numbered commands (canonical Preserves files in the run dir);
//! each child applies commands in strict number order and reports the last applied in its state.

use preserves::ValueImpl as _;

use super::super::*;

const RUN_SCHEMA: &str = "molten.fabric-consistency.fastpath-live-run.v1";
const RUN_FILE: &str = "fastpath-run.preserves";

/// Whether, and how, each child runs the fast-path service beside its replica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum Shell {
    /// The supervised service under an admitted loopback-harness decision.
    Admitted,
    /// The same admitted service, routed by the adaptive loopback routing profile (the benchmark).
    Adaptive,
    /// The supervised service under the same descriptor disabled: a fallback to base.
    Disabled,
    /// No service: the unmodified base replica.
    Absent,
}

impl Shell {
    fn as_str(self) -> &'static str {
        match self {
            Self::Admitted => "admitted",
            Self::Adaptive => "adaptive",
            Self::Disabled => "disabled",
            Self::Absent => "absent",
        }
    }

    fn parse(value: &str) -> crate::failures::Result<Self> {
        match value {
            "admitted" => Ok(Self::Admitted),
            "adaptive" => Ok(Self::Adaptive),
            "disabled" => Ok(Self::Disabled),
            "absent" => Ok(Self::Absent),
            _ => Err(crate::failures::Failure::invalid_harness("fast-path live run names an unknown shell")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct RunConfig {
    pub(in super::super) voters: usize,
    pub(in super::super) shell: Shell,
}

impl RunConfig {
    /// The static voters of the run's group, in node order.
    pub(in super::super) fn voters(&self) -> &'static [&'static str] {
        &VOTERS[..self.voters]
    }
}

pub(in super::super) fn write_config(run_directory: &std::path::Path, config: RunConfig) -> crate::failures::Result<()> {
    let voters = u64::try_from(config.voters)
        .map_err(|_| crate::failures::Failure::invalid_harness("fast-path live voter count exceeds its bound"))?;
    write_value(
        &run_directory.join(RUN_FILE),
        &crate::codec::record(RUN_SCHEMA, vec![
            crate::codec::u64_value(voters),
            crate::codec::string(config.shell.as_str()),
        ]),
    )
}

pub(in super::super) fn read_config(run_directory: &std::path::Path) -> crate::failures::Result<RunConfig> {
    let value = read_value(&run_directory.join(RUN_FILE))?;
    let fields = canonical::required_record(&value, RUN_SCHEMA, 2)?;
    let voters = usize::try_from(canonical::required_u64(&fields[0], "fast-path live voters")?)
        .map_err(|_| crate::failures::Failure::invalid_harness("fast-path live voter count exceeds its bound"))?;
    if ![THREE_STATIC_VOTERS, FIVE_STATIC_VOTERS].contains(&voters) {
        return Err(crate::failures::Failure::invalid_harness("fast-path live run has no admitted static voter count"));
    }
    Ok(RunConfig {
        voters,
        shell: Shell::parse(&canonical::required_string(&fields[1], "fast-path live shell")?)?,
    })
}

/// When a submission enters the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum When {
    Now,
    /// Once this node leads a new term and its recovery has not resumed the view: the shell must
    /// hold it until the recovery marker commits.
    Recovering,
}

/// One client put the child submits through its service, or straight to the base replica when
/// it runs none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct Put {
    pub(in super::super) session: String,
    pub(in super::super) sequence: u64,
    pub(in super::super) key: String,
}

impl Put {
    pub(in super::super) fn new(session: &str, key: PutKey<'_>) -> Self {
        Self {
            session: session.to_owned(),
            sequence: 1,
            key: key.0.to_owned(),
        }
    }

    /// The request ref this put commits under.
    pub(in super::super) fn request_ref(&self) -> String {
        super::super::support::profile::request_ref(&self.session, self.sequence)
    }
}

/// A child-side switch the scripts flip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum Switch {
    /// Drop every base event and fast-path frame this node receives.
    Isolate,
    /// Drop every base `AppendEntries` that carries entries, so the base log learns nothing new.
    HoldEntries,
    /// As leader, defer base responses while a fast attempt is in flight, so the attempt decides
    /// on its acknowledgements before the original path can commit the command.
    FastFirst,
    /// As candidate or leader, handle base responses one per peer in node order once every peer
    /// has answered, so the commit quorum and evidence do not depend on arrival order.
    Canonical,
    /// While the restarted replica still recovers its voting admission, retry it every few turns.
    Rejoin,
}

impl Switch {
    const ALL: [Self; 5] = [Self::Isolate, Self::HoldEntries, Self::FastFirst, Self::Canonical, Self::Rejoin];

    fn as_str(self) -> &'static str {
        match self {
            Self::Isolate => "isolate",
            Self::HoldEntries => "hold-entries",
            Self::FastFirst => "fast-first",
            Self::Canonical => "canonical",
            Self::Rejoin => "rejoin",
        }
    }
}

/// A fast-path frame a node forges from its own current view, changing exactly one binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum Forgery {
    /// One fencing epoch behind the receiver's.
    StaleFencing,
    /// Another group's binding.
    ForeignGroup,
    /// Nothing changed, but sent by a replica that does not lead the term.
    NotLeader,
}

impl Forgery {
    const ALL: [Self; 3] = [Self::StaleFencing, Self::ForeignGroup, Self::NotLeader];

    pub(in super::super) fn as_str(self) -> &'static str {
        match self {
            Self::StaleFencing => "stale-fencing",
            Self::ForeignGroup => "foreign-group",
            Self::NotLeader => "not-leader",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum Command {
    /// Fire this node's election timeout.
    Campaign,
    /// Model this node's leader messages arriving too late: report that its minimum election
    /// timeout passed without leader contact, now and before each pre-vote it judges in this term.
    Lapse,
    /// Fire this node's heartbeat timeout.
    Heartbeat,
    /// Submit the puts in order, in one turn.
    Submit { puts: Vec<Put>, when: When },
    Set(Switch, bool),
    /// Resend, unchanged, the last fast-path `Accept` this node sent to the peer in an earlier term.
    Replay { to: String },
    Forge { to: String, forgery: Forgery },
    /// Send the next two fast-path `Accept` frames to the peer in swapped order.
    SwapAccepts { to: String },
    Stop,
}

fn put_value(put: &Put) -> preserves::IOValue {
    crate::codec::record("put", vec![
        crate::codec::string(&put.session),
        crate::codec::u64_value(put.sequence),
        crate::codec::string(&put.key),
    ])
}

fn put_of(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<Put> {
    let fields = canonical::required_record(value, "put", 3)?;
    Ok(Put {
        session: canonical::required_string(&fields[0], "put session")?,
        sequence: canonical::required_u64(&fields[1], "put sequence")?,
        key: canonical::required_string(&fields[2], "put key")?,
    })
}

pub(in super::super) fn command_value(command: &Command) -> preserves::IOValue {
    match command {
        Command::Campaign => crate::codec::record("campaign", Vec::new()),
        Command::Lapse => crate::codec::record("lapse", Vec::new()),
        Command::Heartbeat => crate::codec::record("heartbeat", Vec::new()),
        Command::Submit { puts, when } => crate::codec::record("submit", vec![
            crate::codec::sequence(puts.iter().map(put_value).collect()),
            crate::codec::bool_value(crate::codec::BooleanAtom::from(*when == When::Recovering)),
        ]),
        Command::Set(switch, is_on) => crate::codec::record("set", vec![
            crate::codec::string(switch.as_str()),
            crate::codec::bool_value(crate::codec::BooleanAtom::from(*is_on)),
        ]),
        Command::Replay { to } => crate::codec::record("replay", vec![crate::codec::string(to)]),
        Command::Forge { to, forgery } => {
            crate::codec::record("forge", vec![crate::codec::string(to), crate::codec::string(forgery.as_str())])
        }
        Command::SwapAccepts { to } => crate::codec::record("swap-accepts", vec![crate::codec::string(to)]),
        Command::Stop => crate::codec::record("stop", Vec::new()),
    }
}

fn named<T: Copy>(all: &[T], name: &str, label: impl Fn(T) -> &'static str) -> crate::failures::Result<T> {
    all.iter()
        .copied()
        .find(|item| label(*item) == name)
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("fast-path live command names unknown {name}")))
}

/// Every command record label with its arity.
const COMMAND_SHAPES: [(&str, usize); 9] = [
    ("campaign", 0),
    ("lapse", 0),
    ("heartbeat", 0),
    ("stop", 0),
    ("submit", 2),
    ("set", 2),
    ("replay", 1),
    ("swap-accepts", 1),
    ("forge", 2),
];

pub(in super::super) fn command_of(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<Command> {
    let (label, fields) = COMMAND_SHAPES
        .into_iter()
        .find_map(|(label, arity)| {
            let fields = value.collect_simple_record(label, Some(arity))?;
            Some((label, fields.iter().collect::<Vec<preserves::Value<preserves::IOValue>>>()))
        })
        .ok_or_else(|| crate::failures::Failure::invalid_harness("fast-path live command is unsupported"))?;
    let peer = || canonical::required_string(&fields[0], "command peer");
    debug_assert!(!label.is_empty());
    debug_assert!(COMMAND_SHAPES.iter().any(|(name, _)| *name == label));
    match label {
        "campaign" => Ok(Command::Campaign),
        "lapse" => Ok(Command::Lapse),
        "heartbeat" => Ok(Command::Heartbeat),
        "stop" => Ok(Command::Stop),
        "submit" => {
            let puts = fields[0]
                .collect_sequence()
                .ok_or_else(|| crate::failures::Failure::invalid_harness("fast-path live puts are not a sequence"))?;
            let is_recovering = canonical::required_bool(&fields[1], "submit timing")?;
            Ok(Command::Submit {
                puts: puts.iter().map(|put| put_of(&put)).collect::<crate::failures::Result<_>>()?,
                when: if is_recovering { When::Recovering } else { When::Now },
            })
        }
        "set" => {
            let name = canonical::required_string(&fields[0], "switch")?;
            let switch = named(&Switch::ALL, &name, Switch::as_str)?;
            Ok(Command::Set(switch, canonical::required_bool(&fields[1], "switch state")?))
        }
        "replay" => Ok(Command::Replay { to: peer()? }),
        "swap-accepts" => Ok(Command::SwapAccepts { to: peer()? }),
        _ => {
            let name = canonical::required_string(&fields[1], "forgery")?;
            Ok(Command::Forge {
                to: peer()?,
                forgery: named(&Forgery::ALL, &name, Forgery::as_str)?,
            })
        }
    }
}

pub(in super::super) fn command_path(run_directory: &std::path::Path, node_id: &str, number: u64) -> std::path::PathBuf {
    run_directory.join(format!("{node_id}-fastpath-command-{number}.preserves"))
}
