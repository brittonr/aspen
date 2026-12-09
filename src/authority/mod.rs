#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::excessive_file_length,
        reason = "the compatibility authority module keeps generated Preserves parsing parts stable during nominal admission"
    )
)]

pub mod nominal;
#[cfg(test)]
mod parity;

/// Converts a capability-authority kernel denial into the shell failure it always was: every
/// kernel variant is classified as an invalid-harness denial whose `Display` is the shell's
/// pre-extraction message.
pub(crate) fn authority_kernel_failure(
    error: molten_capability_authority_core::denial::AuthorityError,
) -> crate::error::Failure {
    crate::error::Failure::from_kernel(error)
}

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/p003/body.rs"));
