//! Bounded public TCP adapter. Only public responses enter model histories.

// r[impl molten.consensus.live_public_adapter]
pub fn execute(request: &super::super::protocol::Request) -> super::super::protocol::Response {
    match exchange(request, None) {
        Ok(response) => response,
        Err(lost) => super::super::protocol::uncertain(request, lost.diagnostic),
    }
}

pub fn execute_at(
    request: &super::super::protocol::Request,
    target: std::net::SocketAddr,
) -> super::super::protocol::Response {
    match exchange_at(request, target) {
        Ok(response) => response,
        Err(lost) => super::super::protocol::uncertain(request, lost.diagnostic),
    }
}

/// A host's forward to the leader it observes. A connection to that leader that never opened
/// carried no byte of the request, so it is a pre-effect denial
/// ([`super::protocol::LEADER_UNREACHABLE`]); any later loss stays uncertain.
// r[impl molten.consensus.reliability_pre_effect_routing]
pub fn forward_at(
    request: &super::super::protocol::Request,
    target: std::net::SocketAddr,
) -> super::super::protocol::Response {
    match exchange_at(request, target) {
        Ok(response) => response,
        Err(lost) if lost.is_unsent => super::super::protocol::response(
            request,
            super::super::protocol::Outcome::Fail,
            serde_json::Value::Null,
            Some(super::super::protocol::LEADER_UNREACHABLE.into()),
        ),
        Err(lost) => super::super::protocol::uncertain(request, lost.diagnostic),
    }
}

/// An exchange that ended without a conformant response; `is_unsent` when no connection opened.
struct Lost {
    is_unsent: bool,
    diagnostic: String,
}

impl From<String> for Lost {
    fn from(diagnostic: String) -> Self {
        Self {
            is_unsent: false,
            diagnostic,
        }
    }
}

fn exchange_at(
    request: &super::super::protocol::Request,
    target: std::net::SocketAddr,
) -> Result<super::super::protocol::Response, Lost> {
    if !request.profile.as_ref().is_some_and(|profile| profile.endpoints.contains(&target.to_string())) {
        return Err(Lost::from("forward-target-outside-admitted-cohort".to_owned()));
    }
    exchange(request, Some(target))
}

fn exchange(
    request: &super::super::protocol::Request,
    target: Option<std::net::SocketAddr>,
) -> Result<super::super::protocol::Response, Lost> {
    let endpoint = target.unwrap_or(super::super::protocol::validate_request(request)?);
    let timeout = std::time::Duration::from_millis(request.deadline_ms);
    let mut deadline = crate::fabric_time::SupervisionDeadline::after(timeout)
        .map_err(|error| format!("deadline-uncertain:{error}"))?;
    let mut stream =
        std::net::TcpStream::connect_timeout(&endpoint, remaining(&mut deadline)?).map_err(|error| Lost {
            is_unsent: true,
            diagnostic: format!("connect-uncertain:{error}"),
        })?;
    stream.set_write_timeout(Some(remaining(&mut deadline)?)).map_err(|error| error.to_string())?;
    let mut bytes = serde_json::to_vec(request).map_err(|error| error.to_string())?;
    if bytes.len() as u64 >= super::super::protocol::MAX_FRAME_BYTES {
        return Err(Lost::from("request-frame-bound".to_owned()));
    }
    bytes.push(b'\n');
    std::io::Write::write_all(&mut stream, &bytes).map_err(|error| format!("write-uncertain:{error}"))?;
    let bytes = read_frame(&mut stream, &mut deadline)?;
    let response = serde_json::from_slice(&bytes).map_err(|error| format!("malformed-response:{error}"))?;
    let validated = super::super::protocol::validate_response(request, response).map_err(Lost::from)?;
    debug_assert_eq!(validated.run_id, request.run_id);
    debug_assert_eq!(validated.endpoint, request.endpoint);
    Ok(validated)
}

fn remaining(deadline: &mut crate::fabric_time::SupervisionDeadline) -> Result<std::time::Duration, String> {
    let remaining = deadline.remaining().map_err(|error| format!("deadline-uncertain:{error}"))?;
    if remaining.is_zero() {
        return Err("deadline-uncertain".into());
    }
    Ok(remaining)
}

fn read_frame(
    stream: &mut std::net::TcpStream,
    deadline: &mut crate::fabric_time::SupervisionDeadline,
) -> Result<Vec<u8>, String> {
    let mut reader = std::io::BufReader::new(stream);
    let mut bytes = Vec::new();
    loop {
        reader.get_mut().set_read_timeout(Some(remaining(deadline)?)).map_err(io_error_string)?;
        let available = std::io::BufRead::fill_buf(&mut reader).map_err(|error| format!("read-uncertain:{error}"))?;
        if available.is_empty() {
            return Err("disconnect-uncertain".into());
        }
        let count = available
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(available.len(), |position| position.saturating_add(1));
        if bytes.len().saturating_add(count) as u64 > super::super::protocol::MAX_FRAME_BYTES {
            return Err("response-frame-bound".into());
        }
        let is_complete = available[count.saturating_sub(1)] == b'\n';
        bytes.extend_from_slice(&available[..count]);
        std::io::BufRead::consume(&mut reader, count);
        if is_complete {
            debug_assert!(bytes.ends_with(b"\n"));
            debug_assert!(bytes.len() as u64 <= super::super::protocol::MAX_FRAME_BYTES);
            return Ok(bytes);
        }
    }
}

fn io_error_string(error: std::io::Error) -> String {
    error.to_string()
}
