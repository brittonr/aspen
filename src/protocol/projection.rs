//! Binds the protocol kernel's choreography projection port to Trellis.
//!
//! Trellis's Verus-verified `choreography_projection` stays the authority for projectability and
//! endpoint projection; this adapter only copies the kernel's registry-numbered tree into Trellis's
//! identical `GlobalChoreo` shape and copies each projected `LocalChoreo` tree back. Both copies
//! use an explicit work stack, so tree depth never bounds the thread stack.

type Global = molten_protocol_session_core::choreography::Global;
type Local = molten_protocol_session_core::choreography::Local;
type TrellisGlobal = trellis::choreography_global::GlobalChoreo;
type TrellisLocal = trellis::choreography_local::LocalChoreo;
type KernelResult<T, E = molten_protocol_session_core::denial::KernelError> =
    molten_protocol_session_core::denial::Result<T, E>;

/// The Trellis binding of [`molten_protocol_session_core::choreography::Projector`].
pub(super) struct Trellis;

impl molten_protocol_session_core::choreography::Projector for Trellis {
    fn project_endpoints(
        &self,
        global: &Global,
        roles: &[molten_protocol_session_core::choreography::RoleId],
    ) -> KernelResult<Option<Vec<Local>>> {
        let global = trellis_global(global)?;
        if !trellis::choreography_projection::projectable(&global) {
            return Ok(None);
        }
        let mut endpoints = Vec::with_capacity(roles.len());
        for role in roles {
            endpoints.push(kernel_local(&trellis::choreography_projection::project_endpoint(*role, &global))?);
        }
        Ok(Some(endpoints))
    }
}

/// Copied trees in completion order plus the pending work.
struct Assembly<W, T> {
    pending: Vec<W>,
    done: Vec<T>,
}

impl<W, T> Assembly<W, T> {
    fn new(root: W) -> Self {
        Self {
            pending: vec![root],
            done: Vec::new(),
        }
    }

    fn next(&mut self) -> Option<W> {
        self.pending.pop()
    }

    /// Queues `node` after `children`: the children copy first, in order, then `node` assembles
    /// them.
    fn open(&mut self, node: W, children: impl DoubleEndedIterator<Item = W>) {
        self.pending.push(node);
        self.pending.extend(children.rev());
    }

    fn finish(&mut self, tree: T) {
        self.done.push(tree);
    }

    fn take_last(&mut self) -> KernelResult<T> {
        self.done.pop().ok_or_else(conversion_fault)
    }

    fn take_children(&mut self, count: usize) -> KernelResult<Vec<T>> {
        let start = self.done.len().checked_sub(count).ok_or_else(conversion_fault)?;
        Ok(self.done.split_off(start))
    }

    fn into_root(mut self) -> KernelResult<T> {
        match (self.done.pop(), self.done.is_empty()) {
            (Some(root), true) => Ok(root),
            (Some(_) | None, _) => Err(conversion_fault()),
        }
    }
}

/// The registry ids of one global communication step.
struct GlobalComm {
    from: u32,
    to: u32,
    label: u32,
    payload_tag: u32,
}

/// The registry ids of one local send (`is_send`) or receive.
struct LocalAction {
    is_send: bool,
    peer: u32,
    label: u32,
    payload_tag: u32,
}

/// Global copy work: a node to copy, or a node whose children are the last copied trees.
#[octet::sealed_enum]
enum GlobalWork<'a> {
    Enter(&'a Global),
    Comm(GlobalComm),
    Choice { decider: u32, labels: Vec<u32> },
}

/// Local copy work: a node to copy, or a node whose children are the last copied trees.
#[octet::sealed_enum]
enum LocalWork<'a> {
    Enter(&'a TrellisLocal),
    Action(LocalAction),
    Choice { from: Option<u32>, labels: Vec<u32> },
}

/// Work items one copy may process: two per node of the largest admitted protocol (1024 branches of
/// 256 steps), with headroom.
const MAX_COPY_STEPS: usize = 1 << 20;

fn copy_bound_fault() -> molten_protocol_session_core::denial::KernelError {
    molten_protocol_session_core::denial::KernelError::artifact("choreography conversion exceeds its step bound")
}

fn trellis_global(root: &Global) -> KernelResult<TrellisGlobal> {
    let mut assembly = Assembly::new(GlobalWork::Enter(root));
    for _step in 0..MAX_COPY_STEPS {
        let Some(work) = assembly.next() else {
            return assembly.into_root();
        };
        match work {
            GlobalWork::Enter(node) => enter_global(&mut assembly, node),
            GlobalWork::Comm(comm) => finish_global_comm(&mut assembly, comm)?,
            GlobalWork::Choice { decider, labels } => finish_global_choice(&mut assembly, decider, labels)?,
        }
    }
    Err(copy_bound_fault())
}

fn finish_global_choice(
    assembly: &mut Assembly<GlobalWork<'_>, TrellisGlobal>,
    decider: u32,
    labels: Vec<u32>,
) -> KernelResult<()> {
    let bodies = assembly.take_children(labels.len())?;
    let branches = labels
        .into_iter()
        .zip(bodies)
        .map(|(label, body)| trellis::choreography_global::GlobalBranch { label, body })
        .collect();
    assembly.finish(TrellisGlobal::Choice { decider, branches });
    Ok(())
}

fn enter_global<'a>(assembly: &mut Assembly<GlobalWork<'a>, TrellisGlobal>, node: &'a Global) {
    match node {
        Global::End => assembly.finish(TrellisGlobal::End),
        Global::Comm {
            from,
            to,
            label,
            payload_tag,
            next,
        } => {
            let comm = GlobalComm {
                from: *from,
                to: *to,
                label: *label,
                payload_tag: *payload_tag,
            };
            assembly.open(GlobalWork::Comm(comm), core::iter::once(GlobalWork::Enter(next)));
        }
        Global::Choice { decider, branches } => {
            let labels = branches.iter().map(|branch| branch.label).collect();
            let bodies = branches.iter().map(|branch| GlobalWork::Enter(&branch.body));
            assembly.open(
                GlobalWork::Choice {
                    decider: *decider,
                    labels,
                },
                bodies,
            );
        }
    }
}

fn kernel_local(root: &TrellisLocal) -> KernelResult<Local> {
    let mut assembly = Assembly::new(LocalWork::Enter(root));
    for _step in 0..MAX_COPY_STEPS {
        let Some(work) = assembly.next() else {
            return assembly.into_root();
        };
        match work {
            LocalWork::Enter(node) => enter_local(&mut assembly, node),
            LocalWork::Action(action) => finish_local_action(&mut assembly, action)?,
            LocalWork::Choice { from, labels } => finish_local_choice(&mut assembly, from, labels)?,
        }
    }
    Err(copy_bound_fault())
}

fn finish_local_choice(
    assembly: &mut Assembly<LocalWork<'_>, Local>,
    from: Option<u32>,
    labels: Vec<u32>,
) -> KernelResult<()> {
    let bodies = assembly.take_children(labels.len())?;
    let branches = labels
        .into_iter()
        .zip(bodies)
        .map(|(label, body)| molten_protocol_session_core::choreography::LocalBranch { label, body })
        .collect();
    assembly.finish(match from {
        Some(from) => Local::Offer { from, branches },
        None => Local::InternalChoice { branches },
    });
    Ok(())
}

fn enter_local<'a>(assembly: &mut Assembly<LocalWork<'a>, Local>, node: &'a TrellisLocal) {
    let (is_send, peer, label, payload_tag, next) = match node {
        TrellisLocal::End => return assembly.finish(Local::End),
        TrellisLocal::InternalChoice { branches } => return enter_local_choice(assembly, None, branches),
        TrellisLocal::Offer { from, branches } => return enter_local_choice(assembly, Some(*from), branches),
        TrellisLocal::Send {
            peer,
            label,
            payload_tag,
            next,
        } => (true, *peer, *label, *payload_tag, next),
        TrellisLocal::Recv {
            peer,
            label,
            payload_tag,
            next,
        } => (false, *peer, *label, *payload_tag, next),
    };
    let action = LocalAction {
        is_send,
        peer,
        label,
        payload_tag,
    };
    debug_assert_eq!(action.is_send, matches!(node, TrellisLocal::Send { .. }));
    debug_assert!(matches!(node, TrellisLocal::Send { .. } | TrellisLocal::Recv { .. }));
    assembly.open(LocalWork::Action(action), core::iter::once(LocalWork::Enter(next)));
}

fn enter_local_choice<'a>(
    assembly: &mut Assembly<LocalWork<'a>, Local>,
    from: Option<u32>,
    branches: &'a [trellis::choreography_local::LocalBranch],
) {
    let labels = branches.iter().map(|branch| branch.label).collect();
    let bodies = branches.iter().map(|branch| LocalWork::Enter(&branch.body));
    assembly.open(LocalWork::Choice { from, labels }, bodies);
}

fn local_action(action: LocalAction, next: Box<Local>) -> Local {
    if action.is_send {
        return Local::Send {
            peer: action.peer,
            label: action.label,
            payload_tag: action.payload_tag,
            next,
        };
    }
    Local::Recv {
        peer: action.peer,
        label: action.label,
        payload_tag: action.payload_tag,
        next,
    }
}

fn finish_global_comm(assembly: &mut Assembly<GlobalWork<'_>, TrellisGlobal>, comm: GlobalComm) -> KernelResult<()> {
    let next = Box::new(assembly.take_last()?);
    assembly.finish(TrellisGlobal::Comm {
        from: comm.from,
        to: comm.to,
        label: comm.label,
        payload_tag: comm.payload_tag,
        next,
    });
    Ok(())
}

fn finish_local_action(assembly: &mut Assembly<LocalWork<'_>, Local>, action: LocalAction) -> KernelResult<()> {
    let next = Box::new(assembly.take_last()?);
    assembly.finish(local_action(action, next));
    Ok(())
}

fn conversion_fault() -> molten_protocol_session_core::denial::KernelError {
    molten_protocol_session_core::denial::KernelError::artifact("choreography conversion lost a node")
}
