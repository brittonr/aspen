//! Scripted schedules of client and storage faults under a stable leader.

use super::*;

/// A request and an acknowledgement are each delivered twice.
pub(in super::super) fn duplicate_convergence() -> Vec<super::super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        choose("duplicate:request:op-0:client>node-1"),
        settle_holding(&["deliver:ack"]),
        choose("duplicate:ack:op-0"),
        settle(),
        choose("heartbeat:node-0"),
        settle(),
    ]);
    script
}

/// `node-2`'s storage fails its staged write; with an in-flight bound of one and `op-0`
/// uncommitted, `op-1` is withheld.
pub(in super::super) fn resource_exhaustion() -> Vec<super::super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        choose("submit:op-1"),
        settle_holding(&["persist:node-2", "raft-append-reply"]),
        choose("exhaust:node-2"),
        settle(),
        choose("heartbeat:node-0"),
        settle(),
    ]);
    script
}

/// The client cancels `op-0` after only the leader received it.
pub(in super::super) fn cancellation() -> Vec<super::super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        choose("deliver:request:op-0:client>node-0"),
        choose("cancel:op-0"),
        settle(),
        choose("heartbeat:node-0"),
        settle(),
    ]);
    script
}
