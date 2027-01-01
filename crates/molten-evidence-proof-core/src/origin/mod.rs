//! Artifact provenance: records, build records, build verification, and trust admission per
//! operation and profile.
//!
//! A content hash names an artifact; it is not trust. Admission requires a provenance record whose
//! trust state meets the operation's threshold, and sensitive operations additionally require a
//! passing build verification bound to that record. Provenance receipts are evidence only: they
//! never stand in for authority, policy, resource, transport, retention or execution gates.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod admission;
mod codec;
mod linkage;
mod model;
mod rules;

mod constants {
    mod states {
        pub const TRUST_STATE_REVIEWED: &str = "reviewed";
        pub const TRUST_STATE_REPRODUCIBLE_VERIFIED: &str = "reproducible-verified";
        pub const TRUST_STATE_POLICY_TRUSTED: &str = "policy-trusted";
        pub const TRUST_STATE_SANDBOX_ONLY: &str = "sandbox-only";
        pub const TRUST_STATE_UNKNOWN: &str = "unknown";
        pub const TRUST_STATE_SOURCE_KNOWN: &str = "source-known";
        pub const TRUST_STATE_BUILDER_ATTESTED: &str = "builder-attested";
        pub const TRUST_STATE_DENIED: &str = "denied";
    }

    mod targets {
        pub const PROFILE_NODE_CONTROL: &str = "node-control";
        pub const PROFILE_LOCAL_TEST: &str = "local-test";
        pub const OPERATION_INSTALL_POLICY_ARTIFACT: &str = "install-policy-artifact";
        pub const OPERATION_INSTALL_MIGRATION_RECIPE: &str = "install-migration-recipe";
        pub const OPERATION_INSTALL_PRODUCTION_EXECUTABLE: &str = "install-production-executable";
        pub const OPERATION_REMOTE_SYNC_EXECUTE: &str = "remote-sync-execute";
        /// The most refs of one kind a provenance artifact or evaluation carries.
        pub const MAX_PROVENANCE_REFS: usize = 64;
    }

    pub use self::states::*;
    pub use self::targets::*;
}

pub use admission::*;
pub use codec::decode::*;
pub use codec::encode::*;
pub use constants::*;
pub use linkage::*;
pub use model::*;
const MAX_BUILD_PARAMS: usize = 64;
const MAX_BUILD_PARAM_BYTES: usize = 256;

const _: () = assert!(MAX_PROVENANCE_REFS > 0);
const _: () = assert!(MAX_BUILD_PARAMS > 0);
const _: () = assert!(MAX_BUILD_PARAM_BYTES > 0);

#[cfg(test)]
mod tests;
