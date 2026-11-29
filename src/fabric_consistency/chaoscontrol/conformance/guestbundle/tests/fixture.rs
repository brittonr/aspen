//! The committed real guest-execution fixture: a byte-exact copy of the interpreted members of
//! ChaosControl #19 campaign `z1-process-restart-085740` (Aspen `c7648afb3`, closure R2), its
//! signed bundle and trust record, and the R2 and Q2 closure manifests.

type GuestInputs = super::super::GuestInputs;

pub(super) const EXECUTION_REF: &str = "blake3:d1ce16359a41ac520722d768dc9edac1affbaed8e1b40010c10ac20d106157ab";
/// The receipt the real CLI stored for this campaign on the campaign host (see the change's
/// 2026-11-29 guest-execution import evidence); the pure core must reproduce it byte for byte.
pub(super) const RECEIPT_REF: &str = "blake3:19ea2baf805b942aea497b3a2d29cda747ee84e9f791a700bc06069ae5c9f765";
pub(super) const Q2_MANIFEST_REF: &str = "blake3:33e7e627a29d2e5a1874eff9b84e9f007b0340248f99041595a43b7d2d68e5b6";
pub(super) const Q2_EXECUTABLE_REF: &str = "blake3:28626f13374f12ff1857cbee488ff345a4a333d8d6152654b8be3abd2d9a5ab0";

macro_rules! fixture {
    ($path:literal) => {
        include_str!(concat!("../../../../../../tests/fixtures/chaoscontrol-guest/", $path)).to_owned()
    };
}

pub(super) fn real_inputs() -> GuestInputs {
    let mut members = std::collections::BTreeMap::new();
    members.insert("run-config".to_owned(), fixture!("z1-process-restart-085740/bundle/run/run-config.json"));
    members.insert("observations".to_owned(), fixture!("z1-process-restart-085740/bundle/run/observations.json"));
    members.insert("drains".to_owned(), fixture!("z1-process-restart-085740/bundle/run/drains.json"));
    members.insert("fault-schedule".to_owned(), fixture!("z1-process-restart-085740/bundle/run/fault-schedule.json"));
    members.insert("fault-outcomes".to_owned(), fixture!("z1-process-restart-085740/bundle/run/fault-outcomes.json"));
    GuestInputs {
        expected: fixture!("z1-process-restart-085740/expected.json"),
        closure_manifest: fixture!("closures/r2/manifest.json"),
        closure_signature: fixture!("closures/r2/manifest.sig"),
        closure_public_key: fixture!("closures/r2/signing-key.pub"),
        trust: fixture!("z1-process-restart-085740/bundle/inputs/trust.json"),
        trust_signature: fixture!("z1-process-restart-085740/bundle/inputs/trust.json.sig"),
        bundle: fixture!("z1-process-restart-085740/bundle/bundle.json"),
        bundle_signature: fixture!("z1-process-restart-085740/bundle/bundle.json.sig"),
        sources: fixture!("z1-process-restart-085740/bundle/inputs/sources.json"),
        members,
        replay_verdict: None,
    }
}

/// The Q2 mutant's closure (`Durability::None`), which the R2 campaign did not run.
pub(super) fn with_q2_closure(inputs: &mut GuestInputs) {
    inputs.closure_manifest = fixture!("closures/q2/manifest.json");
    inputs.closure_signature = fixture!("closures/q2/manifest.sig");
    inputs.closure_public_key = fixture!("closures/q2/signing-key.pub");
}
