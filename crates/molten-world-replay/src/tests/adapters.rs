use std::collections::BTreeMap;

use molten_core::world_replay::*;

use super::super::*;
use super::fixture::*;
use super::ports::*;

#[test]
fn export_uses_exact_declared_members_without_transport_identity_claims() {
    let fixture = fixture(WorldReplayProfileKind::Logical);
    let payloads = payloads(&fixture.request.capsule);
    let mut exchange = Exchange::default();
    let outcome = export_world_replay_capsule(&fixture.request, &payloads, &mut exchange).expect("capsule export");

    assert_eq!(outcome.observations.len(), fixture.request.capsule.members.len());
    assert_eq!(exchange.exported, fixture.request.capsule.members.len());
    assert!(outcome.observations.iter().all(|item| item.locator_hint.starts_with("detached:")));
    let locators = outcome
        .observations
        .iter()
        .map(|item| (item.object_ref.clone(), item.locator_hint.clone()))
        .collect::<BTreeMap<_, _>>();
    let fetched = fetch_world_replay_capsule(&fixture.request, &locators, &mut exchange).expect("capsule fetch");
    assert_eq!(fetched.len(), fixture.request.capsule.members.len());
}

#[test]
fn sealed_reproduction_member_with_enforces_report_kind_protection_and_identity() {
    struct StaticParser(ParsedSealedReproBundle);

    impl SealedReproBundleParser for StaticParser {
        fn parse_repro_bundle(
            &self,
            _bundle_value: &preserves::IOValue,
        ) -> molten_node_host::error::Result<ParsedSealedReproBundle> {
            Ok(self.0.clone())
        }
    }

    let bundle_value = molten_preserves_shell::record("sealed-repro-bundle-v1", vec![molten_preserves_shell::string(
        "report-fixture",
    )]);
    let canonical = molten_preserves_shell::canonical_bytes(&bundle_value).expect("canonical bytes");
    let bundle_ref = molten_preserves_shell::content_ref_from_bytes(&canonical);

    let public_parser = StaticParser(ParsedSealedReproBundle {
        kind: SealedReproBundleKind::Report,
        bundle_ref: bundle_ref.clone(),
        loss_classification: None,
        private_bundle_profile_ref: None,
    });
    let (member, payload) =
        world_replay_sealed_reproduction_member_with(&bundle_value, &public_parser).expect("public bundle");
    assert_eq!(member.object_ref, bundle_ref);
    assert_eq!(member.object_ref, payload.object_ref);
    assert_eq!(member.codec, WorldReplayMemberCodec::SealedReproductionBundleV1);
    assert_eq!(member.protection, WorldReplayMemberProtection::Public);

    let descriptor_ref = digest("private-bundle-profile");
    let ciphertext_parser = StaticParser(ParsedSealedReproBundle {
        kind: SealedReproBundleKind::Report,
        bundle_ref: bundle_ref.clone(),
        loss_classification: Some("requires-reveal".to_string()),
        private_bundle_profile_ref: Some(descriptor_ref.clone()),
    });
    let (ciphertext_member, _) =
        world_replay_sealed_reproduction_member_with(&bundle_value, &ciphertext_parser).expect("ciphertext bundle");
    assert_eq!(ciphertext_member.protection, WorldReplayMemberProtection::Ciphertext { descriptor_ref });

    let failure_parser = StaticParser(ParsedSealedReproBundle {
        kind: SealedReproBundleKind::Failure,
        bundle_ref: bundle_ref.clone(),
        loss_classification: None,
        private_bundle_profile_ref: None,
    });
    world_replay_sealed_reproduction_member_with(&bundle_value, &failure_parser)
        .expect_err("failure reproduction bundles are denied");

    let diagnostic_parser = StaticParser(ParsedSealedReproBundle {
        kind: SealedReproBundleKind::Report,
        bundle_ref: bundle_ref.clone(),
        loss_classification: Some("diagnostic-only".to_string()),
        private_bundle_profile_ref: None,
    });
    world_replay_sealed_reproduction_member_with(&bundle_value, &diagnostic_parser)
        .expect_err("diagnostic-only reproduction bundles are denied");

    let mismatched_parser = StaticParser(ParsedSealedReproBundle {
        kind: SealedReproBundleKind::Report,
        bundle_ref: digest("wrong-bundle-ref"),
        loss_classification: None,
        private_bundle_profile_ref: None,
    });
    world_replay_sealed_reproduction_member_with(&bundle_value, &mismatched_parser)
        .expect_err("mismatched bundle ref is denied");
}

#[test]
fn the_trace_member_binds_the_trace_to_its_exact_record_bytes() {
    // r[verify molten.world_commit.replay_sealed_observation_and_full_comparison]
    let fixture = fixture(WorldReplayProfileKind::Logical);
    let trace = &fixture.request.trace;
    let record = canonical_world_transition_trace(trace).expect("trace record");
    let (member, payload) = world_replay_trace_member(trace, &record).expect("bound trace member");
    assert_eq!(member.object_ref, trace.trace_ref);
    assert_eq!(member.roles, vec![WorldReplayCapsuleMemberRole::Trace]);
    assert_eq!(payload.bytes, record.bytes);

    let mut other = trace.clone();
    other.steps[0].input.input_ref = digest("another-transition-input");
    other.trace_ref = identify_world_transition_trace(&other).expect("other trace identity");
    let other_record = canonical_world_transition_trace(&other).expect("other trace record");
    let error = world_replay_trace_member(trace, &other_record).expect_err("another trace's record is denied");
    assert!(error.to_string().contains("do not encode the trace"), "{error}");

    let mut spliced = record.clone();
    spliced.bytes = other_record.bytes.clone();
    let error = world_replay_trace_member(trace, &spliced).expect_err("spliced bytes are denied");
    assert!(error.to_string().contains("do not encode the trace"), "{error}");

    let mut stale = other.clone();
    stale.trace_ref = trace.trace_ref.clone();
    world_replay_trace_member(&stale, &record).expect_err("a trace whose ref names another trace is denied");
}
