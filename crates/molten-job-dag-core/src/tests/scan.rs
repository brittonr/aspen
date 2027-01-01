//! The ambient-token refusal names the token the value-order port names, and the kernel asks the
//! port only when its own walk finds a token.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::*;
use crate::denial::*;
use crate::graph::*;

/// A port that names a fixed token, or refuses if the kernel asks it at all.
struct Named(Option<&'static str>);

impl AmbientTokenOrder for Named {
    fn first_ambient_token(&self, _: &PackedValue) -> crate::denial::Result<Option<String>> {
        match self.0 {
            Some(token) => Ok(Some(token.to_string())),
            None => Err(WorkflowError::rejected("value-order port consulted")),
        }
    }
}

fn node_with(config: PackedValue, order: &impl AmbientTokenOrder) -> crate::denial::Result<PackedValue> {
    stage_node_value(
        NodeValueInput {
            id: "a",
            kind: "map",
            stage_artifact_ref: None,
            input_ports: &[],
            output_ports: &[],
            config,
            effect_manifest_refs: &[],
            policy_refs: &[],
            evidence_refs: &[],
        },
        order,
    )
}

fn closure_env() -> PackedValue {
    PackedValue::Set([symbol("closure"), symbol("env")].into_iter().collect::<collections::PackedSet>())
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
fn refusal_names_the_value_order_token() {
    let refused = node_with(closure_env(), &Named(Some("closure"))).expect_err("ambient set");
    assert_eq!(refused.to_string(), "job stage config contains mobile/ambient token closure");
    // Canonical byte order puts the shorter symbol first; the port, not the kernel walk, decides.
    let canonical = node_with(closure_env(), &CanonicalOrder).expect_err("ambient set");
    assert_eq!(canonical.to_string(), "job stage config contains mobile/ambient token env");
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
fn clean_config_never_consults_the_port() {
    let config = record("op", vec![PackedValue::Set(
        [symbol("identity"), string("closure")].into_iter().collect(),
    )]);
    assert!(node_with(config, &Named(None)).is_ok());
    let refused = node_with(record("closure", Vec::new()), &Named(None)).expect_err("port refuses");
    assert_eq!(refused.to_string(), "value-order port consulted");
}
