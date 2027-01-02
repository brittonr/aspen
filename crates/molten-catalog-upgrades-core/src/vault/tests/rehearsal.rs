//! The confidentiality fixture, completed with the retention receipt and tombstone the root
//! crate's retention store issued for its secret, pinned record by record.

use molten_retention_core::holds::verdict::*;
use molten_retention_core::vocab::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The reference index the root retention store held for the fixture secret.
const INDEX_REF: &str = "blake3:cb34951c3814544ae87df7e3b76013b16db7e4355b73aa0c624f98bd4d3ed431";
const REPORT_REF: &str = "blake3:0ac6a1347ed145e6bc57d2679f5eb9083bdd81c16907cd8fbf7f17a5732d3d79";

/// Every record value of the fixture run, in emission order.
const EVIDENCE_REFS: [&str; 23] = [
    "blake3:efc5e06021a67d0f9d57d329b84b62df7287ae467d59e0e868038795332bf8e5",
    "blake3:bbba42ebb8105be8b1ca4695bbeef791455bdb15e1cf71b32f3a9cea4f7af37b",
    "blake3:5c30aa5a5a51f9a89800e18db8f6e9b30263149f10818028ceaf3e9a37538fbb",
    "blake3:732fa68f70ff6df0fd58324a57095ae70737db48a67eb2811ffd5b3c3ba95772",
    "blake3:3832e692e1b98e1d9bd991f0f240f00f383ae3e1ec453941d202d250f13e0664",
    "blake3:59fa32a0bdcb12f27597a8d2884d58d7f06168c3c88367b5808be1826eaed0e8",
    "blake3:8e81106d5ff697d1cb346dae01d8686d0de0133d4fa2ebca9db339bb55ba9419",
    "blake3:f110e0a20053247a9c6cc7a7dc577b0c3e62e914f78a9fdc8b926287a9b85dd5",
    "blake3:1385fd383e3670e685cce555699e5684c68780a57f960a4c3995949c3bc738a4",
    "blake3:5268c6e41f08b1884dca6d12ffa5a7dac492703fb1f1a25d5f63b1954b23ee6e",
    "blake3:15c2e2ccd4bc8692488530d8333b451b3837d32fe65375a4168953a4b350e2dd",
    "blake3:f5944aea84543283de5cd9725a956b65804b16a892c7127b547aeb08e70ac1ae",
    "blake3:28bb68518c8e0b3eb01b87112980d1250aefabc858ee42df6fcb1d122e08ff84",
    "blake3:7dc46553ce80652a43d67803e17d10ca79c8bc44917d9bab53186df5f08376a0",
    "blake3:1e630a65b5eede888518a25d97921a05e0722d66e1449f33b696cd9867195aad",
    "blake3:1e911385e4f9b7d077f84ca9a6d9c0ad5cc6f9e1beeed79add931803eb4d9970",
    "blake3:509de5550770eb5e4a7b47957e2838eb5ca840a8be8b91c31f3b8462774dac99",
    "blake3:fa9b63b3c18b938dc9b0a4b3ef1a397aedab04bf5c50c62e5e4360e472a7bdbb",
    "blake3:567438148141ef358abec54500a4cb650c3c682b90f9bbed4405ac9f2485078c",
    "blake3:5d4165fb50b1ed4fd40bf85a3f6b2e5bf0b2548df79a436bfe7cfcac754c1b47",
    "blake3:36a7a9c1ff3932f84cd4dd98020b3ebd88ccd9e14cb99a13f72eca978c9e25b4",
    "blake3:f7d01cea8155948a71577abec9094f9f5fdc343a828c3cbcb20b3d9a81366cbe",
    REPORT_REF,
];

/// The passing redact receipt and its tombstone, as the root retention store issued them.
pub(super) fn retention(fixture: &SecretsFixture) -> (Receipt, Tombstone) {
    let receipt = molten_retention_core::holds::verdict::build_receipt(ReceiptBuildInput {
        decision: "pass",
        action: ACTION_REDACT,
        object_ref: &fixture.secret.secret_ref,
        object_kind: "secret-ref",
        retention_class: CLASS_PRIVATE_SECRET_REF,
        requester_ref: &fixture.requester_ref,
        index_ref: INDEX_REF,
        pin_refs: &[],
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &fixture.policy_refs,
        evidence_refs: &fixture.evidence_refs,
        tombstone_ref: None,
        diagnostics: &[],
    })
    .expect("retention receipt");
    let tombstone = molten_retention_core::holds::verdict::build_tombstone(TombstoneBuildInput {
        object_ref: &fixture.secret.secret_ref,
        object_kind: "secret-ref",
        retention_class: CLASS_PRIVATE_SECRET_REF,
        action: ACTION_REDACT,
        receipt_ref: &receipt.receipt_ref,
        policy_refs: &fixture.policy_refs,
        evidence_refs: &fixture.evidence_refs,
    })
    .expect("retention tombstone");
    assert_eq!(receipt.decision, "pass");
    assert_eq!(tombstone.object_ref, fixture.secret.secret_ref);
    (receipt, tombstone)
}

pub(super) fn fixture_run() -> SecretsFixtureRun {
    let fixture = secrets_fixture().expect("fixture");
    let (receipt, tombstone) = retention(&fixture);
    complete_secrets_fixture(fixture, &receipt, &tombstone).expect("fixture run")
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn fixture_records_match_the_pre_extraction_fixture() {
    let run = fixture_run();
    let refs = run.evidence_values.iter().map(hash).collect::<Vec<_>>();
    assert_eq!(refs, EVIDENCE_REFS);
    assert_eq!((run.report_ref.as_str(), hash(&run.value)), (REPORT_REF, REPORT_REF.to_string()));
    let labels = fixture_field_labels().expect("labels");
    assert_eq!(labels.iter().map(|label| label.label_ref.as_str()).collect::<Vec<_>>(), EVIDENCE_REFS[..9]);
    let expected = format!(
        "secrets fixture decision=pass secret={} encrypted={} plaintext=redacted ref={REPORT_REF}",
        EVIDENCE_REFS[9], EVIDENCE_REFS[10]
    );
    assert_eq!(fixture_report_summary(&run.value).expect("summary"), expected);
    let private_bundle = "blake3:fca799ed0982c467f53f73c5d19a526d558b37c0d5e1a8812d216c50b08acf72";
    assert_eq!(run.private_bundle.profile_ref, private_bundle);
    assert_eq!(run.cleanup.tombstone_ref, EVIDENCE_REFS[21]);
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn fixture_decisions_deny_without_authority_and_pass_with_it() {
    let run = fixture_run();
    let decisions = [
        run.reveal_denied.decision.as_str(),
        run.reveal_pass.decision.as_str(),
        run.decrypt_denied.decision.as_str(),
        run.decrypt_pass.decision.as_str(),
        run.replay.decision.as_str(),
        run.cleanup.decision.as_str(),
    ];
    assert_eq!(decisions, ["deny", "pass", "deny", "pass", "pass", "pass"]);
    assert_eq!((run.reveal_denied.plaintext_ref.as_deref(), run.cleanup.retention_refs.len()), (None, 1));
    assert!(run.reveal_denied.diagnostics.join(";").contains("authority"));
    assert!(run.decrypt_denied.diagnostics.join(";").contains("encrypted refs alone are not authority"));
    assert_eq!(run.decrypt_pass.commitment_ref, run.encrypted.commitment_ref);
    assert_eq!(
        (run.private_bundle.transform_receipt_ref, run.private_bundle.is_gate_preserving),
        (run.transform.receipt_ref, true)
    );
}
