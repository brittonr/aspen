use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod differential;
mod failures;
mod operations;
mod retention;
mod tree;
mod work;

const ENTRY_COUNT: usize = 96;
const VALUE_BYTES: usize = 80;
const UPDATED_VALUE_BYTE: u8 = b'z';
const ORIGINAL_VALUE_BYTE: u8 = b'v';
const GIT_REVISION_HEX_CHARS: usize = 40;
const POINT_INDEX: usize = 4;
const RANGE_END_INDEX: usize = 8;
const RANGE_EXPECTED_COUNT: usize = RANGE_END_INDEX - POINT_INDEX + 1;
const UPDATE_INDEX: usize = ENTRY_COUNT / 2;
const DELETE_INDEX: usize = UPDATE_INDEX + 1;
const PROPERTY_ENTRY_COUNT: usize = 5;

fn profile() -> MerkleSpec {
    standard_merkle_spec().expect("standard profile")
}

fn entries() -> Vec<SemanticEntry> {
    (0..ENTRY_COUNT)
        .map(|index| SemanticEntry {
            key: format!("key-{index:04}").into_bytes(),
            value: vec![ORIGINAL_VALUE_BYTE; VALUE_BYTES],
        })
        .collect()
}

fn entry(index: usize) -> SemanticEntry {
    entries().get(index).cloned().expect("entry index")
}

fn build() -> IndexBuild {
    construct_index(&profile(), &entries()).expect("canonical build")
}

fn text_entries() -> Vec<SemanticEntry> {
    vec![
        SemanticEntry {
            key: b"alpha".to_vec(),
            value: b"one".to_vec(),
        },
        SemanticEntry {
            key: b"beta".to_vec(),
            value: b"two".to_vec(),
        },
    ]
}

/// A deterministic generator, so a failing case reproduces exactly.
struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, bound: usize) -> usize {
        let divisor = u64::try_from(bound).expect("bound");
        usize::try_from(self.next().checked_rem(divisor).expect("nonzero bound")).expect("index")
    }
}
