pub const ID: &str = "spacewasm-core-mvp-pilot";
pub const REVISION: &str = "e24cf09355a90497148eb5029fdb8e3400bd63e3";
pub const ABI: &str = "molten.wasm.abi.v1";
// The exact engine, materialization and evidence cohort the pilot evaluates.
pub const MODULE_FEATURES: &str = "wasm1";
pub const REFERENCE_ENGINE: &str = "wasmtime";
pub const REFERENCE_ENGINE_VERSION: &str = "49.0.5";
pub const NON_CLAIMS: &[&str] = &[
    "not-component-compatible",
    "not-portable-state",
    "not-cross-host-migration",
    "not-runtime-correctness",
    "not-sandbox-completeness",
    "not-production-ready",
    "not-release-eligible",
];
