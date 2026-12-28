//! Kernel tests driven directly through the transition function, without Tokio, sockets, or
//! storage: pre-vote and elections, the leader no-op, replication, read index, snapshots, bounds,
//! liveness, and rejoin, in three- and five-voter groups.

mod barrier;
mod bounds;
mod diskloss;
mod dynamic;
mod liveness;
mod properties;
mod reconfig_multiraft;
mod rejoin;
mod roles;
mod steps;
pub(crate) mod support;

use support::*;

use crate::model::*;
