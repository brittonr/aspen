//! Admission rules keep the diagnostics the shell reported before the kernel existed.

use super::support::*;
use crate::manifest::*;
use crate::rules::*;

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn names_admit_the_protocol_alphabet_only() {
    assert!(validate_name("proto:request-response_v1.2", "protocol name").is_ok());
    let error = validate_name("bad name", "protocol name").expect_err("space");
    assert_eq!(error.message(), "invalid protocol name: bad name");
    assert!(validate_name("", "protocol name").is_err());
    assert!(validate_protocol_id("proto:x").is_ok());
    assert!(validate_protocol_id("x").is_err());
    assert!(validate_session_id("session:x").is_ok());
    assert_eq!(
        validate_session_id("x").expect_err("prefix").message(),
        "expected session: protocol session id, got x"
    );
    assert!(validate_direction("recv").is_ok());
    assert!(validate_direction("offer").is_err());
    assert!(validate_gate_decision("deny", "gate").is_ok());
    assert_eq!(validate_gate_decision("maybe", "gate").expect_err("decision").message(), "unsupported gate maybe");
}

// r[verify molten.runtime_spine.canonical_content_refs.migration]
#[test]
fn content_refs_render_the_shell_reference_diagnostic() {
    assert!(require_ref(&content_ref('0'), "payload").is_ok());
    let missing = require_ref("sha256:00", "payload").expect_err("prefix");
    assert_eq!(
        missing.to_string(),
        "invalid harness artifact: expected canonical content ref for payload, got sha256:00: invalid harness \
         artifact: content ref must start with blake3:, got sha256:00"
    );
    let short = require_ref("blake3:00", "payload").expect_err("length");
    assert_eq!(
        short.message(),
        "expected canonical content ref for payload, got blake3:00: invalid harness artifact: content ref must be \
         blake3:<64 lowercase hex chars>, got blake3:00"
    );
    let upper = content_ref('A');
    let error = require_ref(&upper, "payload").expect_err("case");
    assert!(error.message().ends_with(&format!("content ref must use lowercase hex chars, got {upper}")));
}

#[test]
fn counts_and_duplicates_are_bounded() {
    assert!(ensure_count_at_most(MAX_PROTOCOL_ITEMS, MAX_PROTOCOL_ITEMS, "roles").is_ok());
    assert_eq!(
        ensure_count_at_most(MAX_PROTOCOL_ITEMS + 1, MAX_PROTOCOL_ITEMS, "roles")
            .expect_err("bound")
            .message(),
        "roles count 1025 exceeds bound 1024"
    );
    assert!(validate_unique_names(&names(&["client", "server"]), "protocol roles").is_ok());
    assert_eq!(
        validate_unique_names(&names(&["client", "client"]), "protocol roles")
            .expect_err("duplicate")
            .message(),
        "duplicate protocol roles entry client"
    );
    let branch = |label: &str| ProtocolBranchInput {
        label: label.to_string(),
        steps: Vec::new(),
    };
    assert!(validate_unique_branch_labels(&[branch("ok"), branch("retry")]).is_ok());
    assert!(validate_unique_branch_labels(&[branch("ok"), branch("ok")]).is_err());
    assert!(validate_refs(&[content_ref('1')], "authority").is_ok());
    assert!(validate_refs(&["blake3:".to_string()], "authority").is_err());
    assert!(require_member("client", &names(&["client"]), "role").is_ok());
    assert_eq!(require_member("x", &names(&["client"]), "role").expect_err("member").message(), "unknown role: x");
}
