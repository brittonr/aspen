//! The host ABI id, record bounds and arities, decision words, and lifecycle diagnostics.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub const PLUGIN_HOST_ABI_VERSION: &str = "molten.plugin.host-abi.v1";

pub(crate) const MAX_PLUGIN_CALLBACKS: usize = 16;
pub(crate) const MAX_PLUGIN_REFS: usize = 4096;
pub(crate) const MAX_PLUGIN_DIAGNOSTICS: usize = 256;
pub(crate) const MAX_PLUGIN_CHECKS: usize = 64;
pub(crate) const MAX_PLUGIN_HOSTCALL_DESCRIPTORS: usize = 128;
pub(crate) const PLUGIN_MANIFEST_BASE_ARITY: usize = 12;
/// The manifest arity with the contract-refs field.
pub(crate) const PLUGIN_MANIFEST_CONTRACTS_ARITY: usize = 13;
pub(crate) const PLUGIN_HOSTCALL_RECEIPT_ARITY: u64 = 14;
pub(crate) const PLUGIN_CAPABILITY_GRANT_ARITY: u64 = 13;
pub(crate) const PLUGIN_CONTRACT_ARITY: u64 = 11;
pub(crate) const PLUGIN_HOSTCALL_DESCRIPTOR_ARITY: u64 = 9;
pub(crate) const PLUGIN_NEGOTIATION_RECEIPT_ARITY: u64 = 9;
pub(crate) const PLUGIN_COMPATIBILITY_RECEIPT_ARITY: u64 = 11;
pub(crate) const PLUGIN_SEMVER_PARTS: usize = 3;
pub const PLUGIN_INITIAL_TURN: u64 = 0;

pub(crate) const PLUGIN_LIFECYCLE_INSTALL_MISSING: &str = "plugin lifecycle install receipt missing";
pub(crate) const PLUGIN_LIFECYCLE_INSTALL_FAILED: &str = "plugin lifecycle install receipt did not pass";
pub(crate) const PLUGIN_LIFECYCLE_PERMISSION_MISSING: &str = "plugin lifecycle permission receipt missing";
pub(crate) const PLUGIN_LIFECYCLE_PERMISSION_FAILED: &str = "plugin lifecycle permission receipt did not pass";
pub(crate) const PLUGIN_LIFECYCLE_PERMISSION_BINDING_MISMATCH: &str = "plugin lifecycle permission binding mismatch";
pub(crate) const PLUGIN_LIFECYCLE_ACTIVATION_MISSING: &str = "plugin lifecycle activation receipt missing";
pub(crate) const PLUGIN_LIFECYCLE_ACTIVATION_FAILED: &str = "plugin lifecycle activation receipt did not pass";
pub(crate) const PLUGIN_LIFECYCLE_ACTIVATION_BINDING_MISMATCH: &str = "plugin lifecycle activation binding mismatch";
pub(crate) const PLUGIN_LIFECYCLE_HOSTCALL_FAILED: &str = "plugin lifecycle hostcall receipt did not pass";
pub(crate) const PLUGIN_LIFECYCLE_HOSTCALL_BINDING_MISMATCH: &str = "plugin lifecycle hostcall binding mismatch";
pub(crate) const PLUGIN_LIFECYCLE_HOSTCALL_UNDECLARED: &str = "plugin lifecycle hostcall is not declared by manifest";
pub(crate) const PLUGIN_LIFECYCLE_HEALTH_FAILED: &str = "plugin lifecycle failed health blocks further use";
pub(crate) const PLUGIN_LIFECYCLE_UPGRADE_FAILED: &str = "plugin lifecycle upgrade receipt did not pass";
pub(crate) const PLUGIN_LIFECYCLE_UPGRADE_BINDING_MISMATCH: &str = "plugin lifecycle upgrade manifest binding mismatch";
pub(crate) const PLUGIN_LIFECYCLE_REMOVAL_FAILED: &str = "plugin lifecycle removal cleanup incomplete";
pub(crate) const PLUGIN_LIFECYCLE_REMOVAL_BINDING_MISMATCH: &str = "plugin lifecycle removal binding mismatch";
pub(crate) const PLUGIN_LIFECYCLE_AUTHORITY_CLOSED: &str = "plugin lifecycle authority closed by removal";
pub(crate) const PLUGIN_LIFECYCLE_NEGOTIATION_MISSING: &str = "plugin lifecycle extension negotiation receipt missing";
pub(crate) const PLUGIN_LIFECYCLE_NEGOTIATION_FAILED: &str =
    "plugin lifecycle extension negotiation receipt did not pass";
pub(crate) const PLUGIN_LIFECYCLE_NEGOTIATION_BINDING_MISMATCH: &str =
    "plugin lifecycle extension negotiation manifest binding mismatch";
pub(crate) const PLUGIN_LIFECYCLE_COMPATIBILITY_MISSING: &str =
    "plugin lifecycle extension compatibility receipt missing";
pub(crate) const PLUGIN_LIFECYCLE_COMPATIBILITY_FAILED: &str =
    "plugin lifecycle extension compatibility receipt did not pass";
pub(crate) const PLUGIN_LIFECYCLE_COMPATIBILITY_BINDING_MISMATCH: &str =
    "plugin lifecycle extension compatibility manifest binding mismatch";
pub(crate) const PLUGIN_LIFECYCLE_ACTIVATION_OPERATION: &str = "start";
pub(crate) const PLUGIN_LIFECYCLE_DIAGNOSTICS: &str = "plugin lifecycle diagnostics";
pub const PLUGIN_DECISION_PASS: &str = "pass";
pub const PLUGIN_DECISION_DENY: &str = "deny";
pub(crate) const PLUGIN_CHECK_FAIL: &str = "fail";
pub const PLUGIN_PROFILE_PRODUCTION: &str = "production";
pub const PLUGIN_PROFILE_DEVELOPMENT: &str = "development";
pub(crate) const PLUGIN_LIFECYCLE_FSM_DECISION_SCHEMA: &str = "molten.plugin.lifecycle-fsm-decision.v1";
pub(crate) const PLUGIN_LIFECYCLE_SIDE_EFFECT_NONE: &str = "none";
pub(crate) const PLUGIN_FIXTURE_REPORT_SCHEMA: &str = "molten.plugin.fixture-report.v1";
pub(crate) const PLUGIN_FIXTURE_REPORT_ARITY: u64 = 11;

const _: () = assert!(MAX_PLUGIN_CALLBACKS > 0);
const _: () = assert!(MAX_PLUGIN_REFS > MAX_PLUGIN_CALLBACKS);
const _: () = assert!(MAX_PLUGIN_DIAGNOSTICS > 0);
const _: () = assert!(MAX_PLUGIN_CHECKS > 0);
const _: () = assert!(MAX_PLUGIN_HOSTCALL_DESCRIPTORS > 0);
const _: () = assert!(PLUGIN_MANIFEST_CONTRACTS_ARITY > PLUGIN_MANIFEST_BASE_ARITY);
