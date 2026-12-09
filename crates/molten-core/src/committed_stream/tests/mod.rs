use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod paging;
mod refs;
mod stream;

const SERVICE_ID: &str = "service:orchestrator";
const PAYLOAD_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const STATE_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn stream() -> CommittedChangeStream {
    new_stream(SERVICE_ID, 1).expect("stream")
}

fn commit_input(payload_ref: &str) -> CommitInput {
    CommitInput {
        payload_ref: payload_ref.to_string(),
        state_ref: STATE_REF.to_string(),
        committed_at_tick: 7,
        event_count: 1,
    }
}
