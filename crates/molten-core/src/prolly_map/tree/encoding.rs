use super::super::*;
use super::codec::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const EMPTY_BYTES: usize = 0;

// r[impl molten.prolly_map.canonical_nodes]
pub fn encode_leaf(profile: &MerkleSpec, entries: &[SemanticEntry]) -> Result<EncodedBlock, Vec<MerkleError>> {
    let mut issues = validate_entries(profile, entries);
    if length_exceeds(entries.len(), profile.limits.max_entries) {
        issues.push(MerkleError::EntryLimitExceeded);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let bytes = leaf_bytes(profile, entries).map_err(|issue| vec![issue])?;
    enforce_node_size(profile, bytes.len()).map_err(|issue| vec![issue])?;
    let node_ref = node_identity(&profile.leaf_domain, &profile.profile_ref, &bytes).map_err(|issue| vec![issue])?;
    Ok(EncodedBlock { node_ref, bytes })
}

pub fn encode_internal(profile: &MerkleSpec, children: &[ChildRange]) -> Result<EncodedBlock, Vec<MerkleError>> {
    let issues = validate_children(profile, children);
    if !issues.is_empty() {
        return Err(issues);
    }
    let bytes = internal_bytes(profile, children).map_err(|issue| vec![issue])?;
    enforce_node_size(profile, bytes.len()).map_err(|issue| vec![issue])?;
    let node_ref =
        node_identity(&profile.internal_domain, &profile.profile_ref, &bytes).map_err(|issue| vec![issue])?;
    Ok(EncodedBlock { node_ref, bytes })
}

pub fn decode_block(profile: &MerkleSpec, block: &EncodedBlock) -> Result<MerklePage, Vec<MerkleError>> {
    let mut cursor = Cursor::new(&block.bytes);
    let magic = cursor.take(NODE_MAGIC.len()).map_err(|issue| vec![issue])?;
    if magic != NODE_MAGIC {
        return Err(vec![MerkleError::NodeEncodingMalformed("magic")]);
    }
    let version = cursor.u32().map_err(|issue| vec![issue])?;
    if version != profile.format_version {
        return Err(vec![MerkleError::NodeEncodingMalformed("version")]);
    }
    let kind = cursor.u8().map_err(|issue| vec![issue])?;
    let profile_ref = cursor.string_u16().map_err(|issue| vec![issue])?;
    if profile_ref != profile.profile_ref.as_str() {
        return Err(vec![MerkleError::NodeProfileMismatch]);
    }
    let count = cursor.u32().map_err(|issue| vec![issue])?;
    let node = match kind {
        LEAF_KIND => decode_leaf(profile, block, &mut cursor, count)?,
        INTERNAL_KIND => decode_internal(profile, block, &mut cursor, count)?,
        _ => return Err(vec![MerkleError::NodeEncodingMalformed("kind")]),
    };
    if cursor.remaining() != EMPTY_BYTES {
        return Err(vec![MerkleError::NodeEncodingTrailingBytes]);
    }
    debug_assert_eq!(version, profile.format_version);
    debug_assert_eq!(cursor.remaining(), EMPTY_BYTES);
    Ok(node)
}

pub fn validate_entries(profile: &MerkleSpec, entries: &[SemanticEntry]) -> Vec<MerkleError> {
    let mut has_empty_key = false;
    let mut has_key_limit_exceeded = false;
    let mut has_value_limit_exceeded = false;
    let mut has_duplicate_key = false;
    let mut has_unsorted_entries = false;
    let mut prior: Option<&[u8]> = None;
    for entry in entries {
        if entry.key.is_empty() {
            has_empty_key = true;
        }
        if length_exceeds(entry.key.len(), profile.limits.max_key_bytes) {
            has_key_limit_exceeded = true;
        }
        if length_exceeds(entry.value.len(), profile.limits.max_value_bytes) {
            has_value_limit_exceeded = true;
        }
        if prior.is_some_and(|key| key >= entry.key.as_slice()) {
            if prior == Some(entry.key.as_slice()) {
                has_duplicate_key = true;
            } else {
                has_unsorted_entries = true;
            }
        }
        prior = Some(&entry.key);
    }
    let mut issues = Vec::with_capacity(5);
    if has_empty_key {
        issues.push(MerkleError::EmptyKey);
    }
    if has_key_limit_exceeded {
        issues.push(MerkleError::KeyLimitExceeded);
    }
    if has_value_limit_exceeded {
        issues.push(MerkleError::ValueLimitExceeded);
    }
    if has_duplicate_key {
        issues.push(MerkleError::DuplicateKey);
    }
    if has_unsorted_entries {
        issues.push(MerkleError::EntriesNotStrictlySorted);
    }
    issues.sort();
    issues.dedup();
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    debug_assert!(!issues.is_empty() || (!has_empty_key && !has_duplicate_key && !has_unsorted_entries));
    issues
}

pub fn leaf_encoded_len(profile: &MerkleSpec, entries: &[SemanticEntry]) -> Result<u32, MerkleError> {
    let bytes = leaf_bytes(profile, entries)?;
    u32::try_from(bytes.len()).map_err(|_| MerkleError::NodeSizeLimitExceeded)
}

pub fn internal_encoded_len(profile: &MerkleSpec, children: &[ChildRange]) -> Result<u32, MerkleError> {
    let bytes = internal_bytes(profile, children)?;
    u32::try_from(bytes.len()).map_err(|_| MerkleError::NodeSizeLimitExceeded)
}

fn leaf_bytes(profile: &MerkleSpec, entries: &[SemanticEntry]) -> Result<Vec<u8>, MerkleError> {
    let reserve_bytes = usize::try_from(profile.max_node_bytes).map_err(|_| MerkleError::NodeSizeLimitExceeded)?;
    let mut bytes = Vec::with_capacity(reserve_bytes);
    header(&mut bytes, profile, LEAF_KIND, entries.len())?;
    for entry in entries {
        put_bytes_u16(&mut bytes, &entry.key)?;
        put_bytes_u32(&mut bytes, &entry.value)?;
    }
    Ok(bytes)
}

fn internal_bytes(profile: &MerkleSpec, children: &[ChildRange]) -> Result<Vec<u8>, MerkleError> {
    let reserve_bytes = usize::try_from(profile.max_node_bytes).map_err(|_| MerkleError::NodeSizeLimitExceeded)?;
    let mut bytes = Vec::with_capacity(reserve_bytes);
    header(&mut bytes, profile, INTERNAL_KIND, children.len())?;
    for child in children {
        put_bytes_u16(&mut bytes, &child.min_key)?;
        put_bytes_u16(&mut bytes, &child.max_key)?;
        put_bytes_u16(&mut bytes, child.node_ref.as_str().as_bytes())?;
        bytes.extend_from_slice(&child.encoded_len.to_le_bytes());
    }
    Ok(bytes)
}

fn header(bytes: &mut Vec<u8>, profile: &MerkleSpec, kind: u8, count: usize) -> Result<(), MerkleError> {
    bytes.extend_from_slice(&NODE_MAGIC);
    bytes.extend_from_slice(&profile.format_version.to_le_bytes());
    bytes.push(kind);
    put_bytes_u16(bytes, profile.profile_ref.as_str().as_bytes())?;
    let count = u32::try_from(count).map_err(|_| MerkleError::EntryLimitExceeded)?;
    bytes.extend_from_slice(&count.to_le_bytes());
    Ok(())
}

fn decode_leaf(
    profile: &MerkleSpec,
    block: &EncodedBlock,
    cursor: &mut Cursor<'_>,
    count: u32,
) -> Result<MerklePage, Vec<MerkleError>> {
    if count > profile.limits.max_entries {
        return Err(vec![MerkleError::EntryLimitExceeded]);
    }
    let count = usize::try_from(count).map_err(|_| vec![MerkleError::EntryLimitExceeded])?;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        entries.push(SemanticEntry {
            key: cursor.bytes_u16().map_err(|issue| vec![issue])?,
            value: cursor.bytes_u32().map_err(|issue| vec![issue])?,
        });
    }
    let issues = validate_entries(profile, &entries);
    if !issues.is_empty() {
        return Err(issues);
    }
    validate_decoded_identity(profile, block, &profile.leaf_domain)?;
    let encoded_len = u32::try_from(block.bytes.len()).map_err(|_| vec![MerkleError::NodeSizeLimitExceeded])?;
    debug_assert_eq!(entries.len(), count);
    debug_assert!(encoded_len <= profile.max_node_bytes);
    Ok(MerklePage::Leaf(LeafPage {
        schema: PROLLY_LEAF_SCHEMA.to_string(),
        profile_ref: profile.profile_ref.clone(),
        entries,
        encoded_len,
        node_ref: block.node_ref.clone(),
    }))
}

fn decode_internal(
    profile: &MerkleSpec,
    block: &EncodedBlock,
    cursor: &mut Cursor<'_>,
    count: u32,
) -> Result<MerklePage, Vec<MerkleError>> {
    if count == 0 || count > u32::from(profile.max_fanout) {
        return Err(vec![MerkleError::InternalFanoutExceeded]);
    }
    let count = usize::try_from(count).map_err(|_| vec![MerkleError::InternalFanoutExceeded])?;
    let mut children = Vec::with_capacity(count);
    for _ in 0..count {
        let min_key = cursor.bytes_u16().map_err(|issue| vec![issue])?;
        let max_key = cursor.bytes_u16().map_err(|issue| vec![issue])?;
        let node_ref = cursor.string_u16().map_err(|issue| vec![issue])?;
        let encoded_len = cursor.u32().map_err(|issue| vec![issue])?;
        children.push(ChildRange {
            min_key,
            max_key,
            node_ref: PageRef::new(node_ref),
            encoded_len,
        });
    }
    let issues = validate_children(profile, &children);
    if !issues.is_empty() {
        return Err(issues);
    }
    validate_decoded_identity(profile, block, &profile.internal_domain)?;
    let encoded_len = u32::try_from(block.bytes.len()).map_err(|_| vec![MerkleError::NodeSizeLimitExceeded])?;
    debug_assert_eq!(children.len(), count);
    debug_assert!(encoded_len <= profile.max_node_bytes);
    Ok(MerklePage::Internal(InternalPage {
        schema: PROLLY_INTERNAL_SCHEMA.to_string(),
        profile_ref: profile.profile_ref.clone(),
        children,
        encoded_len,
        node_ref: block.node_ref.clone(),
    }))
}

fn validate_children(profile: &MerkleSpec, children: &[ChildRange]) -> Vec<MerkleError> {
    let mut issues = Vec::with_capacity(4);
    if children.is_empty() {
        issues.push(MerkleError::EmptyInternalNode);
    }
    if children.len() > usize::from(profile.max_fanout) {
        issues.push(MerkleError::InternalFanoutExceeded);
    }
    let mut has_invalid_range = false;
    let mut has_overlap = false;
    let mut prior_max: Option<&[u8]> = None;
    for child in children {
        if child.min_key.is_empty() || child.min_key > child.max_key || !is_content_ref(child.node_ref.as_str()) {
            has_invalid_range = true;
        }
        if prior_max.is_some_and(|prior| prior >= child.min_key.as_slice()) {
            has_overlap = true;
        }
        prior_max = Some(&child.max_key);
    }
    if has_invalid_range {
        issues.push(MerkleError::ChildRangeInvalid);
    }
    if has_overlap {
        issues.push(MerkleError::ChildRangeOverlap);
    }
    issues.sort();
    issues.dedup();
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    debug_assert!(!issues.is_empty() || (!children.is_empty() && !has_overlap));
    issues
}

fn validate_decoded_identity(profile: &MerkleSpec, block: &EncodedBlock, domain: &str) -> Result<(), Vec<MerkleError>> {
    enforce_node_size(profile, block.bytes.len()).map_err(|issue| vec![issue])?;
    let expected = node_identity(domain, &profile.profile_ref, &block.bytes).map_err(|issue| vec![issue])?;
    if expected != block.node_ref {
        return Err(vec![MerkleError::NodeIdentityMismatch]);
    }
    Ok(())
}

fn enforce_node_size(profile: &MerkleSpec, node_bytes: usize) -> Result<(), MerkleError> {
    let maximum = usize::try_from(profile.max_node_bytes).map_err(|_| MerkleError::NodeSizeLimitExceeded)?;
    if node_bytes > maximum {
        return Err(MerkleError::NodeSizeLimitExceeded);
    }
    Ok(())
}

fn length_exceeds(count: usize, maximum: u32) -> bool {
    match u32::try_from(count) {
        Ok(value) => value > maximum,
        Err(_) => true,
    }
}

fn node_identity(domain: &str, profile_ref: &SpecRef, bytes: &[u8]) -> Result<PageRef, MerkleError> {
    let mut hasher = hasher(domain)?;
    hasher.update_tagged_str(b"profile-ref", profile_ref.as_str()).map_err(identity_issue)?;
    hasher.update_tagged_bytes(b"node-bytes", bytes).map_err(identity_issue)?;
    Ok(PageRef::new(format!("blake3:{}", hasher.finish().to_hex())))
}
