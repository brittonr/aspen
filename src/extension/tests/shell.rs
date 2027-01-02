//! Shell behavior: registry-backed install, the fixture, ledger and catalog classification,
//! checked-in exports, and text round trips. Refs are pinned against the base-checkout capture
//! (commit `493563368`, a throwaway `parity_capture/plugin.rs` module in that checkout).
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_catalog_upgrades_core::*;

use super::fixtures::*;

type IoValue = preserves::IOValue;

fn io(value: &molten_preserves_core::model::PackedValue) -> IoValue {
    crate::codec::iovalue_from_packed(value).expect("IOValue")
}

fn hash(value: &IoValue) -> String {
    crate::codec::canonical_hash(value).expect("hash")
}

const FIXTURE_REFS: [&str; 10] = [
    "30e45ebcf1fecb8f45eeccb54684b64944c639b43a6f0b9c07dfac7fbeba3a8a",
    "4b03a0f7b4e6d5208e1ffc1b0d7257c0316094c997d50a63d799ee3c3a200102",
    "b795445848ce5903079b513295ed1d65f37e610b9150bfd0bdfe74fcb64a4683",
    "66a1e91f7a9b70b24191947d7e30607f6577bbf54ff5341f960736b5886def99",
    "4ed8df0da92dfc29db38fcdabeca2a462d64e52ea63b0dd18934ae0c87602086",
    "0e8fc30b42b115a5ee4fdabd8d7ebf27e3bc2161e58563cbd07e552c7a9c7e68",
    "28c9356658ab73cce22c449a1b30a6a6d13392e9cc89faf6d57702f71282595e",
    "88cd602431359aad26316d1bc9f919a4ab6392464505f52a38841919559c1211",
    "adcc703a47868b54386b9976a3dd9b337c68f8ca10d0d0e631084cbff6d640d3",
    "983ed68d0e3f0ca93aa86c5a1e319fad4a43a9bfa78d6ab60ecaac1c97137dbb",
];

const EVIDENCE_REFS: [&str; 3] = [
    "e7883dbbee1eedda4daf4121955dd408a1fc4fde0626b04b12934b5f5ea75098",
    "6b89b094c2c5f503ef6c200a6296bf31362e45cbeec9932f173ee353c97a8c71",
    "e47e71c024edb06d8ca7f6bb5d1a1280dd2fc350468498fc6b272c33bbacbe2e",
];

#[test]
fn fixture_trace_matches_the_pre_extraction_refs() {
    let run = super::super::minimal_plugin_fixture(&temp_dir("plugin-fixture")).expect("fixture");
    assert_eq!(run, super::super::minimal_plugin_fixture(&temp_dir("plugin-fixture")).expect("fixture"));
    assert_eq!(run.decision, extension::PLUGIN_DECISION_PASS);
    let refs = [
        run.manifest_ref.clone(),
        run.install_receipt_ref.clone(),
        run.permission_receipt_ref.clone(),
        run.start_receipt_ref.clone(),
        run.hostcall_receipt_ref.clone(),
        run.health_receipt_ref.clone(),
        run.stop_receipt_ref.clone(),
        run.removal_receipt_ref.clone(),
        run.upgrade_receipt_ref.clone(),
        hash(&run.report_value),
    ];
    assert_eq!(refs, FIXTURE_REFS.map(|reference| format!("blake3:{reference}")));
    let evidence = run.evidence_values.iter().map(hash).collect::<Vec<_>>();
    assert_eq!(evidence.len(), 12);
    let interleaved = [(3, EVIDENCE_REFS[0]), (8, EVIDENCE_REFS[1]), (10, EVIDENCE_REFS[2])];
    for (index, reference) in interleaved {
        assert_eq!(evidence[index], format!("blake3:{reference}"));
    }
    assert_eq!(evidence[0], refs[0]);
    assert!(super::super::plugin_summary(&run.report_value).expect("summary").contains("plugin fixture report"));
}

fn parity_manifest(artifact_ref: &str) -> IoValue {
    let callbacks = ["init", "start", "health", "stop", "remove"].map(str::to_owned);
    io(&extension::plugin_manifest_value(&extension::PluginManifestInput {
        plugin_id: "plugin:parity",
        artifact_ref,
        abi: extension::PLUGIN_HOST_ABI_VERSION,
        lifecycle_callbacks: &callbacks,
        effect_manifest_refs: &[test_ref("effect")],
        hostcall_refs: &[extension::storage_read_hostcall_ref()],
        schema_refs: &[test_ref("schema")],
        policy_refs: &[test_ref("policy")],
        resource_refs: &[test_ref("resource")],
        supply_chain_refs: &[test_ref("supply")],
        extension_contract_refs: &[],
    })
    .expect("manifest"))
}

#[test]
fn install_checks_the_registry_and_matches_the_pre_extraction_refs() {
    let registry = temp_dir("plugin-install").join("registry");
    let installed = crate::objects::install_artifact(&registry, &crate::objects::ArtifactInstallInput {
        kind: "plugin-executor".to_string(),
        payload: crate::codec::record("reviewed-plugin-executor", vec![crate::codec::string("parity")]),
        schema_refs: vec![test_ref("schema")],
        dependency_refs: Vec::new(),
        effect_manifest_ref: Some(test_ref("effect")),
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("supply")],
        installer_ref: test_ref("authority"),
        capability_refs: vec![test_ref("authority")],
    })
    .expect("artifact");
    assert_eq!(installed.artifact_ref, "blake3:0bc9d578a930301ad7e4b83ab565e480e07cf3eeb28da569a96f34033df4a125");
    let pass = super::super::install_plugin(&registry, &parity_manifest(&installed.artifact_ref)).expect("install");
    assert_eq!(pass.receipt_ref, "blake3:7f47f67ddf48f9272198965e78cdde7d514804ecd937bc763f7f3972d4da7483");
    assert_eq!(pass.decision, extension::PLUGIN_DECISION_PASS);
    let missing = super::super::install_plugin(&registry, &parity_manifest(&test_ref("artifact"))).expect("install");
    assert_eq!(missing.receipt_ref, "blake3:2cd773c21e22eea1a5066525ecfea53c11e43d405ab5c27222ff0d0095034b92");
    assert_eq!(missing.decision, extension::PLUGIN_DECISION_DENY);
    assert!(missing.diagnostics.iter().any(|diagnostic| diagnostic.contains("is not present in registry")));
    let raw_path = crate::codec::parse_text(
        "<plugin-manifest-v1 \"molten.plugin.manifest.v1\" <plugin-id \"plugin:path\"> <artifact \"/usr/bin/plugin\"> \
         <abi \"molten.plugin.host-abi.v1\"> <lifecycle [\"start\"]> <effects []> <hostcalls []> <schemas []> \
         <policy []> <resource []> <supply-chain []> <checks [<check \"artifact-backed\" \"fail\">]>>",
    )
    .expect("parse raw path manifest");
    assert!(super::super::install_plugin(&registry, &raw_path).is_err());
}

#[test]
fn checked_in_contract_and_grant_exports_validate() {
    let read = |name: &str| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("config/plugin-extension-contracts")
            .join(name);
        crate::codec::parse_text(&std::fs::read_to_string(path).expect("read export")).expect("parse export")
    };
    let contract =
        super::super::parse_plugin_extension_contract(&read("storage.contract.preserves")).expect("contract");
    assert_eq!(contract.extension_id, "plugin-extension:storage");
    assert!(super::super::parse_plugin_extension_contract(&read("storage-missing-schema.contract.preserves")).is_err());
    let grant = super::super::parse_plugin_capability_grant(&read("storage.grant.preserves")).expect("grant");
    assert_eq!(grant.plugin_id, "plugin:storage");
    assert!(super::super::parse_plugin_capability_grant(&read("storage-missing-proof.grant.preserves")).is_err());
}

#[test]
fn ledger_catalog_and_mcp_classify_plugin_artifacts() {
    let dir = temp_dir("plugin-catalog");
    let (registry, ledger_root) = (dir.join("registry"), dir.join("ledger"));
    let manifest = parity_manifest(&test_ref("artifact"));
    let imported = crate::journal::import_artifact(&ledger_root, &manifest).expect("ledger import");
    assert_eq!(imported.artifact_kind, "plugin-manifest");
    let listed = crate::inventory::list(&registry, Some(&ledger_root), &crate::inventory::ListInput {
        kind: Some("plugin-manifest".to_string()),
        visibility: crate::inventory::VisibilityInput::default(),
    })
    .expect("catalog list plugin manifest");
    assert_eq!(listed.items.len(), 1);
    let rendered = crate::codec::to_text(&listed.value).expect("render catalog result");
    assert!(rendered.contains("ledger-kind:plugin-manifest"));
    let kind = crate::codec::record("kind", vec![crate::codec::string("plugin-manifest")]);
    let request = crate::inventory_api::mcp_request_value("catalog.list", vec![kind]).expect("MCP request");
    let mcp = crate::inventory_api::call(&registry, Some(&ledger_root), &request).expect("MCP list plugin manifest");
    assert_eq!(mcp.decision, extension::PLUGIN_DECISION_PASS);
    assert!(crate::codec::to_text(&mcp.response_value).expect("render MCP").contains("plugin-manifest"));
    let contract = storage_contract(StorageContractSpec {
        profile: extension::PLUGIN_PROFILE_PRODUCTION,
        version: "1.0.0",
    });
    assert_eq!(crate::journal::artifact_kind(&io(&contract.value)), "plugin-extension-contract");
    let receipt = io(&grant_hostcall_value(
        &manifest_value_with_refs(core::slice::from_ref(&contract.contract_ref)),
        &contract,
    ));
    let parsed = super::super::parse_plugin_hostcall_receipt(&receipt).expect("hostcall receipt");
    assert_eq!(parsed.decision, extension::PLUGIN_DECISION_PASS);
    assert!(super::super::plugin_summary(&receipt).expect("summary").contains("plugin hostcall receipt"));
    assert_eq!(
        super::super::classify_plugin_reference_value(&receipt),
        extension::PluginReferenceRole::OtherArtifact
    );
}

#[hegel::test(test_cases = 16)]
fn manifest_refs_survive_text_and_permission_needs_authority(tc: hegel::TestCase) {
    let callback_count = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(4));
    let callbacks = ["init", "start", "health", "stop"]
        .iter()
        .take(usize::try_from(callback_count).expect("bounded callback count"))
        .map(|value| (*value).to_string())
        .collect::<Vec<_>>();
    let value = extension::plugin_manifest_value(&extension::PluginManifestInput {
        plugin_id: "plugin:property",
        artifact_ref: &test_ref("artifact-property"),
        abi: extension::PLUGIN_HOST_ABI_VERSION,
        lifecycle_callbacks: &callbacks,
        effect_manifest_refs: &[test_ref("effect")],
        hostcall_refs: &[extension::storage_read_hostcall_ref()],
        schema_refs: &[test_ref("schema")],
        policy_refs: &[test_ref("policy")],
        resource_refs: &[test_ref("resource")],
        supply_chain_refs: &[test_ref("supply")],
        extension_contract_refs: &[],
    })
    .expect("manifest");
    let rendered = crate::codec::to_text(&io(&value)).expect("render manifest");
    let reparsed = crate::codec::parse_text(&rendered).expect("parse rendered manifest");
    assert_eq!(molten_preserves_core::build::canonical_hash(&value), hash(&reparsed));
    let permission = extension::plugin_permission_receipt_value(&extension::PermissionReviewInput {
        manifest_value: &value,
        authority_refs: &[],
        policy_refs: &[test_ref("policy")],
        resource_refs: &[test_ref("resource")],
        effect_receipt_refs: &[test_ref("effect-receipt")],
        supply_chain_refs: &[test_ref("supply")],
    })
    .expect("permission receipt");
    let parsed = super::super::parse_plugin_permission_receipt(&io(&permission)).expect("parse permission");
    assert_eq!(parsed.decision, extension::PLUGIN_DECISION_DENY);
}
