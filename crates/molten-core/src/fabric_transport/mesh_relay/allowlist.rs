//! Operator self-hosted relay allowlist and address-class admission bounds.
//!
//! Rejects public default Iroh relays, non-HTTPS URLs, credential-bearing URLs,
//! wildcard/loopback/multicast/unspecified addresses, duplicates, and unattested
//! allowlists fail-closed.

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const HTTPS_PREFIX: &str = "https://";
const PROHIBITED_PUBLIC_RELAY_SUFFIXES: [&str; 4] = ["iroh.network", "n0.computer", "number0.computer", "iroh.link"];
const PROHIBITED_RELAY_HOSTS: [&str; 4] = ["*", "0.0.0.0", "::", "[::]"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LoopbackAddressPolicy {
    Prohibited,
    ExplicitLocalTestOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddressClassPolicy {
    pub loopback: LoopbackAddressPolicy,
}

impl AddressClassPolicy {
    pub const fn production_default() -> Self {
        Self {
            loopback: LoopbackAddressPolicy::Prohibited,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RelayAllowlistEntry {
    pub url: OperatorRelayUrl,
    pub relay_identity_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorRelayAllowlist {
    operator_authority_ref: String,
    entries: alloc::collections::BTreeSet<OperatorRelayUrl>,
}

impl OperatorRelayAllowlist {
    pub fn new(operator_authority_ref: &str, entries: &[RelayAllowlistEntry]) -> Result<Self, MeshRelayIssue> {
        if !crate::shared::is_canonical_blake3_ref(operator_authority_ref) {
            return Err(MeshRelayIssue::InvalidAuthorityRef);
        }
        if entries.is_empty() {
            return Err(MeshRelayIssue::EmptyAllowlist);
        }
        let count = u32::try_from(entries.len()).map_err(|_| MeshRelayIssue::CounterOverflow)?;
        if count > MAX_OPERATOR_RELAYS {
            return Err(MeshRelayIssue::BoundExceeded {
                field: "operator-relay-allowlist",
                actual: u64::from(count),
                maximum: u64::from(MAX_OPERATOR_RELAYS),
            });
        }
        let mut admitted = alloc::collections::BTreeSet::new();
        for entry in entries {
            validate_operator_relay_url(entry.url.as_str())?;
            if !crate::shared::is_canonical_blake3_ref(&entry.relay_identity_ref) {
                return Err(MeshRelayIssue::InvalidAuthorityRef);
            }
            if !admitted.insert(entry.url.clone()) {
                return Err(MeshRelayIssue::DuplicateAllowlistEntry);
            }
        }
        debug_assert!(!admitted.is_empty());
        debug_assert_eq!(admitted.len(), entries.len());
        Ok(Self {
            operator_authority_ref: operator_authority_ref.to_string(),
            entries: admitted,
        })
    }

    pub fn operator_authority_ref(&self) -> &str {
        &self.operator_authority_ref
    }

    pub fn entry_count(&self) -> Result<u32, MeshRelayIssue> {
        u32::try_from(self.entries.len()).map_err(|_| MeshRelayIssue::CounterOverflow)
    }

    pub fn admit_relay(&self, url: &OperatorRelayUrl) -> Result<(), MeshRelayIssue> {
        validate_operator_relay_url(url.as_str())?;
        if self.entries.contains(url) {
            Ok(())
        } else {
            Err(MeshRelayIssue::RelayNotAllowlisted)
        }
    }
}

/// Validates a single operator self-hosted relay URL, denying non-HTTPS,
/// credentials, query/fragment components, wildcard hosts, and public default
/// Iroh relay domains.
pub fn validate_operator_relay_url(raw_url: &str) -> Result<(), MeshRelayIssue> {
    if raw_url.is_empty()
        || raw_url.len() > crate::fabric_transport::MAX_TRANSPORT_TEXT_BYTES
        || !raw_url.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return Err(MeshRelayIssue::InvalidRelayUrl);
    }
    let Some(rest) = raw_url.strip_prefix(HTTPS_PREFIX) else {
        return Err(MeshRelayIssue::InvalidRelayUrl);
    };
    if rest.is_empty() || rest.contains(['@', '?', '#']) {
        return Err(MeshRelayIssue::InvalidRelayUrl);
    }
    let Some(authority) = rest.split('/').next() else {
        return Err(MeshRelayIssue::InvalidRelayUrl);
    };
    let host = extract_host(authority)?;
    let lower_host = host.to_ascii_lowercase();
    if PROHIBITED_RELAY_HOSTS.iter().any(|blocked| lower_host == *blocked) {
        return Err(MeshRelayIssue::InvalidRelayUrl);
    }
    if is_public_default_relay_host(&lower_host) {
        return Err(MeshRelayIssue::PublicDefaultRelayProhibited);
    }
    debug_assert!(raw_url.starts_with(HTTPS_PREFIX));
    debug_assert!(!is_public_default_relay_host(&lower_host));
    Ok(())
}

pub fn validate_hint_address_set(
    addrs: &[HintAddress],
    max_addrs: HintAddrLimit,
    policy: AddressClassPolicy,
    allowlist: &OperatorRelayAllowlist,
) -> Result<(), MeshRelayIssue> {
    if addrs.is_empty() {
        return Err(MeshRelayIssue::EmptyAddressSet);
    }
    let count = u32::try_from(addrs.len()).map_err(|_| MeshRelayIssue::CounterOverflow)?;
    if count > max_addrs.get() {
        return Err(MeshRelayIssue::BoundExceeded {
            field: "bounded-addrs",
            actual: u64::from(count),
            maximum: u64::from(max_addrs.get()),
        });
    }
    let mut seen = alloc::collections::BTreeSet::new();
    for addr in addrs {
        if !seen.insert(addr) {
            return Err(MeshRelayIssue::DuplicateAddress);
        }
        match addr {
            HintAddress::DirectSocket(socket) => validate_direct_socket(*socket, policy)?,
            HintAddress::AllowlistedRelay(url) => allowlist.admit_relay(url)?,
        }
    }
    debug_assert!(!addrs.is_empty());
    debug_assert_eq!(seen.len(), addrs.len());
    Ok(())
}

pub fn validate_direct_socket(socket: core::net::SocketAddr, policy: AddressClassPolicy) -> Result<(), MeshRelayIssue> {
    if socket.port() == 0 {
        return Err(MeshRelayIssue::ProhibitedAddress);
    }
    match socket.ip() {
        core::net::IpAddr::V4(ipv4) => validate_ipv4(ipv4, policy),
        core::net::IpAddr::V6(ipv6) => validate_ipv6(ipv6, policy),
    }
}

fn validate_ipv4(addr: core::net::Ipv4Addr, policy: AddressClassPolicy) -> Result<(), MeshRelayIssue> {
    if addr.is_unspecified() || addr.is_multicast() {
        return Err(MeshRelayIssue::ProhibitedAddress);
    }
    if addr.is_broadcast() || addr.is_documentation() {
        return Err(MeshRelayIssue::ProhibitedAddress);
    }
    if addr.is_loopback() {
        return match policy.loopback {
            LoopbackAddressPolicy::Prohibited => Err(MeshRelayIssue::ProhibitedAddress),
            LoopbackAddressPolicy::ExplicitLocalTestOnly => Ok(()),
        };
    }
    Ok(())
}

fn validate_ipv6(addr: core::net::Ipv6Addr, policy: AddressClassPolicy) -> Result<(), MeshRelayIssue> {
    if let Some(mapped) = addr.to_ipv4_mapped() {
        return validate_ipv4(mapped, policy);
    }
    if addr.is_unspecified() || addr.is_multicast() {
        return Err(MeshRelayIssue::ProhibitedAddress);
    }
    if addr.is_loopback() {
        return match policy.loopback {
            LoopbackAddressPolicy::Prohibited => Err(MeshRelayIssue::ProhibitedAddress),
            LoopbackAddressPolicy::ExplicitLocalTestOnly => Ok(()),
        };
    }
    Ok(())
}

fn extract_host(authority: &str) -> Result<&str, MeshRelayIssue> {
    if authority.is_empty() {
        return Err(MeshRelayIssue::InvalidRelayUrl);
    }
    if authority.starts_with('[') {
        let close = authority.find(']').ok_or(MeshRelayIssue::InvalidRelayUrl)?;
        let bracketed = authority.get(..=close).ok_or(MeshRelayIssue::InvalidRelayUrl)?;
        let after_bracket = close.checked_add(1).ok_or(MeshRelayIssue::InvalidRelayUrl)?;
        let suffix = authority.get(after_bracket..).ok_or(MeshRelayIssue::InvalidRelayUrl)?;
        validate_optional_port(suffix)?;
        return Ok(bracketed);
    }
    debug_assert!(!authority.is_empty());
    debug_assert!(!authority.starts_with('['));
    match authority.split_once(':') {
        Some((host, port)) => {
            if host.is_empty() || port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(MeshRelayIssue::InvalidRelayUrl);
            }
            let parsed_port = port.parse::<u16>().map_err(|_| MeshRelayIssue::InvalidRelayUrl)?;
            if parsed_port == 0 {
                return Err(MeshRelayIssue::InvalidRelayUrl);
            }
            Ok(host)
        }
        None => Ok(authority),
    }
}

fn validate_optional_port(suffix: &str) -> Result<(), MeshRelayIssue> {
    if suffix.is_empty() {
        return Ok(());
    }
    let port = suffix.strip_prefix(':').ok_or(MeshRelayIssue::InvalidRelayUrl)?;
    let parsed_port = port.parse::<u16>().map_err(|_| MeshRelayIssue::InvalidRelayUrl)?;
    if parsed_port == 0 {
        return Err(MeshRelayIssue::InvalidRelayUrl);
    }
    Ok(())
}

fn is_public_default_relay_host(lower_host: &str) -> bool {
    PROHIBITED_PUBLIC_RELAY_SUFFIXES.iter().any(|suffix| {
        lower_host == *suffix || lower_host.strip_suffix(suffix).is_some_and(|prefix| prefix.ends_with('.'))
    })
}
