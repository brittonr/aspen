use crate::*;

pub const FILE: &str = "identity.preserves";
const LABEL: &str = "fabric-direct-stream-host-observation-v1";
const MAX_HOST_TEXT_BYTES: u64 = 4096;

/// What one host reports about itself: its public EndpointId (never the secret), host and kernel
/// names, a BLAKE3 of its machine id and a BLAKE3 of the test binary it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostObservation {
    pub endpoint_id: String,
    pub hostname: String,
    pub kernel: String,
    pub machine_ref: String,
    pub binary_ref: String,
}

impl HostObservation {
    pub fn value(&self) -> preserves::IOValue {
        molten::preserves_rail::record(LABEL, vec![
            molten::preserves_rail::string(&self.endpoint_id),
            molten::preserves_rail::string(&self.hostname),
            molten::preserves_rail::string(&self.kernel),
            molten::preserves_rail::string(&self.machine_ref),
            molten::preserves_rail::string(&self.binary_ref),
        ])
    }

    pub fn parse(bytes: &[u8]) -> TestResult<Self> {
        let value = molten::preserves_rail::parse_canonical_bytes(bytes)?;
        let fields = value.collect_simple_record(LABEL, Some(5)).ok_or("not a direct-stream host observation")?;
        let text = |index: usize| molten::preserves_rail::required_string_field(&fields[index], LABEL);
        Ok(Self {
            endpoint_id: text(0)?,
            hostname: text(1)?,
            kernel: text(2)?,
            machine_ref: text(3)?,
            binary_ref: text(4)?,
        })
    }
}

pub fn observe(secret_path: &std::path::Path) -> TestResult<HostObservation> {
    let secret = config::read_secret(secret_path)?;
    Ok(HostObservation {
        endpoint_id: iroh::SecretKey::from_bytes(&secret).public().to_string(),
        hostname: host_text("/proc/sys/kernel/hostname")?,
        kernel: host_text("/proc/sys/kernel/osrelease")?,
        machine_ref: format!("blake3:{}", blake3::hash(host_text("/etc/machine-id")?.as_bytes()).to_hex()),
        binary_ref: file_ref(&std::env::current_exe()?)?,
    })
}

/// Child role: reports this host's observation into its explicit role root.
pub fn run_role(config: &config::RoleConfig) -> TestResult {
    let secret_path = config.secret_path.as_deref().ok_or("identity role needs its host's explicit secret path")?;
    atomic_value(&config.root.join(FILE), &observe(secret_path)?.value())
}

/// Fails closed unless the observations come from two machines with independent keys running one
/// binary.
pub fn require_distinct(listener: &HostObservation, client: &HostObservation) -> Result<(), &'static str> {
    if listener.endpoint_id == client.endpoint_id {
        return Err("two-host-keys-not-independent");
    }
    if listener.machine_ref == client.machine_ref {
        return Err("two-host-same-machine");
    }
    if listener.hostname == client.hostname {
        return Err("two-host-same-hostname");
    }
    if listener.binary_ref != client.binary_ref {
        return Err("two-host-binary-mismatch");
    }
    Ok(())
}

fn host_text(path: &str) -> TestResult<String> {
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(std::fs::File::open(path)?, MAX_HOST_TEXT_BYTES), &mut bytes)?;
    let text = String::from_utf8(bytes)?.trim().to_owned();
    if text.is_empty() {
        return Err(format!("empty host observation: {path}").into());
    }
    Ok(text)
}

fn file_ref(path: &std::path::Path) -> TestResult<String> {
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut hasher)?;
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}
