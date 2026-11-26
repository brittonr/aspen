//! Unit tests of the job DAG shell: graph values and ordering, local runs, blob-ref jobs, sync,
//! admission and execution loopbacks, recorded worker deliveries, and remote-execution closures.

use self::support::*;
use super::*;

mod chunks;
mod closures;
mod graphs;
mod ordering;
mod peers;
mod support;
