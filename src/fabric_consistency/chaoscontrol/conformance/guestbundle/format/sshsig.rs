//! Pure verification of the OpenSSH `SSHSIG` detached signatures (`ssh-keygen -Y sign`) that
//! ChaosControl's campaign tool writes with one disposable ed25519 key. Only ed25519 keys and the
//! `sha512` message hash are admitted.

// pqc-interop-quarantine: OpenSSH SSHSIG (ssh-keygen -Y sign) external Ed25519 detached signature
// interop

use sha2::Digest;

const MAGIC: &[u8] = b"SSHSIG";
const VERSION: u32 = 1;
const KEY_TYPE: &str = "ssh-ed25519";
const HASH_ALGORITHM: &str = "sha512";
const ARMOR_BEGIN: &str = "-----BEGIN SSH SIGNATURE-----";
const ARMOR_END: &str = "-----END SSH SIGNATURE-----";
const MAX_ARMORED_BYTES: usize = 4_096;
const ED25519_KEY_BYTES: usize = 32;
const ED25519_SIGNATURE_BYTES: usize = 64;

/// The ed25519 key of one `ssh-ed25519 <base64>` public key line, with its wire blob.
pub(in super::super) struct PublicKey {
    blob: Vec<u8>,
    key: ed25519_dalek::VerifyingKey,
}

pub(in super::super) fn public_key(line: &str) -> Result<PublicKey, super::ImportIssue> {
    let body = line
        .strip_prefix("ssh-ed25519 ")
        .filter(|body| !body.is_empty() && !body.contains(char::is_whitespace))
        .ok_or(super::ImportIssue::Trust)?;
    let blob = data_encoding::BASE64.decode(body.as_bytes()).map_err(|_| super::ImportIssue::Trust)?;
    let mut reader = Reader(&blob);
    let kind = reader.string().map_err(|_| super::ImportIssue::Trust)?;
    let key = reader.string().map_err(|_| super::ImportIssue::Trust)?;
    reader.finish().map_err(|_| super::ImportIssue::Trust)?;
    let key: [u8; ED25519_KEY_BYTES] = key.try_into().map_err(|_| super::ImportIssue::Trust)?;
    if kind != KEY_TYPE.as_bytes() {
        return Err(super::ImportIssue::Trust);
    }
    let key = ed25519_dalek::VerifyingKey::from_bytes(&key).map_err(|_| super::ImportIssue::Trust)?;
    Ok(PublicKey { blob, key })
}

/// Verify one armored signature by `key` over `message` in `namespace`.
pub(in super::super) fn verify(
    key: &PublicKey,
    namespace: &str,
    message: &[u8],
    armored: &str,
) -> Result<(), super::ImportIssue> {
    let blob = dearmor(armored)?;
    let mut reader = Reader(&blob);
    if reader.take(MAGIC.len())? != MAGIC || reader.u32()? != VERSION || reader.string()? != key.blob.as_slice() {
        return Err(super::ImportIssue::Signature);
    }
    if reader.string()? != namespace.as_bytes()
        || !reader.string()?.is_empty()
        || reader.string()? != HASH_ALGORITHM.as_bytes()
    {
        return Err(super::ImportIssue::Signature);
    }
    let signature = reader.string()?;
    reader.finish()?;
    let mut inner = Reader(signature);
    if inner.string()? != KEY_TYPE.as_bytes() {
        return Err(super::ImportIssue::Signature);
    }
    let signature: [u8; ED25519_SIGNATURE_BYTES] =
        inner.string()?.try_into().map_err(|_| super::ImportIssue::Signature)?;
    inner.finish()?;
    key.key
        .verify_strict(&signed_data(namespace, message)?, &ed25519_dalek::Signature::from_bytes(&signature))
        .map_err(|_| super::ImportIssue::Signature)
}

/// The exact bytes `ssh-keygen -Y` signs: the magic preamble, namespace, reserved field, hash
/// algorithm and the SHA-512 of the message.
pub(in super::super) fn signed_data(namespace: &str, message: &[u8]) -> Result<Vec<u8>, super::ImportIssue> {
    let digest = sha2::Sha512::digest(message);
    let parts = [namespace.as_bytes(), b"", HASH_ALGORITHM.as_bytes(), digest.as_slice()];
    let mut data = Vec::with_capacity(MAGIC.len() + parts.iter().map(|part| part.len() + 4).sum::<usize>());
    data.extend_from_slice(MAGIC);
    for part in parts {
        data.extend_from_slice(&ssh_string(part)?);
    }
    Ok(data)
}

/// One SSH wire `string`: a big-endian `u32` length, then the bytes.
pub(in super::super) fn ssh_string(part: &[u8]) -> Result<Vec<u8>, super::ImportIssue> {
    let length = u32::try_from(part.len()).map_err(|_| super::ImportIssue::Bounds)?;
    let mut encoded = Vec::with_capacity(part.len() + 4);
    encoded.extend_from_slice(&length.to_be_bytes());
    encoded.extend_from_slice(part);
    Ok(encoded)
}

fn dearmor(armored: &str) -> Result<Vec<u8>, super::ImportIssue> {
    if armored.len() > MAX_ARMORED_BYTES {
        return Err(super::ImportIssue::Signature);
    }
    let body = armored
        .trim()
        .strip_prefix(ARMOR_BEGIN)
        .and_then(|rest| rest.strip_suffix(ARMOR_END))
        .ok_or(super::ImportIssue::Signature)?;
    let joined: String = body.lines().map(str::trim).collect();
    data_encoding::BASE64.decode(joined.as_bytes()).map_err(|_| super::ImportIssue::Signature)
}

/// Bounded reader for the SSH wire encoding; every malformed length is a signature denial.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], super::ImportIssue> {
        if self.0.len() < length {
            return Err(super::ImportIssue::Signature);
        }
        let (head, rest) = self.0.split_at(length);
        self.0 = rest;
        Ok(head)
    }

    fn u32(&mut self) -> Result<u32, super::ImportIssue> {
        let bytes: [u8; 4] = self.take(4)?.try_into().map_err(|_| super::ImportIssue::Signature)?;
        Ok(u32::from_be_bytes(bytes))
    }

    fn string(&mut self) -> Result<&'a [u8], super::ImportIssue> {
        let length = usize::try_from(self.u32()?).map_err(|_| super::ImportIssue::Signature)?;
        self.take(length)
    }

    fn finish(&self) -> Result<(), super::ImportIssue> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(super::ImportIssue::Signature)
        }
    }
}
