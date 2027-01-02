//! Trust-root persistence, logical-tick ledger I/O, validation, and session token MAC helpers.

use std::io::Read;

const TRUST_ROOT_FILE: &str = "local-personal-trust-root.v1";
const LOGICAL_TICK_FILE: &str = "local-personal-logical-tick.v1";
const SECRET_MODE: u32 = 0o600;
const MAX_TRUST_ROOT_FILE_BYTES: u64 = 512;
const MAX_TICK_FILE_BYTES: u64 = 128;
const TRUST_ROOT_DOMAIN: &str = "onixresearch.molten.local-personal.trust-root.v1";

pub(super) struct SessionTokenInput<'a> {
    pub(super) secret: &'a [u8; super::types::TRUST_ROOT_SECRET_BYTES],
    pub(super) node_id: &'a str,
    pub(super) bound_uid: u32,
    pub(super) binding: &'a molten_core::fabric::FabricPortBinding,
    pub(super) scopes: &'a [String],
    pub(super) issued_at_tick: u64,
    pub(super) expires_at_tick: u64,
    pub(super) session_nonce: u64,
}

pub(super) fn validate_instance_id(node_id: &str) -> crate::error::Result<()> {
    if node_id.trim().is_empty() || node_id.len() > 128 {
        return Err(crate::error::Failure::invalid_harness(
            "local personal node_id must be 1..=128 non-blank characters",
        ));
    }
    if !node_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')) {
        return Err(crate::error::Failure::invalid_harness("local personal node_id contains invalid characters"));
    }
    Ok(())
}

pub(super) fn normalize_scopes(scopes: &[String]) -> crate::error::Result<Vec<String>> {
    if scopes.is_empty() || scopes.len() > super::types::MAX_SCOPES_PER_SESSION {
        return Err(crate::error::Failure::invalid_harness(format!(
            "session UCAN delegation requires 1..={} explicit scopes",
            super::types::MAX_SCOPES_PER_SESSION
        )));
    }
    let mut set = std::collections::BTreeSet::new();
    for scope in scopes {
        if scope.trim().is_empty() || scope.contains('\n') || scope.contains('\0') {
            return Err(crate::error::Failure::invalid_harness(
                "session UCAN scope must be non-empty single-line text",
            ));
        }
        set.insert(scope.clone());
    }
    Ok(set.into_iter().collect())
}

pub(super) fn load_or_bootstrap_trust_root(
    secrets_scope: &crate::node_state::Scope,
) -> crate::error::Result<([u8; super::types::TRUST_ROOT_SECRET_BYTES], String, bool, Option<u32>)> {
    let path = crate::node_state::RelativePath::parse(TRUST_ROOT_FILE)?;
    match secrets_scope.observe_file(&path)? {
        crate::node_state::FileObservation::Missing => {
            let secret = read_os_entropy()?;
            let root_ref = molten_core::protocol_oracle::domain_ref(TRUST_ROOT_DOMAIN, &secret);
            let encoded = format!("{}\n{root_ref}\n", encode_hex(&secret));
            secrets_scope.write_new_restricted(&path, encoded.as_bytes(), SECRET_MODE)?;
            let uid = read_file_owner_uid(secrets_scope, &path)?;
            Ok((secret, root_ref, true, uid))
        }
        crate::node_state::FileObservation::NonRegular(kind) => Err(crate::error::Failure::invalid_harness(format!(
            "local personal trust root must be a regular file, found {kind:?}"
        ))),
        crate::node_state::FileObservation::Regular(handle) => {
            if let Some(mode) = handle.unix_mode()
                && (mode & 0o077) != 0
            {
                return Err(crate::error::Failure::invalid_harness(format!(
                    "local personal trust root has overly permissive mode {:o}; expected 0600",
                    mode & 0o777
                )));
            }
            let raw = handle.read_bounded(MAX_TRUST_ROOT_FILE_BYTES)?;
            let text = std::str::from_utf8(&raw)
                .map_err(|_| crate::error::Failure::invalid_harness("local personal trust root is not UTF-8"))?;
            let mut lines = text.lines();
            let secret_hex = lines
                .next()
                .ok_or_else(|| crate::error::Failure::invalid_harness("local personal trust root missing secret"))?;
            let stored_ref = lines
                .next()
                .ok_or_else(|| crate::error::Failure::invalid_harness("local personal trust root missing ref"))?;
            if lines.next().is_some() {
                return Err(crate::error::Failure::invalid_harness(
                    "local personal trust root has unexpected trailing lines",
                ));
            }
            let secret = decode_hex_32(secret_hex)?;
            let expected_ref = molten_core::protocol_oracle::domain_ref(TRUST_ROOT_DOMAIN, &secret);
            if stored_ref != expected_ref {
                return Err(crate::error::Failure::invalid_harness("local personal trust root ref integrity mismatch"));
            }
            let uid = read_file_owner_uid(secrets_scope, &path)?;
            debug_assert_eq!(stored_ref, expected_ref);
            debug_assert!(!expected_ref.is_empty());
            Ok((secret, expected_ref, false, uid))
        }
    }
}

fn read_file_owner_uid(
    scope: &crate::node_state::Scope,
    path: &crate::node_state::RelativePath,
) -> crate::error::Result<Option<u32>> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let file = scope.open_database_file(path)?;
        let metadata = file.metadata().map_err(crate::error::Failure::from)?;
        Ok(Some(metadata.uid()))
    }
    #[cfg(not(unix))]
    {
        let _ = (scope, path);
        Ok(None)
    }
}

pub(super) fn load_or_init_logical_tick(ledger_scope: &crate::node_state::Scope) -> crate::error::Result<(u64, bool)> {
    let path = crate::node_state::RelativePath::parse(LOGICAL_TICK_FILE)?;
    match ledger_scope.observe_file(&path)? {
        crate::node_state::FileObservation::Missing => {
            persist_logical_tick(ledger_scope, 1)?;
            Ok((1, false))
        }
        crate::node_state::FileObservation::NonRegular(kind) => Err(crate::error::Failure::invalid_harness(format!(
            "local personal logical tick state must be a regular file, found {kind:?}"
        ))),
        crate::node_state::FileObservation::Regular(handle) => {
            let raw = handle.read_bounded(MAX_TICK_FILE_BYTES)?;
            let text = std::str::from_utf8(&raw).map_err(|_| {
                crate::error::Failure::invalid_harness("local personal logical tick state is not UTF-8")
            })?;
            let tick = text
                .trim()
                .parse::<u64>()
                .map_err(|_| crate::error::Failure::invalid_harness("local personal logical tick state is corrupt"))?;
            if tick == 0 {
                return Err(crate::error::Failure::invalid_harness("local personal logical tick must be >= 1"));
            }
            debug_assert!(tick >= 1);
            debug_assert!(!text.trim().is_empty());
            Ok((tick, true))
        }
    }
}

pub(super) fn persist_logical_tick(ledger_scope: &crate::node_state::Scope, tick: u64) -> crate::error::Result<()> {
    let path = crate::node_state::RelativePath::parse(LOGICAL_TICK_FILE)?;
    let bytes = format!("{tick}\n");
    ledger_scope.write_restricted(&path, bytes.as_bytes(), SECRET_MODE)
}

fn read_os_entropy() -> crate::error::Result<[u8; super::types::TRUST_ROOT_SECRET_BYTES]> {
    #[cfg(unix)]
    {
        let mut file = std::fs::File::open("/dev/urandom").map_err(|error| {
            crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!("failed to open /dev/urandom for local personal trust root: {error}"),
            )
        })?;
        let mut bytes = [0u8; super::types::TRUST_ROOT_SECRET_BYTES];
        file.read_exact(&mut bytes).map_err(|error| {
            crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!("failed to read OS entropy for local personal trust root: {error}"),
            )
        })?;
        Ok(bytes)
    }
    #[cfg(not(unix))]
    {
        Err(crate::error::Failure::classified(
            crate::error::FailureClass::CapabilityUnavailable,
            "local personal trust root OS entropy requires unix /dev/urandom",
        ))
    }
}

pub(super) fn compute_session_token_ref(input: &SessionTokenInput<'_>) -> crate::error::Result<String> {
    let mut payload = FramedPayload::with_capacity(256);
    payload.push_field(input.secret)?;
    payload.push_field(input.node_id.as_bytes())?;
    payload.push_raw(&input.bound_uid.to_be_bytes());
    payload.push_field(input.binding.key.port_id.as_bytes())?;
    payload.push_field(input.binding.key.version.as_bytes())?;
    payload.push_field(input.binding.class.as_str().as_bytes())?;
    payload.push_field(input.binding.implementation_profile.as_bytes())?;
    for scope in input.scopes {
        payload.push_field(scope.as_bytes())?;
    }
    payload.push_raw(&input.issued_at_tick.to_be_bytes());
    payload.push_raw(&input.expires_at_tick.to_be_bytes());
    payload.push_raw(&input.session_nonce.to_be_bytes());
    Ok(molten_core::protocol_oracle::domain_ref(super::types::SESSION_UCAN_DOMAIN, payload.as_bytes()))
}

pub(super) struct FramedPayload {
    bytes: Vec<u8>,
}

impl FramedPayload {
    pub(super) fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    pub(super) fn with_capacity(initial_bytes: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(initial_bytes),
        }
    }

    pub(super) fn push_raw(&mut self, slice: &[u8]) {
        self.bytes.extend_from_slice(slice);
    }

    pub(super) fn push_field(&mut self, bytes: &[u8]) -> crate::error::Result<()> {
        let len = u64::try_from(bytes.len())
            .map_err(|_| crate::error::Failure::invalid_harness("local personal field length exceeds u64 range"))?;
        self.bytes.extend_from_slice(&len.to_be_bytes());
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    pub(super) fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    out
}

fn decode_hex_32(text: &str) -> crate::error::Result<[u8; super::types::TRUST_ROOT_SECRET_BYTES]> {
    if text.len() != super::types::TRUST_ROOT_SECRET_BYTES * 2 {
        return Err(crate::error::Failure::invalid_harness("local personal trust root secret must be 64 hex chars"));
    }
    let bytes = text.as_bytes();
    let mut out = [0u8; super::types::TRUST_ROOT_SECRET_BYTES];
    for (index, slot) in out.iter_mut().enumerate() {
        let hi = hex_nibble(bytes[index.saturating_mul(2)])?;
        let lo = hex_nibble(bytes[index.saturating_mul(2).saturating_add(1)])?;
        *slot = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> crate::error::Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte.saturating_sub(b'0')),
        b'a'..=b'f' => Ok((byte.saturating_sub(b'a')).saturating_add(10)),
        _ => Err(crate::error::Failure::invalid_harness("local personal trust root secret contains non-hex byte")),
    }
}
