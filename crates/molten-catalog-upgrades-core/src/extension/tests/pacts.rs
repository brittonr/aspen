//! Contracts, grants, contract hostcalls, negotiation, and compatibility: parity pins from the
//! base-checkout capture (commit `493563368`) and the decisions behind them.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use super::aid::*;
use crate::extension::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn pin(name: FieldLabel<'_>, value: &PackedValue, expected: &str) {
    assert_eq!(hash(value), format!("blake3:{expected}"), "{}", name.as_str());
}

#[test]
fn contracts_and_grants_match_the_shell() {
    let spec = ContractSpec {
        version: "1.0.0",
        operation: "storage.read",
    };
    let (production, development) = (contract(true, spec), contract(false, spec));
    let manifest_value = bound_manifest(&production);
    let manifest = parsed(&manifest_value);
    let granted = grant(&manifest, &production, &[], 16);
    let revoked = grant(&manifest, &production, &[r("revocation")], 16);
    for (name, value, expected) in [
        (
            "contract-production",
            &production.value,
            "c7d0dc30fe30e418a6f3907fe934613b21732040ae8516702c479c96c5939580",
        ),
        (
            "contract-development",
            &development.value,
            "d64f6377c06f95a8a5355348467fdb22a5b8af4c8216f35038e83bd6a07dde1a",
        ),
        (
            "manifest-bound",
            &manifest_value,
            "30778e0238b39de842cf5eab810f93e6ee587cdd23a49ddb81bb9a775436ac8b",
        ),
        ("grant", &granted.value, "6eab7cc45dc91f3d9f8f56f0c1f86a1dfb7778cba4b5c995e54e76d9b30e991a"),
        ("grant-revoked", &revoked.value, "1f91ebbba7f813a5161642cebbd4e7c6096d062190d051837d7b85d441ce5b46"),
    ] {
        pin(FieldLabel(name), value, expected);
    }
    assert_eq!(granted.typed_ref.as_str(), granted.grant_ref);
    assert_eq!(classify_plugin_reference_value(&granted.value), PluginReferenceRole::CapabilityGrant);
    assert_eq!(classify_plugin_reference_value(&manifest_value), PluginReferenceRole::OtherArtifact);
}

fn contract_call(
    manifest_value: &PackedValue,
    contract: &PluginContract,
    grants: &[PluginCapabilityGrant],
    turn: u64,
) -> PackedValue {
    let descriptor = &contract.hostcall_descriptors[0];
    hostcall(manifest_value, &Call {
        operation: &descriptor.operation,
        hostcall_ref: &descriptor.descriptor_ref,
        contracts: core::slice::from_ref(contract),
        grants,
        turn,
    })
}

#[test]
fn contract_hostcalls_match_the_shell() {
    let production = contract(true, ContractSpec {
        version: "1.0.0",
        operation: "storage.read",
    });
    let manifest_value = bound_manifest(&production);
    let manifest = parsed(&manifest_value);
    let granted = grant(&manifest, &production, &[], 16);
    let revoked = grant(&manifest, &production, &[r("revocation")], 16);
    let mut wrong = granted.clone();
    wrong.manifest_ref = r("wrong-manifest");
    let pins = [
        (
            "pass",
            contract_call(&manifest_value, &production, core::slice::from_ref(&granted), 3),
            "0d45204c6c113afd8127bd424e0abcaaf5ea66f916072735268a9148f237b46f",
        ),
        (
            "revoked",
            contract_call(&manifest_value, &production, core::slice::from_ref(&revoked), 3),
            "7f1a4da5da01efb0f8770e0c1ed486a8f2b8451acb5e4940970ff12fe96faa13",
        ),
        (
            "expired",
            contract_call(&manifest_value, &production, core::slice::from_ref(&granted), 17),
            "58ef8a50c255922cd1beb5746485b3e71a440c1ae2b3c4a94011af0c48cc5185",
        ),
        (
            "missing",
            contract_call(&manifest_value, &production, &[], 3),
            "64aa9eef5a5fc08c36c347046c376a2a0c533ebcda090b12f839b3bceda18313",
        ),
        (
            "wrong-manifest",
            contract_call(&manifest_value, &production, &[wrong], 3),
            "a072a6970711cc39cf68c2753093c975839cd151a63b3c8c44d0bc2e9ab33d46",
        ),
    ];
    for (name, value, expected) in pins {
        pin(FieldLabel(name), &value, expected);
    }
}

struct Ask<'a> {
    required: &'a [String],
    optional: &'a [String],
    supported: &'a [String],
    is_omission_allowed: bool,
}

fn negotiation(manifest: &PluginManifest, contract: &PluginContract, ask: Ask<'_>) -> PackedValue {
    plugin_negotiation_receipt_value(&PluginNegotiationInput {
        manifest,
        required_contract_refs: ask.required,
        optional_contract_refs: ask.optional,
        host_supported_contract_refs: ask.supported,
        host_feature_snapshot_ref: &r("host-features"),
        extension_contracts: core::slice::from_ref(contract),
        production_profile: true,
        allow_optional_omission: ask.is_omission_allowed,
    })
    .expect("negotiation")
}

#[test]
fn negotiation_receipts_match_the_shell_and_fail_closed() {
    let production = contract(true, ContractSpec {
        version: "1.0.0",
        operation: "storage.read",
    });
    let manifest = parsed(&bound_manifest(&production));
    let refs = core::slice::from_ref(&production.contract_ref);
    let ask = |required, optional, supported, is_omission_allowed| Ask {
        required,
        optional,
        supported,
        is_omission_allowed,
    };
    let cases = [
        (
            "pass",
            ask(refs, &[], refs, true),
            PLUGIN_DECISION_PASS,
            "eae4f3f3d723985260d7d3f6ed7926931716b24f98763f6f6af6f3f7dee9b8e9",
        ),
        (
            "missing",
            ask(refs, &[], &[], true),
            PLUGIN_DECISION_DENY,
            "3f4950c20c4c3c80f3fa2798b5b22c308600307c7c724007303e78698c31d673",
        ),
        (
            "omitted",
            ask(&[], refs, &[], true),
            PLUGIN_DECISION_PASS,
            "260bdca47cc1e49ffd2646c27c6145218191d60391368fb08da17304a0fb27c6",
        ),
        (
            "kept",
            ask(&[], refs, &[], false),
            PLUGIN_DECISION_DENY,
            "96fd3a75d2005cb112443449d5b17137c6f86452040f0418fdc8ad0c71f18b17",
        ),
    ];
    for (name, ask, decision, expected) in cases {
        let value = negotiation(&manifest, &production, ask);
        pin(FieldLabel(name), &value, expected);
        assert_eq!(parse_plugin_negotiation_receipt(&value).expect(name).decision, decision, "{name}");
    }
    let development = contract(false, ContractSpec {
        version: "1.0.0",
        operation: "storage.read",
    });
    let manifest = parsed(&bound_manifest(&development));
    let dev_refs = core::slice::from_ref(&development.contract_ref);
    let receipt = negotiation(&manifest, &development, ask(dev_refs, &[], dev_refs, true));
    let parsed = parse_plugin_negotiation_receipt(&receipt).expect("parse conformance denial");
    assert_eq!(parsed.decision, PLUGIN_DECISION_DENY);
    assert!(parsed.diagnostics.iter().any(|diagnostic| diagnostic.contains("production conformance")));
}

fn compatibility(old: &PluginContract, new: &PluginContract, cleanup: &[String]) -> PluginCompatibilityReceipt {
    let (old_manifest, new_manifest) = (parsed(&bound_manifest(old)), parsed(&bound_manifest(new)));
    let value = plugin_compatibility_receipt_value(&PluginCompatibilityInput {
        old_manifest: &old_manifest,
        new_manifest: &new_manifest,
        old_contracts: core::slice::from_ref(old),
        new_contracts: core::slice::from_ref(new),
        migration_refs: &[],
        rollback_ref: &r("rollback"),
        cleanup_refs: cleanup,
        production_profile: true,
    })
    .expect("compatibility");
    parse_plugin_compatibility_receipt(&value).expect("parse compatibility")
}

#[test]
fn compatibility_receipts_match_the_shell_and_deny_regressions() {
    let mk = |prod, version, operation| contract(prod, ContractSpec { version, operation });
    let old = mk(true, "1.0.0", "storage.read");
    let cleanup = [r("cleanup")];
    let cases = [
        (
            "pass",
            mk(true, "1.1.0", "storage.read"),
            &cleanup[..],
            PLUGIN_DECISION_PASS,
            "aec2cebc672e62f6e9a25531c1469f176869e815bfb5245f7f481079cb614d0c",
        ),
        (
            "downgrade",
            mk(true, "0.9.0", "storage.read"),
            &cleanup[..],
            PLUGIN_DECISION_DENY,
            "cb3ad97d7b6c0f335de88258b0dd6b4b12833dc31b5d54ec0acdbcaed9e69494",
        ),
        (
            "removed",
            mk(true, "1.1.0", "storage.write"),
            &[][..],
            PLUGIN_DECISION_DENY,
            "c92057dc8e75e11ae01eb645922d0d19c0f87632418ba750a1cefcc53eb86255",
        ),
        (
            "development",
            mk(false, "1.0.0", "storage.read"),
            &cleanup[..],
            PLUGIN_DECISION_DENY,
            "081be8476b3163a37330467f5cc18257789b0d591eb4af835b5514faa9bd05d6",
        ),
    ];
    for (name, new, cleanup, decision, expected) in cases {
        let receipt = compatibility(&old, &new, cleanup);
        pin(FieldLabel(name), &receipt.value, expected);
        assert_eq!(receipt.decision, decision, "{name}");
    }
    let removed = compatibility(
        &old,
        &contract(true, ContractSpec {
            version: "1.1.0",
            operation: "storage.write",
        }),
        &cleanup,
    );
    assert!(removed.diagnostics.iter().any(|diagnostic| diagnostic.contains("removes required hostcall")));
}

#[test]
fn contract_parse_rejects_duplicate_descriptors_and_bad_profiles() {
    let production = contract(true, ContractSpec {
        version: "1.0.0",
        operation: "storage.read",
    });
    let PackedValue::Record(record) = &production.value else {
        panic!("contract is a record");
    };
    let mut fields = record.fields.clone();
    let PackedValue::Record(hostcalls) = &fields[5] else {
        panic!("hostcalls is a record");
    };
    let PackedValue::Sequence(descriptors) = &hostcalls.fields[0] else {
        panic!("hostcalls holds a sequence");
    };
    let doubled = vec![descriptors[0].clone(), descriptors[0].clone()];
    fields[5] = molten_preserves_core::build::record("hostcalls", vec![PackedValue::Sequence(doubled)]);
    let duplicated = PackedValue::record((*record.label).clone(), fields);
    assert!(parse_plugin_contract(&duplicated).is_err());
    assert!(
        contract(true, ContractSpec {
            version: "0.1.0-beta",
            operation: "storage.read"
        })
        .production_profile
    );
}
