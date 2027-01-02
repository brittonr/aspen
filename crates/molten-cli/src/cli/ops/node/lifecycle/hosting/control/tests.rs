use super::*;

struct RawRequest<'a> {
    mode: &'a str,
    command: &'a str,
    tick: &'a str,
    operation: &'a str,
}

fn request(req: RawRequest<'_>) -> Vec<u8> {
    format!("<node-service-host-control-v1 \"{}\" \"{}\" {} {}>", req.mode, req.command, req.tick, req.operation)
        .into_bytes()
}

#[test]
fn admits_exact_preview_and_execute_with_unsigned_tick_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let status = "<node-service-host-status-v1>";
    for mode in ["preview", "execute"] {
        let parsed = Request::decode(&request(RawRequest {
            mode,
            command: "status",
            tick: "18446744073709551615",
            operation: status,
        }))?;
        assert_eq!(parsed.tick, u64::MAX);
        assert!(matches!(parsed.operation, Action::Host(molten::node_service_host::operation::Invocation::Status)));
    }
    Ok(())
}

#[test]
fn denies_open_modes_commands_tick_types_and_mismatched_operation() {
    let status = "<node-service-host-status-v1>";
    let reconcile = "<node-service-host-reconcile-v1 \"member\">";
    for frame in [
        request(RawRequest {
            mode: "retry",
            command: "status",
            tick: "0",
            operation: status,
        }),
        request(RawRequest {
            mode: "execute",
            command: "unknown",
            tick: "0",
            operation: status,
        }),
        request(RawRequest {
            mode: "execute",
            command: "status",
            tick: "-1",
            operation: status,
        }),
        request(RawRequest {
            mode: "execute",
            command: "status",
            tick: "18446744073709551616",
            operation: status,
        }),
        request(RawRequest {
            mode: "execute",
            command: "status",
            tick: "\"0\"",
            operation: status,
        }),
        request(RawRequest {
            mode: "execute",
            command: "status",
            tick: "0",
            operation: reconcile,
        }),
        b"<node-service-host-control-v1 \"preview\" \"status\" 0>".to_vec(),
        b"<node-service-host-control-v1 \"preview\" \"status\" 0 <node-service-host-status-v1> 1>".to_vec(),
        vec![0xff],
    ] {
        assert!(Request::decode(&frame).is_err());
    }
}

#[test]
fn arbitrary_backend_details_are_not_disclosed() {
    let first = molten::failures::Failure::invalid_harness("service host current authority denied: private-token");
    let second = molten::failures::Failure::invalid_harness("private-payload");
    assert_eq!(failure_detail(&first), failure_detail(&second));
    assert!(!failure_detail(&first).contains("private-token"));
    assert!(!failure_detail(&second).contains("private-payload"));
}

#[test]
fn scope_observation_is_typed_and_rejects_authority_or_schema_substitution() -> Result<(), Box<dyn std::error::Error>> {
    let read = molten::codec::content_ref_from_bytes(b"scope-diagnostic-read");
    let operation = format!("<node-service-host-scope-observe-v1 \"service\" \"{read}\">");
    for mode in ["preview", "execute"] {
        let parsed = Request::decode(&request(RawRequest {
            mode,
            command: "scope-observe",
            tick: "7",
            operation: &operation,
        }))?;
        match parsed.operation {
            Action::ScopeObserve { service, read: actual } => {
                assert_eq!(service, "service");
                assert_eq!(actual.as_str(), read);
            }
            Action::Host(_) => panic!("metadata request became a host action"),
        }
    }
    for operation in [
        "<node-service-host-status-v1>".to_string(),
        "<node-service-host-scope-observe-v1 \"service\" \"bad-ref\">".to_string(),
        format!("<node-service-host-scope-observe-v1 \"\" \"{read}\">"),
        format!("<node-service-host-scope-observe-v1 \"service\" \"{read}\" \"grant\">"),
        format!("<node-service-host-scope-observe-v1 \"service\" {read}>"),
    ] {
        let req = RawRequest {
            mode: "execute",
            command: "scope-observe",
            tick: "7",
            operation: &operation,
        };
        assert!(Request::decode(&request(req)).is_err());
    }
    let deliver = RawRequest {
        mode: "execute",
        command: "deliver",
        tick: "7",
        operation: &operation,
    };
    assert!(Request::decode(&request(deliver)).is_err());
    Ok(())
}

#[test]
fn denies_frame_and_packed_operation_overflow_independently() {
    let oversized = vec![b' '; MAX_FRAME_BYTES + 1];
    assert!(Request::decode(&oversized).is_err());
    let operation = format!(
        "<node-service-host-install-v1 \"{}\">",
        "a".repeat(molten::node_service_host::operation::MAX_OPERATION_BYTES)
    );
    let install = RawRequest {
        mode: "execute",
        command: "install",
        tick: "0",
        operation: &operation,
    };
    assert!(Request::decode(&request(install)).is_err());
    let read = molten::codec::content_ref_from_bytes(b"read");
    let operation = format!(
        "<node-service-host-scope-observe-v1 \"{}\" \"{read}\">",
        "a".repeat(molten::node_service_host::operation::MAX_OPERATION_BYTES)
    );
    let scope = RawRequest {
        mode: "execute",
        command: "scope-observe",
        tick: "0",
        operation: &operation,
    };
    assert!(Request::decode(&request(scope)).is_err());
}

#[test]
fn canonical_denial_codes_never_disclose_appended_material() {
    let wrap = |code| {
        molten::failures::Failure::invalid_harness(format!(
            "native hosting lifecycle failed or remains uncertain: Host(\"malformed observation: {code}\")"
        ))
    };
    assert_eq!(failure_detail(&wrap("collaboration-scope/stale")), "collaboration-scope/stale");
    let opaque = molten::failures::Failure::invalid_harness("unknown backend failure");
    assert_eq!(failure_detail(&wrap("collaboration-scope/stale/private-token")), failure_detail(&opaque));
    let diagnostic = molten::failures::Failure::invalid_harness("collaboration-scope/stale");
    assert_eq!(failure_detail(&diagnostic), "collaboration-scope/stale");
    let injected = molten::failures::Failure::invalid_harness("collaboration-scope/stale/private-token");
    assert_eq!(failure_detail(&injected), failure_detail(&opaque));
}

#[test]
fn uncertainty_is_selected_by_class_not_message_text() {
    const MESSAGE: &str = "native lifecycle intent remains uncertain; callback is not repeated";
    let uncertain =
        molten::failures::Failure::classified(molten::failures::FailureClass::UncertainExternalOutcome, MESSAGE);
    assert_eq!(
        failure_detail(&uncertain),
        "uncertain external outcome: native lifecycle intent remains uncertain; callback is not repeated"
    );
    let same_text = molten::failures::Failure::invalid_harness(MESSAGE);
    let opaque = molten::failures::Failure::invalid_harness("unknown backend failure");
    assert_eq!(failure_detail(&same_text), failure_detail(&opaque));
}
