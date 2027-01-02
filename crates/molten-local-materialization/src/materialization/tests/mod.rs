mod archive;
mod core;

use super::*;

const SMALL_MAX_MEMBERS: usize = 8;
const SMALL_MAX_MEMBER_BYTES: u64 = 1_024;
const SMALL_MAX_TOTAL_BYTES: u64 = 4_096;
const SMALL_MAX_PATH_BYTES: u64 = 128;

fn policy(replacement: ReplacementPolicy) -> Policy {
    Policy::bounded("test-bundle-v1", replacement)
        .expect("base policy")
        .with_bounds(PolicyLimits {
            max_members: u64::try_from(SMALL_MAX_MEMBERS).expect("member bound fits u64"),
            max_member_bytes: SMALL_MAX_MEMBER_BYTES,
            max_total_bytes: SMALL_MAX_TOTAL_BYTES,
            max_path_bytes: SMALL_MAX_PATH_BYTES,
        })
        .expect("bounded policy")
}

fn payloads() -> Vec<Payload> {
    vec![
        Payload::new("nested/b.preserves", b"bravo".to_vec()),
        Payload::new("a.txt", b"alpha".to_vec()),
    ]
}
