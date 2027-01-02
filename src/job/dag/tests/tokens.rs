//! A refused stage config or worker request names its first ambient token in Preserves value
//! order, as the shell did before the kernel existed: `#{closure env}` names `closure`, although
//! canonical packed bytes put the shorter `env` first.

use super::*;

const CONFIG_REFUSAL: &str = "job stage config contains mobile/ambient token closure";

fn closure_env_set() -> IoValue {
    IoValue::new(
        [IoValue::symbol("closure"), IoValue::symbol("env")]
            .into_iter()
            .collect::<preserves::Set<IoValue>>(),
    )
}

fn closure_env_dictionary() -> IoValue {
    let entries = [
        (IoValue::symbol("env"), IoValue::new("second")),
        (IoValue::symbol("closure"), IoValue::new("first")),
    ];
    IoValue::new(entries.into_iter().collect::<preserves::Map<IoValue, IoValue>>())
}

/// The message of an invalid-harness refusal, the class the shell refused ambient tokens with.
fn harness_message(error: Failure) -> String {
    match error {
        Failure::InvalidHarness(message) => message,
        other => panic!("expected an invalid-harness refusal, got {other:?}"),
    }
}

fn built_refusal(config: IoValue) -> String {
    let built =
        test_node_value(TestNodeHeader { id: "bad", kind: "map" }, &["in".to_string()], &["out".to_string()], config);
    harness_message(built.expect_err("ambient config"))
}

/// A built node with its config field replaced by `config`, so only the parser sees the tokens.
fn parsed_refusal(config: IoValue) -> String {
    let clean = crate::codec::record("op", vec![IoValue::symbol("identity")]);
    let clean =
        test_node_value(TestNodeHeader { id: "bad", kind: "map" }, &["in".to_string()], &["out".to_string()], clean)
            .expect("clean");
    let mut fields = clean.iter().map(IoValue::from).collect::<Vec<_>>();
    fields[6] = crate::codec::record("config", vec![config]);
    let tampered = crate::codec::record("job-node-v1", fields);
    harness_message(parse_job_node_value(&tampered).expect_err("ambient config"))
}

#[test]
fn ambient_stage_config_names_its_value_order_token() {
    // r[verify molten.preserves_value_inspection.ambient_token_denial]
    // r[verify molten.job_dag.no_std_job_dag_kernel]
    assert_eq!(built_refusal(closure_env_set()), CONFIG_REFUSAL);
    assert_eq!(built_refusal(closure_env_dictionary()), CONFIG_REFUSAL);
    assert_eq!(parsed_refusal(closure_env_set()), CONFIG_REFUSAL);
    let single = built_refusal(crate::codec::record("op", vec![IoValue::symbol("env")]));
    assert_eq!(single, "job stage config contains mobile/ambient token env");
}

#[test]
fn ambient_worker_request_names_its_value_order_token() {
    // r[verify molten.preserves_value_inspection.ambient_token_denial]
    let request = crate::codec::record("job-worker-request-v1", vec![closure_env_set()]);
    let refused = harness_message(parse_job_worker_request_value(&request).expect_err("ambient request"));
    assert_eq!(refused, "job worker request contains mobile/ambient token closure");
    let clean = crate::codec::record("job-worker-request-v1", vec![IoValue::symbol("envelope")]);
    let refused = parse_job_worker_request_value(&clean).expect_err("short request").to_string();
    assert!(!refused.contains("mobile/ambient"), "{refused}");
}
