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
        debug_assert!(!target.is_empty());
        debug_assert!(!script.is_empty());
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
        debug_assert_eq!(authorities.len(), config.hosts.len());
        debug_assert!(!authorities.is_empty());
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

const CAMPAIGN_CLOCK_PROFILE_ID: &str = "molten.reliability.campaign-clock";
const CAMPAIGN_CLOCK_MAX_TICKS: u64 = 3_600_000_000_000;
const CAMPAIGN_CLOCK_UNIT_BOUND: u64 = 1;

pub(super) struct Clock {
    clock: std::sync::Mutex<molten::fabric_time::LiveClockAdapter>,
}

impl Clock {
    pub(super) fn start() -> molten::failures::Result<Self> {
        let profile = molten::fabric_time::admit_profile(&molten::fabric_time::TimeProfileDescriptor {
            schema: molten::fabric_time::FABRIC_TIME_PROFILE_SCHEMA.to_string(),
            profile_id: CAMPAIGN_CLOCK_PROFILE_ID.to_string(),
            profile_ref: molten::codec::content_ref_from_bytes(CAMPAIGN_CLOCK_PROFILE_ID.as_bytes()),
            kind: molten::fabric_time::TimeProfileKind::Live,
            supported_domains: molten::fabric_time::REQUIRED_TIME_DOMAINS.to_vec(),
            max_span_ticks: CAMPAIGN_CLOCK_MAX_TICKS,
            max_uncertainty_ticks: CAMPAIGN_CLOCK_UNIT_BOUND,
            max_timers: CAMPAIGN_CLOCK_UNIT_BOUND,
            max_runnables: CAMPAIGN_CLOCK_UNIT_BOUND,
            max_entropy_request_bytes: CAMPAIGN_CLOCK_UNIT_BOUND,
            max_entropy_total_bytes: CAMPAIGN_CLOCK_UNIT_BOUND,
            max_scheduler_concurrency: CAMPAIGN_CLOCK_UNIT_BOUND,
            max_scheduler_queue_depth: CAMPAIGN_CLOCK_UNIT_BOUND,
            fairness_bound_turns: None,
            scheduler_policy: molten::fabric_time::SchedulerPolicy {
                ordering: molten::fabric_time::SchedulerOrdering::PriorityThenFifo,
                replay: molten::fabric_time::SchedulerReplayPolicy::RecordedChoiceRequired,
                overload: molten::fabric_time::SchedulerOverloadPolicy::Reject,
            },
            evidence_mode: molten::fabric_time::TimeEvidenceMode::SelectedSemanticBoundaries,
            non_claims: molten::fabric_time::REQUIRED_TIME_NON_CLAIMS.to_vec(),
        })?;
        debug_assert_eq!(profile.profile.profile_id, CAMPAIGN_CLOCK_PROFILE_ID);
        debug_assert_eq!(profile.profile.max_span_ticks, CAMPAIGN_CLOCK_MAX_TICKS);
        Ok(Self {
            clock: std::sync::Mutex::new(molten::fabric_time::LiveClockAdapter::new(&profile.profile, 0)?),
        })
    }
}

impl molten::live_reliability::campaign::ports::Clock for Clock {
    /// Nanoseconds since the controller started, saturating after ~584 years.
    fn now_ns(&self) -> u64 {
        self.clock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .observe_monotonic()
            .map_or(u64::MAX, |instant| instant.ticks)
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
