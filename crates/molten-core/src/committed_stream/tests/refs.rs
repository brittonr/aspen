use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const LOWERCASE_REF: &str = "blake3:abcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcd";
const UPPERCASE_REF: &str = "blake3:ABCDEFABCDEFABCDEFABCDEFABCDEFABCDEFABCDEFABCDEFABCDEFABCDEFABCD";
const MIXED_CASE_REF: &str = "blake3:abcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcD";
const PREFIX_ONLY_REF: &str = "blake3:payload";

struct CommitPair<'a> {
    payload_ref: &'a str,
    state_ref: &'a str,
}

fn input(refs: CommitPair<'_>) -> CommitInput {
    CommitInput {
        payload_ref: refs.payload_ref.to_string(),
        state_ref: refs.state_ref.to_string(),
        committed_at_tick: 7,
        event_count: 1,
    }
}

// r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
#[test]
fn only_lowercase_canonical_digests_commit() {
    let mut accepted = new_journal("service:orchestrator", 1).expect("new");
    commit_transition(
        &mut accepted,
        &input(CommitPair {
            payload_ref: LOWERCASE_REF,
            state_ref: LOWERCASE_REF,
        }),
    )
    .expect("lowercase refs commit");
    assert_eq!(accepted.revision, 1);

    for spelling in [UPPERCASE_REF, MIXED_CASE_REF, PREFIX_ONLY_REF] {
        let mut denied = new_journal("service:orchestrator", 1).expect("new");
        assert_eq!(
            commit_transition(
                &mut denied,
                &input(CommitPair {
                    payload_ref: spelling,
                    state_ref: LOWERCASE_REF
                })
            )
            .expect_err("payload spelling denied"),
            JournalError::InvalidPayloadRef,
            "{spelling}"
        );
        assert_eq!(
            commit_transition(
                &mut denied,
                &input(CommitPair {
                    payload_ref: LOWERCASE_REF,
                    state_ref: spelling
                })
            )
            .expect_err("state spelling denied"),
            JournalError::InvalidStateRef,
            "{spelling}"
        );
        assert_eq!(denied.revision, 0);
    }
}
