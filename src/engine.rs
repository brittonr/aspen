pub use molten_engine_shell::*;

pub fn run_vat_replay_fixture() -> crate::failures::Result<VatReplayFixture> {
    let generic_pass = crate::playback::verify_fixture_value(crate::playback::ReplayFixtureVariant::Baseline)?;
    let generic_deny =
        crate::playback::verify_fixture_value(crate::playback::ReplayFixtureVariant::ChangedEffectResponse)?;
    run_vat_replay_fixture_with_generic_receipts(generic_pass.value, generic_deny.value, generic_deny.first_divergence)
}

#[cfg(test)]
mod tests {
    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn vat_replay_fixture_ref_matches_pre_extraction_capture() {
        let replay = super::run_vat_replay_fixture().expect("replay fixture");
        assert_eq!(replay.fixture_ref, "blake3:43213e5023106e79fb5073705d1370b6a8bdbf416425e345d47d61ba2e427bbf");
        assert_eq!(replay.receipts.len(), 6);
        let rendered = crate::codec::to_text(&replay.value).expect("render replay fixture");
        assert!(rendered.contains("vat-replay-receipt-v1"));
        assert!(rendered.contains("deterministic-replay-verify-v1"));
        assert!(rendered.contains("deterministic-first-divergence-v1"));
        assert!(rendered.contains("evidence-only-debugging-surface"));
        assert!(rendered.contains("deterministic-replay-identical-trace-and-state"));
        assert!(rendered.contains("first-divergence-input"));
        assert!(rendered.contains("first-divergence-effect-response"));
        assert!(rendered.contains("first-divergence-effect-request"));
        assert!(rendered.contains("first-divergence-policy-decision"));
        assert!(rendered.contains("first-divergence-state-hash"));
        assert!(rendered.contains("logical-clock-response-stable"));
        assert!(rendered.contains("seeded-random-response-stable"));
        assert!(rendered.contains("replay-profile-denies-real-external-effects"));
    }
}
