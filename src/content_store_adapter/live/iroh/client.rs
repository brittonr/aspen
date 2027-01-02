//! Client-side Bao-verified `/iroh-bytes/4` fetch and durable capability-rooted commit.

// r[impl molten.content_store.durable_iroh_blobs_streaming]

use n0_future::StreamExt;

/// Classified error emitted by durable `/iroh-bytes/4` blob streaming.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum BlobTransferError {
    /// Provider aborted stream before sending chunks due to Basalt/UCAN permission denial.
    PermissionDenied,
    /// Provider rejected transfer due to direct-only path affinity loss or rate limit.
    DirectPathRequired,
    /// Bao Merkle tree or final BLAKE3 digest verification rejected tampered/corrupted bytes.
    IntegrityViolation(String),
    /// Payload exceeded the configured byte bound.
    BoundExceeded { actual: u64, maximum: u64 },
    /// Connection or stream dropped before completion.
    Disconnected(String),
    /// Transfer exceeded its explicit deadline.
    Timeout,
    /// Destination capability-rooted durable store rejected persistence.
    StorageFailure(String),
    /// Caller supplied an invalid canonical blob reference or empty bound.
    InvalidRequest(String),
}

impl std::fmt::Display for BlobTransferError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PermissionDenied => formatter.write_str("iroh-blobs transfer denied with AbortReason::Permission"),
            Self::DirectPathRequired => formatter.write_str("iroh-blobs bulk transfer refused without direct path"),
            Self::IntegrityViolation(detail) => {
                write!(formatter, "iroh-blobs Bao/BLAKE3 integrity violation: {detail}")
            }
            Self::BoundExceeded { actual, maximum } => {
                write!(formatter, "iroh-blobs payload {actual} bytes exceeds bound {maximum}")
            }
            Self::Disconnected(detail) => write!(formatter, "iroh-blobs connection/stream interrupted: {detail}"),
            Self::Timeout => formatter.write_str("iroh-blobs transfer timed out"),
            Self::StorageFailure(detail) => write!(formatter, "iroh-blobs durable store failure: {detail}"),
            Self::InvalidRequest(detail) => write!(formatter, "iroh-blobs invalid request: {detail}"),
        }
    }
}

impl std::error::Error for BlobTransferError {}

/// Verified durable receipt proving a blob was Bao-verified and persisted into a
/// capability-rooted [`crate::blocks::PersistentBlobStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableBlobFetchReceipt {
    pub blob_ref: String,
    pub iroh_hash: iroh_blobs::Hash,
    pub byte_len: u64,
    pub deduplicated: bool,
    pub durable_commit_ref: String,
}

/// Parameters for one Bao-verified durable `/iroh-bytes/4` blob fetch.
pub struct DurableBlobFetchInput<'a> {
    pub client: &'a iroh::Endpoint,
    pub provider_addr: iroh::EndpointAddr,
    pub expected_blob_ref: &'a str,
    pub expected_len: Option<u64>,
    pub destination_store: &'a crate::blocks::PersistentBlobStore,
    pub max_blob_bytes: usize,
    pub timeout: std::time::Duration,
}

/// Stream a blob over `/iroh-bytes/4`, verify its Bao tree and BLAKE3 digest incrementally,
/// and durably commit it into `destination_store` ONLY AFTER full integrity verification.
pub async fn fetch_and_commit_durable_blob(
    input: DurableBlobFetchInput<'_>,
) -> std::result::Result<DurableBlobFetchReceipt, BlobTransferError> {
    let max_bytes_u64 = u64::try_from(input.max_blob_bytes)
        .map_err(|_| BlobTransferError::InvalidRequest("max_blob_bytes does not fit u64".to_owned()))?;
    if max_bytes_u64 == 0 || max_bytes_u64 > input.destination_store.max_blob_bytes() {
        return Err(BlobTransferError::InvalidRequest(
            "fetch max_blob_bytes must be within 1..=destination_store.max_blob_bytes()".to_owned(),
        ));
    }
    let expected_hash = crate::blocks::iroh_hash_from_ref(input.expected_blob_ref)
        .map_err(|error| BlobTransferError::InvalidRequest(error.to_string()))?;
    let connection = tokio::time::timeout(input.timeout, input.client.connect(input.provider_addr, iroh_blobs::ALPN))
        .await
        .map_err(|_| BlobTransferError::Timeout)?
        .map_err(|error| BlobTransferError::Disconnected(error.to_string()))?;
    let bytes =
        tokio::time::timeout(input.timeout, receive_bao_verified_blob(connection, expected_hash, max_bytes_u64))
            .await
            .map_err(|_| BlobTransferError::Timeout)??;
    let actual_len = u64::try_from(bytes.len())
        .map_err(|_| BlobTransferError::InvalidRequest("received blob length does not fit u64".to_owned()))?;
    if let Some(expected_len) = input.expected_len
        && actual_len != expected_len
    {
        return Err(BlobTransferError::IntegrityViolation(format!(
            "blob length mismatch: expected {expected_len}, got {actual_len}"
        )));
    }
    let actual_ref = crate::codec::content_ref_from_bytes(&bytes);
    if actual_ref != input.expected_blob_ref {
        return Err(BlobTransferError::IntegrityViolation(format!(
            "final BLAKE3 mismatch: expected {}, got {actual_ref}",
            input.expected_blob_ref
        )));
    }
    let outcome = input
        .destination_store
        .put_verified(Some(input.expected_blob_ref), &bytes)
        .map_err(|error| BlobTransferError::StorageFailure(error.to_string()))?;
    let durable_commit_ref = durable_commit_receipt_ref(&outcome.blob_ref, outcome.byte_len);
    debug_assert_eq!(outcome.blob_ref, input.expected_blob_ref);
    debug_assert!(!durable_commit_ref.is_empty());
    Ok(DurableBlobFetchReceipt {
        blob_ref: outcome.blob_ref,
        iroh_hash: outcome.iroh_hash,
        byte_len: outcome.byte_len,
        deduplicated: outcome.deduplicated,
        durable_commit_ref,
    })
}

/// Receive one blob over an established `/iroh-bytes/4` connection with bounded Bao verification.
pub(super) async fn receive_bao_verified_blob(
    connection: iroh::endpoint::Connection,
    hash: iroh_blobs::Hash,
    maximum_bytes: u64,
) -> std::result::Result<Vec<u8>, BlobTransferError> {
    let maximum = usize::try_from(maximum_bytes)
        .map_err(|_| BlobTransferError::InvalidRequest("maximum_bytes does not fit usize".to_owned()))?;
    let mut bytes = Vec::new();
    let mut progress = iroh_blobs::get::request::get_blob(connection, hash);
    loop {
        match progress.next().await {
            Some(iroh_blobs::get::request::GetBlobItem::Item(bao_tree::io::BaoContentItem::Leaf(leaf))) => {
                append_verified_leaf(&mut bytes, &leaf.data, maximum, maximum_bytes)?;
            }
            Some(iroh_blobs::get::request::GetBlobItem::Item(bao_tree::io::BaoContentItem::Parent(_))) => {}
            Some(iroh_blobs::get::request::GetBlobItem::Done(_)) => break,
            Some(iroh_blobs::get::request::GetBlobItem::Error(get_error)) => {
                return Err(classify_get_error(&get_error));
            }
            None => {
                return Err(BlobTransferError::Disconnected(
                    "iroh-blobs stream terminated without Done item".to_owned(),
                ));
            }
        }
    }
    debug_assert!(bytes.len() <= maximum);
    debug_assert_eq!(u64::try_from(maximum).ok(), Some(maximum_bytes));
    Ok(bytes)
}

fn append_verified_leaf(
    bytes: &mut Vec<u8>,
    data: &[u8],
    maximum: usize,
    maximum_bytes: u64,
) -> std::result::Result<(), BlobTransferError> {
    let next_length_bytes = bytes.len().checked_add(data.len()).ok_or_else(|| {
        BlobTransferError::InvalidRequest("iroh-blobs received payload length overflowed usize".to_owned())
    })?;
    if next_length_bytes > maximum {
        let actual = u64::try_from(next_length_bytes).map_err(|_| {
            BlobTransferError::InvalidRequest("iroh-blobs received payload length does not fit u64".to_owned())
        })?;
        return Err(BlobTransferError::BoundExceeded {
            actual,
            maximum: maximum_bytes,
        });
    }
    bytes.extend_from_slice(data);
    Ok(())
}

fn classify_get_error(error: &iroh_blobs::get::GetError) -> BlobTransferError {
    if let Some(code) = error.iroh_error_code() {
        if code == iroh_blobs::protocol::ERR_PERMISSION {
            return BlobTransferError::PermissionDenied;
        }
        if code == iroh_blobs::protocol::ERR_LIMIT {
            return BlobTransferError::DirectPathRequired;
        }
    }
    if let iroh_blobs::get::GetError::Decode {
        source:
            iroh_blobs::get::fsm::DecodeError::LeafHashMismatch { .. }
            | iroh_blobs::get::fsm::DecodeError::ParentHashMismatch { .. },
        ..
    } = error
    {
        return BlobTransferError::IntegrityViolation(error.to_string());
    }
    let message = error.to_string();
    debug_assert!(!message.is_empty());
    debug_assert_ne!(error.iroh_error_code(), Some(iroh_blobs::protocol::ERR_PERMISSION));
    BlobTransferError::Disconnected(message)
}

fn durable_commit_receipt_ref(blob_ref: &str, byte_len: u64) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"onixresearch.molten.content-store.durable-commit-receipt.v1\0");
    hasher.update(blob_ref.as_bytes());
    hasher.update(&byte_len.to_le_bytes());
    crate::codec::content_ref_from_blake3_hash(hasher.finalize())
}
