//! Actor operations on the existing native supervisor and Host intent store.
//!
//! Dormancy is a completed checkpoint followed by drain, never terminal shutdown.
//! Rewake records actual process loss, then recovers the checkpoint with a fresh
//! incarnation. Every operation is bound to exact current Host authority; previews
//! only describe the request for an independent signer and grant no authority.

mod actions;
mod dispatch;
mod dormant;
mod records;

use crate::node_service_hosting::AuthorityPort;
use crate::node_service_hosting::RuntimePort;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputRef<'a> {
    pub member: &'a str,
    pub input_ref: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryMembers<'a> {
    pub delivery_member: &'a str,
    pub actor_member: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IngressRef<'a> {
    pub member: &'a str,
    pub ingress_request_ref: &'a str,
}

/// Exact actor operation projected for an independent current-operation signer.
#[derive(Clone, Copy)]
#[octet::sealed_enum]
pub enum Input<'a> {
    Observe(&'a str),
    Checkpoint(&'a str),
    Sleep(&'a str),
    Drain(&'a str),
    Rewake(&'a str),
    State(&'a str),
    CheckpointValue(&'a str),
}

impl<'a> Input<'a> {
    pub(super) fn parts(self) -> (&'static str, &'a str) {
        match self {
            Self::Observe(member) => ("actor-observe", member),
            Self::Checkpoint(member) => ("actor-checkpoint", member),
            Self::Sleep(member) => ("actor-sleep", member),
            Self::Drain(member) => ("actor-drain", member),
            Self::Rewake(member) => ("actor-rewake", member),
            Self::State(member) => ("actor-state", member),
            Self::CheckpointValue(member) => ("actor-checkpoint-value", member),
        }
    }
}
