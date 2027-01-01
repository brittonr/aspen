//! Local `AF_UNIX` client handshake and bounded length-prefixed framing helpers.

#[cfg(unix)]
use tokio::io::AsyncReadExt as _;
#[cfg(unix)]
use tokio::io::AsyncWriteExt as _;

const MAX_RESPONSE_FRAME_BYTES: usize = 16_384;
const STATUS_ADMIT: u8 = 0x01;
const STATUS_DENY: u8 = 0x00;

/// Async Tokio Linux `AF_UNIX` client connecting with a canonical packed Preserves capability
/// proofset frame.
#[cfg(unix)]
#[derive(Debug)]
pub struct LocalUnixPeerCredClient;

#[cfg(unix)]
impl LocalUnixPeerCredClient {
    /// Connect to `socket_path`, transmit `handshake` as a length-prefixed canonical packed
    /// Preserves frame, and await the server's admission receipt digest.
    ///
    /// # Errors
    /// Returns [`super::LocalUnixTransportError`] if the server denies admission or I/O fails.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub async fn connect_and_handshake(
        socket_path: &std::path::Path,
        handshake: &molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame,
    ) -> Result<(tokio::net::UnixStream, String), super::LocalUnixTransportError> {
        let mut stream = tokio::net::UnixStream::connect(socket_path)
            .await
            .map_err(|err| super::LocalUnixTransportError::Io(format!("connect {}: {err}", socket_path.display())))?;
        let encoded =
            molten_transport_fabric::unix_peercred::encode_local_unix_handshake(handshake).map_err(|issue| {
                super::LocalUnixTransportError::PolicyDenied(Box::new(
                    molten_transport_fabric::unix_peercred::build_local_peer_denial(issue, issue.code()),
                ))
            })?;
        write_framed_bytes(&mut stream, &encoded).await?;
        let reply = read_bounded_frame(&mut stream, MAX_RESPONSE_FRAME_BYTES).await?;
        let Some((&status, rest)) = reply.split_first() else {
            return Err(super::LocalUnixTransportError::Io(String::from("empty handshake response")));
        };
        let text = String::from_utf8(rest.to_vec())
            .map_err(|err| super::LocalUnixTransportError::Io(format!("non-UTF8 handshake reply: {err}")))?;
        match status {
            STATUS_ADMIT => Ok((stream, text)),
            STATUS_DENY => Err(super::LocalUnixTransportError::Io(format!("server denied local AF_UNIX peer: {text}"))),
            other => Err(super::LocalUnixTransportError::UnexpectedStatusByte(other)),
        }
    }
}

#[cfg(unix)]
pub(super) async fn write_framed_bytes(
    stream: &mut tokio::net::UnixStream,
    payload: &[u8],
) -> Result<(), super::LocalUnixTransportError> {
    let len = u32::try_from(payload.len()).map_err(|_| super::LocalUnixTransportError::FrameTooLarge {
        len: payload.len(),
        max: usize::try_from(molten_transport_fabric::unix_peercred::MAX_LOCAL_UNIX_HANDSHAKE_BYTES).unwrap_or(8_192),
    })?;
    stream
        .write_all(&len.to_be_bytes())
        .await
        .map_err(|err| super::LocalUnixTransportError::Io(err.to_string()))?;
    stream.write_all(payload).await.map_err(|err| super::LocalUnixTransportError::Io(err.to_string()))?;
    stream.flush().await.map_err(|err| super::LocalUnixTransportError::Io(err.to_string()))
}

#[cfg(unix)]
pub(super) async fn read_bounded_frame(
    stream: &mut tokio::net::UnixStream,
    max_bytes: usize,
) -> Result<Vec<u8>, super::LocalUnixTransportError> {
    let mut header = [0_u8; 4];
    stream
        .read_exact(&mut header)
        .await
        .map_err(|err| super::LocalUnixTransportError::Io(err.to_string()))?;
    let raw_len = u32::from_be_bytes(header);
    let len = usize::try_from(raw_len).map_err(|_| {
        super::LocalUnixTransportError::Io(format!("frame length {raw_len} exceeds platform address space"))
    })?;
    if len > max_bytes {
        return Err(super::LocalUnixTransportError::FrameTooLarge { len, max: max_bytes });
    }
    let mut buf = vec![0_u8; len];
    if len > 0 {
        stream
            .read_exact(&mut buf)
            .await
            .map_err(|err| super::LocalUnixTransportError::Io(err.to_string()))?;
    }
    Ok(buf)
}

#[cfg(unix)]
pub(super) async fn write_admit_reply(
    stream: &mut tokio::net::UnixStream,
    receipt: &molten_core::fabric_transport::LocalPeerAdmissionReceipt,
) -> Result<(), super::LocalUnixTransportError> {
    let mut payload = Vec::with_capacity(usize::saturating_add(1, receipt.receipt_ref.len()));
    payload.push(STATUS_ADMIT);
    payload.extend_from_slice(receipt.receipt_ref.as_bytes());
    write_framed_bytes(stream, &payload).await
}

#[cfg(unix)]
pub(super) async fn send_denial_reply_best_effort(
    stream: &mut tokio::net::UnixStream,
    denial: &molten_transport_fabric::unix_peercred::CanonicalLocalPeerDenial,
) {
    match write_denial_reply(stream, denial).await {
        Ok(()) => {}
        Err(_reply_err) => {
            // Peer closed or rejected the denial frame; caller returns the primary policy/host
            // denial error without masking it behind a secondary write failure.
        }
    }
}

#[cfg(unix)]
async fn write_denial_reply(
    stream: &mut tokio::net::UnixStream,
    denial: &molten_transport_fabric::unix_peercred::CanonicalLocalPeerDenial,
) -> Result<(), super::LocalUnixTransportError> {
    let summary = format!("{}:{}", denial.issue.code(), denial.receipt_ref);
    let mut payload = Vec::with_capacity(usize::saturating_add(1, summary.len()));
    payload.push(STATUS_DENY);
    payload.extend_from_slice(summary.as_bytes());
    write_framed_bytes(stream, &payload).await
}
