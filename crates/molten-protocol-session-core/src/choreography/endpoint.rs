//! Endpoint-local protocol states, lowered from a projected [`Local`] choreography.
//!
//! A local state is a linear prefix of send and receive actions followed by a terminal: the end,
//! an internal choice, or an offer. Branch bodies are linear; a nested choice or offer is refused.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Local = super::Local;
type LocalBranch = super::LocalBranch;
type SymbolRegistries = crate::manifest::SymbolRegistries;
type Result<T, E = crate::denial::KernelError> = crate::denial::Result<T, E>;

const MAX_PROTOCOL_ITEMS: usize = crate::rules::MAX_PROTOCOL_ITEMS;
const MAX_PROTOCOL_STEPS: usize = crate::rules::MAX_PROTOCOL_STEPS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAction {
    /// `send` or `recv`.
    pub direction: String,
    pub peer: String,
    pub label: String,
    pub payload_tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalArm {
    pub label: String,
    pub actions: Vec<LocalAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LocalTerminal {
    End,
    InternalChoice(Vec<LocalArm>),
    Offer { from_role: String, branches: Vec<LocalArm> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalState {
    pub actions: Vec<LocalAction>,
    pub terminal: LocalTerminal,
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
pub fn local_state(local: &Local, registries: &SymbolRegistries) -> Result<LocalState> {
    let (actions, tail) = action_prefix(local, registries, &STATE_PREFIX)?;
    let terminal = match tail {
        Tail::End => LocalTerminal::End,
        Tail::InternalChoice(branches) => LocalTerminal::InternalChoice(local_branches(branches, registries)?),
        Tail::Offer(from, branches) => LocalTerminal::Offer {
            from_role: crate::manifest::registry_name(&registries.roles, from, "offer from role")?,
            branches: local_branches(branches, registries)?,
        },
    };
    Ok(LocalState { actions, terminal })
}

fn local_branches(branches: &[LocalBranch], registries: &SymbolRegistries) -> Result<Vec<LocalArm>> {
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: branches.len(),
            maximum: MAX_PROTOCOL_ITEMS,
        },
        "projected local branches",
    )?;
    let mut local_branches = Vec::with_capacity(branches.len());
    for branch in branches {
        local_branches.push(LocalArm {
            label: crate::manifest::registry_name(&registries.labels, branch.label, "local branch label")?,
            actions: linear_actions(&branch.body, registries)?,
        });
    }
    Ok(local_branches)
}

fn linear_actions(local: &Local, registries: &SymbolRegistries) -> Result<Vec<LocalAction>> {
    let (actions, tail) = action_prefix(local, registries, &BRANCH_PREFIX)?;
    match tail {
        Tail::End => Ok(actions),
        Tail::InternalChoice(_) => {
            Err(crate::denial::KernelError::artifact("nested internal choice projection is unsupported"))
        }
        Tail::Offer(..) => Err(crate::denial::KernelError::artifact("nested offer projection is unsupported")),
    }
}

#[octet::sealed_enum]
enum PrefixStep<'a> {
    Action(LocalAction, &'a Local),
    Stop(Tail<'a>),
}

fn next_prefix_step<'a>(current: &'a Local, registries: &SymbolRegistries) -> Result<PrefixStep<'a>> {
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
    debug_assert!(matches!(direction, "send" | "recv"));
    debug_assert!(!matches!(current, Local::End | Local::InternalChoice { .. } | Local::Offer { .. }));
    Ok(PrefixStep::Action(
        LocalAction {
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
    registries: &SymbolRegistries,
    labels: &PrefixLabels,
) -> Result<(Vec<LocalAction>, Tail<'a>)> {
    let mut actions: Vec<LocalAction> = Vec::with_capacity(MAX_PROTOCOL_STEPS.min(16));
    let mut current = local;
    for _step in 0..=MAX_PROTOCOL_STEPS {
        crate::rules::ensure_count_at_most(
            crate::rules::CountBound {
                actual: actions.len(),
                maximum: MAX_PROTOCOL_STEPS,
            },
            labels.actions,
        )?;
        match next_prefix_step(current, registries)? {
            PrefixStep::Stop(tail) => {
                debug_assert!(actions.len() <= MAX_PROTOCOL_STEPS);
                debug_assert!(actions.iter().all(|action| matches!(action.direction.as_str(), "send" | "recv")));
                return Ok((actions, tail));
            }
            PrefixStep::Action(action, next) => {
                actions.push(action);
                current = next;
            }
        }
    }
    Err(crate::denial::KernelError::artifact(labels.overflow))
}
