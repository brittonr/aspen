//! Pure `IOValue` facade tests for node profile config resolution. Kernel-coupled node-config
//! parsing and golden parity tests live in root `src/node_profile_config_core/tests.rs`.

use super::*;

const LOCAL_FIXTURE_CAVEAT: &str = "local-fixture-config";

fn local_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

fn required_adapters() -> Vec<molten_service_fsm_core::bindings::NodeAdapterBinding> {
    molten_service_fsm_core::bindings::REQUIRED_RUNTIME_ADAPTERS
        .iter()
        .map(|adapter| {
            molten_service_fsm_core::bindings::node_adapter_binding(
                molten_service_fsm_core::bindings::NodeAdapterBindingInput {
                    name: adapter,
                    profile_ref: &local_ref(&format!("adapter-{adapter}")),
                },
            )
            .expect("adapter")
        })
        .collect()
}

fn refs(label: &str) -> Vec<String> {
    vec![local_ref(label)]
}

fn local_input() -> LocalDefaultInput {
    LocalDefaultInput {
        identity_ref: local_ref("identity"),
        state_root_ref: local_ref("state-root"),
        adapters: required_adapters(),
        policy_refs: refs("policy"),
        capability_refs: refs("capability"),
        resource_refs: refs("resource"),
        effect_profile_refs: refs("effects"),
    }
}

// r[verify molten.node_runtime.local_default_config_caveat]
#[test]
fn local_default_is_fixture_scoped_and_not_release_evidence() {
    let local = resolve_local_default(&local_input()).expect("local resolution");
    assert_eq!(local.decision, "pass");
    assert!(local.diagnostics.iter().any(|diagnostic| diagnostic == LOCAL_FIXTURE_CAVEAT));
    assert!(
        molten_preserves_shell::to_text(&local.resolution_value)
            .expect("local resolution text")
            .contains(LOCAL_FIXTURE_CAVEAT)
    );
}
