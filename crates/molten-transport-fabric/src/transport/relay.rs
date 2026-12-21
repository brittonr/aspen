//! Validated relay roaming policy (`MeshRelayPolicy`) for self-hosted `mesh-relay-v1` traversal.
//!
//! LAN peers keep direct-QUIC fast-path (`MeshRelayPolicy::Disabled`), while roaming laptops and
//! leaf peers may explicitly opt into operator-controlled self-hosted `https://` relay URLs.
//! Every URL is validated fail-closed: empty lists, malformed URLs, non-HTTPS schemes, embedded
//! credentials, whitespace/control characters, query/fragment suffixes, duplicates, and over-bound
//! relay lists are rejected before any Iroh endpoint is constructed.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::net::Ipv6Addr;

/// Protocol identifier for Aspen self-hosted relay servers.
pub const MESH_RELAY_PROTOCOL_ID: &str = "mesh-relay-v1";

/// Maximum number of self-hosted relay URLs admitted in one [`MeshRelayPolicy`].
pub const MAX_SELF_HOSTED_RELAY_URLS: usize = 8;

/// Maximum length in bytes of a single validated relay URL.
pub const MAX_RELAY_URL_BYTES: usize = 256;

const _: () = assert!(MAX_SELF_HOSTED_RELAY_URLS > 0);
const _: () = assert!(MAX_RELAY_URL_BYTES >= 32);

/// Explicit relay traversal policy for Aspen mesh Iroh endpoints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum MeshRelayPolicy {
    /// Disable relay servers completely (direct-QUIC LAN/loopback fast-path only).
    #[default]
    Disabled,
    /// Enable NAT/WAN traversal via explicitly validated self-hosted `https://` `mesh-relay-v1`
    /// servers while keeping direct-QUIC fast-path whenever direct paths are reachable.
    SelfHosted { relay_urls: Vec<String> },
}

impl MeshRelayPolicy {
    /// Construct a disabled relay policy (direct-QUIC only).
    #[must_use]
    pub const fn disabled() -> Self {
        Self::Disabled
    }

    /// Construct and validate a self-hosted relay policy, failing closed on any invalid URL.
    pub fn self_hosted(relay_urls: Vec<String>) -> molten_node_host::error::Result<Self> {
        let normalized = validate_self_hosted_relay_urls(&relay_urls)?;
        Ok(Self::SelfHosted { relay_urls: normalized })
    }

    /// Whether relay roaming is enabled under this policy.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        matches!(self, Self::SelfHosted { .. })
    }

    /// Return the configured relay URLs (empty when disabled).
    #[must_use]
    pub fn relay_urls(&self) -> &[String] {
        match self {
            Self::Disabled => &[],
            Self::SelfHosted { relay_urls } => relay_urls.as_slice(),
        }
    }

    /// Validate this policy and return normalized canonical `https://` relay URLs.
    pub fn validate(&self) -> molten_node_host::error::Result<Vec<String>> {
        match self {
            Self::Disabled => Ok(Vec::new()),
            Self::SelfHosted { relay_urls } => validate_self_hosted_relay_urls(relay_urls),
        }
    }
}

/// Validate a non-empty, bounded, duplicate-free slice of self-hosted `https://` relay URLs.
pub fn validate_self_hosted_relay_urls(relay_urls: &[String]) -> molten_node_host::error::Result<Vec<String>> {
    if relay_urls.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "self-hosted mesh relay policy requires at least one https:// relay URL",
        ));
    }
    if relay_urls.len() > MAX_SELF_HOSTED_RELAY_URLS {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "self-hosted mesh relay policy exceeds maximum of {MAX_SELF_HOSTED_RELAY_URLS} relay URLs"
        )));
    }
    let mut normalized = Vec::with_capacity(relay_urls.len());
    let mut seen = BTreeSet::new();
    for raw in relay_urls {
        let canonical = validate_self_hosted_relay_url(raw)?;
        if !seen.insert(canonical.clone()) {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "duplicate self-hosted mesh relay URL: {canonical}"
            )));
        }
        normalized.push(canonical);
    }
    Ok(normalized)
}

/// Strictly validate one self-hosted `https://` relay URL, returning its canonical form.
pub fn validate_self_hosted_relay_url(raw: &str) -> molten_node_host::error::Result<String> {
    if raw.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness("mesh relay URL must not be empty"));
    }
    if raw.len() > MAX_RELAY_URL_BYTES {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "mesh relay URL exceeds maximum length of {MAX_RELAY_URL_BYTES} bytes"
        )));
    }
    if raw.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || !b.is_ascii()) {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "mesh relay URL must contain only printable non-whitespace ASCII characters",
        ));
    }
    let Some(rest) = raw.strip_prefix("https://") else {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "mesh relay URL must use strict https:// scheme",
        ));
    };
    if rest.contains('?') || rest.contains('#') || rest.contains('\\') {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "mesh relay URL must not contain query strings, fragments, or backslashes",
        ));
    }
    let (authority, path) = match rest.find('/') {
        Some(idx) => {
            let Some(auth) = rest.get(..idx) else {
                return Err(molten_node_host::error::Failure::invalid_harness("malformed mesh relay authority"));
            };
            let Some(tail) = rest.get(idx..) else {
                return Err(molten_node_host::error::Failure::invalid_harness("malformed mesh relay path"));
            };
            (auth, tail)
        }
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness("mesh relay URL must include a host"));
    }
    if authority.contains('@') {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "mesh relay URL must not embed userinfo credentials",
        ));
    }
    let canonical_authority = validate_and_canonicalize_authority(authority)?;
    let lower_path = path.to_ascii_lowercase();
    if path.contains("..") || lower_path.contains("%2e") || lower_path.contains("%2f") || lower_path.contains("%5c") {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "mesh relay URL path must not contain traversal or encoded path separators",
        ));
    }
    let trimmed_path = path.trim_end_matches('/');
    if trimmed_path.is_empty() {
        Ok(format!("https://{canonical_authority}"))
    } else {
        Ok(format!("https://{canonical_authority}{trimmed_path}"))
    }
}

fn validate_and_canonicalize_authority(authority: &str) -> molten_node_host::error::Result<String> {
    if let Some(bracketed) = authority.strip_prefix('[') {
        let Some(close_idx) = bracketed.find(']') else {
            return Err(molten_node_host::error::Failure::invalid_harness("unclosed IPv6 host in mesh relay URL"));
        };
        let Some(ipv6_text) = bracketed.get(..close_idx) else {
            return Err(molten_node_host::error::Failure::invalid_harness("invalid IPv6 host slice in mesh relay URL"));
        };
        let addr: Ipv6Addr = ipv6_text.parse().map_err(|_| {
            molten_node_host::error::Failure::invalid_harness("malformed IPv6 literal in mesh relay URL")
        })?;
        let Some(after) = bracketed.get(close_idx.saturating_add(1)..) else {
            return Err(molten_node_host::error::Failure::invalid_harness("malformed IPv6 port suffix"));
        };
        if !after.is_empty() {
            let Some(port_text) = after.strip_prefix(':') else {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "unexpected trailing characters after IPv6 host in mesh relay URL",
                ));
            };
            validate_port(port_text)?;
            return Ok(format!("[{addr}]:{port_text}"));
        }
        return Ok(format!("[{addr}]"));
    }

    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if host.is_empty() || host.contains(':') {
        return Err(molten_node_host::error::Failure::invalid_harness("malformed host in mesh relay URL"));
    }
    validate_hostname(host)?;
    let lower_host = host.to_ascii_lowercase();
    if let Some(port_text) = port {
        validate_port(port_text)?;
        Ok(format!("{lower_host}:{port_text}"))
    } else {
        Ok(lower_host)
    }
}

fn validate_hostname(host: &str) -> molten_node_host::error::Result<()> {
    let trimmed = host.strip_suffix('.').unwrap_or(host);
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return Err(molten_node_host::error::Failure::invalid_harness("mesh relay URL host must not be empty"));
    }
    let mut last_label = "";
    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh relay URL contains an empty or overlong DNS label",
            ));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh relay URL DNS label must not begin or end with '-'",
            ));
        }
        if !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh relay URL host contains invalid characters",
            ));
        }
        last_label = label;
    }
    // RFC 1123 / WHATWG host rule: an all-numeric final label must be a valid dotted IPv4 address.
    if last_label.bytes().all(|b| b.is_ascii_digit()) {
        let _addr: Ipv4Addr = trimmed.parse().map_err(|_| {
            molten_node_host::error::Failure::invalid_harness("malformed numeric IPv4 host in mesh relay URL")
        })?;
    }
    Ok(())
}

fn validate_port(port_text: &str) -> molten_node_host::error::Result<()> {
    if port_text.is_empty() || !port_text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(molten_node_host::error::Failure::invalid_harness("mesh relay URL port must be numeric"));
    }
    let port: u16 = port_text
        .parse()
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("mesh relay URL port out of range"))?;
    if port == 0 {
        return Err(molten_node_host::error::Failure::invalid_harness("mesh relay URL port must be non-zero"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_relay_policy_admits_valid_https_self_hosted_urls() {
        let policy = MeshRelayPolicy::self_hosted(vec![
            "https://relay.aspen.internal/".to_owned(),
            "https://relay-2.aspen.internal:8443/mesh-relay-v1".to_owned(),
            "https://[2001:db8::1]:443".to_owned(),
        ])
        .expect("valid https self-hosted relay URLs must be admitted");
        assert!(policy.is_enabled());
        assert_eq!(policy.relay_urls(), &[
            "https://relay.aspen.internal".to_owned(),
            "https://relay-2.aspen.internal:8443/mesh-relay-v1".to_owned(),
            "https://[2001:db8::1]:443".to_owned(),
        ]);
        assert!(!MeshRelayPolicy::disabled().is_enabled());
        assert!(MeshRelayPolicy::disabled().validate().expect("disabled validates").is_empty());
    }

    #[test]
    fn mesh_relay_policy_rejects_empty_http_malformed_and_duplicate_urls_fail_closed() {
        assert!(MeshRelayPolicy::self_hosted(Vec::new()).is_err());

        for bad in [
            "",
            "   ",
            "http://relay.aspen.internal",
            "HTTPS://relay.aspen.internal",
            "ws://relay.aspen.internal",
            "wss://relay.aspen.internal",
            "https://",
            "https:///path",
            "https://user:pass@relay.aspen.internal",
            "https://relay.aspen.internal?token=abc",
            "https://relay.aspen.internal#frag",
            "https://relay.aspen.internal:0",
            "https://relay.aspen.internal:99999",
            "https://-bad.aspen.internal",
            "https://bad..aspen.internal",
            "https://relay.aspen.internal/../secret",
            "https://relay.aspen.internal/%2e%2e/secret",
            "https://relay.aspen.internal/%2Fsecret",
            "https://999.999.999.999",
            "https://127.0.0.256:8443",
            "https://relay with space.internal",
            "https://[not-ipv6]:443",
        ] {
            assert!(
                MeshRelayPolicy::self_hosted(vec![bad.to_owned()]).is_err(),
                "expected invalid relay URL to fail closed: {bad:?}"
            );
        }

        assert!(
            MeshRelayPolicy::self_hosted(vec![
                "https://Relay.Aspen.Internal/".to_owned(),
                "https://relay.aspen.internal".to_owned(),
            ])
            .is_err(),
            "case-insensitive duplicate canonical relay URLs must fail closed"
        );

        let too_many: Vec<String> =
            (0..=MAX_SELF_HOSTED_RELAY_URLS).map(|i| format!("https://relay-{i}.aspen.internal")).collect();
        assert!(MeshRelayPolicy::self_hosted(too_many).is_err(), "over-bound relay URL list must fail closed");
    }
}
