pub const SELECTOR_EXACT_REF: &str = "exact-ref";
pub const SELECTOR_REF_PREFIX: &str = "ref-prefix";
pub const SELECTOR_ARTIFACT_CLASS: &str = "artifact-class";
pub const SELECTOR_NAMESPACE: &str = "namespace";
pub const SELECTOR_SCHEMA_ID: &str = "schema-id";
pub const SELECTOR_RELEASE_CHANNEL: &str = "release-channel";
pub const SELECTOR_CLUSTER_ID: &str = "cluster-id";
pub const SELECTOR_POLICY_DEFINED: &str = "policy-defined";
/// Selector kinds that name more than one exact subject.
pub const BROAD_SELECTOR_KINDS: &[&str] = &[
    SELECTOR_REF_PREFIX,
    SELECTOR_NAMESPACE,
    SELECTOR_ARTIFACT_CLASS,
    SELECTOR_SCHEMA_ID,
    SELECTOR_RELEASE_CHANNEL,
    SELECTOR_CLUSTER_ID,
    SELECTOR_POLICY_DEFINED,
];
