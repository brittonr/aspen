//! Replay, gate and summary renderings, tampered reports and denial texts, captured from the shell.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) const RENDERINGS: &[(&str, &str)] = &[
    (
        "pass.replay",
        "blake3:8d24fdf32e1e28bbd6207dccb0472cc9afb3f2827efde7442b457f04a0c8bead blake3:8d24fdf32e1e28bbd6207dccb0472cc9afb3f2827efde7442b457f04a0c8bead pass",
    ),
    (
        "pass.gate",
        "blake3:56df5c5308c14d30d0c1aaae2e9a6ef0cfe538f816edd260b0a163d5076349e2 pass Some(\"pass\") 1 2 0 []",
    ),
    (
        "pass.summary",
        "service supervision report ref=blake3:8d24fdf32e1e28bbd6207dccb0472cc9afb3f2827efde7442b457f04a0c8bead suite=blake3:c66c676e31045e95fa76cc4cd303048e80adc4da09563db01627568892de46d2 monitors=2 restart=pass cleanup=0 retractions=0",
    ),
    (
        "attempt1.replay",
        "blake3:f3ec73dbbea952874c064c005bbb0fc187ddf54e825c3faded3519cb6e800e82 blake3:f3ec73dbbea952874c064c005bbb0fc187ddf54e825c3faded3519cb6e800e82 pass",
    ),
    (
        "attempt1.gate",
        "blake3:590efadc9e20769ce4c6278600ed5ba6f14ccdc70a0ee91082a2db351d1fa5e6 pass Some(\"pass\") 1 2 0 []",
    ),
    (
        "attempt1.summary",
        "service supervision report ref=blake3:f3ec73dbbea952874c064c005bbb0fc187ddf54e825c3faded3519cb6e800e82 suite=blake3:1d33a33241a8d8b2e609d9c3b5847e335defd0f458d3e4dc40e0e769246ff8fb monitors=2 restart=pass cleanup=0 retractions=0",
    ),
    (
        "attempt2.replay",
        "blake3:03339ecf481e398082067e63a16cab772268662c07a8c51d33229880f3d2d8dc blake3:03339ecf481e398082067e63a16cab772268662c07a8c51d33229880f3d2d8dc pass",
    ),
    (
        "attempt2.gate",
        "blake3:8461be421c09f7f9804e4b0eb22ccf09f5f2526a8e55c2c8fd7cac2858700b31 pass Some(\"deny\") 2 2 1 []",
    ),
    (
        "attempt2.summary",
        "service supervision report ref=blake3:03339ecf481e398082067e63a16cab772268662c07a8c51d33229880f3d2d8dc suite=blake3:09ccbf6494d8cafacf098cb0897a79e6e8a57c72de02fc20080dbfb6a439278e monitors=2 restart=deny cleanup=1 retractions=5",
    ),
    (
        "attempt3.replay",
        "blake3:27a7b674c72513751872ac8490826b43fed1737b634f70b2881f6a5cac3080ee blake3:27a7b674c72513751872ac8490826b43fed1737b634f70b2881f6a5cac3080ee pass",
    ),
    (
        "attempt3.gate",
        "blake3:15aaae0f31a4292f54041a18fd499de5b2f34b50cbfbfaa1bf9e18601ef10c52 pass Some(\"deny\") 2 2 1 []",
    ),
    (
        "attempt3.summary",
        "service supervision report ref=blake3:27a7b674c72513751872ac8490826b43fed1737b634f70b2881f6a5cac3080ee suite=blake3:50a1ce1f0bf6f6c3a9a36589d61fd03272c1e2d3af4816d98d39f09267bb7540 monitors=2 restart=deny cleanup=1 retractions=5",
    ),
    (
        "revocation.replay",
        "blake3:c4a5597fdbd32cfdd1da48b7743c7721776f9c6bfedcf4764cea21b6e8f8e55f blake3:c4a5597fdbd32cfdd1da48b7743c7721776f9c6bfedcf4764cea21b6e8f8e55f pass",
    ),
    (
        "revocation.gate",
        "blake3:b5b24abe27d390845ada15b11180e8b2670e136fbdf28a90cb6d49717e02b8f8 pass Some(\"deny\") 2 2 1 []",
    ),
    (
        "revocation.summary",
        "service supervision report ref=blake3:c4a5597fdbd32cfdd1da48b7743c7721776f9c6bfedcf4764cea21b6e8f8e55f suite=blake3:3d32323a237df300e07587f76414a36ea7cbb7fb25e368c4fb3f837e0496f8d5 monitors=2 restart=deny cleanup=1 retractions=5",
    ),
    (
        "foreign.replay",
        "blake3:9558c00712b723bb0b4ed1817322b5cc6f7684c44de506966d30ac0f10e7cbf4 blake3:9558c00712b723bb0b4ed1817322b5cc6f7684c44de506966d30ac0f10e7cbf4 pass",
    ),
    (
        "foreign.gate",
        "blake3:68def011160c096dfef1a82282de1b94c1d2bf80ceabce2c2f47f2b624adb502 pass Some(\"deny\") 2 2 1 []",
    ),
    (
        "foreign.summary",
        "service supervision report ref=blake3:9558c00712b723bb0b4ed1817322b5cc6f7684c44de506966d30ac0f10e7cbf4 suite=blake3:8a9184193bfa62b91f287767ea7e225af0b6db842bb39bc66792c8be66437b4c monitors=2 restart=deny cleanup=1 retractions=0",
    ),
    (
        "resource.replay",
        "blake3:9a1201d7ea1f6c14310ba4b4cc36aa9ec889664b53d68ef327a66b6deb4cefec blake3:9a1201d7ea1f6c14310ba4b4cc36aa9ec889664b53d68ef327a66b6deb4cefec pass",
    ),
    (
        "resource.gate",
        "blake3:69ba7b841b4d566226a7cd2b1270df3e0eeebdf266ebb49c01a90ad6a555fe41 pass Some(\"deny\") 2 2 1 []",
    ),
    (
        "resource.summary",
        "service supervision report ref=blake3:9a1201d7ea1f6c14310ba4b4cc36aa9ec889664b53d68ef327a66b6deb4cefec suite=blake3:f3643d30fd19b786be67362642931760a3671a8131db182fd60d759aff94ff96 monitors=2 restart=deny cleanup=1 retractions=5",
    ),
    (
        "authority.replay",
        "blake3:7fa4f8017a699b2f9885c71de414a190e3be667f40206dfe9737d491f4851c71 blake3:7fa4f8017a699b2f9885c71de414a190e3be667f40206dfe9737d491f4851c71 pass",
    ),
    (
        "authority.gate",
        "blake3:5cec6eb69670247ec9642ff49e9c56ff9c52992905ae51d3d769a6dc7e65cf8d pass Some(\"deny\") 2 2 1 []",
    ),
    (
        "authority.summary",
        "service supervision report ref=blake3:7fa4f8017a699b2f9885c71de414a190e3be667f40206dfe9737d491f4851c71 suite=blake3:d03f45bb681727a86ba360d6b58ffafc02d12d0289b13e6e1e806aaaf9fe5d8e monitors=2 restart=deny cleanup=1 retractions=5",
    ),
    (
        "backoff.replay",
        "blake3:078145766c3b4f7e6540d86c87907254c0786072477840a8422a8817f7396478 blake3:078145766c3b4f7e6540d86c87907254c0786072477840a8422a8817f7396478 pass",
    ),
    (
        "backoff.gate",
        "blake3:e3c39e44304a71c9196781b1f09fda0f3c1b2a6c611f7ea8f23bed56f142d55e pass Some(\"backoff\") 1 2 0 []",
    ),
    (
        "backoff.summary",
        "service supervision report ref=blake3:078145766c3b4f7e6540d86c87907254c0786072477840a8422a8817f7396478 suite=blake3:bd86b669658df3d1ef049bf7838c5554f760ca1919a4d2dc67724c093e69509e monitors=2 restart=backoff cleanup=0 retractions=0",
    ),
    ("tampered.monitor.report", "blake3:392bea7d0390fe600d2897bd2f0e7376711d474a9c10d57eaf6fd0fd9a683fb9"),
    (
        "tampered.monitor.replay",
        "invalid harness artifact: service supervision replay divergence: expected blake3:392bea7d0390fe600d2897bd2f0e7376711d474a9c10d57eaf6fd0fd9a683fb9, got blake3:03339ecf481e398082067e63a16cab772268662c07a8c51d33229880f3d2d8dc",
    ),
    (
        "tampered.monitor.gate",
        "blake3:d67bb3597e0f9ecb351662d255b8ddbf4d5366cbb6bd39279167f5cb8fc8a9b8 deny Some(\"deny\") 2 2 1 [\"service supervision gate replay failed: invalid harness artifact: service supervision replay divergence: expected blake3:392bea7d0390fe600d2897bd2f0e7376711d474a9c10d57eaf6fd0fd9a683fb9, got blake3:03339ecf481e398082067e63a16cab772268662c07a8c51d33229880f3d2d8dc\"]",
    ),
    (
        "tampered.monitor.gate.receipt",
        "blake3:d67bb3597e0f9ecb351662d255b8ddbf4d5366cbb6bd39279167f5cb8fc8a9b8",
    ),
    ("tampered.cleanup.report", "blake3:df622cd54b33545bae2a84b6e542c0a67c5da12045f05b329d7353640232eb3b"),
    (
        "tampered.cleanup.replay",
        "invalid harness artifact: service supervision replay divergence: expected blake3:df622cd54b33545bae2a84b6e542c0a67c5da12045f05b329d7353640232eb3b, got blake3:03339ecf481e398082067e63a16cab772268662c07a8c51d33229880f3d2d8dc",
    ),
    (
        "tampered.cleanup.gate",
        "blake3:efec845b20b9e0e93e1bb04165b78f3353c6a7cf4d71375219acb380f8c81da6 deny Some(\"deny\") 2 2 1 [\"service supervision gate replay failed: invalid harness artifact: service supervision replay divergence: expected blake3:df622cd54b33545bae2a84b6e542c0a67c5da12045f05b329d7353640232eb3b, got blake3:03339ecf481e398082067e63a16cab772268662c07a8c51d33229880f3d2d8dc\"]",
    ),
    (
        "tampered.cleanup.gate.receipt",
        "blake3:efec845b20b9e0e93e1bb04165b78f3353c6a7cf4d71375219acb380f8c81da6",
    ),
    ("tampered.empty.report", "blake3:b3c209284cdaf999fd57c3a158d7f2b0e111c79fda05b565c06b620bec2a8a14"),
    (
        "tampered.empty.gate",
        "blake3:f3c7dc6458a896e8459e544066dbb16fe3ea07b2da941781d1911c803a53e18f deny None 0 2 1 [\"service supervision gate replay failed: invalid harness artifact: service supervision replay divergence: expected blake3:b3c209284cdaf999fd57c3a158d7f2b0e111c79fda05b565c06b620bec2a8a14, got blake3:03339ecf481e398082067e63a16cab772268662c07a8c51d33229880f3d2d8dc\", \"service supervision gate requires a failure marker\", \"service supervision gate requires status evidence\", \"service supervision gate requires lifecycle receipt evidence\", \"service supervision gate requires restart decision evidence\"]",
    ),
    (
        "tampered.empty.gate.receipt",
        "blake3:f3c7dc6458a896e8459e544066dbb16fe3ea07b2da941781d1911c803a53e18f",
    ),
    (
        "tampered.empty.summary",
        "service supervision report ref=blake3:b3c209284cdaf999fd57c3a158d7f2b0e111c79fda05b565c06b620bec2a8a14 suite=blake3:09ccbf6494d8cafacf098cb0897a79e6e8a57c72de02fc20080dbfb6a439278e monitors=2 restart=none cleanup=1 retractions=5",
    ),
    ("err.owned_state.label", "invalid harness artifact: expected <service-owned-state-v1 ...>"),
    ("err.report.label", "invalid harness artifact: expected <service-supervision-report-v1 ...>"),
    (
        "err.gate_receipt.label",
        "invalid harness artifact: expected <service-supervision-gate-receipt-v1 ...>",
    ),
    ("err.suite.label", "invalid harness artifact: expected <service-supervision-suite-v1 ...>"),
    ("err.gate.label", "invalid harness artifact: expected <service-supervision-report-v1 ...>"),
    ("err.replay.label", "invalid harness artifact: expected <service-supervision-report-v1 ...>"),
    ("err.summary.label", "invalid harness artifact: expected <service-supervision-report-v1 ...>"),
    (
        "err.owned_state.service_id",
        "invalid harness artifact: expected svc: service id for service owned-state service id, got web",
    ),
    (
        "err.owned_state.ref",
        "invalid harness artifact: expected canonical content ref for service observer ref, got blake3:short: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:short",
    ),
    (
        "err.owned_state.other_manifest",
        "blake3:4f24221d36aa577e8d04711e1041d0c372771aa051af1e35aa0d0a1d7e056683",
    ),
    ("err.suite.mismatched", "blake3:263f4018069d9ea5452db9cfe52ce99b11957c855aa27daba87b4e447a6cc5af"),
    (
        "err.suite.manifest_mismatch",
        "invalid harness artifact: owned state manifest ref must match manifest",
    ),
    (
        "err.suite.service_mismatch",
        "invalid harness artifact: owned state service id must match manifest service id",
    ),
    (
        "err.suite.negative_step",
        "invalid harness artifact: u64 out of range for logical-step: The value -1 is out of range",
    ),
    (
        "err.suite.schema",
        "invalid harness artifact: expected molten.service.supervision-suite.v1 for service supervision suite schema, got molten.wrong.v1",
    ),
    (
        "err.suite.checks",
        "invalid harness artifact: missing passing check logical-supervision-only for service supervision suite",
    ),
    ("err.suite.string_attempt", "invalid harness artifact: expected u64 for restart-attempt"),
    (
        "err.suite.monitor_bound",
        "invalid harness artifact: service supervision monitors count 4097 exceeds bound 4096",
    ),
    (
        "err.suite.evidence_ref",
        "invalid harness artifact: expected canonical content ref for service supervision authority ref, got nope: invalid harness artifact: content ref must start with blake3:, got nope",
    ),
];
