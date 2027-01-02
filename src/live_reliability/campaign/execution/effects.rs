//! The provider effect record: every root ssh action appends
//! `{at_ns, host, target, command, exit, stdout_b3}` to `effects.jsonl`, whose BLAKE3 is the
//! independent provider effect reference of the run. `target` is the ssh destination: the member's
//! guest, or the physical host that runs its VM.

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub at_ns: u64,
    pub host: String,
    pub target: String,
    pub command: String,
    pub exit: i32,
    pub stdout_b3: String,
}

/// One campaign's admitted config, ports and effect log.
pub struct Session<'a> {
    pub admitted: &'a super::super::config::Admitted,
    pub ports: super::super::ports::Bindings<'a>,
    log: std::sync::Mutex<Vec<Entry>>,
}

impl<'a> Session<'a> {
    pub fn new(admitted: &'a super::super::config::Admitted, ports: super::super::ports::Bindings<'a>) -> Self {
        Self {
            admitted,
            ports,
            log: std::sync::Mutex::new(Vec::new()),
        }
    }

    pub fn config(&self) -> &super::super::config::Selection {
        &self.admitted.config
    }

    pub fn now_ns(&self) -> u64 {
        self.ports.clock.now_ns()
    }

    /// Runs `action` on `host` and records it.
    pub fn run(
        &self,
        host: &super::super::config::Host,
        action: &super::super::actions::Action,
    ) -> super::super::ports::Output {
        let at_ns = self.now_ns();
        let output = self.ports.remote.run(self.config(), host, action);
        let entry = Entry {
            at_ns,
            host: host.node.clone(),
            target: if action.is_on_vm_host() {
                host.vm.ssh.clone()
            } else {
                host.ssh.clone()
            },
            command: action.script(self.config(), host),
            exit: output.exit,
            stdout_b3: super::super::digest(&output.stdout),
        };
        self.log.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(entry);
        output
    }

    /// Runs `action` on every member in config order.
    pub fn run_all(&self, action: &super::super::actions::Action) -> Vec<super::super::ports::Output> {
        self.config().hosts.iter().map(|host| self.run(host, action)).collect()
    }

    /// Whether no member holds a residual fault table.
    pub fn is_residual_free(&self) -> bool {
        self.run_all(&super::super::actions::Action::Residual)
            .iter()
            .all(super::super::ports::Output::is_success)
    }

    /// Polls `condition` every probe interval until it holds or `bound_ms` elapses.
    pub fn wait_until(&self, bound_ms: u64, mut condition: impl FnMut(&Self) -> bool) -> bool {
        let start = self.now_ns();
        loop {
            if condition(self) {
                return true;
            }
            if self.now_ns().saturating_sub(start) >= bound_ms.saturating_mul(NS_PER_MS) {
                return false;
            }
            self.ports.clock.sleep_ms(self.config().timing.probe_interval_ms);
        }
    }

    /// Sleeps until `window.bound_ms` has elapsed since `window.since_ns`.
    pub fn hold_until(&self, window: HoldWindow) {
        let target = window.since_ns.saturating_add(window.bound_ms.saturating_mul(NS_PER_MS));
        let now = self.now_ns();
        if now < target {
            self.ports.clock.sleep_ms(target.saturating_sub(now).div_ceil(NS_PER_MS));
        }
    }

    /// `effects.jsonl`: one JSON entry per line, in action order.
    pub fn effects_jsonl(&self) -> Vec<u8> {
        let entries = self.log.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        entries
            .iter()
            .filter_map(|entry| serde_json::to_vec(entry).ok())
            .flat_map(|mut line| {
                line.push(b'\n');
                line
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
pub struct HoldWindow {
    pub since_ns: u64,
    pub bound_ms: u64,
}

pub const NS_PER_MS: u64 = 1_000_000;
