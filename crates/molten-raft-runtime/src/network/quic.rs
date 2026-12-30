//! Thin internal QUIC transport adapter supporting both `iroh-relay` (default) and
//! `no-reqwest` (direct `noq` + `iroh-base` Ed25519 RFC 7250 raw public keys with zero HTTP/relay
//! dependencies).

#[cfg(feature = "iroh-relay")]
mod iroh_backend;
#[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
mod noq_backend;

#[cfg(feature = "iroh-relay")]
pub(super) use iroh_backend::*;
#[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
pub(super) use noq_backend::*;
