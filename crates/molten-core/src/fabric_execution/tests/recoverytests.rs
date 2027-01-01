use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_execution.uncertainty]
#[test]
fn recovery_distinguishes_prestart_terminal_unknown_and_stale() {
    let identity = request().identity();
    let base = RunnerRecoveryFacts {
        identity: identity.clone(),
        active_generation: GENERATION,
        intent_committed: true,
        start_observed: false,
        terminal_observed: false,
        teardown_observed: false,
    };
    assert_eq!(classify_runner_recovery(&base), RunnerRecoveryDecision::DefiniteNotStarted);
    assert_eq!(
        classify_runner_recovery(&RunnerRecoveryFacts {
            start_observed: true,
            ..base.clone()
        }),
        RunnerRecoveryDecision::UnknownRequiresReconciliation
    );
    assert_eq!(
        classify_runner_recovery(&RunnerRecoveryFacts {
            start_observed: true,
            terminal_observed: true,
            teardown_observed: true,
            ..base.clone()
        }),
        RunnerRecoveryDecision::Terminal
    );
    assert_eq!(
        classify_runner_recovery(&RunnerRecoveryFacts {
            identity: RunnerIdentity {
                generation: STALE_GENERATION,
                ..identity
            },
            ..base
        }),
        RunnerRecoveryDecision::Stale
    );
}
