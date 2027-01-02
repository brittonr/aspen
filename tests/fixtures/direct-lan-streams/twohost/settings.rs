use crate::*;

pub const SCHEMA: &str = "molten-direct-stream-two-host-settings-v1";
const MAX_SETTINGS_BYTES: u64 = 16 * 1024;
const MAX_BUILD_REF_BYTES: usize = 512;

/// Explicit operator settings for one two-host run. Nothing here has a default: every address,
/// port, key and path is named, and relay/discovery must be stated as disabled.
#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunSpec {
    pub schema: String,
    /// ssh destination used only to orchestrate the client host; the stream itself uses the direct
    /// LAN path.
    pub remote_ssh_target: String,
    /// The client host's copy of this test binary; its BLAKE3 must equal the local binary's.
    pub remote_binary: std::path::PathBuf,
    /// Existing client-host directory under which the run creates its own private run directory.
    pub remote_root: std::path::PathBuf,
    pub listener_ip: std::net::IpAddr,
    pub client_ip: std::net::IpAddr,
    /// Fixed UDP port of the listener; the client host binds its explicit IP with an ephemeral
    /// port.
    pub listener_port: u16,
    /// Listener host's own secret-key file.
    pub listener_key: std::path::PathBuf,
    /// Client host's own secret-key file, read only on the client host.
    pub client_key: std::path::PathBuf,
    pub relay: String,
    pub discovery: String,
    pub source_revision: String,
    /// Operator-declared build/closure identity, recorded next to the measured binary BLAKE3.
    pub build_ref: String,
    /// Fresh evidence directory, for example
    /// `.cairn/changes/<change>/evidence/two-host-<date>` under the change that requests the run.
    pub evidence_dir: std::path::PathBuf,
}

pub fn load(path: &std::path::Path) -> TestResult<RunSpec> {
    let metadata = std::fs::metadata(path)?;
    if !metadata.is_file() || metadata.len() > MAX_SETTINGS_BYTES {
        return Err("two-host settings must be a bounded regular file".into());
    }
    let settings = serde_json::from_slice::<RunSpec>(&std::fs::read(path)?)?;
    validate(&settings)?;
    Ok(settings)
}

pub fn validate(settings: &RunSpec) -> Result<(), &'static str> {
    if settings.schema != SCHEMA {
        return Err("two-host-settings-schema");
    }
    if settings.relay != "disabled" {
        return Err("two-host-relay-not-disabled");
    }
    if settings.discovery != "disabled" {
        return Err("two-host-discovery-not-disabled");
    }
    validate_addresses(settings)?;
    validate_paths(settings)?;
    if !is_revision(&settings.source_revision) {
        return Err("two-host-source-revision");
    }
    if settings.build_ref.trim().is_empty() || settings.build_ref.len() > MAX_BUILD_REF_BYTES {
        return Err("two-host-build-ref");
    }
    debug_assert_eq!(settings.schema, SCHEMA);
    debug_assert_eq!(settings.relay, "disabled");
    Ok(())
}

fn validate_addresses(settings: &RunSpec) -> Result<(), &'static str> {
    if !is_explicit_lan_ip(settings.listener_ip) {
        return Err("two-host-listener-ip-not-explicit-unicast");
    }
    if !is_explicit_lan_ip(settings.client_ip) {
        return Err("two-host-client-ip-not-explicit-unicast");
    }
    if settings.listener_ip == settings.client_ip {
        return Err("two-host-ips-not-distinct");
    }
    if settings.listener_ip.is_ipv4() != settings.client_ip.is_ipv4() {
        return Err("two-host-ip-family-mismatch");
    }
    if settings.listener_port == 0 {
        return Err("two-host-port-not-fixed");
    }
    Ok(())
}

fn validate_paths(settings: &RunSpec) -> Result<(), &'static str> {
    if !is_ssh_target(&settings.remote_ssh_target) {
        return Err("two-host-remote-target");
    }
    let paths = [
        &settings.remote_binary,
        &settings.remote_root,
        &settings.listener_key,
        &settings.client_key,
        &settings.evidence_dir,
    ];
    if paths.iter().any(|path| !path.is_absolute() || path.to_str().is_none()) {
        return Err("two-host-path-not-absolute-utf8");
    }
    Ok(())
}

/// A numeric unicast address another LAN host can reach: no wildcard, loopback, multicast,
/// broadcast or link-local.
pub fn is_explicit_lan_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            !(v4.is_unspecified() || v4.is_loopback() || v4.is_multicast() || v4.is_broadcast() || v4.is_link_local())
        }
        std::net::IpAddr::V6(v6) => {
            !(v6.is_unspecified() || v6.is_loopback() || v6.is_multicast() || v6.is_unicast_link_local())
        }
    }
}

fn is_ssh_target(target: &str) -> bool {
    !target.is_empty()
        && !target.starts_with('-')
        && target.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@'))
}

fn is_revision(revision: &str) -> bool {
    revision.len() == 40 && revision.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}
