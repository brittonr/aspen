//! Live bindings of the campaign ports: root ssh to each guest (or its VM's physical host), the
//! signing public client, the controller's monotonic clock, and the operator-pinned checker.

const SSH_OPTIONS: [&str; 8] = [
    "-o",
    "BatchMode=yes",
    "-o",
    "ConnectTimeout=5",
    "-o",
    "ServerAliveInterval=5",
    "-o",
    "ServerAliveCountMax=2",
];

pub(super) struct Ssh;

impl molten::live_reliability::campaign::ports::Remote for Ssh {
    fn run(
        &self,
        config: &molten::live_reliability::campaign::config::Selection,
        host: &molten::live_reliability::campaign::config::Host,
        action: &molten::live_reliability::campaign::actions::Action,
    ) -> molten::live_reliability::campaign::ports::Output {
        let target = if action.is_on_vm_host() {
            &host.vm.ssh
        } else {
            &host.ssh
        };
        let script = action.script(config, host);
        match std::process::Command::new("ssh").args(SSH_OPTIONS).arg(target).arg("--").arg(&script).output() {
            Ok(output) => molten::live_reliability::campaign::ports::Output {
                exit: output.status.code().unwrap_or(molten::live_reliability::campaign::faults::SSH_DISCONNECTED),
                stdout: output.stdout,
                stderr: output.stderr,
            },
            Err(error) => molten::live_reliability::campaign::ports::Output {
                exit: molten::live_reliability::campaign::faults::SSH_DISCONNECTED,
                stdout: Vec::new(),
                stderr: error.to_string().into_bytes(),
            },
        }
    }
}

/// The controller's client: one verified grant per member endpoint and the shared client key.
pub(super) struct Client {
    authorities: std::collections::BTreeMap<
        String,
        (molten::node_state::DirectoryRoot, molten::live_reliability::authority::VerifiedGrant),
    >,
    key: iroh::SecretKey,
}

impl Client {
    pub(super) fn open(
        config: &molten::live_reliability::campaign::config::Selection,
    ) -> molten::failures::Result<Self> {
        let authorities = config
            .hosts
            .iter()
            .map(|host| {
                let root =
                    molten::node_state::DirectoryRoot::open_existing(std::path::Path::new(&host.authority_root))?;
                let grant = molten::live_reliability::authority::load(&root)?;
                if grant.endpoint() != host.endpoint {
                    return Err(molten::failures::Failure::invalid_harness("client authority names another endpoint"));
                }
                Ok((host.endpoint.clone(), (root, grant)))
            })
            .collect::<molten::failures::Result<std::collections::BTreeMap<_, _>>>()?;
        let secret: [u8; 32] = super::super::read(std::path::Path::new(&config.client_key))?;
        Ok(Self {
            authorities,
            key: iroh::SecretKey::from_bytes(&secret),
        })
    }
}

impl molten::live_reliability::campaign::ports::Client for Client {
    fn sign(
        &self,
        request: &molten::live_reliability::protocol::Request,
        fence_term: u64,
    ) -> Result<molten::live_reliability::protocol::Request, String> {
        let (root, grant) = self.authorities.get(&request.endpoint).ok_or("no client authority for the endpoint")?;
        let mut nonce = [0; 32];
        molten::fabric_time::CryptographicEntropySource::fill_secret(
            &mut molten::fabric_time::OperatingSystemEntropySource,
            &mut nonce,
        )
        .map_err(|error| format!("client nonce entropy: {error:?}"))?;
        let mut unsigned = request.clone();
        unsigned.authorization = None;
        let authorization =
            molten::live_reliability::authority::sign_request(&self.key, grant, &unsigned, nonce, fence_term)
                .map_err(|error| error.to_string())?;
        grant.verify_current(root).map_err(|error| error.to_string())?;
        unsigned.authorization = Some(authorization);
        Ok(unsigned)
    }

    fn send(
        &self,
        request: &molten::live_reliability::protocol::Request,
        target: &str,
    ) -> molten::live_reliability::protocol::Response {
        match target.parse() {
            Ok(address) => molten::live_reliability::client::execute_at(request, address),
            Err(_) => molten::live_reliability::protocol::uncertain(request, "invalid-target-endpoint".into()),
        }
    }
}

pub(super) struct Clock {
    origin: std::time::Instant,
}

impl Clock {
    pub(super) fn start() -> Self {
        Self { origin: monotonic() }
    }
}

/// The campaign controller's single read of the host monotonic source.
#[cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::ambient_clock,
        reason = "the campaign controller clock's single read of the host monotonic source"
    )
)]
fn monotonic() -> std::time::Instant {
    std::time::Instant::now()
}

impl molten::live_reliability::campaign::ports::Clock for Clock {
    /// Nanoseconds since the controller started, saturating after ~584 years.
    fn now_ns(&self) -> u64 {
        let elapsed = monotonic().duration_since(self.origin);
        elapsed.as_secs().saturating_mul(1_000_000_000).saturating_add(u64::from(elapsed.subsec_nanos()))
    }

    fn sleep_ms(&self, milliseconds: u64) {
        std::thread::sleep(std::time::Duration::from_millis(milliseconds));
    }
}

/// The operator-pinned checker run over a scratch work root.
pub(super) struct Checker {
    pub config: std::path::PathBuf,
    pub work_root: std::path::PathBuf,
}

impl molten::live_reliability::campaign::ports::Checker for Checker {
    fn check(&self, history: &serde_json::Value) -> Result<serde_json::Value, String> {
        let checker = super::super::read(&self.config).map_err(|error| error.to_string())?;
        let (checked, _) =
            super::super::checked(&checker, None, history, &self.work_root).map_err(|error| error.to_string())?;
        Ok(checked.report().clone())
    }
}
