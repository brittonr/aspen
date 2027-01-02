//! Lowering a protocol onto the choreography, projecting it through the port, and lowering each
//! projection to an endpoint-local state.

use super::support::*;
use crate::choreography::endpoint::*;
use crate::choreography::projection::*;
use crate::choreography::*;
use crate::manifest::*;
use crate::rules::*;

fn request_response() -> GlobalScript {
    GlobalScript::Script(vec![
        comm(CommSpec {
            from_role: "client",
            to_role: "server",
            label: "request",
            payload_tag: "request",
        }),
        comm(CommSpec {
            from_role: "server",
            to_role: "client",
            label: "response",
            payload_tag: "response",
        }),
    ])
}

struct ActionSpec<'a> {
    direction: &'a str,
    peer: &'a str,
    label: &'a str,
    payload_tag: &'a str,
}

fn action(spec: ActionSpec<'_>) -> LocalAction {
    LocalAction {
        direction: spec.direction.to_string(),
        peer: spec.peer.to_string(),
        label: spec.label.to_string(),
        payload_tag: spec.payload_tag.to_string(),
    }
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn scripts_compile_to_registry_numbered_comm_chains() {
    let compiled = compile_global(&request_response(), &registries()).expect("compiled script");
    let expected = Global::Comm {
        from: 0,
        to: 1,
        label: 0,
        payload_tag: 0,
        next: Box::new(Global::Comm {
            from: 1,
            to: 0,
            label: 1,
            payload_tag: 1,
            next: Box::new(Global::End),
        }),
    };
    assert_eq!(compiled, expected);
}

#[test]
fn compiling_an_unregistered_name_is_refused() {
    let global = GlobalScript::Script(vec![comm(CommSpec {
        from_role: "client",
        to_role: "auditor",
        label: "request",
        payload_tag: "request",
    })]);
    let error = compile_global(&global, &registries()).expect_err("unknown role");
    assert_eq!(error.to_string(), "missing comm to role registry entry auditor");
    let choice = GlobalScript::Choice(ChoiceInput {
        decider: "client".to_string(),
        branches: vec![BranchInput {
            label: "abort".to_string(),
            steps: Vec::new(),
        }],
    });
    let error = compile_global(&choice, &registries()).expect_err("unknown branch label");
    assert_eq!(error.to_string(), "missing branch label registry entry abort");
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn projected_scripts_lower_to_one_local_state_per_role() {
    let projection = project_roles(&request_response(), &registries(), &ScriptProjector).expect("projection");
    let Outcome::Endpoints(states) = projection else {
        panic!("expected endpoints, got {projection:?}");
    };
    assert_eq!(states.len(), 2);
    assert_eq!(states[0].actions, vec![
        action(ActionSpec {
            direction: "send",
            peer: "server",
            label: "request",
            payload_tag: "request"
        }),
        action(ActionSpec {
            direction: "recv",
            peer: "server",
            label: "response",
            payload_tag: "response"
        }),
    ]);
    assert_eq!(states[1].actions, vec![
        action(ActionSpec {
            direction: "recv",
            peer: "client",
            label: "request",
            payload_tag: "request"
        }),
        action(ActionSpec {
            direction: "send",
            peer: "client",
            label: "response",
            payload_tag: "response"
        }),
    ]);
    assert!(states.iter().all(|state| state.terminal == LocalTerminal::End));
}

#[test]
fn rejected_and_misshapen_projections_are_reported_not_lowered() {
    let rejected = project_roles(&request_response(), &registries(), &TableProjector(None)).expect("rejection");
    assert_eq!(rejected, Outcome::NotProjectable);
    let nested = Local::InternalChoice {
        branches: vec![LocalBranch {
            label: 2,
            body: Local::Offer {
                from: 1,
                branches: Vec::new(),
            },
        }],
    };
    let projector = TableProjector(Some(vec![Local::End, nested]));
    let shaped = project_roles(&request_response(), &registries(), &projector).expect("shape report");
    let Outcome::UnsupportedShape(error) = shaped else {
        panic!("expected an unsupported shape, got {shaped:?}");
    };
    assert_eq!(error.to_string(), "nested offer projection is unsupported");
    assert_eq!(error.rendered(), "invalid harness artifact: nested offer projection is unsupported");
    let short = TableProjector(Some(vec![Local::End]));
    let error = project_roles(&request_response(), &registries(), &short).expect_err("endpoint count");
    assert_eq!(error.to_string(), "choreography projection returned 1 endpoints for 2 roles");
}

#[test]
fn offers_and_internal_choices_keep_their_linear_branches() {
    let offer = recv(
        StepTags {
            peer: 0,
            label: 0,
            payload_tag: 0,
        },
        Local::Offer {
            from: 0,
            branches: vec![
                LocalBranch {
                    label: 2,
                    body: send(
                        StepTags {
                            peer: 0,
                            label: 1,
                            payload_tag: 1,
                        },
                        Local::End,
                    ),
                },
                LocalBranch {
                    label: 3,
                    body: Local::End,
                },
            ],
        },
    );
    let state = local_state(&offer, &registries()).expect("offer state");
    assert_eq!(state.actions, vec![action(ActionSpec {
        direction: "recv",
        peer: "client",
        label: "request",
        payload_tag: "request"
    })]);
    let LocalTerminal::Offer { from_role, branches } = state.terminal else {
        panic!("expected an offer terminal");
    };
    assert_eq!(from_role, "client");
    assert_eq!(branches.len(), 2);
    assert_eq!(branches[0].label, "ok");
    assert_eq!(branches[0].actions, vec![action(ActionSpec {
        direction: "send",
        peer: "client",
        label: "response",
        payload_tag: "response"
    })]);
    assert!(branches[1].actions.is_empty());
    let unknown_peer = send(
        StepTags {
            peer: 7,
            label: 0,
            payload_tag: 0,
        },
        Local::End,
    );
    let error = local_state(&unknown_peer, &registries()).expect_err("unregistered peer id");
    assert_eq!(error.to_string(), "missing local action peer registry id 7");
}

#[test]
fn local_states_admit_exactly_the_step_bound() {
    let chain = |count: usize| {
        (0..count).fold(Local::End, |next, _| {
            send(
                StepTags {
                    peer: 1,
                    label: 0,
                    payload_tag: 0,
                },
                next,
            )
        })
    };
    let bounded = local_state(&chain(MAX_PROTOCOL_STEPS), &registries()).expect("bounded state");
    assert_eq!(bounded.actions.len(), MAX_PROTOCOL_STEPS);
    let error = local_state(&chain(MAX_PROTOCOL_STEPS + 1), &registries()).expect_err("overlong state");
    assert_eq!(error.to_string(), "projected local state exceeds protocol step bound");
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[hegel::test(test_cases = 32)]
fn generated_scripts_project_each_role_onto_its_own_steps(tc: hegel::TestCase) {
    let step_count = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(12));
    let roles = ["client", "server"];
    let labels = ["request", "response"];
    let steps = (0..step_count)
        .map(|_| {
            let sender = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(1));
            let label = labels[tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(1))];
            comm(CommSpec {
                from_role: roles[sender],
                to_role: roles[1 - sender],
                label,
                payload_tag: label,
            })
        })
        .collect::<Vec<_>>();
    let projection = project_roles(&GlobalScript::Script(steps.clone()), &registries(), &ScriptProjector)
        .expect("generated projection");
    let Outcome::Endpoints(states) = projection else {
        panic!("generated scripts are linear");
    };
    for (role, state) in roles.iter().zip(&states) {
        let expected = steps
            .iter()
            .map(|step| {
                if step.from_role == *role {
                    action(ActionSpec {
                        direction: "send",
                        peer: &step.to_role,
                        label: &step.label,
                        payload_tag: &step.payload_tag,
                    })
                } else {
                    action(ActionSpec {
                        direction: "recv",
                        peer: &step.from_role,
                        label: &step.label,
                        payload_tag: &step.payload_tag,
                    })
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(state.actions, expected);
        assert_eq!(state.terminal, LocalTerminal::End);
    }
}
