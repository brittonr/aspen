#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) const NODE_MAGIC: [u8; 4] = *b"MPL1";
pub(super) const LEAF_KIND: u8 = 1;
pub(super) const INTERNAL_KIND: u8 = 2;

pub(super) fn put_bytes_u16(target: &mut Vec<u8>, bytes: &[u8]) -> Result<(), super::super::MerkleError> {
    let len_bytes =
        u16::try_from(bytes.len()).map_err(|_| super::super::MerkleError::NodeEncodingMalformed("u16-length"))?;
    target.extend_from_slice(&len_bytes.to_le_bytes());
    target.extend_from_slice(bytes);
    Ok(())
}

pub(super) fn put_bytes_u32(target: &mut Vec<u8>, bytes: &[u8]) -> Result<(), super::super::MerkleError> {
    let len_bytes =
        u32::try_from(bytes.len()).map_err(|_| super::super::MerkleError::NodeEncodingMalformed("u32-length"))?;
    target.extend_from_slice(&len_bytes.to_le_bytes());
    target.extend_from_slice(bytes);
    Ok(())
}

pub(super) struct Cursor<'a> {
    bytes: &'a [u8],
    offset_bytes: usize,
}

impl<'a> Cursor<'a> {
    pub(super) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset_bytes: 0 }
    }

    pub(super) fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.offset_bytes)
    }

    pub(super) fn take(&mut self, count_bytes: usize) -> Result<&'a [u8], super::super::MerkleError> {
        let end = self
            .offset_bytes
            .checked_add(count_bytes)
            .ok_or(super::super::MerkleError::NodeEncodingMalformed("offset-overflow"))?;
        let value = self
            .bytes
            .get(self.offset_bytes..end)
            .ok_or(super::super::MerkleError::NodeEncodingMalformed("truncated"))?;
        self.offset_bytes = end;
        Ok(value)
    }

    pub(super) fn u8(&mut self) -> Result<u8, super::super::MerkleError> {
        self.take(1)?.first().copied().ok_or(super::super::MerkleError::NodeEncodingMalformed("u8"))
    }

    pub(super) fn u16(&mut self) -> Result<u16, super::super::MerkleError> {
        let bytes = self.take(core::mem::size_of::<u16>())?;
        let array = <[u8; core::mem::size_of::<u16>()]>::try_from(bytes)
            .map_err(|_| super::super::MerkleError::NodeEncodingMalformed("u16"))?;
        Ok(u16::from_le_bytes(array))
    }

    pub(super) fn u32(&mut self) -> Result<u32, super::super::MerkleError> {
        let bytes = self.take(core::mem::size_of::<u32>())?;
        let array = <[u8; core::mem::size_of::<u32>()]>::try_from(bytes)
            .map_err(|_| super::super::MerkleError::NodeEncodingMalformed("u32"))?;
        Ok(u32::from_le_bytes(array))
    }

    pub(super) fn bytes_u16(&mut self) -> Result<Vec<u8>, super::super::MerkleError> {
        let len_bytes = usize::from(self.u16()?);
        self.take(len_bytes).map(<[u8]>::to_vec)
    }

    pub(super) fn bytes_u32(&mut self) -> Result<Vec<u8>, super::super::MerkleError> {
        let len_bytes =
            usize::try_from(self.u32()?).map_err(|_| super::super::MerkleError::NodeEncodingMalformed("usize"))?;
        self.take(len_bytes).map(<[u8]>::to_vec)
    }

    pub(super) fn string_u16(&mut self) -> Result<String, super::super::MerkleError> {
        String::from_utf8(self.bytes_u16()?).map_err(|_| super::super::MerkleError::NodeEncodingMalformed("utf8"))
    }
}
