//! Typed capability grants: the subject, hostcall descriptor, resource scope, effects, policy and
//! proofs, deterministic attenuation, and explicit revocation one extension hostcall needs.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod decode;
pub mod encode;
pub mod shape;
