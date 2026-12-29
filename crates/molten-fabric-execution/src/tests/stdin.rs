use super::*;

/// Exceeds the default Linux pipe capacity (64 KiB), so a writer to a child that
/// exits without reading must observe a closed pipe instead of buffering.
const PIPE_OVERFLOW_INPUT_BYTES: u64 = 262_144;

/// Admits a request whose child never reads stdin, so no input is supplied.
pub(super) fn canonical_request_without_input(
    kind: ExecutionProfileKind,
    arguments: Vec<String>,
) -> (Profile, Request) {
    canonicalize_request(kind, request_without_input(arguments))
}

pub(super) fn request_without_input(arguments: Vec<String>) -> ExecutionRequest {
    ExecutionRequest {
        stdin_ref: None,
        ..request(arguments)
    }
}

// r[verify molten.fabric_execution.uncertainty]
// bounded-exec 36f5a09ae5 adopts input-delivery observation (InputStatus::Piped) so a
// normally exited child that closes stdin before consuming oversized input takes the
// normal publication path instead of failing with a WriteStdin error, while duplicate
// retries are still rejected without re-execution.
// r[verify molten.bounded_execution.live_adapter_binding_and_no_replay]
#[test]
fn live_adapter_publishes_normal_exit_with_unconsumed_oversized_input_without_replay() {
    let input = vec![0_u8; usize::try_from(PIPE_OVERFLOW_INPUT_BYTES).expect("fixture input fits the host")];
    let mut oversized_request = request(script_arguments("exit 0"));
    oversized_request.limits.stdin_max_bytes = PIPE_OVERFLOW_INPUT_BYTES;
    oversized_request.stdin_ref = Some(molten_preserves_shell::content_ref_from_bytes(&input));
    let mut oversized_descriptor = descriptor(ExecutionProfileKind::LiveBoundedProcess);
    oversized_descriptor.max_stdin_bytes = PIPE_OVERFLOW_INPUT_BYTES;
    let (profile, request) = canonicalize_request_with_descriptor(&oversized_descriptor, oversized_request);
    let mut adapter = Adapter::new(profile, MemoryPublisher::default()).expect("live adapter");
    let receipt = adapter
        .execute(&request, &resolved(Some(input.clone())), None)
        .expect("bounded-exec 36f5a09ae5 completes normally when child exits without reading stdin");
    assert_eq!(receipt.process.lifecycle, ExecutionLifecycleState::Exited);
    assert_eq!(receipt.process.exit_code, Some(SUCCESS_EXIT_CODE));
    assert_eq!(receipt.process.disposition, ObservedDisposition::ExitPolicyAccepted);
    assert!(!adapter.publisher().published.is_empty());
    assert_eq!(adapter.reconcile(HASH_B, GENERATION), ReconciliationStatus::Terminal {
        receipt_ref: receipt.receipt_ref.clone()
    });

    let retry = adapter
        .execute(&request, &resolved(Some(input)), None)
        .expect_err("completed work is not re-executed");
    assert_eq!(retry.kind, PortFailureKind::DuplicateOperation);
    assert!(retry.process_observation.is_none());
    assert_eq!(adapter.reconcile(HASH_B, GENERATION), ReconciliationStatus::Terminal {
        receipt_ref: receipt.receipt_ref
    });
}
