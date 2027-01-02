//! Closed local service-host protocol. Transport framing never grants authority.

pub(in super::super) const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

pub(super) struct Request {
    pub(super) mode: &'static str,
    pub(super) command: &'static str,
    pub(super) tick: u64,
    pub(super) operation: Action,
}

#[octet::sealed_enum]
pub(super) enum Action {
    Host(molten::node_service_host::operation::Invocation),
    ScopeObserve {
        service: String,
        read: molten::collaboration_scope::RequestRef,
    },
}

impl Request {
    pub(super) fn decode(frame: &[u8]) -> Result<Self, &'static str> {
        if frame.len() > MAX_FRAME_BYTES {
            return Err("control frame exceeds byte bound");
        }
        let text = std::str::from_utf8(frame).map_err(|_| "control frame requires UTF-8")?;
        let value = molten::codec::parse_text(text).map_err(|_| "invalid control frame")?;
        let fields = molten::codec::simple_record_fields(&value, "node-service-host-control-v1", 4)
            .map_err(|_| "control frame requires exactly four fields")?;
        let mode = match fields[0].as_string().as_deref() {
            Some("preview") => "preview",
            Some("execute") => "execute",
            Some(_) | None => return Err("unknown control mode"),
        };
        let command = match fields[1].as_string().as_deref() {
            Some("install") => "install",
            Some("status") => "status",
            Some("supervise") => "supervise",
            Some("submit") => "submit",
            Some("readmit") => "readmit",
            Some("upgrade") => "upgrade",
            Some("reconcile") => "reconcile",
            Some("deliver") => "deliver",
            Some("scope-observe") => "scope-observe",
            Some(_) | None => return Err("unknown service host command"),
        };
        let tick = fields[2]
            .as_u64()
            .ok_or("control tick requires u64")?
            .map_err(|_| "control tick outside u64 range")?;
        let value = molten::codec::value_to_iovalue(&fields[3]);
        let operation = molten::codec::canonical_bytes(&value).map_err(|_| "invalid control operation")?;
        // Both branches preserve the packed operation bound, independently of framing.
        if operation.len() > molten::node_service_host::operation::MAX_OPERATION_BYTES {
            return Err("invalid or oversized service host operation");
        }
        let operation = if command == "scope-observe" {
            let fields = molten::codec::simple_record_fields(&value, "node-service-host-scope-observe-v1", 2)
                .map_err(|_| "invalid scope observation operation")?;
            let service = fields[0].as_string().ok_or("invalid scope observation service")?;
            if service.is_empty() || service.len() > 1024 {
                return Err("invalid scope observation service");
            }
            let read = fields[1].as_string().ok_or("invalid scope observation read")?;
            molten::codec::ContentRef::parse(&read).map_err(|_| "invalid scope observation read")?;
            let read =
                molten::collaboration_scope::RequestRef::new(read).map_err(|_| "invalid scope observation read")?;
            Action::ScopeObserve {
                service: service.into_owned(),
                read,
            }
        } else {
            Action::Host(
                molten::node_service_host::operation::decode(&operation, command, tick)
                    .map_err(|_| "invalid or oversized service host operation")?,
            )
        };
        debug_assert!(frame.len() <= MAX_FRAME_BYTES);
        debug_assert!(matches!(mode, "preview" | "execute"));
        Ok(Self {
            mode,
            command,
            tick,
            operation,
        })
    }
}

pub(super) fn failure_detail(error: &molten::failures::Failure) -> &'static str {
    // Only exact existing public diagnostics known not to contain operator material are disclosed.
    match error {
        molten::failures::Failure::Classified {
            class: molten::failures::FailureClass::UncertainExternalOutcome,
            message,
        } if message == "native lifecycle intent remains uncertain; callback is not repeated" => {
            "uncertain external outcome: native lifecycle intent remains uncertain; callback is not repeated"
        }
        molten::failures::Failure::InvalidHarness(message) => match message.as_str() {
            "service host current authority denied" => {
                "invalid harness artifact: service host current authority denied"
            }
            "service host concrete effect authority denied" => {
                "invalid harness artifact: service host concrete effect authority denied"
            }
            "scope effect runtime is stale, uncertain, or bound to another native service" => {
                "invalid harness artifact: scope effect runtime is stale, uncertain, or bound to another native service"
            }
            "hosting logical time regressed" => "invalid harness artifact: hosting logical time regressed",
            _ => scope_failure_detail(message)
                .unwrap_or("operation failed; outcome may be uncertain; inspect durable state before retry"),
        },
        molten::failures::Failure::Io(_)
        | molten::failures::Failure::NodeStateWriteOpenDenied { .. }
        | molten::failures::Failure::NodeStatusHealthOpenDenied { .. }
        | molten::failures::Failure::Preserves(_)
        | molten::failures::Failure::HarnessDivergence(_)
        | molten::failures::Failure::Classified { .. } => {
            "operation failed; outcome may be uncertain; inspect durable state before retry"
        }
    }
}

fn scope_failure_detail(message: &str) -> Option<&'static str> {
    let code = message
        .strip_prefix("native hosting lifecycle failed or remains uncertain: Host(\"malformed observation: ")
        .and_then(|message| message.strip_suffix("\")"))
        .unwrap_or(message);
    let found = [
        "collaboration-scope/bound",
        "collaboration-scope/domain",
        "collaboration-scope/missing",
        "collaboration-scope/stale",
        "collaboration-scope/expired",
        "collaboration-scope/membership",
        "collaboration-scope/authority",
        "collaboration-scope/conflict",
        "collaboration-scope/owner",
        "collaboration-scope/replay",
        "collaboration-scope/uncertain",
        "collaboration-scope/partition",
    ]
    .into_iter()
    .find(|known| *known == code);
    debug_assert!(found.is_none_or(|matched| matched.starts_with("collaboration-scope/")));
    debug_assert!(code.len() <= message.len());
    found
}

pub(in super::super) struct ErrorFrame<'a> {
    pub(in super::super) command: &'a str,
    pub(in super::super) tick: u64,
    pub(in super::super) detail: &'a str,
}

pub(in super::super) fn error(frame: ErrorFrame<'_>) -> preserves::IOValue {
    molten::codec::record("node-service-host-control-error-v1", vec![
        molten::codec::string(frame.command),
        molten::codec::u64_value(frame.tick),
        molten::codec::string(frame.detail),
    ])
}

#[cfg(test)]
#[path = "control/tests.rs"]
mod tests;
