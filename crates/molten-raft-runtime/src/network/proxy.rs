//! Validated relay roaming policy and self-hosted `https://` `mesh-relay-v1` URL validation.

/// Explicit, validated relay roaming policy for Aspen mesh Iroh endpoints.
///
/// LAN peers keep direct-QUIC fast-path (`Disabled`), while roaming laptops and leaf peers can
/// traverse NAT/WAN via validated self-hosted `https://` `mesh-relay-v1` URLs while still
/// preferring direct QUIC whenever reachable.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[octet::sealed_enum]
pub enum MeshRelayPolicy {
    /// Disable relay servers completely (direct-QUIC LAN/loopback fast-path only).
    #[default]
    Disabled,
    /// Enable NAT/WAN roaming via explicitly validated self-hosted `https://` relay URLs.
    SelfHosted { relay_urls: Vec<String> },
}

impl MeshRelayPolicy {
    /// Construct a disabled relay policy (direct-QUIC only).
    #[must_use]
    pub const fn disabled() -> Self {
        Self::Disabled
    }

    /// Construct and validate a self-hosted relay policy, failing closed on any invalid URL.
    pub fn self_hosted(relay_urls: Vec<String>) -> Result<Self, crate::member::NodeError> {
        let canonical = validate_relay_url_list(&relay_urls)?;
        Ok(Self::SelfHosted { relay_urls: canonical })
    }

    /// Whether relay roaming is enabled under this policy.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        matches!(self, Self::SelfHosted { .. })
    }

    /// Configured canonical relay URLs (empty when disabled).
    #[must_use]
    pub fn relay_urls(&self) -> &[String] {
        match self {
            Self::Disabled => &[],
            Self::SelfHosted { relay_urls } => relay_urls.as_slice(),
        }
    }

    /// Validate this policy and parse its `iroh::RelayUrl` list fail-closed.
    #[cfg(feature = "iroh-relay")]
    pub fn validate(&self) -> Result<Vec<iroh::RelayUrl>, crate::member::NodeError> {
        match self {
            Self::Disabled => Ok(Vec::new()),
            Self::SelfHosted { relay_urls } => {
                let canonical = validate_relay_url_list(relay_urls)?;
                let mut parsed_urls = Vec::with_capacity(canonical.len());
                for raw in canonical {
                    let parsed: iroh::RelayUrl = raw.parse().map_err(|err| {
                        crate::member::NodeError::Config(format!("invalid iroh relay URL '{raw}': {err}"))
                    })?;
                    if parsed.scheme() != "https" {
                        return Err(crate::member::NodeError::Config(format!(
                            "self-hosted relay URL '{raw}' must use https scheme"
                        )));
                    }
                    parsed_urls.push(parsed);
                }
                Ok(parsed_urls)
            }
        }
    }

    /// Resolve this policy into an [`iroh::RelayMode`], failing closed on any invalid URL.
    #[cfg(feature = "iroh-relay")]
    pub fn to_iroh_relay_mode(&self) -> Result<iroh::RelayMode, crate::member::NodeError> {
        match self {
            Self::Disabled => Ok(iroh::RelayMode::Disabled),
            Self::SelfHosted { .. } => {
                let urls = self.validate()?;
                Ok(iroh::RelayMode::custom(urls))
            }
        }
    }
}

fn validate_relay_url_list(relay_urls: &[String]) -> Result<Vec<String>, crate::member::NodeError> {
    if relay_urls.is_empty() {
        return Err(crate::member::NodeError::Config(
            "self-hosted mesh relay policy requires at least one https:// relay URL".to_owned(),
        ));
    }
    if relay_urls.len() > super::MAX_SELF_HOSTED_RELAY_URLS {
        return Err(crate::member::NodeError::Config(format!(
            "self-hosted mesh relay policy exceeds maximum of {} URLs",
            super::MAX_SELF_HOSTED_RELAY_URLS
        )));
    }
    let mut normalized = Vec::with_capacity(relay_urls.len());
    let mut seen = std::collections::BTreeSet::new();
    for raw in relay_urls {
        let canonical = validate_self_hosted_relay_url(raw)?;
        if !seen.insert(canonical.clone()) {
            return Err(crate::member::NodeError::Config(format!("duplicate self-hosted relay URL: {canonical}")));
        }
        normalized.push(canonical);
    }
    debug_assert_eq!(normalized.len(), relay_urls.len());
    debug_assert_eq!(seen.len(), normalized.len());
    Ok(normalized)
}

/// Strictly validate a single self-hosted `https://` relay URL fail-closed.
pub fn validate_self_hosted_relay_url(raw: &str) -> Result<String, crate::member::NodeError> {
    if raw.is_empty() {
        return Err(crate::member::NodeError::Config("mesh relay URL must not be empty".to_owned()));
    }
    if raw.len() > super::MAX_RELAY_URL_BYTES {
        return Err(crate::member::NodeError::Config(format!(
            "mesh relay URL exceeds maximum length of {} bytes",
            super::MAX_RELAY_URL_BYTES
        )));
    }
    if raw.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || !b.is_ascii()) {
        return Err(crate::member::NodeError::Config(
            "mesh relay URL must contain only printable non-whitespace ASCII characters".to_owned(),
        ));
    }
    let Some(rest) = raw.strip_prefix("https://") else {
        return Err(crate::member::NodeError::Config("mesh relay URL must start with strict https://".to_owned()));
    };
    if rest.contains('?') || rest.contains('#') || rest.contains('\\') {
        return Err(crate::member::NodeError::Config(
            "mesh relay URL must not contain query strings, fragments, or backslashes".to_owned(),
        ));
    }
    let (authority, path) = match rest.find('/') {
        Some(idx) => {
            let Some(auth) = rest.get(..idx) else {
                return Err(crate::member::NodeError::Config("malformed mesh relay authority".to_owned()));
            };
            let Some(tail) = rest.get(idx..) else {
                return Err(crate::member::NodeError::Config("malformed mesh relay path".to_owned()));
            };
            (auth, tail)
        }
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err(crate::member::NodeError::Config("mesh relay URL must specify a host".to_owned()));
    }
    if authority.contains('@') {
        return Err(crate::member::NodeError::Config("mesh relay URL must not embed userinfo credentials".to_owned()));
    }
    let canonical_authority = validate_and_canonicalize_relay_authority(authority)?;
    let lower_path = path.to_ascii_lowercase();
    let has_encoded_sep = lower_path.contains("%2e") || lower_path.contains("%2f") || lower_path.contains("%5c");
    if path.contains("..") || has_encoded_sep {
        return Err(crate::member::NodeError::Config(
            "mesh relay URL path must not contain traversal or encoded path separators".to_owned(),
        ));
    }
    let trimmed_path = path.trim_end_matches('/');
    debug_assert!(raw.starts_with("https://"));
    debug_assert!(!canonical_authority.is_empty());
    if trimmed_path.is_empty() {
        Ok(format!("https://{canonical_authority}"))
    } else {
        Ok(format!("https://{canonical_authority}{trimmed_path}"))
    }
}

fn validate_and_canonicalize_relay_authority(authority: &str) -> Result<String, crate::member::NodeError> {
    if let Some(bracketed) = authority.strip_prefix('[') {
        let Some(close_idx) = bracketed.find(']') else {
            return Err(crate::member::NodeError::Config("unclosed IPv6 literal in mesh relay URL".to_owned()));
        };
        let Some(ipv6_text) = bracketed.get(..close_idx) else {
            return Err(crate::member::NodeError::Config("invalid IPv6 literal slice in mesh relay URL".to_owned()));
        };
        let addr: std::net::Ipv6Addr = ipv6_text
            .parse()
            .map_err(|_| crate::member::NodeError::Config("malformed IPv6 host in mesh relay URL".to_owned()))?;
        let Some(after) = bracketed.get(close_idx.saturating_add(1)..) else {
            return Err(crate::member::NodeError::Config("malformed IPv6 port suffix in mesh relay URL".to_owned()));
        };
        if !after.is_empty() {
            let Some(port_text) = after.strip_prefix(':') else {
                return Err(crate::member::NodeError::Config(
                    "unexpected suffix after IPv6 host in mesh relay URL".to_owned(),
                ));
            };
            validate_relay_port(port_text)?;
            return Ok(format!("[{addr}]:{port_text}"));
        }
        return Ok(format!("[{addr}]"));
    }

    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if host.is_empty() || host.contains(':') {
        return Err(crate::member::NodeError::Config("malformed host in mesh relay URL".to_owned()));
    }
    let trimmed = host.strip_suffix('.').unwrap_or(host);
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return Err(crate::member::NodeError::Config("mesh relay URL host must not be empty".to_owned()));
    }
    let mut last_label = "";
    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(crate::member::NodeError::Config(
                "mesh relay URL contains an empty or overlong DNS label".to_owned(),
            ));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(crate::member::NodeError::Config(
                "mesh relay URL DNS label must not start or end with '-'".to_owned(),
            ));
        }
        if !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(crate::member::NodeError::Config("mesh relay URL host contains invalid characters".to_owned()));
        }
        last_label = label;
    }
    // RFC 1123 / WHATWG host rule: an all-numeric final label must be a valid dotted IPv4 address.
    if last_label.bytes().all(|b| b.is_ascii_digit()) {
        let _addr: std::net::Ipv4Addr = trimmed.parse().map_err(|_| {
            crate::member::NodeError::Config("malformed numeric IPv4 host in mesh relay URL".to_owned())
        })?;
    }
    let lower_host = host.to_ascii_lowercase();
    debug_assert!(!trimmed.is_empty());
    debug_assert!(!last_label.is_empty());
    if let Some(port_text) = port {
        validate_relay_port(port_text)?;
        Ok(format!("{lower_host}:{port_text}"))
    } else {
        Ok(lower_host)
    }
}

fn validate_relay_port(port_text: &str) -> Result<(), crate::member::NodeError> {
    if port_text.is_empty() || !port_text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(crate::member::NodeError::Config("mesh relay URL port must be numeric".to_owned()));
    }
    let port: u16 = port_text
        .parse()
        .map_err(|_| crate::member::NodeError::Config("mesh relay URL port out of u16 range".to_owned()))?;
    if port == 0 {
        return Err(crate::member::NodeError::Config("mesh relay URL port must be non-zero".to_owned()));
    }
    Ok(())
}
