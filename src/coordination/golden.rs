//! Byte-parity goldens for the coordination kernel: canonical refs captured from the pre-extraction
//! `IOValue` implementation. Every evidence value, receipt and state a scripted scenario produces
//! is folded into one digest, so any change to an encoder, a check list, or a transition shows up
//! here.

#![cfg(test)]

use super::tests::InstallClockForTest;
use super::*;

type Packed = molten_preserves_core::model::PackedValue;

fn g_record(label: &'static str, fields: Vec<Packed>) -> Packed {
    molten_preserves_core::build::record(label, fields)
}

fn g_string(value: impl AsRef<str>) -> Packed {
    molten_preserves_core::build::string(value)
}

fn g_u64(value: u64) -> Packed {
    molten_preserves_core::build::u64_value(value)
}

fn canonical_hash(value: &Packed) -> crate::failures::Result<String> {
    Ok(molten_preserves_core::build::canonical_hash(value))
}

fn fixture_ref(label: &str) -> String {
    molten_coordination_core::scripted::fixture_ref(label)
}

fn snapshot_from_state(state: &ControlState) -> crate::failures::Result<ControlStateSnapshot> {
    molten_coordination_core::capture::snapshot_from_state(state).map_err(crate::failures::Failure::from_kernel)
}

fn digest(refs: &[String]) -> String {
    molten_preserves_core::build::content_ref_from_bytes(refs.join("\n").as_bytes())
}

struct Scenario {
    runtime: CoordinationRuntime,
    refs: Vec<String>,
    next_sequence: u64,
}

struct Svc(&'static str);
struct Op(&'static str);
struct Sess<'a>(&'a str);

impl Scenario {
    fn new() -> Self {
        let manifest = coordination_fixture_manifest_value().expect("manifest");
        let runtime = new_coordination_simulation_runtime(&manifest, CoordinationClock::fixture(5)).expect("runtime");
        Self {
            runtime,
            refs: vec![canonical_hash(&manifest).expect("manifest ref")],
            next_sequence: 1,
        }
    }

    fn request(
        &mut self,
        service: Svc,
        operation: Op,
        key: &str,
        session: Sess<'_>,
        payload: Option<Packed>,
    ) -> Packed {
        let auth = vec![fixture_ref("golden-authority")];
        let resources = vec![fixture_ref("golden-resource")];
        let policies = vec![fixture_ref("golden-policy")];
        let refs = molten_coordination_core::scripted::ControlRefSlices {
            authority_refs: &auth,
            resource_refs: &resources,
            policy_refs: &policies,
        };
        let sequence = self.next_sequence;
        self.next_sequence += 1;
        debug_assert!(!key.is_empty());
        debug_assert_eq!(self.next_sequence, sequence.saturating_add(1));
        molten_coordination_core::scripted::fixture_request(molten_coordination_core::scripted::FixtureRequestInput {
            service: service.0,
            operation: operation.0,
            key,
            client_session: session.0,
            sequence,
            payload,
            refs: &refs,
        })
        .expect("golden request")
    }

    fn apply(&mut self, request: &Packed) -> ControlApplyResult {
        let result = apply_coordination_request(&mut self.runtime, request).expect("golden apply");
        self.refs.push(result.receipt.receipt_ref.clone());
        for value in &result.evidence_values {
            self.refs.push(canonical_hash(value).expect("evidence ref"));
        }
        result
    }

    fn step(
        &mut self,
        service: Svc,
        operation: Op,
        key: &str,
        session: Sess<'_>,
        payload: Option<Packed>,
    ) -> ControlApplyResult {
        let request = self.request(service, operation, key, session, payload);
        self.apply(&request)
    }
}

fn primitive_steps(scenario: &mut Scenario) {
    let lease = |ttl| Some(g_record("lease", vec![g_u64(ttl)]));
    let lock = scenario.step(Svc(SERVICE_LOCK), Op(OP_ACQUIRE), "resource:golden", Sess("holder"), lease(100));
    let token = lock.token.expect("lock token").token;
    scenario.step(Svc(SERVICE_LOCK), Op(OP_ACQUIRE), "resource:golden", Sess("contender"), None);
    scenario.step(Svc(SERVICE_SEMAPHORE), Op(OP_ACQUIRE), "sem:golden", Sess("a"), None);
    scenario.step(Svc(SERVICE_SEMAPHORE), Op(OP_ACQUIRE), "sem:golden", Sess("b"), None);
    scenario.step(Svc(SERVICE_SEMAPHORE), Op(OP_ACQUIRE), "sem:golden", Sess("c"), None);
    scenario.step(Svc(SERVICE_SEMAPHORE), Op(OP_RELEASE), "sem:golden", Sess("a"), None);
    scenario.step(Svc(SERVICE_RATE_LIMIT), Op(OP_ACQUIRE), "rate:golden", Sess("a"), None);
    let candidacy = g_record("candidate", vec![g_string("leader-a"), g_record("lease", vec![g_u64(50)])]);
    let leader =
        scenario.step(Svc(SERVICE_ELECTION), Op(OP_ELECT), "election:golden", Sess("operator"), Some(candidacy));
    let leader_token = leader.token.expect("leader token").token;
    scenario.step(Svc(SERVICE_BARRIER), Op(OP_ARRIVE), "barrier:golden", Sess("a"), None);
    scenario.step(Svc(SERVICE_BARRIER), Op(OP_ARRIVE), "barrier:golden", Sess("b"), Some(g_string("participant-b")));
    scenario.step(
        Svc(SERVICE_QUEUE),
        Op(OP_ENQUEUE),
        "queue:golden",
        Sess("a"),
        Some(g_record("item", vec![g_string("job-1")])),
    );
    scenario.step(Svc(SERVICE_QUEUE), Op(OP_DEQUEUE), "queue:golden", Sess("b"), None);
    scenario.step(Svc(SERVICE_QUEUE), Op(OP_DEQUEUE), "queue:golden", Sess("b"), None);
    let endpoint = g_record("endpoint", vec![
        g_string(fixture_ref("golden-endpoint")),
        g_string(fixture_ref("golden-evidence")),
    ]);
    scenario.step(Svc(SERVICE_REGISTRY), Op(OP_REGISTER), "svc:golden", Sess("a"), Some(endpoint));
    for read_mode in [
        READ_CONSISTENCY_LOCAL_COMMITTED,
        READ_CONSISTENCY_LOCAL_STALE,
        READ_CONSISTENCY_LINEARIZABLE,
    ] {
        let request = scenario.request(Svc(SERVICE_REGISTRY), Op(OP_READ), "svc:golden", Sess("reader"), None);
        let mut parsed = parse_coordination_request(&request).expect("read request");
        parsed.read_consistency_mode = read_mode.to_string();
        let request = coordination_request_value(&ControlRequestInput {
            service: parsed.service,
            operation: parsed.operation,
            key: parsed.key,
            client_session: parsed.client_session,
            operation_id_ref: parsed.operation_id_ref,
            read_consistency_mode: parsed.read_consistency_mode,
            payload: parsed.payload,
            authority_refs: parsed.authority_refs,
            resource_refs: parsed.resource_refs,
            policy_refs: parsed.policy_refs,
        })
        .expect("read request value");
        scenario.apply(&request);
    }
    scenario.step(Svc(SERVICE_REGISTRY), Op(OP_UNREGISTER), "svc:golden", Sess("a"), None);
    let leader_payload = Some(g_record("token", vec![g_u64(leader_token)]));
    scenario.step(Svc(SERVICE_ELECTION), Op(OP_RESIGN), "election:golden", Sess("leader-a"), leader_payload);
    scenario.runtime.install_clock_for_test(CoordinationClock::fixture(105));
    scenario.step(Svc(SERVICE_LOCK), Op(OP_EXPIRE), "resource:golden", Sess("contender"), None);
    let token_payload = Some(g_record("token", vec![g_u64(token)]));
    scenario.step(Svc(SERVICE_LOCK), Op(OP_RELEASE), "resource:golden", Sess("holder"), token_payload);
    debug_assert!(token > 0);
    debug_assert!(leader_token > 0);
}

fn batch_steps(scenario: &mut Scenario) {
    let first = scenario.request(
        Svc(SERVICE_QUEUE),
        Op(OP_ENQUEUE),
        "queue:batch",
        Sess("a"),
        Some(g_record("item", vec![g_string("job-2")])),
    );
    let second = scenario.request(Svc(SERVICE_LOCK), Op(OP_ACQUIRE), "resource:batch", Sess("a"), None);
    let state_ref = snapshot_from_state(&scenario.runtime.state).expect("snapshot").state_ref;
    debug_assert!(!state_ref.is_empty());
    let refs_before = scenario.refs.len();
    for compare_state_ref in [Some(state_ref), Some(fixture_ref("stale-golden-state")), None] {
        let envelope = coordination_batch_envelope_value(&ControlBatchEnvelopeInput {
            batch_id_ref: fixture_ref("golden-batch"),
            compare_state_ref,
            requests: vec![first.clone(), second.clone()],
            policy_refs: vec![fixture_ref("golden-policy")],
        })
        .expect("batch envelope");
        let batch = apply_coordination_batch(&mut scenario.runtime, &envelope).expect("batch");
        scenario.refs.push(batch.batch_ref);
        scenario.refs.push(batch.report.report_ref);
        for value in &batch.evidence_values {
            scenario.refs.push(canonical_hash(value).expect("batch evidence ref"));
        }
    }
    debug_assert!(scenario.refs.len() > refs_before);
}

fn clock_transition_steps(scenario: &mut Scenario) {
    let auth = vec![fixture_ref("golden-clock-authority")];
    let next = CoordinationClock::fixture_on_basis(fixture_ref("golden-next-basis"), 7).expect("next clock");
    let reading = molten_coordination_core::chronology::SharedClockReading {
        retiring_ticks: 110,
        next_ticks: 7,
    };
    let transition =
        super::rebasing::commit_clock_transition(&mut scenario.runtime, next, &auth, |_, _, _| Ok(reading))
            .expect("transition");
    scenario.refs.push(transition.transition_ref);
    scenario.refs.push(transition.raft_commit_ref);
    for value in &transition.evidence_values {
        scenario.refs.push(canonical_hash(value).expect("transition evidence ref"));
    }
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn coordination_fixture_refs_match_the_pre_extraction_encoding() {
    let run = run_coordination_fixture().expect("fixture run");
    let mut refs = vec![
        run.manifest_ref.clone(),
        run.final_state_ref.clone(),
        canonical_hash(&run.report_value).expect("report"),
    ];
    refs.extend(run.receipt_refs.iter().cloned());
    refs.extend(run.assertion_refs.iter().cloned());
    refs.extend(run.evidence_values.iter().map(|value| canonical_hash(value).expect("evidence")));
    let fixture_digest = digest(&refs);
    println!("golden coordination fixture: {} {fixture_digest}", run.final_state_ref);
    assert_eq!(run.final_state_ref, GOLDEN_FIXTURE_STATE_REF);
    assert_eq!(fixture_digest, GOLDEN_FIXTURE_DIGEST);
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn coordination_primitive_scenario_refs_match_the_pre_extraction_encoding() {
    let mut scenario = Scenario::new();
    primitive_steps(&mut scenario);
    batch_steps(&mut scenario);
    clock_transition_steps(&mut scenario);
    let final_state = snapshot_from_state(&scenario.runtime.state).expect("final state");
    scenario.refs.push(final_state.state_ref.clone());
    let scenario_digest = digest(&scenario.refs);
    println!("golden coordination scenario: {} {scenario_digest} {}", final_state.state_ref, scenario.refs.len());
    assert_eq!(final_state.state_ref, GOLDEN_SCENARIO_STATE_REF);
    assert_eq!(scenario_digest, GOLDEN_SCENARIO_DIGEST);
}

// Captured from the pre-extraction `IOValue` implementation (commit 524d3e08a).
const GOLDEN_FIXTURE_STATE_REF: &str = "blake3:77202d6c00d13500d1a296d6181b070fc93b3638de17ded3b71f2e92661588e9";
const GOLDEN_FIXTURE_DIGEST: &str = "blake3:f4c3f445a796c658e62f903533c0418991fb4742506a45b28732b37d67f5c89f";
const GOLDEN_SCENARIO_STATE_REF: &str = "blake3:f8cb6d5058c6fbc57de328844152b6f6a9e16dd290e8142512aff264d65e7263";
const GOLDEN_SCENARIO_DIGEST: &str = "blake3:16b7044afedc0d1b53d1cc7908c944564c37622f93b49b7a6d0f5bdcb6d41f31";
