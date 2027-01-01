//! The choreography projection port.
//!
//! A protocol global lowers onto [`Global`], a finite choreography whose roles, labels, and payload
//! tags are registry ids. Projecting it onto one role yields that endpoint's [`Local`] behavior.
//! The kernel never decides projectability itself: the shell binds [`Projector`] to Trellis's
//! Verus-verified projection, and tests bind fixed tables. The trees mirror Trellis's
//! `GlobalChoreo` and `LocalChoreo` shapes one to one, so the binding is a structural copy.
//!
//! [`projection`] lowers a protocol onto [`Global`] and projects it through the port;
//! [`endpoint`] holds the endpoint-local states each projection lowers to.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod endpoint;
pub mod projection;

pub type RoleId = u32;
pub type LabelId = u32;
pub type PayloadTag = u32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalBranch {
    pub label: LabelId,
    pub body: Global,
}

/// A finite global choreography.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Global {
    End,
    Comm {
        from: RoleId,
        to: RoleId,
        label: LabelId,
        payload_tag: PayloadTag,
        next: Box<Global>,
    },
    Choice {
        decider: RoleId,
        branches: Vec<GlobalBranch>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalBranch {
    pub label: LabelId,
    pub body: Local,
}

/// The behavior of one endpoint after projection.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Local {
    End,
    Send {
        peer: RoleId,
        label: LabelId,
        payload_tag: PayloadTag,
        next: Box<Local>,
    },
    Recv {
        peer: RoleId,
        label: LabelId,
        payload_tag: PayloadTag,
        next: Box<Local>,
    },
    InternalChoice {
        branches: Vec<LocalBranch>,
    },
    Offer {
        from: RoleId,
        branches: Vec<LocalBranch>,
    },
}

/// Projects a global choreography onto endpoints.
pub trait Projector {
    /// The projection of `global` onto each of `roles`, in the order given, or `Ok(None)` when the
    /// projectability check rejects `global`. An `Err` reports a binding fault, never a rejection.
    fn project_endpoints(&self, global: &Global, roles: &[RoleId]) -> crate::denial::Result<Option<Vec<Local>>>;
}
