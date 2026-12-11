//! Offline ChaosControl contract interoperability and external evidence admission:
//! bounded instrumentation data (`admission`) and signed guest-execution bundles under
//! disposable experimental trust (`guestbundle`). Neither grants authority or release claims.

/// Exact immutable source cohort admitted by this optional consumer.
pub const PRODUCER_REVISION: &str = "ec8aa799bad4735bf1028a092ca39feb08fb4bb7";

pub mod admission;
pub mod cohort;
pub mod guestbundle;
pub mod profiles;
pub mod safety;
pub mod shared;
pub mod wire;

#[cfg(test)]
mod faulttests;
#[cfg(test)]
mod profilestests;
#[cfg(test)]
mod safetytests;
#[cfg(test)]
mod sharedtests;
#[cfg(test)]
mod testfixtures;
