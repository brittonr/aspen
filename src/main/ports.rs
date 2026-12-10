#[rustfmt::skip]
#[path = "../cli/ops/reliability/mod.rs"]
mod reliability_port;
pub(crate) mod cli_reliability {
    pub(crate) use super::reliability_port::*;
}
#[rustfmt::skip]
#[path = "../cli/workflow/federation.rs"]
mod federation_port;
pub(crate) mod cli_federation {
    pub(crate) use super::federation_port::*;
}
#[cfg(feature = "spacewasm-pilot")]
#[rustfmt::skip]
#[path = "../cli/runtime/pilots/mod.rs"]
mod runtime_pilot_port;
#[cfg(feature = "spacewasm-pilot")]
pub(crate) mod cli_pilots {
    pub(crate) use super::runtime_pilot_port::*;
}
