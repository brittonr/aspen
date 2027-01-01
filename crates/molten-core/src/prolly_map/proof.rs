#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const TRELLIS_PROOF_REFERENCE_REVISION: &str = "0bf65150d4c75da5887d5cc53392c3da6b94b9d2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WitnessObligationStatus {
    ModelChecked,
    OpenFormal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerkleWitnessObligation {
    pub id: &'static str,
    pub target_owner: &'static str,
    pub statement: &'static str,
    pub assumptions: &'static [&'static str],
    pub status: WitnessObligationStatus,
    pub proves_database_correctness: bool,
    pub proves_collision_impossibility: bool,
}

// r[impl molten.prolly_map.proof_boundary]
pub fn standard_witness_obligations() -> Vec<MerkleWitnessObligation> {
    vec![
        obligation(
            "prolly.sorted-unique",
            "canonical build preserves strict key order and uniqueness",
            &["input entries are admitted canonical bytes"],
            WitnessObligationStatus::ModelChecked,
        ),
        obligation(
            "prolly.search-containment",
            "point and range reads return exactly entries within the requested key interval",
            &["all supplied node bytes pass canonical validation"],
            WitnessObligationStatus::ModelChecked,
        ),
        obligation(
            "prolly.boundary-determinism",
            "equal profile key and encoded-size inputs yield equal split decisions",
            &["content identity framing is deterministic"],
            WitnessObligationStatus::ModelChecked,
        ),
        obligation(
            "prolly.edit-preservation",
            "admitted edits preserve canonical ordering and yield the canonical equal-state root",
            &["the rebuild-first pilot receives a complete valid prior snapshot"],
            WitnessObligationStatus::ModelChecked,
        ),
        obligation(
            "prolly.diff-soundness",
            "complete diff records exactly added removed and modified entries",
            &["equal BLAKE3 node identities are treated as equal under collision resistance"],
            WitnessObligationStatus::ModelChecked,
        ),
        obligation(
            "prolly.reachability",
            "complete supplied graph facts classify every node reachable from roots or pins",
            &["graph facts are complete and bind the supplied node identities"],
            WitnessObligationStatus::ModelChecked,
        ),
        obligation(
            "prolly.formal-refinement",
            "future Trellis proofs refine the production-linked Rust profile and node codecs",
            &["a reviewed production linkage is supplied"],
            WitnessObligationStatus::OpenFormal,
        ),
    ]
}

pub fn validate_witness_obligations(obligations: &[MerkleWitnessObligation]) -> bool {
    let mut ids = alloc::collections::BTreeSet::new();
    !obligations.is_empty()
        && obligations.iter().all(|obligation| {
            ids.insert(obligation.id)
                && obligation.target_owner == "trellis"
                && !obligation.statement.is_empty()
                && !obligation.assumptions.is_empty()
                && !obligation.proves_database_correctness
                && !obligation.proves_collision_impossibility
        })
}

fn obligation(
    id: &'static str,
    statement: &'static str,
    assumptions: &'static [&'static str],
    status: WitnessObligationStatus,
) -> MerkleWitnessObligation {
    MerkleWitnessObligation {
        id,
        target_owner: "trellis",
        statement,
        assumptions,
        status,
        proves_database_correctness: false,
        proves_collision_impossibility: false,
    }
}
