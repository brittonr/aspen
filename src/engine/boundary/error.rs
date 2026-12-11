//! Runtime boundary errors live in the `no_std` dataspace kernel; this module keeps their public
//! `engine` paths.

pub use molten_dataspace_core::fault::RuntimeBoundaryError;
pub use molten_dataspace_core::fault::RuntimeErrorCategory;
