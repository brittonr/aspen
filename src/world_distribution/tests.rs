use std::os::fd::AsRawFd;

use molten_core::content_replication::*;
use molten_core::dag_sync::*;
use molten_core::world_commit::*;
use molten_core::world_distribution::*;
use molten_core::world_head::*;

use super::*;
use crate::content_replication::ContentPort;
use crate::content_replication::TransportPort;
use crate::dag_sync::DagAuthorityPort;
use crate::dag_sync::DagObservationPort;
use crate::dag_sync::DagProgressPort;
use crate::dag_sync::DagReceiptPort;
use crate::dag_sync::DagResourcePort;
use crate::world_commit::WorldCommitPublicationPort;
use crate::world_commit::WorldImmutableObjectPort;

const CURRENT_GENERATION: u64 = 1;
const NEXT_GENERATION: u64 = CURRENT_GENERATION + 1;
const ROOT_BYTES: u64 = 64;
const DESIRED_REPLICAS: usize = 2;
const MINIMUM_REPLICAS: usize = 1;
const MINIMUM_DOMAINS: usize = 2;
const MAX_ATTEMPTS: u32 = 3;
const TRANSFER_LIMIT: usize = 64;
const QUEUE_LIMIT: usize = 128;
const TIMER_LIMIT: usize = 16;

mod cases;
mod fixture;
mod support;
