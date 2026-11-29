//! Explicit cohort input of one single-vCPU ChaosControl guest: membership, unicast addresses,
//! disposable experimental keys, the bounded workload and the ChaosControl protocol and SMR
//! workload profiles every guest and the intake read from the same file.

pub const GUEST_INPUT_SCHEMA: &str = "molten.chaoscontrol-guest.v1";
/// Transport keys are generated per campaign and shared through the cohort input: they prove no
/// key secrecy between guests and carry no operator or production trust.
pub const GUEST_KEY_PROFILE: &str = "disposable-experimental";
pub const MAX_GUEST_INPUT_BYTES: usize = 65_536;
pub const MAX_GUEST_REQUESTS: usize = 4;
pub const MAX_GUEST_ID: u32 = 63;
pub const MIN_GUEST_TICK_MILLIS: u64 = 50;
pub const MAX_GUEST_TICK_MILLIS: u64 = 10_000;
pub const MAX_GUEST_RUN_MILLIS: u64 = 3_600_000;
/// A run must cover at least this many timer ticks: several election timeouts plus replication.
pub const MIN_GUEST_RUN_TICKS: u64 = 20;
/// Every participant reports the Raft group's service generation.
pub const GUEST_GENERATION: u64 = 1;
const MAX_REQUEST_LABEL_BYTES: usize = 64;
const SECRET_KEY_BYTES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuestMember {
    pub node_id: String,
    pub guest_id: u32,
    pub address: String,
    pub secret_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuestInput {
    pub schema: String,
    pub profile: String,
    pub key_profile: String,
    pub members: Vec<GuestMember>,
    pub client: String,
    pub requests: Vec<String>,
    pub tick_millis: u64,
    pub run_millis: u64,
    pub protocol: chaoscontrol_smr::observation::ProtocolProfile,
    pub workload: chaoscontrol_smr::SmrWorkloadProfile,
}

fn deny(message: &str) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(format!("guest cohort input: {message}"))
}

/// Decode and admit one cohort input; any violation rejects before effects.
// r[impl molten.testing.chaoscontrol_smr_profile]
pub fn decode_guest_input(bytes: &[u8]) -> crate::error::Result<GuestInput> {
    if bytes.len() > MAX_GUEST_INPUT_BYTES {
        return Err(deny("exceeds its byte bound"));
    }
    let input: GuestInput = serde_json::from_slice(bytes).map_err(|error| deny(&format!("malformed JSON: {error}")))?;
    input.validate()?;
    Ok(input)
}

/// The application state before any command: the live handler's empty applied sequence.
pub fn guest_initial_state_ref() -> crate::error::Result<String> {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record("live-cluster-application-state-v1", vec![
        crate::preserves_rail::sequence(Vec::new()),
    ]))
}

impl GuestInput {
    pub fn validate(&self) -> crate::error::Result<()> {
        if self.schema != GUEST_INPUT_SCHEMA
            || self.profile != crate::fabric_simulation::bounded_client::GUEST_PROFILE
            || self.key_profile != GUEST_KEY_PROFILE
        {
            return Err(deny("unsupported schema, profile or key profile"));
        }
        self.validate_members()?;
        if !self.members.iter().any(|member| member.node_id == self.client) {
            return Err(deny("client is not a cohort member"));
        }
        self.validate_requests()?;
        if !(MIN_GUEST_TICK_MILLIS..=MAX_GUEST_TICK_MILLIS).contains(&self.tick_millis) {
            return Err(deny("tick is outside its admitted range"));
        }
        let minimum_run = self.tick_millis.saturating_mul(MIN_GUEST_RUN_TICKS);
        if !(minimum_run..=MAX_GUEST_RUN_MILLIS).contains(&self.run_millis) {
            return Err(deny("run duration is outside its admitted range"));
        }
        self.validate_profiles()
    }

    fn validate_members(&self) -> crate::error::Result<()> {
        if !self
            .members
            .iter()
            .map(|member| member.node_id.as_str())
            .eq(crate::fabric_simulation::bounded_client::CLIENT_PARTICIPANTS)
        {
            return Err(deny("members must be exactly the three admitted Raft participants in order"));
        }
        let mut guest_ids = std::collections::BTreeSet::new();
        let mut addresses = std::collections::BTreeSet::new();
        let mut secrets = std::collections::BTreeSet::new();
        for member in &self.members {
            if member.guest_id > MAX_GUEST_ID || !guest_ids.insert(member.guest_id) {
                return Err(deny("guest ids must be distinct and bounded"));
            }
            if !addresses.insert(member_address(member)?) {
                return Err(deny("member addresses must be distinct"));
            }
            if !secrets.insert(member_secret(member)?) {
                return Err(deny("member keys must be distinct"));
            }
        }
        Ok(())
    }

    fn validate_requests(&self) -> crate::error::Result<()> {
        if self.requests.is_empty() || self.requests.len() > MAX_GUEST_REQUESTS {
            return Err(deny("request count is outside its bound"));
        }
        let distinct = self.requests.iter().collect::<std::collections::BTreeSet<_>>();
        if distinct.len() != self.requests.len() {
            return Err(deny("request labels must be distinct"));
        }
        let is_label = |label: &String| {
            (1..=MAX_REQUEST_LABEL_BYTES).contains(&label.len())
                && label.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        };
        if !self.requests.iter().all(is_label) {
            return Err(deny("request labels must be short lowercase ASCII"));
        }
        Ok(())
    }

    fn validate_profiles(&self) -> crate::error::Result<()> {
        self.protocol.admit().map_err(|error| deny(&format!("protocol profile: {error}")))?;
        let participant_ids = self
            .protocol
            .participants
            .iter()
            .map(|participant| participant.guest_id)
            .collect::<std::collections::BTreeSet<_>>();
        let member_ids = self.members.iter().map(|member| member.guest_id).collect::<std::collections::BTreeSet<_>>();
        if participant_ids.len() != self.protocol.participants.len() || participant_ids != member_ids {
            return Err(deny("protocol participants must be exactly the member guest ids"));
        }
        if self.protocol.participants.iter().any(|participant| participant.generation != GUEST_GENERATION) {
            return Err(deny("protocol participants must report the group service generation"));
        }
        let plan = chaoscontrol_smr::admit_profile(&self.workload)
            .map_err(|error| deny(&format!("workload profile: {error}")))?;
        if plan.profile.observation_mode != chaoscontrol_smr::ObservationMode::Lossless {
            return Err(deny("workload observation must be lossless"));
        }
        if plan.profile.initial_state_ref != guest_initial_state_ref()? {
            return Err(deny("workload initial state is not the empty application state"));
        }
        let commands = u64::try_from(self.requests.len()).map_err(|_| deny("request count does not fit u64"))?;
        if plan.profile.bounds.maximum_commands < commands {
            return Err(deny("workload command bound is below the request count"));
        }
        Ok(())
    }

    pub fn member_for_guest(&self, guest_id: u32) -> crate::error::Result<&GuestMember> {
        self.members
            .iter()
            .find(|member| member.guest_id == guest_id)
            .ok_or_else(|| deny("launch guest id is not a cohort member"))
    }

    pub fn participant_for_guest(
        &self,
        guest_id: u32,
    ) -> crate::error::Result<&chaoscontrol_smr::observation::Participant> {
        self.protocol
            .participants
            .iter()
            .find(|participant| participant.guest_id == guest_id)
            .ok_or_else(|| deny("launch guest id has no protocol participant"))
    }

    /// Canonical identity of the admitted input. Member keys enter only through their digests.
    pub fn input_ref(&self) -> crate::error::Result<String> {
        let members = self
            .members
            .iter()
            .map(|member| {
                Ok(crate::preserves_rail::record("molten-chaoscontrol-guest-member-v1", vec![
                    crate::preserves_rail::string(&member.node_id),
                    crate::preserves_rail::u64_value(u64::from(member.guest_id)),
                    crate::preserves_rail::string(member_address(member)?.to_string()),
                    crate::preserves_rail::string(format!("blake3:{}", blake3::hash(member.secret_key.as_bytes()))),
                ]))
            })
            .collect::<crate::error::Result<Vec<_>>>()?;
        let protocol_ref = self.protocol.admit().map_err(|error| deny(&error.to_string()))?;
        let workload_ref = chaoscontrol_smr::admit_profile(&self.workload)
            .map_err(|error| deny(&error.to_string()))?
            .profile_ref;
        crate::preserves_rail::canonical_hash(&crate::preserves_rail::record(
            "molten-chaoscontrol-guest-input-v1",
            vec![
                crate::preserves_rail::string(&self.schema),
                crate::preserves_rail::string(&self.profile),
                crate::preserves_rail::string(&self.key_profile),
                crate::preserves_rail::sequence(members),
                crate::preserves_rail::string(&self.client),
                crate::preserves_rail::sequence(self.requests.iter().map(crate::preserves_rail::string).collect()),
                crate::preserves_rail::u64_value(self.tick_millis),
                crate::preserves_rail::u64_value(self.run_millis),
                crate::preserves_rail::string(protocol_ref),
                crate::preserves_rail::string(workload_ref),
            ],
        ))
    }
}

/// The explicit unicast (or, for a native control, loopback) address a member binds.
pub fn member_address(member: &GuestMember) -> crate::error::Result<std::net::SocketAddr> {
    let address = member.address.parse::<std::net::SocketAddr>().map_err(|_| deny("member address is not IP:PORT"))?;
    crate::fabric_transport::admit_ip_hint(&address).map_err(|issue| deny(issue.as_str()))?;
    if address.port() == 0 {
        return Err(deny("member address needs an explicit port"));
    }
    Ok(address)
}

/// The member's 32-byte disposable listener key.
pub fn member_secret(member: &GuestMember) -> crate::error::Result<[u8; SECRET_KEY_BYTES]> {
    if member.secret_key.len() != SECRET_KEY_BYTES * 2
        || member.secret_key.bytes().any(|byte| byte.is_ascii_uppercase())
    {
        return Err(deny("member key must be 64 lowercase hex digits"));
    }
    let bytes = hex::decode(&member.secret_key).map_err(|_| deny("member key is not hexadecimal"))?;
    let secret = <[u8; SECRET_KEY_BYTES]>::try_from(bytes.as_slice()).map_err(|_| deny("member key length"))?;
    if secret.iter().all(|byte| *byte == 0) {
        return Err(deny("member key must not be all zero"));
    }
    Ok(secret)
}

/// The member's dialing key, derived from its listener key so both come from one input entry.
pub fn member_dialer_secret(member: &GuestMember) -> crate::error::Result<[u8; SECRET_KEY_BYTES]> {
    let mut hasher = blake3::Hasher::new_derive_key("molten.chaoscontrol-guest.dialer-key.v1");
    hasher.update(&member_secret(member)?);
    Ok(*hasher.finalize().as_bytes())
}

/// Canonical request and command identities of one workload label.
pub fn request_refs(label: &str) -> crate::error::Result<(String, String)> {
    let reference = |kind: &'static str| {
        crate::preserves_rail::canonical_hash(&crate::preserves_rail::record(kind, vec![
            crate::preserves_rail::string(label),
        ]))
    };
    Ok((
        reference("molten-chaoscontrol-guest-request-v1")?,
        reference("molten-chaoscontrol-guest-command-v1")?,
    ))
}
