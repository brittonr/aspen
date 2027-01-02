//! Canonical binary plaintext codec and `EndpointInfo` conversion for `SignedAddressHint`.

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;

const ED25519_SIG_BYTES: usize = 64;
const ADDR_KIND_DIRECT_V4: u8 = 1;
const ADDR_KIND_DIRECT_V6: u8 = 2;
const ADDR_KIND_RELAY: u8 = 3;

struct Encoder {
    buf: Vec<u8>,
}

impl Encoder {
    fn with_capacity(capacity_bytes: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity_bytes),
        }
    }

    fn push_u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    fn push_bytes(&mut self, slice: &[u8]) {
        self.buf.extend_from_slice(slice);
    }

    fn push_str(&mut self, value: &str) -> Result<(), FrameError> {
        let len = u32::try_from(value.len()).map_err(|_| FrameError::Malformed("str-len"))?;
        self.buf.extend_from_slice(&len.to_le_bytes());
        self.buf.extend_from_slice(value.as_bytes());
        Ok(())
    }
}

pub(super) fn encode_signed_hint_plaintext(
    hint: &SignedAddressHint,
    signature: &iroh::Signature,
) -> Result<Vec<u8>, FrameError> {
    let addr_count = u32::try_from(hint.bounded_addrs.len()).map_err(|_| FrameError::Malformed("addr-count"))?;
    if addr_count > MAX_HINT_ADDRS {
        return Err(FrameError::Malformed("hint-addr-count"));
    }
    let mut enc = Encoder::with_capacity(512);
    enc.push_str(&hint.profile_id)?;
    enc.push_str(hint.cluster_id.as_str())?;
    enc.push_str(hint.member_id.as_str())?;
    enc.push_bytes(&hint.membership_epoch.get().to_le_bytes());
    enc.push_bytes(&hint.generation.get().to_le_bytes());
    enc.push_str(hint.allowed_recipient_scope.as_str())?;
    enc.push_bytes(&hint.issued_at_ms.get().to_le_bytes());
    enc.push_bytes(&hint.expires_at_ms.get().to_le_bytes());
    enc.push_str(hint.signer_endpoint_id.as_str())?;
    enc.push_bytes(&addr_count.to_le_bytes());
    for addr in &hint.bounded_addrs {
        match addr {
            HintAddress::DirectSocket(std::net::SocketAddr::V4(v4)) => {
                enc.push_u8(ADDR_KIND_DIRECT_V4);
                enc.push_bytes(&v4.ip().octets());
                enc.push_bytes(&v4.port().to_le_bytes());
            }
            HintAddress::DirectSocket(std::net::SocketAddr::V6(v6)) => {
                enc.push_u8(ADDR_KIND_DIRECT_V6);
                enc.push_bytes(&v6.ip().octets());
                enc.push_bytes(&v6.port().to_le_bytes());
            }
            HintAddress::AllowlistedRelay(url) => {
                enc.push_u8(ADDR_KIND_RELAY);
                enc.push_str(url.as_str())?;
            }
        }
    }
    enc.push_bytes(&signature.to_bytes());
    debug_assert!(addr_count <= MAX_HINT_ADDRS);
    debug_assert!(enc.buf.len() >= ED25519_SIG_BYTES);
    Ok(enc.buf)
}

pub(super) fn decode_signed_hint_plaintext(bytes: &[u8]) -> Result<(SignedAddressHint, iroh::Signature), FrameError> {
    let mut cursor = Cursor { bytes, pos: 0 };
    let profile_id = cursor.take_str()?;
    let cluster_id = ClusterId::new(&cursor.take_str()?).map_err(FrameError::Relay)?;
    let member_id = MemberId::new(&cursor.take_str()?).map_err(FrameError::Relay)?;
    let membership_epoch = MembershipEpoch::new(cursor.take_u64()?).map_err(FrameError::Relay)?;
    let generation = MeshGeneration::new(cursor.take_u64()?).map_err(FrameError::Pool)?;
    let allowed_recipient_scope = RecipientScopeId::new(&cursor.take_str()?).map_err(FrameError::Relay)?;
    let issued_at_ms = TimestampMs::new(cursor.take_u64()?);
    let expires_at_ms = TimestampMs::new(cursor.take_u64()?);
    let signer_endpoint_id = MeshEndpointId::new(&cursor.take_str()?).map_err(FrameError::Pool)?;
    let bounded_addrs = decode_bounded_addrs(&mut cursor)?;
    let sig_bytes: [u8; ED25519_SIG_BYTES] =
        cursor.take_bytes(ED25519_SIG_BYTES)?.try_into().map_err(|_| FrameError::Malformed("sig"))?;
    if cursor.pos != cursor.bytes.len() {
        return Err(FrameError::Malformed("trailing-bytes"));
    }
    debug_assert_eq!(cursor.pos, bytes.len());
    debug_assert!(bounded_addrs.len() as u64 <= u64::from(MAX_HINT_ADDRS));
    Ok((
        SignedAddressHint {
            profile_id,
            cluster_id,
            member_id,
            membership_epoch,
            generation,
            allowed_recipient_scope,
            bounded_addrs,
            issued_at_ms,
            expires_at_ms,
            signer_endpoint_id,
        },
        iroh::Signature::from_bytes(&sig_bytes),
    ))
}

fn decode_bounded_addrs(cursor: &mut Cursor<'_>) -> Result<Vec<HintAddress>, FrameError> {
    let addr_count = cursor.take_u32()?;
    if addr_count > MAX_HINT_ADDRS {
        return Err(FrameError::Malformed("hint-addr-count"));
    }
    let cap = usize::try_from(addr_count).map_err(|_| FrameError::Malformed("addr-cap"))?;
    let mut bounded_addrs = Vec::with_capacity(cap);
    for _ in 0..addr_count {
        match cursor.take_u8()? {
            ADDR_KIND_DIRECT_V4 => {
                let ip: [u8; 4] = cursor.take_bytes(4)?.try_into().map_err(|_| FrameError::Malformed("v4"))?;
                let port = cursor.take_u16()?;
                bounded_addrs.push(HintAddress::DirectSocket(std::net::SocketAddr::new(
                    std::net::IpAddr::V4(std::net::Ipv4Addr::from(ip)),
                    port,
                )));
            }
            ADDR_KIND_DIRECT_V6 => {
                let ip: [u8; 16] = cursor.take_bytes(16)?.try_into().map_err(|_| FrameError::Malformed("v6"))?;
                let port = cursor.take_u16()?;
                bounded_addrs.push(HintAddress::DirectSocket(std::net::SocketAddr::new(
                    std::net::IpAddr::V6(std::net::Ipv6Addr::from(ip)),
                    port,
                )));
            }
            ADDR_KIND_RELAY => {
                let url = OperatorRelayUrl::parse(&cursor.take_str()?).map_err(FrameError::Relay)?;
                bounded_addrs.push(HintAddress::AllowlistedRelay(url));
            }
            _ => return Err(FrameError::Malformed("addr-kind")),
        }
    }
    debug_assert_eq!(bounded_addrs.len(), cap);
    debug_assert!(addr_count <= MAX_HINT_ADDRS);
    Ok(bounded_addrs)
}

pub(super) fn parse_endpoint_id(mesh_id: &MeshEndpointId) -> Result<iroh::EndpointId, FrameError> {
    let raw = mesh_id.as_str().strip_prefix("iroh:").ok_or(FrameError::Malformed("iroh-prefix"))?;
    raw.parse::<iroh::EndpointId>().map_err(|_| FrameError::Malformed("endpoint-id"))
}

pub(super) fn build_endpoint_info(
    endpoint_id: iroh::EndpointId,
    locators: &[HintAddress],
) -> Result<iroh::address_lookup::EndpointInfo, FrameError> {
    let mut transport_addrs = Vec::with_capacity(locators.len());
    for locator in locators {
        match locator {
            HintAddress::DirectSocket(socket) => transport_addrs.push(iroh::TransportAddr::Ip(*socket)),
            HintAddress::AllowlistedRelay(url) => {
                let parsed: iroh::RelayUrl =
                    url.as_str().parse().map_err(|_| FrameError::Relay(MeshRelayIssue::InvalidRelayUrl))?;
                transport_addrs.push(iroh::TransportAddr::Relay(parsed));
            }
        }
    }
    Ok(iroh::address_lookup::EndpointInfo::from(iroh::EndpointAddr::from_parts(
        endpoint_id,
        transport_addrs,
    )))
}

pub(super) fn extract_admitted_hint_addrs(
    endpoint_addr: &iroh::EndpointAddr,
    allowlist: &OperatorRelayAllowlist,
) -> Result<Vec<HintAddress>, FrameError> {
    let cap = usize::try_from(MAX_HINT_ADDRS).map_err(|_| FrameError::Malformed("hint-cap"))?;
    let mut out = Vec::with_capacity(cap);
    for addr in &endpoint_addr.addrs {
        if out.len() >= cap {
            break;
        }
        match addr {
            iroh::TransportAddr::Ip(socket) => out.push(HintAddress::DirectSocket(*socket)),
            iroh::TransportAddr::Relay(url) => {
                let parsed = OperatorRelayUrl::parse(url.as_str()).map_err(FrameError::Relay)?;
                allowlist.admit_relay(&parsed).map_err(FrameError::Relay)?;
                out.push(HintAddress::AllowlistedRelay(parsed));
            }
            other => {
                let _ = other;
            }
        }
    }
    if out.is_empty() {
        return Err(FrameError::Relay(MeshRelayIssue::EmptyAddressSet));
    }
    debug_assert!(!out.is_empty());
    debug_assert!(out.len() <= cap);
    Ok(out)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take_bytes(&mut self, len: usize) -> Result<&'a [u8], FrameError> {
        let end = self.pos.checked_add(len).ok_or(FrameError::Malformed("cursor-overflow"))?;
        let slice = self.bytes.get(self.pos..end).ok_or(FrameError::Malformed("cursor-eof"))?;
        self.pos = end;
        Ok(slice)
    }

    fn take_u8(&mut self) -> Result<u8, FrameError> {
        self.take_bytes(1)?.first().copied().ok_or(FrameError::Malformed("u8"))
    }

    fn take_u16(&mut self) -> Result<u16, FrameError> {
        let arr: [u8; 2] = self.take_bytes(2)?.try_into().map_err(|_| FrameError::Malformed("u16"))?;
        Ok(u16::from_le_bytes(arr))
    }

    fn take_u32(&mut self) -> Result<u32, FrameError> {
        let arr: [u8; 4] = self.take_bytes(4)?.try_into().map_err(|_| FrameError::Malformed("u32"))?;
        Ok(u32::from_le_bytes(arr))
    }

    fn take_u64(&mut self) -> Result<u64, FrameError> {
        let arr: [u8; 8] = self.take_bytes(8)?.try_into().map_err(|_| FrameError::Malformed("u64"))?;
        Ok(u64::from_le_bytes(arr))
    }

    fn take_str(&mut self) -> Result<String, FrameError> {
        let len = usize::try_from(self.take_u32()?).map_err(|_| FrameError::Malformed("str-cap"))?;
        let raw = self.take_bytes(len)?;
        std::str::from_utf8(raw).map(str::to_owned).map_err(|_| FrameError::Malformed("utf8"))
    }
}
