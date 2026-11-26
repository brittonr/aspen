//! Byte parity with the `molten` shell before extraction.
//!
//! Every ref below was computed by the shell's `IOValue` implementation of the same scenario before
//! the code moved into this kernel; a changed ref is a bug in the port, never a value to update.

use molten_preserves_core::fault::*;

use super::cases::*;
use super::*;

/// `(label, prior state ref, next state ref, transition ref, decision)`.
const TRANSITIONS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "init",
        "blake3:35636ba4244bac1a612835651eff2d09cee2dac4fd5f77ffe6b8331c834dfa8d",
        "blake3:e4a87367daa5a04e09aa806e0763f4f911ed038edc4baf3a67694448b1368cd3",
        "blake3:abcd5329bdb7c79cef498fda4d70917bb5677b07e9b0b6f6b2e2c5268fae110f",
        "pass",
    ),
    (
        "startup",
        "blake3:e4a87367daa5a04e09aa806e0763f4f911ed038edc4baf3a67694448b1368cd3",
        "blake3:66968c5277084b4eecdea4b7fde8ce4a1154dd905a08b52fecb1b2e87b1ec526",
        "blake3:0742ba6a57f7b73f5f449ec516ba5e8b8fbf8770b3660e3801a01927ac049dda",
        "pass",
    ),
    (
        "acquire",
        "blake3:66968c5277084b4eecdea4b7fde8ce4a1154dd905a08b52fecb1b2e87b1ec526",
        "blake3:50c4e2bd2eab35dc1aedfc292df74c16a94c797afbd89649fa16ecb5c20f9611",
        "blake3:43ca27df8b7cfe09d4f65ce99909f96ef35435d5af6350a79e38998b3d1cdcaf",
        "pass",
    ),
    (
        "acquire-missing-lock",
        "blake3:66968c5277084b4eecdea4b7fde8ce4a1154dd905a08b52fecb1b2e87b1ec526",
        "blake3:66968c5277084b4eecdea4b7fde8ce4a1154dd905a08b52fecb1b2e87b1ec526",
        "blake3:6fa3c05fe0fe74b5a689cb44694b70bbea70710b0fb3ddd5b966ba077696d31c",
        "deny",
    ),
    (
        "serve",
        "blake3:50c4e2bd2eab35dc1aedfc292df74c16a94c797afbd89649fa16ecb5c20f9611",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:2e07b975afd879015f24b7e91c4afad607d40bdcb8e6028c6455e4b5bf993c2e",
        "pass",
    ),
    (
        "serve-without-startup",
        "blake3:1c5f0056ea175b7a24119709545770936dc61360e8afa94d208ea0cba45db81e",
        "blake3:1c5f0056ea175b7a24119709545770936dc61360e8afa94d208ea0cba45db81e",
        "blake3:30221d7d247fb2d9c9ec127e4cf243460fb6779480e95e485625d3ff3f185964",
        "deny",
    ),
    (
        "heartbeat",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:96016056ba0bf8ca4d23fe9833c7ce753ab4bb1462b0282c4c8784e9a381cff8",
        "blake3:d8032ad30d9c570eef669b19a6e6d2d511f63d984538d61b15b2beedbca3d402",
        "pass",
    ),
    (
        "shutdown",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:b50e4e8463cac331cf38d16f53eaf96d5af3a8802e0ad09d063b2b2a53364920",
        "blake3:621f3dafd1c672723573d8568202dfa151e188775886efd63aa4fe07d1bfa143",
        "pass",
    ),
    (
        "drain",
        "blake3:b50e4e8463cac331cf38d16f53eaf96d5af3a8802e0ad09d063b2b2a53364920",
        "blake3:2fef783c14539f970d5a8716b7f3eaa4c1ed6229a445fc4f622fbbe550d58954",
        "blake3:ad1344d5e04167892663ae9ca11c6d273f212554db571d1bf3cbac2efd55afe2",
        "pass",
    ),
    (
        "duplicate",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:1848bb8d8c81185bedc3bf8653df276a428d452b820b25dc2dd959315b980118",
        "deny",
    ),
    (
        "stale-detected-unobserved",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:f1c80f2c0f9ffb7b7da0ce1a4e245bb85a36b43f0ee4d57cb3222bb7f0de277f",
        "deny",
    ),
    (
        "stale-recover",
        "blake3:7f09bd9f4e7e4407ae7d53183e2d4f65b69cf0614dca415f77a426d3c139fd80",
        "blake3:c283046b4e2d645e29f684f50680ebccd43d9338cc43b4edd9f8268131807e60",
        "blake3:a5b1c53a539d06d8fb67068d176b9e779aa696c42ef7d333969f03bfa78d36bc",
        "pass",
    ),
    (
        "restart",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:292df648c6e162a0d4b0efe29661db0a4cb2d6dca1e811f8c0f384d80d9caf42",
        "blake3:f62eabf9f808eaad19fe9b82699ae8a1e709c42a123bb00cce4d63492f725176",
        "pass",
    ),
    (
        "stop",
        "blake3:2fef783c14539f970d5a8716b7f3eaa4c1ed6229a445fc4f622fbbe550d58954",
        "blake3:2fef783c14539f970d5a8716b7f3eaa4c1ed6229a445fc4f622fbbe550d58954",
        "blake3:73ade3a63992d425fb2ae413618b2d3c3992d72a83a3fd7e86591b7d7d7533b8",
        "pass",
    ),
    (
        "failure",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:3fb27e433ded734a9173646530f2fedd020602eede1d139062d5bfc9e3ac833b",
        "blake3:68c8aa214a30650d858559e00a4e88781f33ce302efd0bb440658b1c58def6c3",
        "pass",
    ),
    (
        "illegal",
        "blake3:e4a87367daa5a04e09aa806e0763f4f911ed038edc4baf3a67694448b1368cd3",
        "blake3:e4a87367daa5a04e09aa806e0763f4f911ed038edc4baf3a67694448b1368cd3",
        "blake3:8ead73192ec5076f0d42f73b30ae4b6e3c6518c64f0390a977f572f3ac12d7e0",
        "deny",
    ),
    (
        "heartbeat-timeout",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:8496621ad8a33bbdae03073521fe545be79947d576b7f97a4502fd5c2a014152",
        "deny",
    ),
    (
        "shutdown-missing-ref",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:c7f55b64b7fb9dd17dcc18866df327299966594bf8e57611f49740fe5b7c227d",
        "deny",
    ),
    (
        "drain-bound",
        "blake3:b50e4e8463cac331cf38d16f53eaf96d5af3a8802e0ad09d063b2b2a53364920",
        "blake3:b50e4e8463cac331cf38d16f53eaf96d5af3a8802e0ad09d063b2b2a53364920",
        "blake3:565e12194599ca52272b018665c0c793db7967e55f2857e57a6be88b405426cc",
        "deny",
    ),
    (
        "stale-detected",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:7f09bd9f4e7e4407ae7d53183e2d4f65b69cf0614dca415f77a426d3c139fd80",
        "blake3:0f79d53ab59df79ef5cfe49e377403fcf671d70adfce3ee99f1c3166e4e90b94",
        "pass",
    ),
    (
        "stale-recover-missing-policy",
        "blake3:7f09bd9f4e7e4407ae7d53183e2d4f65b69cf0614dca415f77a426d3c139fd80",
        "blake3:7f09bd9f4e7e4407ae7d53183e2d4f65b69cf0614dca415f77a426d3c139fd80",
        "blake3:556e3d639fa5bd9aa0c5ee8e2d7243a66d7d1e9e8824dc4a8c34ce4bf6239fcb",
        "deny",
    ),
    (
        "restart-exhausted",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:fb07d5d41e8d821758688c23926433534f95afb49e70bc339524ccc0dc81a5a5",
        "deny",
    ),
    (
        "restart-missing-policy",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:9eaa94c3befe5d9fe76a3e9efd8ed1edfe5e932709c0f91db3499321044bfa86",
        "deny",
    ),
    (
        "duplicate-flag",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:07f8f31673adbb4321cabc585d374209af62b9ac8b62ea80febe02d0d41053ec",
        "blake3:5cf7f075e992d805d3088cf4b75cb50a0ddc15be1ab992e327c7ae1e0e6fd89c",
        "deny",
    ),
    (
        "serve-bare",
        "blake3:d24c46f4c6015c8a7c971ab2a5d08fd0b949a0a4e83963610342834affc4736e",
        "blake3:d24c46f4c6015c8a7c971ab2a5d08fd0b949a0a4e83963610342834affc4736e",
        "blake3:b804d4c11153746e3190767e06d9879d8500c47c28a0d92f64a30324daaf7362",
        "deny",
    ),
];

/// `(label, shell failure message)` of every input the validators reject.
const REJECTIONS: &[(&str, &str)] = &[
    ("bad-state", "unsupported service FSM state bogus"),
    ("bad-event", "unsupported service FSM event bogus"),
    (
        "bad-state-ref",
        "invalid service FSM state ref blake3:short: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:short",
    ),
    (
        "bad-authority",
        "invalid service FSM authority ref sha256:nope: invalid harness artifact: content ref must start with blake3:, got sha256:nope",
    ),
    ("too-many-policy", "service FSM policy ref count 129 exceeds maximum 128"),
    (
        "bad-shutdown",
        "invalid service FSM shutdown ref : invalid harness artifact: content ref must start with blake3:, got ",
    ),
];

// r[verify molten.node_runtime.service_fsm_receipts]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_transition_keeps_its_captured_refs_and_decision() {
    let cases = transitions();
    assert_eq!(cases.len(), TRANSITIONS.len());
    for ((label, state, event), (expected_label, prior, next, transition_ref, decision)) in
        cases.iter().zip(TRANSITIONS)
    {
        assert_eq!(label, expected_label);
        let transition = evaluate_transition(state, event).expect(label);
        assert_eq!(transition.prior_state_ref, *prior, "{label} prior state");
        assert_eq!(transition.next_state_ref, *next, "{label} next state");
        assert_eq!(transition.transition_ref, *transition_ref, "{label} transition");
        assert_eq!(transition.decision, *decision, "{label} decision");
        assert_eq!(molten_preserves_core::build::canonical_hash(&transition.value), *transition_ref, "{label} value");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_rejection_keeps_its_captured_shell_message_and_class() {
    let cases = rejections();
    assert_eq!(cases.len(), REJECTIONS.len());
    for ((label, state, event), (expected_label, message)) in cases.iter().zip(REJECTIONS) {
        assert_eq!(label, expected_label);
        let error = evaluate_transition(state, event).expect_err(label);
        assert_eq!(error.failure_kind(), FailureKind::InvalidHarness, "{label} class");
        assert_eq!(error.to_string(), *message, "{label} message");
    }
}
