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

pub(super) fn denial<T: core::fmt::Debug>(result: crate::failure::Result<T>) -> String {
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
    let with = |edit: fn(&mut PluginManifestInput<'_>)| {
        let mut input = base;
        edit(&mut input);
        input
    };
    let cases = [
        (
            with(|i| i.artifact_ref = "blake3:00"),
            "plugin artifact ref must be a canonical content ref: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:00",
        ),
        (with(|i| i.plugin_id = "nope"), "plugin id nope must start with plugin:"),
        (with(|i| i.plugin_id = "plugin:a b"), "unsupported plugin id plugin:a b"),
        (with(|i| i.abi = "v0"), "unsupported plugin ABI v0; expected molten.plugin.host-abi.v1"),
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
    let value = manifest(
        ManifestSpec {
            plugin_id: "plugin:ambient",
            artifact_ref: &r("artifact"),
            effect: "effect",
        },
        &[],
    );
    let (storage, network) = (storage_read_hostcall_ref(), network_open_hostcall_ref());
    let run = |operation, hostcall_ref| {
        parse_plugin_hostcall_receipt(&primitive(&value, PrimitiveSpec {
            operation,
            hostcall_ref,
        }))
        .expect("receipt")
    };
    assert_eq!(run("storage.read", &storage).decision, PLUGIN_DECISION_PASS);
    for (op, href, needle) in [
        ("network.open", &network, "ambient"),
        ("network.open", &storage, "operation/ref binding mismatch"),
    ] {
        let receipt = run(op, href);
        assert_eq!(receipt.decision, PLUGIN_DECISION_DENY);
        assert!(receipt.diagnostics.iter().any(|d| d.contains(needle)));
    }
}

struct ForgedReceiptSpec<'a> {
    decision: &'a str,
    declared: &'a str,
}

/// A hostcall receipt record with the given decision, diagnostics, and declared-hostcall status.
fn forged(spec: ForgedReceiptSpec<'_>) -> PackedValue {
    let manifest = parsed(&manifest(
        ManifestSpec {
            plugin_id: "plugin:forged",
            artifact_ref: &r("artifact-forged"),
            effect: "effect",
        },
        &[],
    ));
    let tagged = |label: &str, value: PackedValue| record(label, vec![value]);
    let refs = |values: &[String]| molten_preserves_core::build::refs_sequence(values);
    assert!(!spec.decision.is_empty());
    assert!(!spec.declared.is_empty());
    record("plugin-hostcall-receipt-v1", vec![
        string(molten_preserves_core::schema::PLUGIN_HOSTCALL_RECEIPT_SCHEMA),
        tagged("decision", string(spec.decision)),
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
            ("declared-hostcall", spec.declared),
            ("operation-ref-bound", "pass"),
            ("effect-handle-boundary", "pass"),
            ("capability-grant-match", "pass"),
        ]),
    ])
}

#[test]
fn forged_pass_and_unexplained_deny_receipts_are_rejected() {
    let check = |decision, declared| parse_plugin_hostcall_receipt(&forged(ForgedReceiptSpec { decision, declared }));
    assert!(check("pass", "pass").is_ok());
    assert_eq!(
        denial(check("pass", "fail")),
        "plugin hostcall receipt pass decision carries failed required checks"
    );
    assert_eq!(
        denial(check("deny", "pass")),
        "plugin hostcall receipt deny decision requires failed checks or diagnostics"
    );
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
    let contract = contract(true, ContractSpec {
        version: "1.0.0",
        operation: "storage.read",
    });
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
    let contract = contract(true, ContractSpec {
        version: "1.0.0",
        operation: "storage.read",
    });
    let descriptor = &contract.hostcall_descriptors[0];
    let manifest_value = bound_manifest(&contract);
    let value =
        grant_for(&parsed(&manifest_value), &contract, &descriptor.operation, &descriptor.resource_refs, &[], BOUNDS);
    let PackedValue::Record(granted) = &value else {
        panic!("grant is a record")
    };
    let mut fields = granted.fields.clone();
    let PackedValue::Record(attenuation) = &fields[9] else {
        panic!("attenuation is a record")
    };
    let mut att_fields = attenuation.fields.clone();
    att_fields[3] = record("budgets", vec![PackedValue::Sequence(Vec::new())]);
    fields[9] = record("attenuation", att_fields);
    let budgetless = PackedValue::record((*granted.label).clone(), fields);
    assert_eq!(
        denial(parse_plugin_capability_grant(&budgetless)),
        "plugin capability grant budget refs must not be empty"
    );
    let generic = parse_plugin_hostcall_receipt(&hostcall(&manifest_value, &Call {
        operation: &descriptor.operation,
        hostcall_ref: &descriptor.descriptor_ref,
        contracts: core::slice::from_ref(&contract),
        grants: &[],
        turn: PLUGIN_INITIAL_TURN,
    }))
    .expect("generic");
    assert_eq!(generic.decision, PLUGIN_DECISION_DENY);
    assert!(generic.diagnostics.iter().any(|d| d.contains("descriptor-specific")));
}
