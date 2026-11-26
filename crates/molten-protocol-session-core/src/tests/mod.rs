//! Kernel tests driven without Trellis, Preserves values, or I/O: fixture projectors stand in for
//! the verified projection, so these tests pin the lowering and admission rules around it.

mod guard;
mod projection;
mod rules;
mod sansio;
mod support;
