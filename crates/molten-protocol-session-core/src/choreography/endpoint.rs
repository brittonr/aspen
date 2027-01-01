//! Endpoint-local protocol states, lowered from a projected [`Local`] choreography.
//!
//! A local state is a linear prefix of send and receive actions followed by a terminal: the end,
//! an internal choice, or an offer. Branch bodies are linear; a nested choice or offer is refused.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Local = super::Local;
type LocalBranch = super::LocalBranch;
type ProtocolRegistries = crate::manifest::ProtocolRegistries;
type Result<T, E = crate::denial::ProtocolError> = crate::denial::Result<T, E>;

const MAX_PROTOCOL_ITEMS: usize = crate::rules::MAX_PROTOCOL_ITEMS;
const MAX_PROTOCOL_STEPS: usize = crate::rules::MAX_PROTOCOL_STEPS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolLocalAction {
    /// `send` or `recv`.
    pub direction: String,
    pub peer: String,
    pub label: String,
    pub payload_tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolLocalBranch {
    pub label: String,
    pub actions: Vec<ProtocolLocalAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ProtocolLocalTerminal {
    End,
    InternalChoice(Vec<ProtocolLocalBranch>),
    Offer {
        from_role: String,
        branches: Vec<ProtocolLocalBranch>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolLocalState {
    pub actions: Vec<ProtocolLocalAction>,
    pub terminal: ProtocolLocalTerminal,
}

/// Where a linear action prefix stops.
#[octet::sealed_enum]
enum Tail<'a> {
    End,
    InternalChoice(&'a [LocalBranch]),
    Offer(super::RoleId, &'a [LocalBranch]),
}

/// The diagnostics one action-prefix walk reports.
struct PrefixLabels {
    actions: &'static str,
    overflow: &'static str,
}

const STATE_PREFIX: PrefixLabels = PrefixLabels {
    actions: "projected local actions",
    overflow: "projected local state exceeds protocol step bound",
};

const BRANCH_PREFIX: PrefixLabels = PrefixLabels {
    actions: "projected branch actions",
    overflow: "projected branch actions exceed protocol step bound",
};

/// The endpoint-local state of a projected choreography, with registry ids resolved to names.
pub fn local_state(local: &Local, registries: &ProtocolRegistries) -> Result<ProtocolLocalState> {
    let (actions, tail) = action_prefix(local, registries, &STATE_PREFIX)?;
    let terminal = match tail {
        Tail::End => ProtocolLocalTerminal::End,
        Tail::InternalChoice(branches) => ProtocolLocalTerminal::InternalChoice(local_branches(branches, registries)?),
        Tail::Offer(from, branches) => ProtocolLocalTerminal::Offer {
            from_role: crate::manifest::registry_name(&registries.roles, from, "offer from role")?,
            branches: local_branches(branches, registries)?,
        },
    };
    Ok(ProtocolLocalState { actions, terminal })
}

fn local_branches(branches: &[LocalBranch], registries: &ProtocolRegistries) -> Result<Vec<ProtocolLocalBranch>> {
    crate::rules::ensure_count_at_most(branches.len(), MAX_PROTOCOL_ITEMS, "projected local branches")?;
    let mut local_branches = Vec::with_capacity(branches.len());
    for branch in branches {
        local_branches.push(ProtocolLocalBranch {
            label: crate::manifest::registry_name(&registries.labels, branch.label, "local branch label")?,
            actions: linear_actions(&branch.body, registries)?,
        });
    }
    Ok(local_branches)
}

fn linear_actions(local: &Local, registries: &ProtocolRegistries) -> Result<Vec<ProtocolLocalAction>> {
    let (actions, tail) = action_prefix(local, registries, &BRANCH_PREFIX)?;
    match tail {
        Tail::End => Ok(actions),
        Tail::InternalChoice(_) => {
            Err(crate::denial::ProtocolError::artifact("nested internal choice projection is unsupported"))
        }
        Tail::Offer(..) => Err(crate::denial::ProtocolError::artifact("nested offer projection is unsupported")),
    }
}

#[octet::sealed_enum]
enum PrefixStep<'a> {
    Action(ProtocolLocalAction, &'a Local),
    Stop(Tail<'a>),
}

fn next_prefix_step<'a>(current: &'a Local, registries: &ProtocolRegistries) -> Result<PrefixStep<'a>> {
    let (direction, peer, label, payload_tag, next) = match current {
        Local::End => return Ok(PrefixStep::Stop(Tail::End)),
        Local::InternalChoice { branches } => return Ok(PrefixStep::Stop(Tail::InternalChoice(branches))),
        Local::Offer { from, branches } => return Ok(PrefixStep::Stop(Tail::Offer(*from, branches))),
        Local::Send {
            peer,
            label,
            payload_tag,
            next,
        } => ("send", *peer, *label, *payload_tag, next),
        Local::Recv {
            peer,
            label,
            payload_tag,
            next,
        } => ("recv", *peer, *label, *payload_tag, next),
    };
    Ok(PrefixStep::Action(
        ProtocolLocalAction {
            direction: direction.to_string(),
            peer: crate::manifest::registry_name(&registries.roles, peer, "local action peer")?,
            label: crate::manifest::registry_name(&registries.labels, label, "local action label")?,
            payload_tag: crate::manifest::registry_name(&registries.payloads, payload_tag, "local action payload")?,
        },
        next,
    ))
}

/// The send and receive actions leading `local`, and the terminal they stop at.
fn action_prefix<'a>(
    local: &'a Local,
    registries: &ProtocolRegistries,
    labels: &PrefixLabels,
) -> Result<(Vec<ProtocolLocalAction>, Tail<'a>)> {
    let mut actions = Vec::with_capacity(MAX_PROTOCOL_STEPS.min(16));
    let mut current = local;
    for _step in 0..=MAX_PROTOCOL_STEPS {
        crate::rules::ensure_count_at_most(actions.len(), MAX_PROTOCOL_STEPS, labels.actions)?;
        match next_prefix_step(current, registries)? {
            PrefixStep::Stop(tail) => return Ok((actions, tail)),
            PrefixStep::Action(action, next) => {
                actions.push(action);
                current = next;
            }
        }
    }
    Err(crate::denial::ProtocolError::artifact(labels.overflow))
}
