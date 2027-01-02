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
        obligation(ObligationSpec {
            id: "prolly.sorted-unique",
            statement: "canonical build preserves strict key order and uniqueness",
            assumptions: &["input entries are admitted canonical bytes"],
            status: WitnessObligationStatus::ModelChecked,
        }),
        obligation(ObligationSpec {
            id: "prolly.search-containment",
            statement: "point and range reads return exactly entries within the requested key interval",
            assumptions: &["all supplied node bytes pass canonical validation"],
            status: WitnessObligationStatus::ModelChecked,
        }),
        obligation(ObligationSpec {
            id: "prolly.boundary-determinism",
            statement: "equal profile key and encoded-size inputs yield equal split decisions",
            assumptions: &["content identity framing is deterministic"],
            status: WitnessObligationStatus::ModelChecked,
        }),
        obligation(ObligationSpec {
            id: "prolly.edit-preservation",
            statement: "admitted edits preserve canonical ordering and yield the canonical equal-state root",
            assumptions: &["the rebuild-first pilot receives a complete valid prior snapshot"],
            status: WitnessObligationStatus::ModelChecked,
        }),
        obligation(ObligationSpec {
            id: "prolly.diff-soundness",
            statement: "complete diff records exactly added removed and modified entries",
            assumptions: &["equal BLAKE3 node identities are treated as equal under collision resistance"],
            status: WitnessObligationStatus::ModelChecked,
        }),
        obligation(ObligationSpec {
            id: "prolly.reachability",
            statement: "complete supplied graph facts classify every node reachable from roots or pins",
            assumptions: &["graph facts are complete and bind the supplied node identities"],
            status: WitnessObligationStatus::ModelChecked,
        }),
        obligation(ObligationSpec {
            id: "prolly.formal-refinement",
            statement: "future Trellis proofs refine the production-linked Rust profile and node codecs",
            assumptions: &["a reviewed production linkage is supplied"],
            status: WitnessObligationStatus::OpenFormal,
        }),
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

struct ObligationSpec {
    id: &'static str,
    statement: &'static str,
    assumptions: &'static [&'static str],
    status: WitnessObligationStatus,
}

fn obligation(spec: ObligationSpec) -> MerkleWitnessObligation {
    MerkleWitnessObligation {
        id: spec.id,
        target_owner: "trellis",
        statement: spec.statement,
        assumptions: spec.assumptions,
        status: spec.status,
        proves_database_correctness: false,
        proves_collision_impossibility: false,
    }
}
