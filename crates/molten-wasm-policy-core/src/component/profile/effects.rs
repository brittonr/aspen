pub const COMPONENT_RECORDED_HOST_INPUTS: &str = "recorded-effects-only";

/// The closed no-WASI effect-request cohort; the carrier codec and host stay in the shell.
pub const HOST_PROFILE_ID: &str = "molten.wasm.component.effects.v1";
pub const HOST_WIT_PACKAGE: &str = "molten:component-effects@1.0.0";
pub const HOST_WIT_WORLD: &str = "actor-effects";
pub const HOST_WIT_SOURCE_REF: &str = "blake3:9478f7ddd9380bcbe898f2101d615674067e0f167ddc6f0fc345553751b5eaa2";
pub const HOST_REQUEST_IMPORT: &str = "effect-request";

pub const COMPONENT_NON_CLAIMS: &[&str] = &[
    "not-behavioral-correctness",
    "not-semantic-equivalence",
    "not-authority",
    "not-release-eligibility",
    "not-whole-system-safety",
    "not-build-trust-transfer",
];

pub const COMPONENT_PROFILE_REF_DOMAIN: &str = "molten.wasm-component-profile-ref.v2";
pub const COMPONENT_PROFILE_RECORD_LABEL: &str = "wasm-component-runtime-profile-v2";
