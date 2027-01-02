//! Length-prefixed QUIC stream framing and compact 32-byte BLAKE3 digest acknowledgements.

const FRAME_PREFIX_BYTES: usize = 8;

/// Compute the 32-byte compact BLAKE3 digest acknowledgement for an encoded frame.
#[must_use]
pub fn compute_compact_digest_ack(payload: &[u8]) -> [u8; super::COMPACT_DIGEST_ACK_BYTES] {
    *blake3::hash(payload).as_bytes()
}

/// Verify a compact 32-byte BLAKE3 digest acknowledgement in constant time.
pub fn verify_compact_digest_ack(payload: &[u8], ack: &[u8]) -> Result<(), crate::member::NodeError> {
    let ack_bytes: [u8; super::COMPACT_DIGEST_ACK_BYTES] = ack.try_into().map_err(|_| {
        crate::member::NodeError::Transport(format!(
            "compact digest ACK length mismatch: expected {}, got {}",
            super::COMPACT_DIGEST_ACK_BYTES,
            ack.len()
        ))
    })?;
    let expected = blake3::hash(payload);
    if expected != blake3::Hash::from_bytes(ack_bytes) {
        return Err(crate::member::NodeError::Transport("compact digest ACK mismatch".to_owned()));
    }
    Ok(())
}

pub(super) async fn write_uni_frame(
    conn: &super::driver::QuicConnection,
    bytes: &[u8],
    timeout: std::time::Duration,
) -> Result<(), ()> {
    let mut send = tokio::time::timeout(timeout, conn.open_uni()).await.map_err(|_| ())?.map_err(|_| ())?;
    write_framed(&mut send, bytes, timeout).await
}

pub(super) async fn send_bi_with_digest_ack(
    conn: &super::driver::QuicConnection,
    bytes: &[u8],
    timeout: std::time::Duration,
    counters: &super::TransportCounters,
) -> Result<[u8; super::COMPACT_DIGEST_ACK_BYTES], crate::member::NodeError> {
    let (mut send, mut recv) = tokio::time::timeout(timeout, conn.open_bi())
        .await
        .map_err(|_| crate::member::NodeError::Timeout("timed out opening pooled bidirectional stream".to_owned()))?
        .map_err(|err| crate::member::NodeError::Transport(format!("open pooled bi stream: {err}")))?;
    write_framed(&mut send, bytes, timeout)
        .await
        .map_err(|()| crate::member::NodeError::Transport("failed writing pooled frame".to_owned()))?;
    let ack = read_framed_bounded(&mut recv, super::COMPACT_DIGEST_ACK_BYTES, timeout)
        .await
        .map_err(|()| crate::member::NodeError::Transport("failed reading compact digest ACK".to_owned()))?;
    if let Err(err) = verify_compact_digest_ack(bytes, &ack) {
        counters.digest_acks_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return Err(err);
    }
    debug_assert_eq!(ack.len(), super::COMPACT_DIGEST_ACK_BYTES);
    let digest: [u8; super::COMPACT_DIGEST_ACK_BYTES] = ack
        .try_into()
        .map_err(|_| crate::member::NodeError::Transport("compact digest ACK length mismatch".to_owned()))?;
    counters.digest_acks_verified.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    debug_assert_eq!(digest, compute_compact_digest_ack(bytes));
    Ok(digest)
}

pub(super) async fn write_framed(
    send: &mut super::driver::QuicSendStream,
    payload: &[u8],
    timeout: std::time::Duration,
) -> Result<(), ()> {
    let len = u64::try_from(payload.len()).map_err(|_| ())?;
    let prefix = len.to_be_bytes();
    tokio::time::timeout(timeout, send.write_all(&prefix)).await.map_err(|_| ())?.map_err(|_| ())?;
    tokio::time::timeout(timeout, send.write_all(payload)).await.map_err(|_| ())?.map_err(|_| ())?;
    send.finish().map_err(|_| ())
}

pub(super) async fn read_framed(
    recv: &mut super::driver::QuicRecvStream,
    timeout: std::time::Duration,
) -> Result<Vec<u8>, ()> {
    read_framed_bounded(recv, crate::protocol::MAX_FRAME_BYTES, timeout).await
}

pub(super) async fn read_framed_bounded(
    recv: &mut super::driver::QuicRecvStream,
    max_bytes: usize,
    timeout: std::time::Duration,
) -> Result<Vec<u8>, ()> {
    let mut prefix = [0_u8; FRAME_PREFIX_BYTES];
    tokio::time::timeout(timeout, recv.read_exact(&mut prefix)).await.map_err(|_| ())?.map_err(|_| ())?;
    let payload_len_u64 = u64::from_be_bytes(prefix);
    let max_u64 = u64::try_from(max_bytes).map_err(|_| ())?;
    if payload_len_u64 == 0 || payload_len_u64 > max_u64 {
        return Err(());
    }
    let payload_len = usize::try_from(payload_len_u64).map_err(|_| ())?;
    let mut buf = vec![0_u8; payload_len];
    tokio::time::timeout(timeout, recv.read_exact(&mut buf)).await.map_err(|_| ())?.map_err(|_| ())?;
    Ok(buf)
}
