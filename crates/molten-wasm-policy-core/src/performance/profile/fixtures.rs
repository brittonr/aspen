pub const FAST_BUNDLE_REFS: &[&str] = &["blake3:8984e68c835ce8bd0b3af729092b98cc2c47d3a7a8f2eada28f2d23970e26884"];
pub const DEEP_BUNDLE_REFS: &[&str] = &[
    "blake3:6ea7c323251905bff8a51935567a0ce75fad233ac498530f202307c35ea9b925",
    "blake3:7393db08a46ff6733394426fa42c38c3a4be2ca11eaf8746631d0cae2fdc8a5b",
];
pub const ACTOR_WORKLOAD_REF: &str = "blake3:31e5f8b8a4579f62dde10521790a1a36905cb1900480fabb0e190f61b3f95a3b";
pub const SYSTEM_EXTENSION_WORKLOAD_REF: &str =
    "blake3:c41e25ce415096156dde58eb0057e60a3b84a6d4f1912506accc4eab1da39e26";
pub const HOST_CLASS_REF: &str = "blake3:09959b9b17ddf92cef356c835fc8bfb6020f642d7f5018b9b758f0f8e9bfa62c";
pub const RESOURCE_ENVELOPE_REF: &str = "blake3:291658cf3a3c5653c1f109b66453cef93e3f1b9e8a9bcb20d55014d2ad93ff1b";
pub const ENGINE_COHORT_REF: &str = "blake3:5295b3f4ef5ec7f4ebabff7a2e8aaa8ef585a4dda6c40226b67988c5474c09d1";
pub const ENGINE_ARTIFACT_REF: &str = "blake3:5295b3f4ef5ec7f4ebabff7a2e8aaa8ef585a4dda6c40226b67988c5474c09d1";
pub const RUNNER_ARTIFACT_REF: &str = "blake3:b06044cd1cc2067897ae836504de53e63e56b4171ec09180e08f9c4208927462";

pub const PERFORMANCE_NON_CLAIMS: &[&str] = &[
    "not-behavioral-correctness",
    "not-determinism-beyond-conformance",
    "not-authority",
    "not-security",
    "not-cross-machine-performance",
    "not-cross-runtime-ranking",
    "not-release-eligibility",
    "not-semantic-equivalence",
];
