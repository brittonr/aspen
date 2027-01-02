//! Canonical identities pinned against the pre-extraction root plugin host: the base checkout
//! (commit `493563368`) built the same inputs through `molten::extension` and printed each
//! `canonical_hash` (a throwaway `parity_capture/plugin.rs` module in that checkout).
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::aid::*;
use super::journey::*;
use crate::extension::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn pin(name: molten_preserves_core::view::FieldLabel<'_>, value: &PackedValue, expected: &str) {
    assert_eq!(hash(value), expected, "{}", name.as_str());
}

fn plain() -> PackedValue {
    manifest(
        ManifestSpec {
            plugin_id: "plugin:parity",
            artifact_ref: &r("artifact"),
            effect: "effect",
        },
        &[],
    )
}

#[test]
fn manifest_and_primitive_refs_match_the_shell() {
    let plain = plain();
    pin(
        molten_preserves_core::view::FieldLabel("manifest"),
        &plain,
        "blake3:df0d9d5963ecd10d560f7e3c95465522d79da2adaf3459e3e38c577bcaf0ea81",
    );
    let expected = "blake3:fff6a7399ff4a7e87c9dc6cec5ac2c4de0e2f749128660e16d15c2a48018847f";
    assert_eq!(parsed(&plain).plugin_ref, expected);
    let storage = "blake3:989b73f61f8ed7df9746f6be8137194d1984efde6281cc8e7fa72312a41a52cb";
    assert_eq!(storage_read_hostcall_ref(), storage);
    let network = "blake3:79d9fbfd82a8471d0a1435df73965d3f5dcd0bc8a37d72e49d861e52663375ad";
    assert_eq!(network_open_hostcall_ref(), network);
}

fn permission_value(manifest_value: &PackedValue, authority: &[String], supply: &str) -> PackedValue {
    plugin_permission_receipt_value(&PermissionReviewInput {
        manifest_value,
        authority_refs: authority,
        policy_refs: &[r("policy")],
        resource_refs: &[r("resource")],
        effect_receipt_refs: &[r("effect-receipt")],
        supply_chain_refs: &[r(supply)],
    })
    .expect("permission")
}

fn lifecycle_value(manifest_value: &PackedValue, operation: &str, authority: &[String]) -> PackedValue {
    plugin_lifecycle_receipt_value(&LifecycleReceiptInput {
        operation,
        manifest_value,
        permission_receipt_ref: &r("permission"),
        executor_receipt_ref: &r("executor"),
        authority_refs: authority,
        resource_refs: &[r("resource")],
        effect_receipt_refs: &[r("effect-receipt")],
        diagnostics: &[],
    })
    .expect("lifecycle")
}

#[test]
fn permission_and_lifecycle_receipts_match_the_shell() {
    let plain = plain();
    let authority = [r("authority")];
    let pins = [
        (
            "permission-pass",
            permission_value(&plain, &authority, "supply"),
            "c24a872e1f8f627e25a73089bf86b1d826fc91d6d6cc756d77160b7fb816ba26",
        ),
        (
            "permission-deny",
            permission_value(&plain, &[], "stale"),
            "e87a3b0eb250ab6b0aabc6c420a58ea76bddb99fc6ffbaa16196d760f3c7cf5c",
        ),
        (
            "lifecycle-start",
            lifecycle_value(&plain, "start", &authority),
            "20729904dfa806e152baccc4600faf6135ad1fbeba88d9556c05c1b2552620f5",
        ),
        (
            "lifecycle-undeclared",
            lifecycle_value(&plain, "upgrade", &[]),
            "84c147c50e79e6c2321dc272d5935afd08d8bbab3b293775a38412d46ebb7b2a",
        ),
    ];
    for (name, value, expected) in pins {
        pin(molten_preserves_core::view::FieldLabel(name), &value, &format!("blake3:{expected}"));
    }
}

#[test]
fn primitive_hostcall_receipts_match_the_shell() {
    let plain = plain();
    let storage = storage_read_hostcall_ref();
    let binding = hostcall(&plain, &Call {
        operation: "network.open",
        hostcall_ref: &storage,
        contracts: &[],
        grants: &[],
        turn: 3,
    });
    let pins = [
        (
            "pass",
            primitive(&plain, PrimitiveSpec {
                operation: "storage.read",
                hostcall_ref: &storage,
            }),
            "23ba829dc104b2f22e8441688228bbe19bb72c8b9817490e4c2f69f7f05b1cfb",
        ),
        (
            "ambient",
            primitive(&plain, PrimitiveSpec {
                operation: "network.open",
                hostcall_ref: &network_open_hostcall_ref(),
            }),
            "69451ff1ab9b23ed66707fb736e9edf94b095555b48bb8602ac65e670f48b111",
        ),
        ("binding", binding, "b8b2966b0e9f56f44ad2fd6a62e9f285a650086dae4f38c2c5201554abd075d9"),
    ];
    for (name, value, expected) in pins {
        pin(molten_preserves_core::view::FieldLabel(name), &value, &format!("blake3:{expected}"));
    }
}

fn health(manifest_value: &PackedValue, status: &str, diagnostics: &[String]) -> PackedValue {
    plugin_health_receipt_value(&HealthReceiptInput {
        manifest_value,
        lifecycle_receipt_ref: &r("start"),
        service_refs: &[r("service")],
        health_status: status,
        diagnostics,
    })
    .expect("health")
}

fn upgrade(old: &PackedValue, new: &PackedValue, cleanup: &[String]) -> PackedValue {
    plugin_upgrade_receipt_value(&UpgradeReceiptInput {
        old_manifest_value: old,
        new_manifest_value: new,
        rollback_ref: &r("rollback"),
        cleanup_refs: cleanup,
        diagnostics: &[],
    })
    .expect("upgrade")
}

#[test]
fn health_removal_and_swap_receipts_match_the_shell() {
    let plain = plain();
    let next = manifest(
        ManifestSpec {
            plugin_id: "plugin:parity",
            artifact_ref: &r("artifact-2"),
            effect: "effect",
        },
        &[],
    );
    let renamed = manifest(
        ManifestSpec {
            plugin_id: "plugin:renamed",
            artifact_ref: &r("artifact-2"),
            effect: "effect",
        },
        &[],
    );
    let pins = [
        (
            "healthy",
            health(&plain, "healthy", &[]),
            "7156a6911039396aba6838384236e53fd24656e4ebae79cb6254413c316ba18e",
        ),
        (
            "failed",
            health(&plain, "failed", &[]),
            "95e3ed9655e007a28ce9f45c87a82003530c06885f99049349c2453d1b4900eb",
        ),
        (
            "degraded",
            health(&plain, "degraded", &s(&["probe slow"])),
            "6e8999ef43d06ea772b70f94823b9f54e53d78d2ff2526445289fd93b27f0dbf",
        ),
        (
            "removal",
            removal_value(&plain, &r("remove"), &[r("assertion")]),
            "7749d4e28c3db474c315951b5b0c5f498446a190bba6730ac3414630037da83f",
        ),
        (
            "removal-incomplete",
            removal_value(&plain, &r("remove"), &[]),
            "664377be1b8ca17c4267b10c49e89b0424891916205b13428e529c01d474535b",
        ),
        (
            "swap-pass",
            upgrade(&plain, &next, &[r("cleanup")]),
            "3528fc2e0621415cb25f8339df063292f2e34f42a955ea7ab86589e1a1716f75",
        ),
        (
            "swap-deny",
            upgrade(&plain, &renamed, &[]),
            "6ea0d1cd94d8155f5ae1a544c711ddaa07c85243cb6255159f9edec112d61552",
        ),
    ];
    for (name, value, expected) in pins {
        pin(molten_preserves_core::view::FieldLabel(name), &value, &format!("blake3:{expected}"));
    }
}

#[test]
fn host_abi_results_match_the_shell() {
    let abi = |status: &str, payload: Option<&str>, error: Option<&str>| {
        plugin_host_abi_result_value(&HostAbiResultInput {
            status,
            payload_ref: payload,
            error,
        })
    };
    let ok = abi("ok", Some(&r("payload")), None).expect("ok");
    pin(
        molten_preserves_core::view::FieldLabel("abi-ok"),
        &ok,
        "blake3:420bb5b049e3d798cddcaf448c661d78a265884b31b0d18f58d0ac0160e43e4a",
    );
    let error = abi("error", None, Some("boom")).expect("error");
    pin(
        molten_preserves_core::view::FieldLabel("abi-error"),
        &error,
        "blake3:574f4a7bf41caea26f568db333435305a1769b6cfa9b69d6c1bb8249e222d82a",
    );
    let denials = [
        (abi("ok", None, Some("boom")), "successful plugin ABI result must not carry an error"),
        (abi("error", None, None), "error plugin ABI result requires an error message"),
        (abi("maybe", None, None), "unsupported plugin ABI result status maybe"),
    ];
    for (result, message) in denials {
        assert_eq!(result.expect_err(message), crate::failure::KernelError::invalid_harness(message));
    }
}

#[test]
fn install_receipts_match_the_shell() {
    let trace = trace();
    pin(
        molten_preserves_core::view::FieldLabel("install-pass"),
        &trace.install.value,
        "blake3:7f47f67ddf48f9272198965e78cdde7d514804ecd937bc763f7f3972d4da7483",
    );
    let missing = parsed(&plain());
    pin(
        molten_preserves_core::view::FieldLabel("install-missing"),
        &install_value(&missing, false),
        "blake3:2cd773c21e22eea1a5066525ecfea53c11e43d405ab5c27222ff0d0095034b92",
    );
}

#[test]
fn summaries_name_each_artifact_or_deny() {
    let value = manifest(
        ManifestSpec {
            plugin_id: "plugin:parity",
            artifact_ref: &r("artifact"),
            effect: "effect",
        },
        &[],
    );
    let expected = "plugin manifest ref=blake3:df0d9d5963ecd10d560f7e3c95465522d79da2adaf3459e3e38c577bcaf0ea81 \
                    id=plugin:parity artifact=blake3:e068dc010bf492707f7e8d896457770f24703784cfe76bd785f8b76cc010bbf3 \
                    hostcalls=1 lifecycle=5 (summary is non-normative)";
    assert_eq!(plugin_summary(&value).expect("summary"), expected);
    let report = plugin_fixture_report_value(&PluginFixtureReportInput {
        manifest_ref: &r("m"),
        install_receipt_ref: &r("i"),
        permission_receipt_ref: &r("p"),
        start_receipt_ref: &r("s"),
        hostcall_receipt_ref: &r("h"),
        health_receipt_ref: &r("e"),
        stop_receipt_ref: &r("t"),
        removal_receipt_ref: &r("r"),
        upgrade_receipt_ref: &r("u"),
    })
    .expect("report");
    assert!(plugin_summary(&report).expect("report summary").starts_with("plugin fixture report ref="));
    let denied = plugin_summary(&record("nothing", Vec::new())).expect_err("unsupported");
    assert_eq!(denied, KernelError::invalid_harness("unsupported plugin host artifact for summary"));
}
