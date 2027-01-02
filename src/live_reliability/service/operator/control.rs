const ACTIVE: &str = "coordination-active.json";
const STOP: &str = "coordination-stop.json";
const BOOTSTRAP: &str = "coordination-bootstrap.preserves";
/// Bound on one coordination document read back from the state root.
const MAX_CONTROL_BYTES: u64 = 65_536;
/// Consecutive serve-loop polls (100 ms apart) that may find an unparseable stop request before the
/// host reports it. Every writer here publishes atomically, so this only absorbs a reader racing a
/// writer outside this module (an earlier release's `stop`, manual tooling) without letting a
/// request that stays corrupt go unreported; ten polls stay well inside `stop`'s 10 s deadline.
const MAX_UNREADABLE_STOP_POLLS: u32 = 10;

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Active {
    schema: String,
    instance_ref: String,
    grant_ref: String,
    node_id: String,
    endpoint: String,
    state: String,
}

pub(in super::super) fn instance_ref(
    grant: &super::super::super::authority::VerifiedGrant,
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("coordination-process-instance-v1", vec![
        crate::codec::string(grant.grant_ref()),
        preserves::IOValue::bytes(iroh::SecretKey::generate().to_bytes()),
    ]))
}

pub(in super::super) fn initialize(
    authority: &super::super::operator::access::Authorization,
    source: &crate::kernel::ValidatedNodeSourceGate,
    group: &crate::fabric_consistency::Group,
) -> crate::failures::Result<serde_json::Value> {
    authority.require("init")?;
    let grant = authority.grant.grant();
    let is_binding_mismatch = source.binding_ref() != grant.source_binding_ref || group.binding_ref != grant.group_ref;
    let is_membership_mismatch =
        group.membership_ref != grant.membership_ref || group.service_generation != grant.generation;
    if is_binding_mismatch || is_membership_mismatch {
        return Err(crate::failures::Failure::invalid_harness(
            "bootstrap differs from independently signed domain grant",
        ));
    }
    let value = bootstrap_value(authority.grant.grant_ref(), grant);
    let bytes = crate::codec::canonical_bytes(&value)?;
    let path = path(BOOTSTRAP)?;
    if authority.root.try_exists(&path)? {
        if authority.root.read(&path, MAX_CONTROL_BYTES)? != bytes {
            return Err(crate::failures::Failure::invalid_harness(
                "existing coordination bootstrap differs from current authority",
            ));
        }
    } else {
        authority.root.write_new(&path, &bytes)?;
    }
    let hash = crate::codec::canonical_hash(&value)?;
    debug_assert!(!bytes.is_empty());
    debug_assert!(!hash.is_empty());
    Ok(serde_json::json!({"schema":"molten.coordination-initialized.v1",
        "bootstrap_ref":hash, "production_admitted":false}))
}

pub(in super::super) fn bootstrap_ref(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<String> {
    let value = crate::codec::parse_canonical_bytes(&root.read(&path(BOOTSTRAP)?, MAX_CONTROL_BYTES)?)?;
    crate::codec::canonical_hash(&value)
}

pub(in super::super) fn check_bootstrap(
    authority: &super::super::operator::access::Authorization,
) -> crate::failures::Result<()> {
    authority.grant.verify_current(&authority.root)?;
    let actual = bootstrap_ref(&authority.root)?;
    let expected = bootstrap_reference(authority.grant.grant_ref(), authority.grant.grant())?;
    if actual != expected {
        return Err(crate::failures::Failure::invalid_harness("rooted bootstrap differs from signed current grant"));
    }
    Ok(())
}

pub fn bootstrap_value(grant_ref: &str, grant: &super::super::super::authority::Grant) -> preserves::IOValue {
    crate::codec::record("live-coordination-bootstrap-v1", vec![
        crate::codec::string(grant_ref),
        crate::codec::string(&grant.source_binding_ref),
        crate::codec::string(&grant.group_ref),
        crate::codec::string(&grant.membership_ref),
        crate::codec::u64_value(grant.generation),
        crate::codec::string(&grant.endpoint),
    ])
}

pub fn bootstrap_reference(
    grant_ref: &str,
    grant: &super::super::super::authority::Grant,
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&bootstrap_value(grant_ref, grant))
}

pub(in super::super) fn started(
    context: &super::super::runner::session::Context,
    admission: &super::super::runner::runtime::HostAdmission,
) -> crate::failures::Result<()> {
    context.authorization.require("serve")?;
    publish(context, "running")?;
    let descriptor = serde_json::json!({"schema":"molten.coordination-endpoint.v1",
        "node_id":context.authorization.grant.node_id(), "endpoint":admission.endpoint.to_string(),
        "run_id":admission.run_id, "profile":admission.profile});
    context.authorization.root.publish(
        &path("coordination-endpoint.json")?,
        &serde_json::to_vec(&descriptor)
            .map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?,
    )
}

pub(in super::super) fn publish(
    context: &super::super::runner::session::Context,
    state: &str,
) -> crate::failures::Result<()> {
    let active = Active {
        schema: "molten.coordination-active.v1".into(),
        instance_ref: context.instance_ref.clone(),
        grant_ref: context.authorization.grant.grant_ref().into(),
        node_id: context.authorization.grant.node_id().into(),
        endpoint: context.authorization.grant.endpoint().into(),
        state: state.into(),
    };
    context.authorization.root.publish(
        &path(ACTIVE)?,
        &serde_json::to_vec(&active).map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?,
    )
}

/// The serve loop's view of the operator stop request across its polls.
#[derive(Debug, Default)]
pub(in super::super) struct StopPoll {
    unreadable_polls: u32,
}

impl StopPoll {
    /// Whether a complete stop request for this process instance is published under the current
    /// grant. A request that does not parse is no request for this poll, up to
    /// `MAX_UNREADABLE_STOP_POLLS` consecutive polls; after that it is reported.
    // r[impl molten.consensus.coordination_stop_publication]
    pub(in super::super) fn requested(
        &mut self,
        authority: &super::super::operator::access::Authorization,
        instance_ref: &str,
    ) -> crate::failures::Result<bool> {
        let Some(request) = self.observe(&authority.root)? else {
            return Ok(false);
        };
        if request.instance_ref != instance_ref {
            return Ok(false);
        }
        authority.require("stop")?;
        validate(authority, &request)?;
        Ok(request.state == "stop-requested")
    }

    fn observe(&mut self, root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<Option<Active>> {
        let path = path(STOP)?;
        if !root.try_exists(&path)? {
            self.unreadable_polls = 0;
            return Ok(None);
        }
        match serde_json::from_slice(&root.read(&path, MAX_CONTROL_BYTES)?) {
            Ok(request) => {
                self.unreadable_polls = 0;
                Ok(Some(request))
            }
            Err(error) => self.unreadable(&error),
        }
    }

    fn unreadable(&mut self, error: &serde_json::Error) -> crate::failures::Result<Option<Active>> {
        self.unreadable_polls = self.unreadable_polls.saturating_add(1);
        if self.unreadable_polls < MAX_UNREADABLE_STOP_POLLS {
            return Ok(None);
        }
        Err(crate::failures::Failure::invalid_harness(format!(
            "coordination stop request unparseable for {} consecutive polls: {error}",
            self.unreadable_polls
        )))
    }
}

pub(in super::super) fn stop(
    authority: &super::super::operator::access::Authorization,
) -> crate::failures::Result<serde_json::Value> {
    authority.require("stop")?;
    let mut active = active(authority)?;
    if active.state == "stopped" {
        return Ok(serde_json::json!({"stopped":true,"instance_ref":active.instance_ref}));
    }
    if active.state != "running" {
        return Err(crate::failures::Failure::invalid_harness("coordination host not in running state"));
    }
    active.state = "stop-requested".into();
    authority.root.publish(
        &path(STOP)?,
        &serde_json::to_vec(&active).map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?,
    )?;
    let mut deadline = crate::fabric_time::SupervisionDeadline::after(std::time::Duration::from_secs(10))?;
    while !deadline.is_expired()? {
        let observed = self::active(authority)?;
        if observed.instance_ref != active.instance_ref {
            return Err(crate::failures::Failure::invalid_harness("coordination process changed while stopping"));
        }
        if observed.state == "stopped" {
            debug_assert_eq!(observed.instance_ref, active.instance_ref);
            debug_assert_eq!(observed.state, "stopped");
            return Ok(serde_json::json!({"stopped":true,"instance_ref":active.instance_ref}));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err(crate::failures::Failure::invalid_harness("coordination host stop deadline exceeded"))
}

fn active(authority: &super::super::operator::access::Authorization) -> crate::failures::Result<Active> {
    let value: Active = serde_json::from_slice(&authority.root.read(&path(ACTIVE)?, MAX_CONTROL_BYTES)?)
        .map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?;
    validate(authority, &value)?;
    Ok(value)
}

fn validate(authority: &super::super::operator::access::Authorization, value: &Active) -> crate::failures::Result<()> {
    authority.grant.verify_current(&authority.root)?;
    let is_grant_mismatch =
        value.schema != "molten.coordination-active.v1" || value.grant_ref != authority.grant.grant_ref();
    let is_endpoint_mismatch =
        value.node_id != authority.grant.node_id() || value.endpoint != authority.grant.endpoint();
    if is_grant_mismatch || is_endpoint_mismatch {
        return Err(crate::failures::Failure::invalid_harness(
            "coordination control state differs from current signed grant",
        ));
    }
    crate::codec::validate_content_ref(&value.instance_ref)
}

fn path(name: &str) -> crate::failures::Result<crate::node_state::RelativePath> {
    crate::node_state::RelativePath::parse(name)
}

#[cfg(test)]
mod tests;
