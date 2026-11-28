//! Unit tests of the job DAG shell: graph values and ordering, local runs, blob-ref jobs, sync,
//! admission and execution loopbacks, recorded worker deliveries, remote-execution closures, and
//! parity pins of the shell-only rows against the pre-extraction root.

use self::support::*;
use super::*;

mod chunks;
mod closures;
mod graphs;
mod ordering;
mod parity;
mod peers;
mod support;
mod tokens;
