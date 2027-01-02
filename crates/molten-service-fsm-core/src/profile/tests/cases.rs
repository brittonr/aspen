//! The resolution scenarios whose refs were captured from the shell before extraction.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `(label, resolution)` for every captured backed and local-default scenario.
pub(super) fn resolutions() -> Vec<(&'static str, Result<Resolved>)> {
    let mut dev = input();
    dev.profile.tier = TIER_DEVELOPMENT.to_string();
    dev.overrides.state_root_ref = Some(local_ref("override-state-root"));
    let mut release = input();
    release.profile.tier = TIER_RELEASE.to_string();
    release.overrides.state_root_ref = Some(local_ref("override-state-root"));
    let mut tampered = input();
    tampered.profile.actual_profile_ref = Some(local_ref("tampered-node-profile"));
    tampered.profile.source_kind = SOURCE_KIND_NICKEL_SOURCE.to_string();
    let unsupported = node_adapter_binding(NodeAdapterBindingInput {
        name: "unsupported-adapter",
        profile_ref: &local_ref("unsupported-adapter"),
    });
    tampered.profile.adapters.push(unsupported.expect("unsupported shape ok"));
    let mut adapters_dev = input();
    adapters_dev.profile.tier = TIER_DEVELOPMENT.to_string();
    adapters_dev.profile.overrideable_fields =
        vec![OVERRIDE_ADAPTER_REFS.to_string(), OVERRIDE_POLICY_REFS.to_string()];
    adapters_dev.overrides.adapters = Some(required_adapters()[..2].to_vec());
    adapters_dev.overrides.policy_refs = Some(refs("override-policy"));
    let mut release_policy = input();
    release_policy.profile.tier = TIER_RELEASE.to_string();
    release_policy.profile.overrideable_fields = vec![OVERRIDE_POLICY_REFS.to_string()];
    release_policy.overrides.policy_refs = Some(Vec::new());
    release_policy.overrides.adapters = Some(required_adapters()[..1].to_vec());
    let mut missing = input();
    missing.profile.adapters.truncate(3);
    missing.profile.actual_profile_ref = None;
    assert_eq!(dev.profile.tier, TIER_DEVELOPMENT);
    assert_eq!(release.profile.tier, TIER_RELEASE);
    vec![
        ("backed", resolve_backed(&input())),
        ("development-override", resolve_backed(&dev)),
        ("release-override", resolve_backed(&release)),
        ("tampered", resolve_backed(&tampered)),
        ("development-adapter-policy-override", resolve_backed(&adapters_dev)),
        ("release-policy-adapter-override", resolve_backed(&release_policy)),
        ("missing-adapters", resolve_backed(&missing)),
        ("local-default", resolve_local_default(&local_input())),
    ]
}

/// `(label, resolution)` for every captured input the validators reject.
pub(super) fn rejections() -> Vec<(&'static str, Result<Resolved>)> {
    let mut cases = vec![
        ("bad-tier", backed_with(|input| input.profile.tier = "bogus".to_string())),
        ("bad-source-kind", backed_with(|input| input.profile.source_kind = "bogus".to_string())),
        ("empty-schema-id", backed_with(|input| input.profile.schema_id = "  ".to_string())),
        ("bad-identity", backed_with(|input| input.identity_ref = "blake3:short".to_string())),
        (
            "bad-override-field",
            backed_with(|input| input.profile.overrideable_fields = vec!["bogus".to_string()]),
        ),
        ("too-many-adapters", backed_with(|input| input.profile.adapters.extend(required_adapters()))),
        ("bad-adapter-name", backed_with(|input| input.profile.adapters[0].name = "bad name".to_string())),
        ("empty-adapter-ref", backed_with(|input| input.profile.adapters[0].profile_ref = String::new())),
    ];
    let mut no_adapters = local_input();
    no_adapters.adapters.clear();
    cases.push(("local-no-adapters", resolve_local_default(&no_adapters)));
    let mut local_policy = local_input();
    local_policy.policy_refs = vec!["nope".to_string()];
    cases.push(("local-bad-policy", resolve_local_default(&local_policy)));
    let bad_override = backed_with(|input| input.overrides.state_root_ref = Some("blake3:00".to_string()));
    cases.push(("bad-override-state-root", bad_override));
    assert!(no_adapters.adapters.is_empty());
    assert_eq!(cases.len(), 11);
    cases
}

fn backed_with(change: impl FnOnce(&mut BackedInput)) -> Result<Resolved> {
    let mut changed = input();
    change(&mut changed);
    resolve_backed(&changed)
}
