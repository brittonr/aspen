//! Manifest admission denials, hostcall admission, grant mismatch diagnostics, boundary frames, and
//! summaries; denial texts pinned against the base-checkout capture (commit `493563368`).
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::build::*;
use molten_preserves_core::fault::Classified;
use molten_preserves_core::model::*;

use super::aid::*;
use crate::extension::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn denial<T: core::fmt::Debug>(result: crate::failure::Result<T>) -> String {
    let error = result.expect_err("denied");
    assert!(matches!(error.failure_kind(), molten_preserves_core::fault::FailureKind::InvalidHarness));
    error.to_string()
}

#[test]
fn manifest_admission_denies_like_the_shell() {
    let start = s(&["start"]);
    let (duplicate, unknown) = (s(&["start", "start"]), s(&["launch"]));
    let artifact = r("artifact");
    let base = PluginManifestInput {
        plugin_id: "plugin:deny",
        artifact_ref: &artifact,
        abi: PLUGIN_HOST_ABI_VERSION,
        lifecycle_callbacks: &[],
        effect_manifest_refs: &[],
        hostcall_refs: &[],
        schema_refs: &[],
        policy_refs: &[],
        resource_refs: &[],
        supply_chain_refs: &[],
        extension_contract_refs: &[],
    };
    let cases = [
        (
            PluginManifestInput {
                artifact_ref: "blake3:00",
                ..base
            },
            "plugin artifact ref must be a canonical content ref: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:00",
        ),
        (
            PluginManifestInput {
                plugin_id: "nope",
                ..base
            },
            "plugin id nope must start with plugin:",
        ),
        (
            PluginManifestInput {
                plugin_id: "plugin:a b",
                ..base
            },
            "unsupported plugin id plugin:a b",
        ),
        (
            PluginManifestInput { abi: "v0", ..base },
            "unsupported plugin ABI v0; expected molten.plugin.host-abi.v1",
        ),
        (base, "plugin lifecycle callbacks must not be empty"),
        (
            PluginManifestInput {
                lifecycle_callbacks: &duplicate,
                ..base
            },
            "duplicate plugin lifecycle callback start",
        ),
        (
            PluginManifestInput {
                lifecycle_callbacks: &unknown,
                ..base
            },
            "unsupported plugin lifecycle operation launch",
        ),
        (
            PluginManifestInput {
                lifecycle_callbacks: &start,
                ..base
            },
            "plugin effect manifest refs must not be empty",
        ),
    ];
    for (input, message) in cases {
        assert_eq!(denial(plugin_manifest_value(&input)), message);
    }
}

#[test]
fn manifest_records_of_the_wrong_shape_deny_like_the_shell() {
    let shaped = [
        (
            record("plugin-manifest-v1", vec![string("x")]),
            "expected <plugin-manifest-v1 ...> with arity 12 or 13, got 1",
        ),
        (record("other", Vec::new()), "expected <plugin-manifest-v1 ...>"),
        (
            record(
                "plugin-manifest-v1",
                (0..12_u64).map(|index| if index == 0 { string("x") } else { index.into() }).collect(),
            ),
            "unsupported plugin manifest schema x; expected molten.plugin.manifest.v1",
        ),
    ];
    for (value, message) in shaped {
        assert_eq!(denial(parse_plugin_manifest(&value)), message);
    }
}

#[test]
fn ambient_and_unbound_primitive_hostcalls_deny() {
    let value = manifest("plugin:ambient", &r("artifact"), &[], "effect");
    let storage = storage_read_hostcall_ref();
    let pass = parse_plugin_hostcall_receipt(&primitive(&value, "storage.read", &storage)).expect("pass");
    assert_eq!(pass.decision, PLUGIN_DECISION_PASS);
    let ambient = primitive(&value, "network.open", &network_open_hostcall_ref());
    let ambient = parse_plugin_hostcall_receipt(&ambient).expect("ambient");
    assert_eq!(ambient.decision, PLUGIN_DECISION_DENY);
    assert!(ambient.diagnostics.iter().any(|diagnostic| diagnostic.contains("ambient")));
    let unbound = parse_plugin_hostcall_receipt(&primitive(&value, "network.open", &storage)).expect("unbound");
    assert_eq!(unbound.decision, PLUGIN_DECISION_DENY);
    assert!(unbound.diagnostics.iter().any(|diagnostic| diagnostic.contains("operation/ref binding mismatch")));
}

/// A hostcall receipt record with the given decision, diagnostics, and declared-hostcall status.
fn forged(decision: &str, declared: &str) -> PackedValue {
    let manifest = parsed(&manifest("plugin:forged", &r("artifact-forged"), &[], "effect"));
    let tagged = |label: &str, value: PackedValue| record(label, vec![value]);
    let refs = |values: &[String]| molten_preserves_core::build::refs_sequence(values);
    record("plugin-hostcall-receipt-v1", vec![
        string(molten_preserves_core::schema::PLUGIN_HOSTCALL_RECEIPT_SCHEMA),
        tagged("decision", string(decision)),
        tagged("plugin", string(&manifest.plugin_ref)),
        tagged("manifest", string(&manifest.manifest_ref)),
        tagged("operation", string("storage.read")),
        tagged("hostcall", string(storage_read_hostcall_ref())),
        tagged("executor", string(r("executor"))),
        tagged("effect", string(r("effect"))),
        tagged("authority", refs(&[r("authority")])),
        tagged("capability-grants", refs(&[])),
        tagged("resource", refs(&[r("resource")])),
        tagged("evaluation-turn", PLUGIN_INITIAL_TURN.into()),
        tagged("diagnostics", refs(&[])),
        molten_preserves_core::build::checks_value(&[
            ("declared-hostcall", declared),
            ("operation-ref-bound", "pass"),
            ("effect-handle-boundary", "pass"),
            ("capability-grant-match", "pass"),
        ]),
    ])
}

#[test]
fn forged_pass_and_unexplained_deny_receipts_are_rejected() {
    assert!(parse_plugin_hostcall_receipt(&forged("pass", "pass")).is_ok());
    let forged_pass = denial(parse_plugin_hostcall_receipt(&forged("pass", "fail")));
    assert_eq!(forged_pass, "plugin hostcall receipt pass decision carries failed required checks");
    let empty_deny = denial(parse_plugin_hostcall_receipt(&forged("deny", "pass")));
    assert_eq!(empty_deny, "plugin hostcall receipt deny decision requires failed checks or diagnostics");
}

fn grant_receipt(
    manifest_value: &PackedValue,
    contract: &PluginContract,
    grant: &PluginCapabilityGrant,
    turn: u64,
) -> PluginHostcallReceipt {
    let descriptor = &contract.hostcall_descriptors[0];
    let value = plugin_hostcall_receipt_value(&HostcallReceiptInput {
        manifest_value,
        operation: &descriptor.operation,
        hostcall_ref: &descriptor.descriptor_ref,
        executor_receipt_ref: &r("executor"),
        effect_receipt_ref: &r("effect-receipt"),
        authority_refs: &descriptor.authority_refs,
        capability_grants: core::slice::from_ref(grant),
        resource_refs: &descriptor.resource_refs,
        extension_contracts: core::slice::from_ref(contract),
        input_schema_ref: Some(&descriptor.input_schema_ref),
        output_schema_ref: Some(&descriptor.output_schema_ref),
        evaluation_turn: turn,
    })
    .expect("hostcall with grant");
    parse_plugin_hostcall_receipt(&value).expect("parse hostcall with grant")
}

#[test]
fn grant_mismatches_name_their_cause() {
    let contract = contract(true, "1.0.0", "storage.read");
    let descriptor = &contract.hostcall_descriptors[0];
    let manifest_value = bound_manifest(&contract);
    let manifest = parsed(&manifest_value);
    let matching = grant(&manifest, &contract, &[], BOUNDS.until);
    assert_eq!(
        grant_receipt(&manifest_value, &contract, &matching, PLUGIN_INITIAL_TURN).decision,
        PLUGIN_DECISION_PASS
    );
    let edited = |edit: fn(&mut PluginCapabilityGrant)| {
        let mut grant = matching.clone();
        edit(&mut grant);
        grant
    };
    let fresh = |operation: &str, resources: &[String], bounds: Bounds| {
        let value = grant_for(&manifest, &contract, operation, resources, &[], bounds);
        parse_plugin_capability_grant(&value).expect("grant")
    };
    let wrong_resources = [r("wrong-resource")];
    let cases = [
        (edited(|grant| grant.manifest_ref = r("wrong-manifest")), 0, "wrong-manifest"),
        (edited(|grant| grant.hostcall_descriptor_ref = r("wrong-descriptor")), 0, "wrong-descriptor"),
        (edited(|grant| grant.input_schema_ref = r("wrong-schema")), 0, "wrong-schema"),
        (fresh("storage.write", &descriptor.resource_refs, BOUNDS), 0, "wrong-operation"),
        (fresh(&descriptor.operation, &wrong_resources, BOUNDS), 0, "wrong-resource"),
        (
            fresh(&descriptor.operation, &descriptor.resource_refs, Bounds {
                depth: MAX_DEPTH + 1,
                ..BOUNDS
            }),
            0,
            "over-delegated",
        ),
        (grant(&manifest, &contract, &[r("revocation")], BOUNDS.until), 0, "revoked"),
        (
            fresh(&descriptor.operation, &descriptor.resource_refs, Bounds { until: 0, ..BOUNDS }),
            17,
            "expired",
        ),
    ];
    for (grant, turn, cause) in cases {
        let receipt = grant_receipt(&manifest_value, &contract, &grant, turn);
        assert_eq!(receipt.decision, PLUGIN_DECISION_DENY, "{cause}");
        assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains(cause)), "{cause}");
    }
}

#[test]
fn grants_need_budgets_and_descriptor_evidence() {
    let contract = contract(true, "1.0.0", "storage.read");
    let descriptor = &contract.hostcall_descriptors[0];
    let manifest_value = bound_manifest(&contract);
    let manifest = parsed(&manifest_value);
    let value = grant_for(&manifest, &contract, &descriptor.operation, &descriptor.resource_refs, &[], BOUNDS);
    let PackedValue::Record(granted) = &value else {
        panic!("grant is a record");
    };
    let mut fields = granted.fields.clone();
    let PackedValue::Record(attenuation) = &fields[9] else {
        panic!("attenuation is a record");
    };
    let mut attenuation_fields = attenuation.fields.clone();
    attenuation_fields[3] = record("budgets", vec![PackedValue::Sequence(Vec::new())]);
    fields[9] = record("attenuation", attenuation_fields);
    let budgetless = PackedValue::record((*granted.label).clone(), fields);
    assert_eq!(
        denial(parse_plugin_capability_grant(&budgetless)),
        "plugin capability grant budget refs must not be empty"
    );
    let generic = hostcall(&manifest_value, &Call {
        operation: &descriptor.operation,
        hostcall_ref: &descriptor.descriptor_ref,
        contracts: core::slice::from_ref(&contract),
        grants: &[],
        turn: PLUGIN_INITIAL_TURN,
    });
    let generic = parse_plugin_hostcall_receipt(&generic).expect("generic");
    assert_eq!(generic.decision, PLUGIN_DECISION_DENY);
    assert!(generic.diagnostics.iter().any(|diagnostic| diagnostic.contains("descriptor-specific")));
}

#[test]
fn boundary_frames_deny_like_the_shell() {
    let [receipt_ref, contract_ref] = border::schema_refs();
    let hostcall_frame = "blake3:f537598db801bb0fa9fd5e25c67e2c383d49f2fde8924a64a2a183916440f4c2";
    let contract_frame = "blake3:479f545493f01ac6743188f971ab6563cd589ff0c2d8731e739381bdf21cb1cd";
    assert_eq!((receipt_ref.as_str(), contract_ref.as_str()), (hostcall_frame, contract_frame));
    let receipt = denial(parse_plugin_hostcall_receipt(&record("plugin-hostcall-receipt-v1", Vec::new())));
    let expected = format!(
        "plugin-hostcall-receipt schema validation deny: expected <plugin-hostcall-receipt-v1 ...> with arity 14 \
         using schema {hostcall_frame}"
    );
    assert_eq!(receipt, expected);
    let contract = denial(parse_plugin_contract(&record("plugin-extension-contract-v1", Vec::new())));
    let expected = format!(
        "plugin-extension-contract schema validation deny: expected <plugin-extension-contract-v1 ...> with arity \
         11 using schema {contract_frame}"
    );
    assert_eq!(contract, expected);
}
