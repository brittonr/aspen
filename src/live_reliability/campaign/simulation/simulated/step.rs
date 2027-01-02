impl super::State {
    /// Finishes boots whose time has come (the unit starts at boot and an in-guest fault table,
    /// never persisted, is gone), then elects.
    pub(super) fn settle(&mut self, now_ns: u64) {
        self.now_ns = now_ns;
        for member in self.members.values_mut() {
            if member.rebooting_until.is_some_and(|until| until <= now_ns) {
                (member.rebooting_until, member.drops) = (None, None);
                (member.running, member.boot, member.pid) = (true, member.boot.saturating_add(1), self.next_pid);
                (member.observes, member.rebuild_until) = (false, None);
                self.next_pid = self.next_pid.saturating_add(1);
            }
        }
        self.elect(now_ns);
    }

    /// Recomputes the quorate members. A leader outside the quorum is lost: once the election delay
    /// has passed, the quorum elects its first member in a new term, or no leader is observed. A
    /// pending election is never called off.
    pub(super) fn elect(&mut self, now_ns: u64) {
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
            self.term = self.term.saturating_add(1);
        }
        debug_assert!(self.election_at.is_none());
        debug_assert!(self.leader.is_none() || self.term > 0);
    }

    /// Whether `node` runs and answers its public endpoint.
    pub(super) fn is_serving(&self, node: &str) -> bool {
        self.members.get(node).is_some_and(|member| member.running && member.rebooting_until.is_none())
    }

    /// Members that reach a majority of voters (themselves included) through running, undropped
    /// links. A member still rebuilding lost Raft state is no voter, though it answers and listens.
    fn quorate(&self) -> Vec<String> {
        let majority = (self.members.len() / 2).saturating_add(1);
        let reaches = |a: &super::Member, b: &super::Member| {
            let drops = |member: &super::Member, peer: &super::Member| {
                member.drops.as_ref().is_some_and(|drops| drops.contains(&peer.peer_address))
            };
            a.running && b.running && !drops(a, b) && !drops(b, a)
        };
        let is_voter = |peer: &super::Member| peer.rebuild_until.is_none_or(|until| until <= self.now_ns);
        let voters = |member: &super::Member| {
            self.members.values().filter(|peer| reaches(member, peer) && is_voter(peer)).count()
        };
        self.members
            .iter()
            .filter(|(_, member)| voters(member) >= majority)
            .map(|(node, _)| node.clone())
            .collect()
    }

    pub(super) fn node_where(&self, is_it: impl Fn(&super::Member) -> bool) -> Option<String> {
        self.members.iter().find(|(_, member)| is_it(member)).map(|(node, _)| node.clone())
    }

    pub(super) fn is_reachable(&self, node: &str) -> bool {
        self.members.get(node).is_some_and(|member| member.powered && member.rebooting_until.is_none())
    }
}
