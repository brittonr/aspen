//! Bounded properties of the service records.

use molten_preserves_core::build::*;
use molten_preserves_core::reader::*;
use molten_preserves_core::writer::*;

use super::super::*;
use super::fixtures::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type TestCase = hegel::TestCase;

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[hegel::test(test_cases = 16)]
fn hegel_service_manifest_refs_are_stable_and_bounds_fail_closed(tc: TestCase) {
    let dependency_count = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(4));
    let dependency_count_usize = usize::try_from(dependency_count).expect("bounded dependency count");
    let mut input = manifest_input();
    input.dependencies = (0..dependency_count_usize).map(|index| format!("svc:dep-{index}")).collect::<Vec<_>>();
    let value = service_manifest_value(&input).expect("manifest value");
    let first_ref = canonical_hash(&value);
    let decoded = decode_canonical(&encode_canonical(&value), &DecodeLimits::IN_MEMORY).expect("decode manifest");
    assert_eq!(first_ref, canonical_hash(&decoded));
    assert_eq!(parse_service_manifest(&decoded).expect("parse decoded manifest").manifest_ref, first_ref);
    let mut too_many = input;
    too_many.dependencies = (0..=MAX_SERVICE_IDS).map(|index| format!("svc:overflow-{index}")).collect::<Vec<_>>();
    assert!(service_manifest_value(&too_many).is_err());
}
