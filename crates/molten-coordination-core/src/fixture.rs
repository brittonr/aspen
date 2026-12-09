//! The deterministic coordination fixture: its manifest, requests, and scripted run.

use molten_preserves_core::bounded::PushLimited;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::registry::CommandScreen;
use crate::time::CoordinationClockPort;

/// The canonical ref of a fixture label's bytes.
pub fn fixture_ref(label: &str) -> String {
    molten_preserves_core::build::content_ref_from_bytes(label.as_bytes())
}

/// Basis ref of deterministic simulation and fixture clocks.
pub fn coordination_fixture_time_basis_ref() -> String {
    molten_preserves_core::build::content_ref_from_bytes(b"molten.coordination.fixture-clock.v1")
}

/// The evidence refs a fixture request carries.
#[derive(Debug, Clone, Copy)]
pub struct CoordinationRefSlices<'a> {
    pub authority_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub policy_refs: &'a [String],
}

/// One fixture request: its operation id is derived in the control-command scope of the fixture
/// group.
#[derive(Debug, Clone)]
pub struct FixtureRequestInput<'a> {
    pub service: &'a str,
    pub operation: &'a str,
    pub key: &'a str,
    pub client_session: &'a str,
    pub sequence: u64,
    pub payload: Option<molten_preserves_core::model::PackedValue>,
    pub refs: &'a CoordinationRefSlices<'a>,
}

pub fn fixture_request(
    input: FixtureRequestInput<'_>,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    let scope =
        crate::operation_id::control_command_scope_ref(&fixture_ref("coordination-group"), input.client_session)?;
    let payload_ref = input
        .payload
        .as_ref()
        .map_or_else(|| fixture_ref("coordination-empty-payload"), crate::values::canonical_hash);
    let operation_id = crate::operation_id::derive_operation_id(crate::operation_id::OperationIdInput {
        scope_ref: scope,
        producer: input.client_session.to_owned(),
        consumer: format!("coordination:{}:{}", input.service, input.key),
        sequence: input.sequence,
        intent: format!("{}:{}", input.service, input.operation),
        payload_ref,
        policy_refs: input.refs.policy_refs.to_vec(),
    })?;
    crate::request::coordination_request_value(&crate::request::CoordinationRequestInput {
        service: input.service.to_owned(),
        operation: input.operation.to_owned(),
        key: input.key.to_owned(),
        client_session: input.client_session.to_owned(),
        operation_id_ref: operation_id.operation_ref,
        read_consistency_mode: crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED.to_owned(),
        payload: input.payload,
        authority_refs: input.refs.authority_refs.to_vec(),
        resource_refs: input.refs.resource_refs.to_vec(),
        policy_refs: input.refs.policy_refs.to_vec(),
    })
}

/// The fixture manifest, bound to the built-in control-registry fixture group.
pub fn coordination_fixture_manifest_value() -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    let group_ref = crate::values::canonical_hash(&crate::registry::control_registry_fixture_manifest_value()?);
    crate::manifest::coordination_service_manifest_value(&crate::manifest::CoordinationServiceManifestInput {
        service_id: crate::vocab::DEFAULT_COORDINATION_SERVICE_ID.to_owned(),
        services: crate::manifest::supported_services(),
        control_group_ref: group_ref,
        queue_capacity: crate::vocab::DEFAULT_COORDINATION_QUEUE_CAPACITY,
        semaphore_capacity: crate::vocab::DEFAULT_COORDINATION_SEMAPHORE_CAPACITY,
        rate_limit: crate::vocab::DEFAULT_COORDINATION_RATE_LIMIT,
        barrier_parties: crate::vocab::DEFAULT_COORDINATION_BARRIER_PARTIES,
        policy_refs: vec![fixture_ref("coordination-policy")],
        resource_refs: vec![fixture_ref("coordination-resource")],
    })
}

fn case_requests(
    refs: &CoordinationRefSlices<'_>,
) -> crate::error::Result<Vec<molten_preserves_core::model::PackedValue>> {
    let token = molten_preserves_core::build::record("token", vec![molten_preserves_core::build::u64_value(0)]);
    let item = molten_preserves_core::build::record("item", vec![molten_preserves_core::build::string("job-1")]);
    let endpoint = molten_preserves_core::build::record("endpoint", vec![
        molten_preserves_core::build::string(fixture_ref("endpoint-api")),
        molten_preserves_core::build::string(fixture_ref("registry-evidence")),
    ]);
    let cases = [
        (crate::vocab::SERVICE_LOCK, crate::vocab::OP_ACQUIRE, "resource:alpha", "client-a", 1, None),
        (crate::vocab::SERVICE_LOCK, crate::vocab::OP_ACQUIRE, "resource:alpha", "client-a", 1, None),
        (crate::vocab::SERVICE_LOCK, crate::vocab::OP_RELEASE, "resource:alpha", "client-b", 2, Some(token)),
        (crate::vocab::SERVICE_QUEUE, crate::vocab::OP_ENQUEUE, "queue:work", "client-a", 3, Some(item)),
        (crate::vocab::SERVICE_QUEUE, crate::vocab::OP_DEQUEUE, "queue:work", "client-b", 4, None),
        (crate::vocab::SERVICE_REGISTRY, crate::vocab::OP_REGISTER, "svc:api", "client-a", 5, Some(endpoint)),
        (crate::vocab::SERVICE_REGISTRY, crate::vocab::OP_READ, "svc:api", "client-b", 6, None),
    ];
    cases
        .into_iter()
        .map(|(service, operation, key, client_session, sequence, payload)| {
            fixture_request(FixtureRequestInput {
                service,
                operation,
                key,
                client_session,
                sequence,
                payload,
                refs,
            })
        })
        .collect()
}

/// Runs the scripted fixture on `runtime`, a simulation runtime the shell built from
/// `manifest_value` with a deterministic clock (outside tests, frozen at tick zero on the fixture
/// basis).
pub fn run_coordination_fixture<C: CoordinationClockPort>(
    runtime: &mut crate::runtime::CoordinationRuntime<C>,
    manifest_value: &molten_preserves_core::model::PackedValue,
    screen: &dyn CommandScreen,
) -> core::result::Result<crate::runtime::CoordinationFixtureRun, crate::runtime::RuntimeError<C::Error>> {
    let auth = vec![fixture_ref("coordination-authority")];
    let resources = vec![fixture_ref("coordination-resource")];
    let policies = vec![fixture_ref("coordination-policy")];
    let refs = CoordinationRefSlices {
        authority_refs: &auth,
        resource_refs: &resources,
        policy_refs: &policies,
    };
    let mut evidence_values = vec![manifest_value.clone()];
    let mut refs_seen = FixtureRefs::default();
    for request_value in case_requests(&refs)? {
        let result = crate::apply::apply_coordination_request(runtime, &request_value, screen)?;
        evidence_values.push(request_value);
        evidence_values.extend(result.evidence_values.iter().cloned());
        refs_seen.record(&result)?;
    }
    let FixtureRefs {
        receipt_refs,
        assertion_refs,
    } = refs_seen;
    let final_state = crate::snapshot::snapshot_from_state(&runtime.state)?;
    let report_value =
        crate::report::fixture_report_value(manifest_value, &final_state.state_ref, &receipt_refs, &assertion_refs);
    evidence_values.push(final_state.value.clone());
    evidence_values.push(report_value.clone());
    Ok(crate::runtime::CoordinationFixtureRun {
        decision: "pass".to_owned(),
        manifest_ref: crate::values::canonical_hash(manifest_value),
        final_state_ref: final_state.state_ref,
        receipt_refs,
        assertion_refs,
        evidence_values,
        report_value,
    })
}

/// The receipt and status-assertion refs the fixture run emitted, in request order.
#[derive(Default)]
struct FixtureRefs {
    receipt_refs: Vec<String>,
    assertion_refs: Vec<String>,
}

impl FixtureRefs {
    fn record(&mut self, result: &crate::runtime::CoordinationApplyResult) -> crate::error::Result<()> {
        let receipt_ref = result.receipt.receipt_ref.clone();
        self.receipt_refs.push_limited(
            receipt_ref,
            crate::vocab::MAX_COORDINATION_ITEMS,
            "coordination fixture receipts",
        )?;
        for assertion in &result.assertions {
            let assertion_ref = assertion.assertion_ref.clone();
            self.assertion_refs.push_limited(
                assertion_ref,
                crate::vocab::MAX_COORDINATION_ITEMS,
                "coordination fixture assertions",
            )?;
        }
        Ok(())
    }
}
