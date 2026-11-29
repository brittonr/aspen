//! The dry-run cohort: an in-memory model of the members, their units, boot ids, fault tables
//! and the replicated register, behind the same ports the shell binds to root ssh and the live
//! client. Time is virtual. A dry run contacts no host and its summary says `mode = "dry-run"`;
//! [`super::bundle`] refuses it as evidence.

const REBOOT_MS: u64 = 3_000;
const SEND_COST_MS: u64 = 1;
const REMOTE_COST_MS: u64 = 2;

/// Answers an action before the model does (readiness, operator scripts in tests); `None` defers.
pub type Hook =
    Box<dyn Fn(&super::config::Host, &super::actions::Action) -> Option<super::ports::Output> + Send + Sync>;

pub struct Cohort {
    state: std::sync::Mutex<State>,
    now_ns: std::sync::atomic::AtomicU64,
    hook: Option<Hook>,
}

#[derive(Debug, Clone)]
struct Member {
    endpoint: String,
    peer_address: String,
    running: bool,
    /// The guest's VM unit is up (a power loss clears it until the host starts the unit again).
    powered: bool,
    pid: u32,
    boot: u64,
    rebooting_until: Option<u64>,
    drops: Option<Vec<String>>,
    /// The last term this member saw while it reached a majority; a cut-off member keeps it stale.
    term: u64,
}

#[derive(Debug, Default)]
struct State {
    members: std::collections::BTreeMap<String, Member>,
    term: u64,
    quorum: Vec<String>,
    value: Option<i64>,
    nonces: std::collections::BTreeSet<[u8; 32]>,
    next_pid: u32,
    next_nonce: u64,
}

impl Cohort {
    pub fn new(config: &super::config::Selection, hook: Option<Hook>) -> Self {
        let members = config
            .hosts
            .iter()
            .zip(100_u32..)
            .map(|(host, pid)| {
                let member = Member {
                    endpoint: host.endpoint.clone(),
                    peer_address: host.peer_address.clone(),
                    running: true,
                    powered: true,
                    pid,
                    boot: 1,
                    rebooting_until: None,
                    drops: None,
                    term: 0,
                };
                (host.node.clone(), member)
            })
            .collect();
        let mut state = State {
            members,
            next_pid: 1_000,
            ..State::default()
        };
        state.elect();
        Self {
            state: std::sync::Mutex::new(state),
            now_ns: std::sync::atomic::AtomicU64::new(1),
            hook,
        }
    }

    fn advance(&self, milliseconds: u64) {
        self.now_ns.fetch_add(milliseconds * super::effects::NS_PER_MS, std::sync::atomic::Ordering::SeqCst);
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, State> {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.settle(super::ports::Clock::now_ns(self));
        state
    }
}

impl State {
    /// Finishes boots whose time has come; the unit starts at boot and an in-guest fault table,
    /// never persisted, is gone.
    fn settle(&mut self, now_ns: u64) {
        let mut has_booted = false;
        for member in self.members.values_mut() {
            if member.rebooting_until.is_some_and(|until| until <= now_ns) {
                (member.rebooting_until, member.drops) = (None, None);
                (member.running, member.boot, member.pid) = (true, member.boot + 1, self.next_pid);
                self.next_pid += 1;
                has_booted = true;
            }
        }
        if has_booted {
            self.elect();
        }
    }

    /// Members that reach a majority (themselves included) through running, undropped links.
    fn elect(&mut self) {
        let majority = self.members.len() / 2 + 1;
        let reaches = |a: &Member, b: &Member| {
            let drops = |member: &Member, peer: &Member| {
                member.drops.as_ref().is_some_and(|drops| drops.contains(&peer.peer_address))
            };
            a.running && b.running && !drops(a, b) && !drops(b, a)
        };
        let quorum: Vec<String> = self
            .members
            .iter()
            .filter(|(_, member)| self.members.values().filter(|peer| reaches(member, peer)).count() >= majority)
            .map(|(node, _)| node.clone())
            .collect();
        if quorum != self.quorum {
            self.quorum = quorum;
            self.term += 1;
        }
        for node in &self.quorum {
            if let Some(member) = self.members.get_mut(node) {
                member.term = self.term;
            }
        }
    }

    fn node_at(&self, endpoint: &str) -> Option<String> {
        self.members.iter().find(|(_, member)| member.endpoint == endpoint).map(|(node, _)| node.clone())
    }

    fn is_reachable(&self, node: &str) -> bool {
        self.members.get(node).is_some_and(|member| member.powered && member.rebooting_until.is_none())
    }
}

impl super::ports::Clock for Cohort {
    fn now_ns(&self) -> u64 {
        self.now_ns.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn sleep_ms(&self, milliseconds: u64) {
        self.advance(milliseconds.max(1));
    }
}

impl super::ports::Remote for Cohort {
    fn run(
        &self,
        _config: &super::config::Selection,
        host: &super::config::Host,
        action: &super::actions::Action,
    ) -> super::ports::Output {
        self.advance(REMOTE_COST_MS);
        if let Some(output) = self.hook.as_ref().and_then(|hook| hook(host, action)) {
            return output;
        }
        let now_ns = super::ports::Clock::now_ns(self);
        let mut state = self.locked();
        if !action.is_on_vm_host() && !state.is_reachable(&host.node) {
            return output(255, "", "ssh: connect to host: no route to host");
        }
        let output = remote::act(&mut state, &host.node, action, now_ns + REBOOT_MS * super::effects::NS_PER_MS);
        state.elect();
        output
    }
}

pub(super) fn output(exit: i32, stdout: &str, stderr: &str) -> super::ports::Output {
    super::ports::Output {
        exit,
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
    }
}

impl super::ports::Client for Cohort {
    fn sign(
        &self,
        request: &crate::live_reliability::protocol::Request,
        fence_term: u64,
    ) -> Result<crate::live_reliability::protocol::Request, String> {
        let mut state = self.locked();
        state.next_nonce += 1;
        let nonce = *blake3::hash(&state.next_nonce.to_le_bytes()).as_bytes();
        let unsigned = serde_json::to_vec(request).map_err(|error| error.to_string())?;
        let mut signed = request.clone();
        signed.authorization = Some(crate::live_reliability::authority::SignedInvocation {
            client_scope_ref: "dry-run-client-scope".into(),
            request_digest: super::digest(&unsigned),
            nonce,
            fence_term,
            signature: Vec::new(),
        });
        Ok(signed)
    }

    fn send(
        &self,
        request: &crate::live_reliability::protocol::Request,
        target: &str,
    ) -> crate::live_reliability::protocol::Response {
        self.advance(SEND_COST_MS);
        let mut state = self.locked();
        let response = client::answer(&mut state, request, target);
        state.elect();
        response
    }
}

#[path = "simulatedclient.rs"]
mod client;
#[path = "simulatedremote.rs"]
mod remote;
