//! Kernel tests driven without Trellis, the `preserves` crate, or I/O: fixture projectors stand in
//! for the verified projection, so these tests pin the lowering, admission, session, gate, and
//! sans-I/O rules around it.

mod conversation;
mod projection;
mod release;
mod rules;
mod sansio;
mod support;
