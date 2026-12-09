//! Refs and texts the shell computed before extraction, by scenario label, in capture order.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) const GOLDENS: &[(&str, &str)] = &[
    ("test_ref(authority)", "blake3:482076a7c367f0503581e809ee56af1f2026a56b682a0260f5bd4e079f291d60"),
    (
        "synthetic_ref(service-authority)",
        "blake3:e4d6aed61f9ac1f9ab2eddd0d27057b8d875822822a4f751314f5bcd69adadbc",
    ),
    ("two_service_suite_value", "blake3:2452e9147f73272f5bc6269e3d56b7d7d43d3fb763d2010f2788f7d7639e75d5"),
    ("two_service.suite_ref", "blake3:2452e9147f73272f5bc6269e3d56b7d7d43d3fb763d2010f2788f7d7639e75d5"),
    ("two_service.suite_value", "blake3:2452e9147f73272f5bc6269e3d56b7d7d43d3fb763d2010f2788f7d7639e75d5"),
    ("two_service.report_ref", "blake3:228fa127f60d7c3a784f05d9e1b4b7db2e0ff512e35e77b9e519a23d3b6b7656"),
    ("two_service.value", "blake3:228fa127f60d7c3a784f05d9e1b4b7db2e0ff512e35e77b9e519a23d3b6b7656"),
    (
        "two_service.lifecycle_receipts[0]",
        "blake3:76e7e530447da85e90052c987120f1cd2623622c305ce66c688cf83a26595854",
    ),
    (
        "two_service.lifecycle_receipts[1]",
        "blake3:a63c8ee539d07ac2e7d840d3366b99373fc151abc9ee3ce9b3da549ada780e6d",
    ),
    ("two_service.statuses[0]", "blake3:9b7e30ee806c7e6edb247d5f8a615a7f0ae93d270d20c91cdbea51ca80e7dd24"),
    ("two_service.statuses[1]", "blake3:4012dc156b8b60a9b8569b00b11782f438f4e4c5b7bf0f57acd9274480c45c0d"),
    (
        "two_service.readiness_assertions[0]",
        "blake3:3c31eb49d938bbee30620cd2cde9001916e18337b8a5f7e5b5657d58b193c9f7",
    ),
    (
        "two_service.readiness_assertions[1]",
        "blake3:f54f7e5298b7b656bf3d58207e2a87aeff07019243f3ec92add0e689758af66a",
    ),
    (
        "two_service.replay_identities[0]",
        "blake3:b2a669c69efa39282bec4d2b11b865cef03db2249195578c82a967d66fbf83ac",
    ),
    (
        "two_service.replay_identities[1]",
        "blake3:f24c94aa03949eaff8e6ceffbeebf69a29aba75cc5897ccf0d300c060a0c3a68",
    ),
    (
        "two_service.turn_contexts[0]",
        "blake3:99f73d0975350e27c914f146341500012532a6d1072f1ba263b2240ff354da26",
    ),
    (
        "two_service.turn_contexts[1]",
        "blake3:851055bcdfaab5a63e304dfcf47a5fe8268a491e3fc0b0779547dadd5b68d708",
    ),
    (
        "two_service.replay",
        "Replay { expected_report_ref: \"blake3:228fa127f60d7c3a784f05d9e1b4b7db2e0ff512e35e77b9e519a23d3b6b7656\", actual_report_ref: \"blake3:228fa127f60d7c3a784f05d9e1b4b7db2e0ff512e35e77b9e519a23d3b6b7656\", decision: \"pass\" }",
    ),
    (
        "two_service.summary",
        "service runtime report ref=blake3:228fa127f60d7c3a784f05d9e1b4b7db2e0ff512e35e77b9e519a23d3b6b7656 suite=blake3:2452e9147f73272f5bc6269e3d56b7d7d43d3fb763d2010f2788f7d7639e75d5 lifecycle=2 pass=2 statuses=2 readiness=2",
    ),
    (
        "two_service.suite_summary",
        "service runtime suite ref=blake3:2452e9147f73272f5bc6269e3d56b7d7d43d3fb763d2010f2788f7d7639e75d5 manifests=2 demands=2 statuses=0",
    ),
    ("two_service.parse_report_eq", "true"),
    (
        "missing_authority.suite_ref",
        "blake3:4c88ddfc7714cb1c65eb4e2bb58f9b2d4943badc3380dee586f1095a2b498d2b",
    ),
    (
        "missing_authority.suite_value",
        "blake3:4c88ddfc7714cb1c65eb4e2bb58f9b2d4943badc3380dee586f1095a2b498d2b",
    ),
    (
        "missing_authority.report_ref",
        "blake3:b25284ee19e9b67f8cc08a1017a5266e2d8a6c992ed45b03fa5b0479b07494c3",
    ),
    ("missing_authority.value", "blake3:b25284ee19e9b67f8cc08a1017a5266e2d8a6c992ed45b03fa5b0479b07494c3"),
    (
        "missing_authority.lifecycle_receipts[0]",
        "blake3:51713168a45be29d7edc70acc1aa77f933cc7dec6c97f0e534521593fe831d5c",
    ),
    (
        "missing_source_gate.suite_ref",
        "blake3:0c505ead5a16326ad55d6700dcc99345e21a601137d5e34c369f9b5d85248eb7",
    ),
    (
        "missing_source_gate.suite_value",
        "blake3:0c505ead5a16326ad55d6700dcc99345e21a601137d5e34c369f9b5d85248eb7",
    ),
    (
        "missing_source_gate.report_ref",
        "blake3:4e981438d83f2824c9fd674a8ca1ede845cebe533985c5fd2a8f683608197a01",
    ),
    (
        "missing_source_gate.value",
        "blake3:4e981438d83f2824c9fd674a8ca1ede845cebe533985c5fd2a8f683608197a01",
    ),
    (
        "missing_source_gate.lifecycle_receipts[0]",
        "blake3:51d1fe4d4ed3fa0702a7f836d2e2ba1628483cfc876158e4254ee98c7160339d",
    ),
    ("missing_all.suite_ref", "blake3:d0c62bdf6e2f42423bc036e10b42ee6cb4380ce648c935fb1510401902f30b93"),
    ("missing_all.suite_value", "blake3:d0c62bdf6e2f42423bc036e10b42ee6cb4380ce648c935fb1510401902f30b93"),
    ("missing_all.report_ref", "blake3:750cf88aa9dbbfcac506bad3aa3f857f6710f4c4601b33b9d481d7fdd4534fcd"),
    ("missing_all.value", "blake3:750cf88aa9dbbfcac506bad3aa3f857f6710f4c4601b33b9d481d7fdd4534fcd"),
    (
        "missing_all.lifecycle_receipts[0]",
        "blake3:1af5fd02624610195149519e15e314b10ba8ca62eb7957f453c8e6f6567ba43b",
    ),
    (
        "missing_all.diagnostics",
        "[\"missing startup authority evidence; missing startup policy evidence; missing startup resource evidence; missing startup effect-handle evidence; missing strict source-gate evidence\"]",
    ),
    (
        "unmet_dependency.suite_ref",
        "blake3:c3d5e7f284537a06d01ba596355fc841029158f4f43a19bfa108e62cf75067de",
    ),
    (
        "unmet_dependency.suite_value",
        "blake3:c3d5e7f284537a06d01ba596355fc841029158f4f43a19bfa108e62cf75067de",
    ),
    (
        "unmet_dependency.report_ref",
        "blake3:4244a377b219a5c5edfb33d5b1a37fcd11d12fc4934f72e0874b87b9b2cd833c",
    ),
    ("unmet_dependency.value", "blake3:4244a377b219a5c5edfb33d5b1a37fcd11d12fc4934f72e0874b87b9b2cd833c"),
    (
        "unmet_dependency.lifecycle_receipts[0]",
        "blake3:8b3d6617b8b7cafe2eaf36ff6ca2ae5b2b20d1a79aed7ca93a53f0b4eb3bca94",
    ),
    (
        "dependency_cycle.suite_ref",
        "blake3:f28f1840322d78f6ac7dcc3d0139faba77bd98ef472f641f1fb42dc8c55625ca",
    ),
    (
        "dependency_cycle.suite_value",
        "blake3:f28f1840322d78f6ac7dcc3d0139faba77bd98ef472f641f1fb42dc8c55625ca",
    ),
    (
        "dependency_cycle.report_ref",
        "blake3:9b81711906ef236b909ed1094980d16903ba761eb35857b3570d65808edc12d1",
    ),
    ("dependency_cycle.value", "blake3:9b81711906ef236b909ed1094980d16903ba761eb35857b3570d65808edc12d1"),
    (
        "dependency_cycle.lifecycle_receipts[0]",
        "blake3:dcd748de1f0bc9d9c8077bfab1f0e8072f67a053912c33d2264b0b66e55a4d95",
    ),
    (
        "dependency_cycle.lifecycle_receipts[1]",
        "blake3:3f3fadb7101a83194183b0654e475e7e11fc79b7e4164212e046930029c50f7b",
    ),
    ("malformed_manifest.error", "invalid harness artifact: expected <service-manifest-v1 ...>"),
    (
        "bad_ref.error",
        "invalid harness artifact: expected canonical blake3 content ref for service runtime authority ref: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:fixture",
    ),
    ("tampered.value", "blake3:e14516a9c8924e226f278d78c617bf519cdb616fcdb717bcb9a2085199ba5d7f"),
    (
        "tampered.error",
        "invalid harness artifact: service runtime replay divergence: expected blake3:e14516a9c8924e226f278d78c617bf519cdb616fcdb717bcb9a2085199ba5d7f, got blake3:228fa127f60d7c3a784f05d9e1b4b7db2e0ff512e35e77b9e519a23d3b6b7656",
    ),
    (
        "prestarted_dependency.suite_ref",
        "blake3:dc47cc7722bb0f8d8c67affcdd338c15f906c3d82e563b4c13eb29c1c7e5b07e",
    ),
    (
        "prestarted_dependency.suite_value",
        "blake3:dc47cc7722bb0f8d8c67affcdd338c15f906c3d82e563b4c13eb29c1c7e5b07e",
    ),
    (
        "prestarted_dependency.report_ref",
        "blake3:5ef15ce1a9894c58b496ee993e396975323d6f7d75b1d162c7b26cb691977488",
    ),
    (
        "prestarted_dependency.value",
        "blake3:5ef15ce1a9894c58b496ee993e396975323d6f7d75b1d162c7b26cb691977488",
    ),
    (
        "prestarted_dependency.lifecycle_receipts[0]",
        "blake3:3f1ff886d9141ec347c89d4f3ba790514435424913b13828eabb851441ce5988",
    ),
    (
        "prestarted_dependency.statuses[0]",
        "blake3:9b7e30ee806c7e6edb247d5f8a615a7f0ae93d270d20c91cdbea51ca80e7dd24",
    ),
    (
        "prestarted_dependency.statuses[1]",
        "blake3:64c43467df9ff4871ca6b3784ec76c6dafc301751e3d5cacf69cf7d76f2aa8b7",
    ),
    (
        "prestarted_dependency.readiness_assertions[0]",
        "blake3:b801c3bf454e9b1a1d178ae6309ac77d6bd2f23eea52ec100ac9ccce60350e96",
    ),
    (
        "prestarted_dependency.replay_identities[0]",
        "blake3:2e3d6b61ce8a8f2696d78b59e2d62d55e8402e3e4fd53fadbc2c71463447a9c9",
    ),
    (
        "prestarted_dependency.turn_contexts[0]",
        "blake3:230b72731dd3197c5c4b5f5812f9da018272052dc69655f7e765bc78a5e3fa35",
    ),
    ("generated_0.suite_ref", "blake3:6b30edcc884d0fa561269a2538aaf76d0fea38ad3755336236952825d7c2f80f"),
    ("generated_0.suite_value", "blake3:6b30edcc884d0fa561269a2538aaf76d0fea38ad3755336236952825d7c2f80f"),
    ("generated_0.report_ref", "blake3:477bd542c6a5108bc4163de433dd71a1213c16a8b7f3e398497340360be0a400"),
    ("generated_0.value", "blake3:477bd542c6a5108bc4163de433dd71a1213c16a8b7f3e398497340360be0a400"),
    (
        "generated_0.lifecycle_receipts[0]",
        "blake3:950a47ad8a57ed2e852439910fad19df6f207d40aeb006188ed78788aea9810c",
    ),
    ("generated_0.statuses[0]", "blake3:58a667bf1763ad05c124c2006b2161fe1b5272d481824640eee7ad1bf4fdb009"),
    (
        "generated_0.readiness_assertions[0]",
        "blake3:b03c451c2a20e942e413f10e1c3dd682c9409cea409559b14948f3d666d128f6",
    ),
    (
        "generated_0.replay_identities[0]",
        "blake3:3959a53a7547ff7a3c052c94b6581964553b9deb1b0409d52737ba6d08fa2e3c",
    ),
    (
        "generated_0.turn_contexts[0]",
        "blake3:5cc304ccefb7f64eeea2f4d0b8093fe5ea1af1b1d5bfae88d2921125f52ce859",
    ),
    ("generated_1.suite_ref", "blake3:2b90b7a1c141ba42070e757fcee2a311414d1970942e62bea907c28e977d63e5"),
    ("generated_1.suite_value", "blake3:2b90b7a1c141ba42070e757fcee2a311414d1970942e62bea907c28e977d63e5"),
    ("generated_1.report_ref", "blake3:25175c1f4153904e067d0a8453d918d16a40a2123f44bc3e0d8a44921f5dea6e"),
    ("generated_1.value", "blake3:25175c1f4153904e067d0a8453d918d16a40a2123f44bc3e0d8a44921f5dea6e"),
    (
        "generated_1.lifecycle_receipts[0]",
        "blake3:33fce22158680c8e279ba65b727c58eacc440fb5d55a1378f9c83ec0798be78f",
    ),
    ("generated_2.suite_ref", "blake3:ec7cc0499d12e75ecdce9701a8c5f1fe2dfb19c292988ad2fb8ea5aef8460dba"),
    ("generated_2.suite_value", "blake3:ec7cc0499d12e75ecdce9701a8c5f1fe2dfb19c292988ad2fb8ea5aef8460dba"),
    ("generated_2.report_ref", "blake3:4674cc2b45b7d51e8012b38b48ebe7a88d72ebb65fb73764709f2a7bbfd8892e"),
    ("generated_2.value", "blake3:4674cc2b45b7d51e8012b38b48ebe7a88d72ebb65fb73764709f2a7bbfd8892e"),
    (
        "generated_2.lifecycle_receipts[0]",
        "blake3:f62daee0cc580fe86e1a5be4e8bb707413e8c7dd16010ca085a4927d4c625342",
    ),
    ("generated_3.suite_ref", "blake3:aafd74c4b5b04be5c08534e6a4d64189d3f8ffc47ab0993c86fdda3600589d95"),
    ("generated_3.suite_value", "blake3:aafd74c4b5b04be5c08534e6a4d64189d3f8ffc47ab0993c86fdda3600589d95"),
    ("generated_3.report_ref", "blake3:c087334601b833bec8e4d6cf36e33d0aabd0088e938fd531e4bb960ecd39f90d"),
    ("generated_3.value", "blake3:c087334601b833bec8e4d6cf36e33d0aabd0088e938fd531e4bb960ecd39f90d"),
    (
        "generated_3.lifecycle_receipts[0]",
        "blake3:689fe7916d2fdac17b844b77890372ef625c1f3e4b830db6c3084f7e582dd4a9",
    ),
];
