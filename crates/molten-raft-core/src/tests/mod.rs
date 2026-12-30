//! Kernel tests driven directly through the transition function, without Tokio, sockets, or
//! storage: pre-vote and elections, the leader no-op, replication, read index, snapshots, bounds,
//! liveness, and rejoin, in three- and five-voter groups.

mod barrier;
mod bounds;
mod diskloss;
mod elastic;
mod grouprouting;
mod liveness;
mod properties;
mod rejoin;
mod roles;
mod steps;
pub(crate) mod support;

use support::*;

use crate::model::*;
