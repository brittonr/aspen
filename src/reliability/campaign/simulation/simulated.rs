//! The dry-run cohort: an in-memory model of the members, their units, boot ids, fault tables,
//! the Raft leader and the replicated register, behind the same ports the shell binds to root ssh
//! and the live client. Time is virtual. A dry run contacts no host and its summary says
//! `mode = "dry-run"`; [`super::bundle`] refuses it as evidence.
//!
//! A lost leader stays the leader every member observes until [`ELECTION_MS`], inside the live
//! cohort's 2-4 s election timeout, has passed; until then a follower forwards to it and, while it
//! is down, denies with `leader-unreachable` before any effect, as a host does. Then a quorum
//! elects a new leader, and a cohort without one observes none.

const REBOOT_MS: u64 = 3_000;
const SEND_COST_MS: u64 = 1;
const REMOTE_COST_MS: u64 = 2;
/// How long the cohort runs without a leader once it lost one.
pub const ELECTION_MS: u64 = 3_000;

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
    /// Whether this member's process observes the cohort's leader; a restarted process does not
    /// until a leader it can hear from leads without a pending election.
    observes: bool,
}

#[derive(Debug, Default)]
struct State {
    members: std::collections::BTreeMap<String, Member>,
    term: u64,
    quorum: Vec<String>,
    /// The member every member observes as leader: kept after its loss until the election delay
    /// has passed, then the quorum's elected member, or `None` without a quorum.
    leader: Option<String>,
    /// When the pending election completes.
    election_at: Option<u64>,
    election_ns: u64,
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
                    observes: false,
                };
                (host.node.clone(), member)
            })
            .collect();
        // The cohort starts with a leader elected in term 1.
        let mut state = State {
            members,
            next_pid: 1_000,
            election_at: Some(0),
            election_ns: ELECTION_MS * super::effects::NS_PER_MS,
            ..State::default()
        };
        state.elect(0);
        Self {
            state: std::sync::Mutex::new(state),
            now_ns: std::sync::atomic::AtomicU64::new(1),
            hook,
        }
    }

    /// The same cohort, replacing a lost leader only after `milliseconds`.
    pub fn with_election_ms(self, milliseconds: u64) -> Self {
        self.locked().election_ns = milliseconds.saturating_mul(super::effects::NS_PER_MS);
        self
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
    /// Finishes boots whose time has come (the unit starts at boot and an in-guest fault table,
    /// never persisted, is gone), then elects.
    fn settle(&mut self, now_ns: u64) {
        for member in self.members.values_mut() {
            if member.rebooting_until.is_some_and(|until| until <= now_ns) {
                (member.rebooting_until, member.drops) = (None, None);
                (member.running, member.boot, member.pid) = (true, member.boot + 1, self.next_pid);
                member.observes = false;
                self.next_pid += 1;
            }
        }
        self.elect(now_ns);
    }

    /// Recomputes the quorate members. A leader outside the quorum is lost: once the election delay
    /// has passed, the quorum elects its first member in a new term, or no leader is observed. A
    /// pending election is never called off.
    fn elect(&mut self, now_ns: u64) {
        self.quorum = self.quorate();
        let is_led =
            self.election_at.is_none() && self.leader.as_ref().is_some_and(|leader| self.quorum.contains(leader));
        if !is_led {
            self.campaign(now_ns);
        }
        let is_heard = self.election_at.is_none() && self.leader.is_some();
        for node in &self.quorum {
            if let Some(member) = self.members.get_mut(node) {
                member.term = self.term;
                member.observes |= is_heard;
            }
        }
    }

    fn campaign(&mut self, now_ns: u64) {
        if self.leader.is_none() && self.quorum.is_empty() {
            self.election_at = None;
            return;
        }
        let at = *self.election_at.get_or_insert(now_ns.saturating_add(self.election_ns));
        if at > now_ns {
            return;
        }
        (self.leader, self.election_at) = (self.quorum.first().cloned(), None);
        if self.leader.is_some() {
            self.term += 1;
        }
    }

    /// Whether `node` runs and answers its public endpoint.
    fn is_serving(&self, node: &str) -> bool {
        self.members.get(node).is_some_and(|member| member.running && member.rebooting_until.is_none())
    }

    /// Members that reach a majority (themselves included) through running, undropped links.
    fn quorate(&self) -> Vec<String> {
        let majority = self.members.len() / 2 + 1;
        let reaches = |a: &Member, b: &Member| {
            let drops = |member: &Member, peer: &Member| {
                member.drops.as_ref().is_some_and(|drops| drops.contains(&peer.peer_address))
            };
            a.running && b.running && !drops(a, b) && !drops(b, a)
        };
        self.members
            .iter()
            .filter(|(_, member)| self.members.values().filter(|peer| reaches(member, peer)).count() >= majority)
            .map(|(node, _)| node.clone())
            .collect()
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
        state.elect(now_ns);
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
        state.elect(super::ports::Clock::now_ns(self));
        response
    }
}

#[path = "simulatedclient.rs"]
mod client;
#[path = "simulatedremote.rs"]
mod remote;
