//! Capability-rooted current-node evidence, reused by signer and verifier.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub source_binding_ref: String,
    pub source_trust_ref: String,
    pub startup_ref: String,
    pub health_ref: String,
    pub run_ref: String,
}

pub fn read(root: &crate::node_state::DirectoryRoot, health_path: &str) -> crate::failures::Result<Node> {
    let trust_ref = source_trust_ref(root)?;
    let source = admit_source(root)?;
    read_with_admitted_source(root, SourceExpectation {
        health_path,
        source: &source,
        expected_trust_ref: &trust_ref,
    })
}

/// Full source admission authenticates the signed Nix-store output of the executing binary.
fn admit_source(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<crate::kernel::ValidatedNodeSourceGate> {
    #[cfg(test)]
    if let Some(source) = fixture_source::installed() {
        return Ok(source);
    }
    crate::daemon_core::admit_startup_source_gate_with_root(root)
}

fn verify_active_node_lock(
    root: &crate::node_state::DirectoryRoot,
    binding: &crate::kernel::NodeRunBinding,
    startup_receipt_ref: &str,
) -> crate::failures::Result<String> {
    let lock = artifact(root, "control/node.lock.preserves")?;
    let fields = lock
        .collect_simple_record("node-control-lock-v2", Some(7))
        .ok_or_else(|| denied("missing canonical active node lock"))?;
    if crate::codec::required_string_field(&fields[0], "node lock schema")? != crate::codec::NODE_CONTROL_LOCK_SCHEMA_V2
    {
        return Err(denied("wrong active node lock schema"));
    }
    let state = crate::codec::record_string_field(&fields[1], crate::codec::RecordField {
        record: "state-root",
        field: "lock state root",
    })?;
    let startup_ref = crate::codec::record_string_field(&fields[2], crate::codec::RecordField {
        record: "startup",
        field: "lock startup",
    })?;
    let run_ref = crate::codec::record_string_field(&fields[6], crate::codec::RecordField {
        record: "run",
        field: "lock current run",
    })?;
    if state != binding.state_root_ref || startup_ref != startup_receipt_ref || run_ref != binding.run_ref {
        return Err(denied("active node lock does not bind current run"));
    }
    debug_assert_eq!(startup_ref, startup_receipt_ref);
    debug_assert_eq!(run_ref, binding.run_ref);
    Ok(run_ref)
}

#[derive(Clone, Copy)]
pub struct SourceExpectation<'a> {
    pub health_path: &'a str,
    pub source: &'a crate::kernel::ValidatedNodeSourceGate,
    pub expected_trust_ref: &'a str,
}

/// The source token authenticates an immutable signed Nix store cohort. The local trust selection
/// must remain byte-identical; changed selections require full source admission, never cached
/// trust.
pub fn read_with_admitted_source(
    root: &crate::node_state::DirectoryRoot,
    expected: SourceExpectation<'_>,
) -> crate::failures::Result<Node> {
    let trust_ref = source_trust_ref(root)?;
    if trust_ref != expected.expected_trust_ref {
        return Err(denied("source trust selection changed; full re-admission required"));
    }
    let startup = crate::kernel::parse_node_startup_receipt(&artifact(root, "startup-receipt.preserves")?)?;
    let health = crate::kernel::parse_node_health_receipt(&artifact(root, expected.health_path)?)?;
    let is_health_ok = startup.decision == "pass"
        && health.decision == "pass"
        && health.startup_receipt_ref == startup.receipt_ref
        && health.shutdown_receipt_ref.is_none()
        && health.open_job_refs.is_empty();
    let is_gate_ok = startup.source_gate_receipt_refs.as_slice() == [expected.source.gate_ref()]
        && startup.source_gate_validation_refs.as_slice() == [expected.source.validation_ref()];
    if !is_health_ok || !is_gate_ok {
        return Err(denied("current canonical startup/health does not bind admitted source"));
    }
    let binding = crate::kernel::parse_node_run_binding(&artifact(root, "control/current-run.preserves")?)?;
    if binding.startup_receipt_ref != startup.receipt_ref {
        return Err(denied("stale current-run startup"));
    }
    let run_ref = verify_active_node_lock(root, &binding, &startup.receipt_ref)?;
    let completion = optional(root, "control/current-run-shutdown.preserves")?
        .as_ref()
        .map(crate::kernel::parse_node_run_shutdown_observation)
        .transpose()?;
    let shutdown = optional(root, "shutdown-receipt.preserves")?
        .as_ref()
        .map(crate::kernel::parse_node_shutdown_receipt)
        .transpose()?;
    let lifecycle = crate::kernel::classify_node_run_lifecycle(&crate::kernel::NodeRunLifecycleInput {
        operation: "shutdown",
        is_duplicate: false,
        current_run_ref: &binding.run_ref,
        current_startup_receipt_ref: &startup.receipt_ref,
        active_run_ref: Some(&run_ref),
        shutdown_observation: completion.as_ref(),
        shutdown_receipt: shutdown.as_ref(),
        control_receipt: None,
    });
    if lifecycle.lifecycle != crate::kernel::NodeRunLifecycle::Active {
        return Err(denied("node lifecycle is not currently active"));
    }
    if source_trust_ref(root)? != trust_ref {
        return Err(denied("source trust changed during current-run check"));
    }
    debug_assert_eq!(trust_ref, expected.expected_trust_ref);
    debug_assert_eq!(lifecycle.lifecycle, crate::kernel::NodeRunLifecycle::Active);
    Ok(Node {
        source_binding_ref: expected.source.binding_ref().into(),
        startup_ref: startup.receipt_ref,
        health_ref: health.receipt_ref,
        run_ref,
        source_trust_ref: trust_ref,
    })
}

pub fn artifact(root: &crate::node_state::DirectoryRoot, path: &str) -> crate::failures::Result<preserves::IOValue> {
    let path = crate::node_state::RelativePath::parse(path)?;
    let text = root.read_to_string(&path, crate::node_state::MAX_NODE_STATE_FILE_BYTES)?;
    crate::codec::parse_text(&text)
}

fn optional(
    root: &crate::node_state::DirectoryRoot,
    path: &str,
) -> crate::failures::Result<Option<preserves::IOValue>> {
    if !root.try_exists(&crate::node_state::RelativePath::parse(path)?)? {
        return Ok(None);
    }
    artifact(root, path).map(Some)
}

fn denied(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}

fn source_trust_ref(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<String> {
    let path = crate::node_state::RelativePath::parse("source-gate-trust.json")?;
    Ok(crate::codec::content_ref_from_bytes(&root.read(&path, 16_384)?))
}
/// Test-only source for one thread. A unit-test binary is not the signed Nix-store output that
/// production source admission authenticates, so the multi-host reliability harness installs the
/// node daemon's explicit fixture source (the one its node runs started with) on the thread that
/// serves a host. Every other readiness check still runs; production builds never compile this.
#[cfg(test)]
pub(crate) mod fixture_source {
    thread_local! {
        static SOURCE: std::cell::RefCell<Option<crate::kernel::ValidatedNodeSourceGate>> =
            const { std::cell::RefCell::new(None) };
    }

    pub(crate) fn install(source: crate::kernel::ValidatedNodeSourceGate) {
        SOURCE.with(|slot| *slot.borrow_mut() = Some(source));
    }

    pub(super) fn installed() -> Option<crate::kernel::ValidatedNodeSourceGate> {
        SOURCE.with(|slot| slot.borrow().clone())
    }
}
