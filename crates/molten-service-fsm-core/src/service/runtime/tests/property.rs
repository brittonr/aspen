//! The demand replay property.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[hegel::test(test_cases = 16)]
fn hegel_demand_identity_replay_and_no_side_effects_on_wait(tc: hegel::TestCase) {
    let dependency_count = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(3));
    let dependency_count_usize = usize::try_from(dependency_count).expect("bounded dependency count");
    let dependencies = (0..dependency_count_usize).map(|index| format!("svc:dep-{index}")).collect::<Vec<_>>();
    let run = run_suite_value(&single_service_suite("svc:generated", dependencies)).expect("generated run");
    let replay = replay_report(&run.value).expect("generated replay");
    assert_eq!(replay.decision, "pass");
    if dependency_count_usize == 0 {
        assert_eq!(run.readiness_assertions.len(), 1);
    } else {
        assert!(run.readiness_assertions.is_empty());
        assert_eq!(receipt(&run.lifecycle_receipts[0]).operation, "dependency-wait");
    }
}
