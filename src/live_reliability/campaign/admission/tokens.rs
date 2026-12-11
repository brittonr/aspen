//! Closed character sets for every campaign token that reaches a rendered root ssh script or a
//! retained file name.

/// A unicast IPv4 address: never loopback, unspecified, multicast or broadcast.
pub fn ipv4(value: &str) -> Option<std::net::Ipv4Addr> {
    let address: std::net::Ipv4Addr = value.parse().ok()?;
    let is_unicast = !address.is_loopback() && !address.is_unspecified() && !address.is_multicast();
    (is_unicast && !address.is_broadcast()).then_some(address)
}

/// Bounded identifier: `[A-Za-z0-9._:-]`, 1..=128 bytes.
pub fn is_name(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

/// Absolute path in a closed character set, without `..` segments.
pub fn is_path(value: &str) -> bool {
    value.starts_with('/')
        && value.len() <= 256
        && !value.split('/').any(|segment| segment == "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b'+' | b'@'))
}

/// A declared environment id; the reserved `production` and `model` scopes are refused.
pub fn is_environment(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !matches!(value, "production" | "model")
}

/// An exact 40-hex git revision.
pub fn is_revision(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `root@<host>`: fault mechanisms need root.
pub fn is_ssh_target(value: &str) -> bool {
    value.strip_prefix("root@").is_some_and(|host| {
        (1..=128).contains(&host.len())
            && host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-'))
    })
}

/// A systemd service unit name.
pub fn is_unit(value: &str) -> bool {
    value.strip_suffix(".service").is_some_and(|stem| {
        (1..=96).contains(&stem.len())
            && stem
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'@' | b'.'))
    })
}

pub fn is_user(value: &str) -> bool {
    (1..=32).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
