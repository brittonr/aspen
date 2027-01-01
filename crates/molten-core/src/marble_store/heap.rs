use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The version byte of every block frame.
pub const BLOCK_FRAME_VERSION: u8 = 1;
/// Bytes before a frame's payload: the version byte and the digest.
pub const FRAME_HEADER_BYTES: u32 = 33;
const NODE_REF_PREFIX: &str = "blake3:";

/// One decoded block frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockFrame<'a> {
    pub digest: Digest,
    pub payload: &'a [u8],
}

/// Parse a Prolly node reference into its fixed-length digest.
///
/// Only the canonical form, `blake3:` followed by 64 lowercase hexadecimal
/// digits, is accepted, so the digest renders back to the identical reference.
// r[impl aspen.marble_store.art_index]
pub fn digest_of_node_ref(node_ref: &crate::prolly_map::PageRef) -> Result<Digest, MarbleStoreIssue> {
    let hex = node_ref.as_str().strip_prefix(NODE_REF_PREFIX).ok_or(MarbleStoreIssue::InvalidNodeRef)?;
    if hex.len() != DIGEST_BYTES * 2 {
        return Err(MarbleStoreIssue::InvalidNodeRef);
    }
    let mut digest = [0_u8; DIGEST_BYTES];
    for (slot, pair) in digest.iter_mut().zip(hex.as_bytes().chunks_exact(2)) {
        let [high, low] = pair else {
            return Err(MarbleStoreIssue::InvalidNodeRef);
        };
        *slot = (hex_value(*high)? << 4) | hex_value(*low)?;
    }
    Ok(digest)
}

/// Render a digest as its canonical Prolly node reference.
pub fn node_ref_of_digest(digest: &Digest) -> crate::prolly_map::PageRef {
    let mut text = String::with_capacity(NODE_REF_PREFIX.len().saturating_add(DIGEST_BYTES * 2));
    text.push_str(NODE_REF_PREFIX);
    for byte in digest {
        text.push(hex_digit(byte >> 4));
        text.push(hex_digit(byte & 0x0f));
    }
    crate::prolly_map::PageRef::new(text)
}

/// Frame a block payload under its digest for the marble heap.
///
/// The digest travels with the payload so a crash recovery can rebuild the
/// index from the heap alone.
pub fn encode_block_frame(digest: &Digest, payload: &[u8], max_object_bytes: u32) -> Result<Vec<u8>, MarbleStoreIssue> {
    let length_bytes = u32::try_from(payload.len())
        .ok()
        .and_then(|bytes| bytes.checked_add(FRAME_HEADER_BYTES))
        .filter(|bytes| *bytes <= max_object_bytes)
        .ok_or(MarbleStoreIssue::PayloadTooLarge)?;
    let capacity_bytes = usize::try_from(length_bytes).map_err(|_| MarbleStoreIssue::PayloadTooLarge)?;
    let mut frame = Vec::with_capacity(capacity_bytes);
    frame.push(BLOCK_FRAME_VERSION);
    frame.extend_from_slice(digest);
    frame.extend_from_slice(payload);
    Ok(frame)
}

/// Decode one block frame read back from the heap.
pub fn decode_block_frame(frame: &[u8], max_object_bytes: u32) -> Result<BlockFrame<'_>, MarbleStoreIssue> {
    let is_within_bound = u32::try_from(frame.len()).is_ok_and(|length| length <= max_object_bytes);
    if !is_within_bound {
        return Err(MarbleStoreIssue::PayloadTooLarge);
    }
    let (&version, rest) = frame.split_first().ok_or(MarbleStoreIssue::TruncatedFrame)?;
    if version != BLOCK_FRAME_VERSION {
        return Err(MarbleStoreIssue::UnknownFrameVersion(version));
    }
    let (digest, payload) = rest.split_first_chunk::<DIGEST_BYTES>().ok_or(MarbleStoreIssue::TruncatedFrame)?;
    Ok(BlockFrame {
        digest: *digest,
        payload,
    })
}

const fn hex_value(digit: u8) -> Result<u8, MarbleStoreIssue> {
    match digit {
        b'0'..=b'9' => Ok(digit.saturating_sub(b'0')),
        b'a'..=b'f' => Ok(digit.saturating_sub(b'a').saturating_add(10)),
        _ => Err(MarbleStoreIssue::InvalidNodeRef),
    }
}

const fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => u8::saturating_add(b'0', nibble) as char,
        _ => u8::saturating_add(b'a', nibble).saturating_sub(10) as char,
    }
}
