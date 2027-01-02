// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Receipt evidence that already names what it binds; `None` models a receipt the verifier rejects.
type FakeReceipt = Option<ReceiptBinding>;

struct FakeVerifier;

impl StepReceiptVerifier<FakeReceipt> for FakeVerifier {
    type Error = &'static str;

    fn verify(&self, receipt: &FakeReceipt, _receipt_ref: &str) -> Result<ReceiptBinding, Self::Error> {
        receipt.clone().ok_or("receipt signature mismatch")
    }
}

fn reference(name: &str) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(name.as_bytes()).into_string()
}

struct StepSpec<'a> {
    before: &'a str,
    after: &'a str,
    transition: &'a str,
}

struct TraceBounds<'a> {
    initial: &'a str,
    last: &'a str,
}

fn step(spec: StepSpec<'_>) -> Step<FakeReceipt> {
    let transition_ref = reference(spec.transition);
    Step {
        before_state_ref: reference(spec.before),
        transition_ref: transition_ref.clone(),
        after_state_ref: reference(spec.after),
        check_names: vec!["a-check".to_owned(), "b-check".to_owned()],
        decision: "pass".to_owned(),
        diagnostics: Vec::new(),
        receipt_ref: reference(&format!("receipt:{}", spec.transition)),
        receipt: Some(ReceiptBinding {
            transition_ref,
            decision: "pass".to_owned(),
            diagnostics: Vec::new(),
        }),
    }
}

fn steps() -> Vec<Step<FakeReceipt>> {
    vec![
        step(StepSpec {
            before: "declared",
            after: "spawning",
            transition: "spawn",
        }),
        step(StepSpec {
            before: "spawning",
            after: "ready",
            transition: "ready",
        }),
    ]
}

fn run(steps: &[Step<FakeReceipt>], bounds: TraceBounds<'_>) -> Validation {
    let initial = reference(bounds.initial);
    let last = reference(bounds.last);
    validate(
        &Run {
            initial_state_ref: &initial,
            final_state_ref: &last,
            steps,
        },
        &FakeVerifier,
    )
}

fn first_diagnostic(validation: &Validation) -> &str {
    assert_eq!(validation.decision, "deny");
    validation.diagnostics.first().map_or("", String::as_str)
}

const DECLARED_TO_READY: TraceBounds<'static> = TraceBounds {
    initial: "declared",
    last: "ready",
};

#[test]
fn valid_trace_passes_with_deterministic_summary() {
    let steps = steps();
    let first = run(&steps, DECLARED_TO_READY);
    let second = run(&steps, DECLARED_TO_READY);
    assert_eq!(first.decision, "pass");
    assert_eq!(first.accepted_steps, 2);
    assert!(first.diagnostics.is_empty());
    assert_eq!(first, second);
    assert!(first.summary.starts_with("state-machine-proof-trace decision=pass accepted_steps=2 "));
}

#[test]
fn empty_trace_is_denied() {
    let validation = run(&[], DECLARED_TO_READY);
    assert_eq!(first_diagnostic(&validation), "proof trace must contain at least one step");
    assert_eq!(validation.accepted_steps, 0);
}

#[test]
fn non_canonical_receipt_ref_is_denied() {
    let mut steps = steps();
    steps[0].receipt_ref.clear();
    let validation = run(&steps, DECLARED_TO_READY);
    assert!(first_diagnostic(&validation).starts_with(
        "proof trace receipt ref is not canonical: invalid harness artifact: content ref must start with blake3:"
    ));
}

#[test]
fn state_chain_breaks_are_denied() {
    let steps = steps();
    let wrong_final = run(&steps, TraceBounds {
        initial: "declared",
        last: "elsewhere",
    });
    assert!(first_diagnostic(&wrong_final).starts_with("proof trace final-state mismatch"));
    assert_eq!(wrong_final.accepted_steps, 2);

    let mut reversed = steps.clone();
    reversed.reverse();
    let out_of_order = run(&reversed, DECLARED_TO_READY);
    assert!(first_diagnostic(&out_of_order).starts_with("proof trace step 0 before-state mismatch"));
}

#[test]
fn receipt_binding_mismatches_are_denied() {
    let mut rejected = steps();
    rejected[1].receipt = None;
    let validation = run(&rejected, DECLARED_TO_READY);
    assert_eq!(first_diagnostic(&validation), "proof trace step 1 receipt invalid: receipt signature mismatch");
    assert_eq!(validation.accepted_steps, 1);

    let mut tampered = steps();
    tampered[0].diagnostics.push("forged".to_owned());
    assert_eq!(
        first_diagnostic(&run(&tampered, DECLARED_TO_READY)),
        "proof trace step 0 diagnostics do not match receipt"
    );

    let mut redirected = steps();
    redirected[0].transition_ref = reference("other");
    assert_eq!(
        first_diagnostic(&run(&redirected, DECLARED_TO_READY)),
        "proof trace step 0 transition ref does not match receipt"
    );
}

#[test]
fn check_names_must_be_sorted_unique_and_non_empty() {
    let mut unsorted = steps();
    unsorted[0].check_names = vec!["b-check".to_owned(), "a-check".to_owned(), " ".to_owned()];
    assert_eq!(
        first_diagnostic(&run(&unsorted, DECLARED_TO_READY)),
        "proof trace check names must be sorted and unique"
    );

    let mut blank = steps();
    blank[0].check_names = vec!["a-check".to_owned(), " ".to_owned()];
    assert_eq!(first_diagnostic(&run(&blank, DECLARED_TO_READY)), "proof trace check names must be non-empty");

    let mut bad_decision = steps();
    bad_decision[0].decision = "maybe".to_owned();
    assert_eq!(
        first_diagnostic(&run(&bad_decision, DECLARED_TO_READY)),
        "proof trace decision must be pass or deny, got maybe"
    );
}
