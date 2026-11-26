#![allow(
    tigerstyle::excessive_file_length,
    reason = "the compatibility authority module keeps generated Preserves parsing parts stable during nominal admission"
)]

pub mod nominal;
#[cfg(test)]
mod parity;

/// Converts a capability-authority kernel denial into the shell failure it always was: every
/// kernel variant is an invalid-harness denial whose `Display` is the shell's pre-extraction
/// message.
pub(crate) fn authority_kernel_failure(
    error: molten_capability_authority_core::error::AuthorityError,
) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(error.to_string())
}

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/p005/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/p006/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/p004/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/p002/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/p003/body.rs"));
