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
pub type Hook = Box<
    dyn Fn(&super::super::config::Host, &super::super::actions::Action) -> Option<super::super::ports::Output>
        + Send
        + Sync,
>;

pub struct Cohort {
    state: std::sync::Mutex<State>,
    now_ns: std::sync::atomic::AtomicU64,
    hook: Option<Hook>,
}

#[derive(Debug, Clone)]
struct Member {
    endpoint: String,
    ssh: String,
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
    /// Paths under the member's state root: its Raft namespace and the files a disk loss keeps.
    files: std::collections::BTreeSet<String>,
    state_root: String,
    /// When this process's rebuild of a lost Raft namespace ends; `None` if it started as a voter.
    rebuild_until: Option<u64>,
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
    now_ns: u64,
}

impl Cohort {
    pub fn new(config: &super::super::config::Selection, hook: Option<Hook>) -> Self {
        let members = config
            .hosts
            .iter()
            .zip(100_u32..)
            .map(|(host, pid)| {
                let member = Member {
                    endpoint: host.endpoint.clone(),
                    ssh: format!("root@{}", host.peer_address),
                    peer_address: host.peer_address.clone(),
                    running: true,
                    powered: true,
                    pid,
                    boot: 1,
                    rebooting_until: None,
                    drops: None,
                    term: 0,
                    observes: false,
                    files: remote::seeded(&host.state_root),
                    state_root: host.state_root.clone(),
                    rebuild_until: None,
                };
                (host.node.clone(), member)
            })
            .collect();
        // The cohort starts with a leader elected in term 1.
        let mut state = State {
            members,
            next_pid: 1_000,
            election_at: Some(0),
            election_ns: ELECTION_MS * super::super::effects::NS_PER_MS,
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
        self.locked().election_ns = milliseconds.saturating_mul(super::super::effects::NS_PER_MS);
        self
    }

    fn advance(&self, milliseconds: u64) {
        self.now_ns
            .fetch_add(milliseconds * super::super::effects::NS_PER_MS, std::sync::atomic::Ordering::SeqCst);
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, State> {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.settle(super::super::ports::Clock::now_ns(self));
        state
    }
}

impl State {
    /// Finishes boots whose time has come (the unit starts at boot and an in-guest fault table,
    /// never persisted, is gone), then elects.
    fn settle(&mut self, now_ns: u64) {
        self.now_ns = now_ns;
        for member in self.members.values_mut() {
            if member.rebooting_until.is_some_and(|until| until <= now_ns) {
                (member.rebooting_until, member.drops) = (None, None);
                (member.running, member.boot, member.pid) = (true, member.boot + 1, self.next_pid);
                (member.observes, member.rebuild_until) = (false, None);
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
        let is_voter = |node: &&String| {
            self.members
                .get(*node)
                .is_some_and(|member| member.rebuild_until.is_none_or(|until| until <= self.now_ns))
        };
        let candidate = self.quorum.iter().find(is_voter).cloned();
        (self.leader, self.election_at) = (candidate, None);
        if self.leader.is_some() {
            self.term += 1;
        }
    }

    /// Whether `node` runs and answers its public endpoint.
    fn is_serving(&self, node: &str) -> bool {
        self.members.get(node).is_some_and(|member| member.running && member.rebooting_until.is_none())
    }

    /// Members that reach a majority of voters (themselves included) through running, undropped
    /// links. A member still rebuilding lost Raft state is no voter, though it answers and listens.
    fn quorate(&self) -> Vec<String> {
        let majority = self.members.len() / 2 + 1;
        let reaches = |a: &Member, b: &Member| {
            let drops = |member: &Member, peer: &Member| {
                member.drops.as_ref().is_some_and(|drops| drops.contains(&peer.peer_address))
            };
            a.running && b.running && !drops(a, b) && !drops(b, a)
        };
        let is_voter = |peer: &Member| peer.rebuild_until.is_none_or(|until| until <= self.now_ns);
        let voters =
            |member: &Member| self.members.values().filter(|peer| reaches(member, peer) && is_voter(peer)).count();
        self.members
            .iter()
            .filter(|(_, member)| voters(member) >= majority)
            .map(|(node, _)| node.clone())
            .collect()
    }

    fn node_where(&self, is_it: impl Fn(&Member) -> bool) -> Option<String> {
        self.members.iter().find(|(_, member)| is_it(member)).map(|(node, _)| node.clone())
    }

    fn is_reachable(&self, node: &str) -> bool {
        self.members.get(node).is_some_and(|member| member.powered && member.rebooting_until.is_none())
    }
}

impl super::super::ports::Clock for Cohort {
    fn now_ns(&self) -> u64 {
        self.now_ns.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn sleep_ms(&self, milliseconds: u64) {
        self.advance(milliseconds.max(1));
    }
}

impl super::super::ports::Remote for Cohort {
    fn run(
        &self,
        _config: &super::super::config::Selection,
        host: &super::super::config::Host,
        action: &super::super::actions::Action,
    ) -> super::super::ports::Output {
        self.advance(REMOTE_COST_MS);
        if let Some(output) = self.hook.as_ref().and_then(|hook| hook(host, action)) {
            return output;
        }
        let now_ns = super::super::ports::Clock::now_ns(self);
        let mut state = self.locked();
        let node = if action.is_on_vm_host() {
            Some(host.node.clone())
        } else {
            state.node_where(|member| member.ssh == host.ssh)
        };
        let Some(node) = node.filter(|node| action.is_on_vm_host() || state.is_reachable(node)) else {
            return output(255, "", "ssh: connect to host: no route to host");
        };
        let output = remote::act(&mut state, &node, action, now_ns + REBOOT_MS * super::super::effects::NS_PER_MS);
        state.elect(now_ns);
        output
    }
}

pub(in super::super) fn output(exit: i32, stdout: &str, stderr: &str) -> super::super::ports::Output {
    super::super::ports::Output {
        exit,
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
    }
}

impl super::super::ports::Client for Cohort {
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
            request_digest: super::super::digest(&unsigned),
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
        state.elect(super::super::ports::Clock::now_ns(self));
        response
    }
}

mod client;
mod remote;
