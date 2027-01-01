use molten_core::world_replay::*;

use super::super::*;
use super::fixture::*;
use super::ports::*;

#[test]
fn logical_playback_uses_ports_and_emits_bounded_receipts() {
    // r[verify molten.world_replay.transition_chain]
    // r[verify molten.world_replay.receipts]
    let fixture = harness(PlaybackProfileKind::Logical);
    let mut materialization = Materialization::default();
    let mut restore = Restore::default();
    let mut admission = Admission { allowed: true };
    let mut transitions = Transitions::for_fixture(&fixture);
    let mut capture = Capture::from_fixture(&fixture);
    let mut receipts = Receipts::default();
    let outcome = execute_harness(
        &fixture,
        &mut materialization,
        &mut restore,
        &mut admission,
        &mut transitions,
        &mut capture,
        &mut receipts,
    )
    .expect("logical replay");

    assert_eq!(outcome.receipt.decision, PlaybackReceiptDecision::Replayed);
    assert_eq!(outcome.receipt.horizon, EXPECTED_TRANSITIONS);
    assert_eq!(transitions.positions, vec![0, 1]);
    assert_eq!(restore.logical_calls, 1);
    assert_eq!(restore.opaque_calls, 0);
    assert_eq!(materialization.members, fixture.request.capsule.members.len());
    assert_eq!(
        fixture
            .request
            .capsule
            .members
            .iter()
            .map(|member| member.object_ref.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        fixture.request.capsule.members.len()
    );
    assert!(outcome.divergence_record.is_none());
    assert!(receipts.kinds.contains(&WORLD_REPLAY_RECEIPT_RECORD));
}

#[test]
fn current_authority_denial_emits_receipt_before_transition_execution() {
    // r[verify molten.world_replay.execution_boundary]
    let fixture = harness(PlaybackProfileKind::Logical);
    let mut materialization = Materialization::default();
    let mut restore = Restore::default();
    let mut admission = Admission { allowed: false };
    let mut transitions = Transitions::for_fixture(&fixture);
    let mut capture = Capture::from_fixture(&fixture);
    let mut receipts = Receipts::default();
    let outcome = execute_harness(
        &fixture,
        &mut materialization,
        &mut restore,
        &mut admission,
        &mut transitions,
        &mut capture,
        &mut receipts,
    )
    .expect("bounded denial outcome");

    assert_eq!(outcome.receipt.decision, PlaybackReceiptDecision::Denied);
    assert!(outcome.executions.is_empty());
    assert!(transitions.positions.is_empty());
    assert_eq!(outcome.receipt.diagnostics, vec!["current replay admission denied"]);
}

#[test]
fn playback_stops_before_later_steps_after_first_divergence() {
    // r[verify molten.world_replay.divergence]
    let fixture = harness(PlaybackProfileKind::Logical);
    let mut materialization = Materialization::default();
    let mut restore = Restore::default();
    let mut admission = Admission { allowed: true };
    let mut transitions = Transitions::for_fixture(&fixture);
    let mut capture = Capture::from_fixture(&fixture);
    capture.diverge_at = Some(0);
    let mut receipts = Receipts::default();
    let outcome = execute_harness(
        &fixture,
        &mut materialization,
        &mut restore,
        &mut admission,
        &mut transitions,
        &mut capture,
        &mut receipts,
    )
    .expect("divergence outcome");

    assert_eq!(outcome.receipt.decision, PlaybackReceiptDecision::Diverged);
    assert_eq!(transitions.positions, vec![0]);
    assert!(outcome.divergence_record.is_some());
    assert!(outcome.receipt.divergence_ref.is_some());
}

#[test]
fn exact_opaque_playback_executes_without_logical_fallback() {
    // r[verify molten.world_replay.execution_boundary]
    let fixture = harness(PlaybackProfileKind::Opaque);
    let mut materialization = Materialization::default();
    let mut restore = Restore::default();
    let mut admission = Admission { allowed: true };
    let mut transitions = Transitions::for_fixture(&fixture);
    let mut capture = Capture::from_fixture(&fixture);
    let mut receipts = Receipts::default();
    let outcome = execute_harness(
        &fixture,
        &mut materialization,
        &mut restore,
        &mut admission,
        &mut transitions,
        &mut capture,
        &mut receipts,
    )
    .expect("exact opaque replay");

    assert_eq!(outcome.receipt.decision, PlaybackReceiptDecision::Replayed);
    assert_eq!(restore.logical_calls, 0);
    assert_eq!(restore.opaque_calls, 1);
}

#[test]
fn opaque_playback_uses_only_the_exact_adapter_and_rejects_fallback() {
    // r[verify molten.world_replay.execution_boundary]
    let fixture = harness(PlaybackProfileKind::Opaque);
    let mut materialization = Materialization::default();
    let mut restore = Restore {
        logical_fallback: true,
        ..Restore::default()
    };
    let mut admission = Admission { allowed: true };
    let mut transitions = Transitions::for_fixture(&fixture);
    let mut capture = Capture::from_fixture(&fixture);
    let mut receipts = Receipts::default();
    let error = execute_harness(
        &fixture,
        &mut materialization,
        &mut restore,
        &mut admission,
        &mut transitions,
        &mut capture,
        &mut receipts,
    )
    .expect_err("opaque logical fallback denied");

    assert!(error.to_string().contains("logical fallback"));
    assert_eq!(restore.logical_calls, 0);
    assert_eq!(restore.opaque_calls, 1);
    assert!(transitions.positions.is_empty());
}

pub(super) fn execute_with_transitions(
    fixture: &Harness,
    transitions: &mut Transitions,
) -> molten_node_host::error::Result<PlaybackRunOutcome> {
    let mut materialization = Materialization::default();
    let mut restore = Restore::default();
    let mut admission = Admission { allowed: true };
    let mut capture = Capture::from_fixture(fixture);
    let mut receipts = Receipts::default();
    execute_harness(
        fixture,
        &mut materialization,
        &mut restore,
        &mut admission,
        transitions,
        &mut capture,
        &mut receipts,
    )
}

fn execute_harness(
    fixture: &Harness,
    materialization: &mut Materialization,
    restore: &mut Restore,
    admission: &mut Admission,
    transitions: &mut Transitions,
    capture: &mut Capture,
    receipts: &mut Receipts,
) -> molten_node_host::error::Result<PlaybackRunOutcome> {
    execute_playback(&fixture.request, &fixture.commits[0], &dependency_refs(), PlaybackPorts {
        materialization,
        restore,
        admission,
        transitions,
        capture,
        receipts,
    })
}
