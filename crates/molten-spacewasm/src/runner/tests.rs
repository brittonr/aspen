use super::super::continuation::CurrentAdmission;

const CREATED_TURN: u64 = 10;
const RETENTION_TURNS: u64 = 2;
const LAST_RETAINED_TURN: u64 = CREATED_TURN + RETENTION_TURNS;

fn at_retention_limit() -> (super::Engine, super::super::continuation::ResumeContext) {
    let wasm = wat::parse_str(
        r#"(module
        (memory (export "memory") 1 1)
        (func (export "molten_alloc") (param i32) (result i32) i32.const 0)
        (func (export "molten_run") (param i32 i32) (result i64) local.get 1 i64.extend_i32_u)
        (func (export "molten_dealloc") (param i32 i32)))"#,
    )
    .unwrap();
    let mut profile = super::super::profile::Profile::default();
    profile.limits.retention_turns = RETENTION_TURNS;
    let (mut engine, context) = start_local(&wasm, profile);
    assert!(
        matches!(engine.resume(&context), super::super::continuation::Progress::Yield { .. }),
        "allocator phase"
    );
    assert!(
        matches!(engine.resume(&context), super::super::continuation::Progress::Yield { .. }),
        "run phase at the same turn"
    );
    (engine, context)
}

fn start_local(
    wasm: &[u8],
    profile: super::super::profile::Profile,
) -> (super::Engine, super::super::continuation::ResumeContext) {
    // Run the actual engine under explicitly local admission; no provider evidence or live effects.
    let value = molten_preserves_shell::record("retention-probe", Vec::new());
    let input = molten_preserves_shell::canonical_bytes(&value).unwrap();
    let binding = super::super::continuation::Binding {
        actor: "fixture".into(),
        generation: 1,
        artifact: molten_preserves_shell::content_ref_from_bytes(wasm),
        profile: profile.content_ref().unwrap(),
        input: molten_preserves_shell::canonical_hash(&value).unwrap(),
        authority: String::new(),
        resource: molten_preserves_shell::content_ref_from_bytes(b"local retention resources"),
        effects: molten_preserves_shell::content_ref_from_bytes(b"no fixture effects"),
    };
    let current = std::rc::Rc::new(super::super::fixtureauthority::Authority::new(binding).unwrap());
    let binding = current.current().unwrap();
    let plan = super::super::admission::Plan {
        profile,
        profile_ref: binding.profile.clone(),
        artifact_ref: binding.artifact.clone(),
        actor: binding.actor.clone(),
        generation: binding.generation,
        authority_ref: binding.authority.clone(),
        resource_ref: binding.resource.clone(),
        evidence_ref: molten_preserves_shell::content_ref_from_bytes(b"local test only"),
        fixture_name: "local-retention-probe".into(),
        input_ref: binding.input.clone(),
        hostcalls: Vec::new(),
        memory_pages: 1,
        table_elements: 0,
    };
    let engine = super::Engine::start(wasm, super::Start {
        plan,
        binding,
        current: current.clone(),
        host: std::rc::Rc::new(super::super::replay::Replay::new(Vec::new())),
        input,
        logical_turn: CREATED_TURN,
    })
    .unwrap();
    let context = super::super::continuation::ResumeContext {
        current,
        logical_turn: LAST_RETAINED_TURN,
    };
    assert_eq!(engine.instructions(), 0);
    assert_eq!(context.logical_turn, LAST_RETAINED_TURN);
    (engine, context)
}

// r[verify molten.spacewasm_core.resume]
#[test]
fn retained_turn_rejects_clock_regression_and_expiry() {
    for turn in [LAST_RETAINED_TURN - 1, LAST_RETAINED_TURN + 1] {
        for cancel in [false, true] {
            let (mut engine, mut context) = at_retention_limit();
            let spent = engine.instructions();
            context.logical_turn = turn;
            let progress = if cancel {
                engine.cancel(&context, "operator-cancelled".into())
            } else {
                engine.resume(&context)
            };
            let super::super::continuation::Progress::Terminal(observation) = progress else {
                panic!("a stale continuation must terminate before executing");
            };
            assert_eq!(
                observation.terminal,
                super::super::receipt::Terminal::Failed(super::super::continuation::Failure::Denied(
                    "stale continuation".into()
                ))
            );
            assert_eq!(engine.instructions(), spent, "stale turn must not consume work");
            assert!(engine.cleanup().iter().any(|event| event.detail() == "guest-code-stack-memory-released"));
            assert!(super::super::allocation::Budget::enter(0).is_ok());
        }
    }
    let (mut engine, context) = at_retention_limit();
    let super::super::continuation::Progress::Terminal(observation) = engine.resume(&context) else {
        panic!("another segment at the retention limit must finish");
    };
    assert_eq!(observation.terminal, super::super::receipt::Terminal::Finished);
}

// r[verify molten.spacewasm_core.resources]
#[test]
fn exhausting_the_turn_budget_terminates_without_a_resumable_fuel_yield() {
    let wasm = wat::parse_str(
        r#"(module
        (memory (export "memory") 1 1)
        (func (export "molten_alloc") (param i32) (result i32) i32.const 0)
        (func (export "molten_run") (param i32 i32) (result i64) (loop $spin (br $spin)) i64.const 0)
        (func (export "molten_dealloc") (param i32 i32)))"#,
    )
    .unwrap();
    // One whole-turn grant must not yield; a segmented turn yields before the same terminal bound.
    for (segment_fuel, expect_fuel_yield) in [(100, false), (10, true)] {
        let mut profile = super::super::profile::Profile::default();
        profile.limits.total_fuel = 100;
        profile.limits.segment_fuel = segment_fuel;
        let (mut engine, context) = start_local(&wasm, profile);
        let terminal = loop {
            match engine.resume(&context) {
                super::super::continuation::Progress::Yield { .. } => {}
                super::super::continuation::Progress::Terminal(observation) => break observation.terminal,
                super::super::continuation::Progress::ProofFailed(error) => {
                    panic!("unexpected proof failure: {error:?}")
                }
            }
        };
        assert_eq!(terminal, super::super::receipt::Terminal::Failed(super::super::continuation::Failure::TotalFuel));
        assert_eq!(engine.instructions(), 100);
        let events = engine.cleanup();
        let has_fuel_yield = events.iter().any(|event| event.phase() == "yield" && event.detail() == "out-of-fuel");
        assert_eq!(has_fuel_yield, expect_fuel_yield, "segment fuel {segment_fuel}");
    }
}
