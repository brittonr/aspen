//! One reliability host per OS process: this test binary re-executed for its child entry, which
//! runs the production `molten reliability service serve` path for one node root. The parent owns
//! every child it starts and kills and reaps it on every exit path.

const NODE_ROOT_ENV: &str = "MOLTEN_RELIABILITY_HARNESS_NODE_ROOT";
const OUTCOME_ENV: &str = "MOLTEN_RELIABILITY_HARNESS_OUTCOME";
const ENTRY: &str = "live_reliability::service::harness::support::process::host_child_entry";
const EXIT_POLL: std::time::Duration = std::time::Duration::from_millis(10);
const OUTCOME_STOPPED: &str = "stopped";

/// How a host process ended: its exit status and the result its serve call returned.
#[derive(Debug)]
pub(in super::super) struct Exit {
    pub success: bool,
    pub outcome: String,
}

impl Exit {
    /// A clean exit after `Host::serve` returned `Ok`, as on a local teardown.
    pub(in super::super) fn is_stopped(&self) -> bool {
        self.success && self.outcome == OUTCOME_STOPPED
    }
}

/// An owned host process; dropping it kills and reaps the child.
pub(in super::super) struct Host {
    child: Option<std::process::Child>,
    outcome: std::path::PathBuf,
}

impl Host {
    /// Start one host for `node_root`; its log and serve outcome go to `run` under `label`.
    pub(in super::super) fn spawn(
        node_root: &std::path::Path,
        run: &std::path::Path,
        label: &str,
    ) -> crate::failures::Result<Self> {
        let outcome = run.join(format!("{label}.outcome"));
        let log = std::fs::File::create(run.join(format!("{label}.log"))).map_err(crate::failures::Failure::from)?;
        let error_log = log.try_clone().map_err(crate::failures::Failure::from)?;
        let child = std::process::Command::new(std::env::current_exe().map_err(crate::failures::Failure::from)?)
            .args(["--exact", ENTRY, "--nocapture", "--test-threads", "1"])
            .env(NODE_ROOT_ENV, node_root)
            .env(OUTCOME_ENV, &outcome)
            .stdin(std::process::Stdio::null())
            .stdout(log)
            .stderr(error_log)
            .spawn()
            .map_err(crate::failures::Failure::from)?;
        Ok(Self {
            child: Some(child),
            outcome,
        })
    }

    pub(in super::super) fn is_running(&mut self) -> crate::failures::Result<bool> {
        let Some(child) = self.child.as_mut() else {
            return Ok(false);
        };
        Ok(child.try_wait().map_err(crate::failures::Failure::from)?.is_none())
    }

    /// Wait for the host to exit on its own within `bound`; a host still running is killed and
    /// reported as an error.
    pub(in super::super) fn wait_exit(&mut self, bound: std::time::Duration) -> crate::failures::Result<Exit> {
        let child = self
            .child
            .as_mut()
            .ok_or_else(|| super::super::support::cohort::invalid("host process already reaped"))?;
        let mut deadline = crate::fabric_time::SupervisionDeadline::after(bound)?;
        while !deadline.is_expired()? {
            if let Some(status) = child.try_wait().map_err(crate::failures::Failure::from)? {
                self.child = None;
                let outcome = std::fs::read_to_string(&self.outcome).unwrap_or_default();
                debug_assert!(self.child.is_none());
                debug_assert!(!bound.is_zero());
                return Ok(Exit {
                    success: status.success(),
                    outcome,
                });
            }
            std::thread::sleep(EXIT_POLL);
        }
        self.kill();
        Err(super::super::support::cohort::invalid("reliability host did not exit within its bound"))
    }

    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _killed = child.kill();
            let _reaped = child.wait();
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Child entry: a no-op unless a parent harness started this process for one node root.
#[test]
fn host_child_entry() {
    let Some(node_root) = std::env::var_os(NODE_ROOT_ENV) else {
        return;
    };
    let outcome = std::env::var_os(OUTCOME_ENV).expect("harness outcome path");
    let result = serve(std::path::Path::new(&node_root));
    let text = match &result {
        Ok(()) => OUTCOME_STOPPED.to_string(),
        Err(error) => format!("failed: {error}"),
    };
    std::fs::write(outcome, text).expect("harness outcome");
    result.expect("reliability host serve");
}

/// `molten reliability service serve` for one node root, with the fixture source the node runs
/// started with standing in for full source admission on this thread.
fn serve(node_root: &std::path::Path) -> crate::failures::Result<()> {
    let root = crate::node_state::DirectoryRoot::open_existing(node_root)?;
    let source = crate::daemon_core::fixture_source_gate_for_tests()?;
    crate::live_reliability::readiness::current::fixture_source::install(source.clone());
    let authorization = super::super::super::Authorization::load(&root)?;
    authorization.require("serve")?;
    let (configuration, group) = super::super::super::Configuration::load(&authorization, &source)?;
    super::super::super::operator::control::check_bootstrap(&authorization)?;
    // One thread, so every readiness read of the host sees the installed source.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(crate::failures::Failure::from)?;
    runtime.block_on(async { configuration.assemble(authorization, source, group).await?.serve().await })
}
