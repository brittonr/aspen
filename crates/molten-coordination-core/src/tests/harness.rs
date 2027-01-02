//! An in-memory coordination runtime for kernel tests: a settable deterministic clock, a failing
//! clock, a command screen, and fixture requests.

use crate::chronology::CoordinationClockPort;
use crate::roster::CommandScreen;

/// A deterministic clock whose reading the test sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TestClock {
    pub(super) time_basis_ref: String,
    pub(super) ticks: u64,
    pub(super) fails: bool,
}

impl TestClock {
    pub(super) fn at(ticks: u64) -> Self {
        Self {
            time_basis_ref: crate::scripted::control_fixture_time_basis_ref(),
            ticks,
            fails: false,
        }
    }
}

impl CoordinationClockPort for TestClock {
    type Admission = ();
    type Error = &'static str;

    fn time_basis_ref(&self) -> &str {
        &self.time_basis_ref
    }

    fn sample(&mut self) -> Result<crate::chronology::ControlTimeSample, Self::Error> {
        if self.fails {
            return Err("test clock unavailable");
        }
        Ok(crate::chronology::ControlTimeSample {
            time_basis_ref: self.time_basis_ref.clone(),
            ticks: self.ticks,
        })
    }
}

/// Classifies every unparseable command as ordinary control-plane noise.
pub(super) struct NoPayloadScreen;

impl CommandScreen for NoPayloadScreen {
    fn carries_non_control_plane_payload(&self, _command: &molten_preserves_core::model::PackedValue) -> bool {
        false
    }
}

pub(super) type TestRuntime = crate::machine::ControlRuntime<TestClock>;

pub(super) fn runtime_at(ticks: u64) -> TestRuntime {
    let manifest = crate::scripted::control_fixture_manifest_value().expect("manifest");
    let group = crate::roster::control_registry_fixture_manifest_value().expect("group");
    crate::machine::ControlRuntime::build(&manifest, &group, TestClock::at(ticks), ()).expect("runtime")
}

pub(super) struct RequestSpec<'a> {
    pub(super) service: &'a str,
    pub(super) operation: &'a str,
    pub(super) key: &'a str,
    pub(super) session: &'a str,
    pub(super) sequence: u64,
    pub(super) payload: Option<molten_preserves_core::model::PackedValue>,
}

pub(super) fn request(spec: RequestSpec<'_>) -> molten_preserves_core::model::PackedValue {
    let auth = vec![crate::scripted::fixture_ref("kernel-authority")];
    let resources = vec![crate::scripted::fixture_ref("kernel-resource")];
    let policies = vec![crate::scripted::fixture_ref("kernel-policy")];
    let refs = crate::scripted::ControlRefSlices {
        authority_refs: &auth,
        resource_refs: &resources,
        policy_refs: &policies,
    };
    debug_assert!(!spec.service.is_empty());
    debug_assert!(!spec.operation.is_empty());
    crate::scripted::fixture_request(crate::scripted::FixtureRequestInput {
        service: spec.service,
        operation: spec.operation,
        key: spec.key,
        client_session: spec.session,
        sequence: spec.sequence,
        payload: spec.payload,
        refs: &refs,
    })
    .expect("request")
}

pub(super) fn token_payload(token: u64) -> Option<molten_preserves_core::model::PackedValue> {
    Some(molten_preserves_core::build::record("token", vec![molten_preserves_core::build::u64_value(token)]))
}

pub(super) fn lease_payload(ttl: u64) -> Option<molten_preserves_core::model::PackedValue> {
    Some(molten_preserves_core::build::record("lease", vec![molten_preserves_core::build::u64_value(ttl)]))
}

pub(super) fn apply(
    runtime: &mut TestRuntime,
    request: &molten_preserves_core::model::PackedValue,
) -> Result<crate::machine::ControlApplyResult, crate::machine::RuntimeError<&'static str>> {
    crate::pipeline::apply_control_request(runtime, request, &NoPayloadScreen)
}

pub(super) fn applied(
    runtime: &mut TestRuntime,
    request: &molten_preserves_core::model::PackedValue,
) -> crate::machine::ControlApplyResult {
    apply(runtime, request).expect("applied")
}
