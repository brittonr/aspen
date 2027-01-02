struct WatModuleSpec<'a> {
    memory: &'a str,
    extra: &'a str,
    body: &'a str,
}

fn module(spec: WatModuleSpec<'_>) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
        {}
        (memory (export "memory") {})
        (func (export "molten_alloc") (param i32) (result i32) i32.const 0)
        (func (export "molten_dealloc") (param i32 i32))
        (func (export "molten_run") (param i32 i32) (result i64) {})
    )"#,
        spec.extra, spec.memory, spec.body
    ))
    .expect("valid fixture WAT")
}

#[test]
fn rejects_unbounded_memory_growth_and_start_before_execution() {
    let profile = super::super::profile::Profile::default();
    let cases = [
        module(WatModuleSpec {
            memory: "1",
            extra: "",
            body: "i64.const 0",
        }),
        module(WatModuleSpec {
            memory: "1 257",
            extra: "",
            body: "i64.const 0",
        }),
        module(WatModuleSpec {
            memory: "1 1",
            extra: "",
            body: "i32.const 1 memory.grow drop i64.const 0",
        }),
        module(WatModuleSpec {
            memory: "1 1",
            extra: "(func $start) (start $start)",
            body: "i64.const 0",
        }),
        module(WatModuleSpec {
            memory: "1 1",
            extra: "(table 1 1 funcref)",
            body: "i64.const 0",
        }),
    ];
    for bytes in cases {
        assert!(super::inspect(&bytes, &profile).is_err());
    }
}

// r[verify molten.spacewasm_core.execution]
#[test]
fn resolves_signatures_and_denies_ambient_or_wrong_hostcalls() {
    let profile = super::super::profile::Profile::default();
    let admitted = module(WatModuleSpec {
        memory: "1 1",
        extra: r#"(import "molten:hostcall" "send" (func (param i32 i32) (result i64)))"#,
        body: "i64.const 0",
    });
    assert_eq!(super::inspect(&admitted, &profile).expect("admitted").hostcalls, vec!["send"]);
    for import in [
        r#"(import "wasi_snapshot_preview1" "random_get" (func (param i32 i32) (result i64)))"#,
        r#"(import "molten:hostcall" "send" (func (param i64) (result i64)))"#,
        r#"(import "molten:hostcall" "clock" (func (param i32 i32) (result i64)))"#,
    ] {
        assert!(
            super::inspect(
                &module(WatModuleSpec {
                    memory: "1 1",
                    extra: import,
                    body: "i64.const 0"
                }),
                &profile
            )
            .is_err()
        );
    }
}

// r[verify molten.spacewasm_core.abi]
#[test]
fn denies_wrong_run_abi_post_mvp_and_promotion() {
    let mut profile = super::super::profile::Profile::default();
    let wrong = wat::parse_str(
        r#"(module (memory (export "memory") 1 1)
        (func (export "molten_alloc") (param i32) (result i32) i32.const 0)
        (func (export "molten_dealloc") (param i32 i32))
        (func (export "molten_run") (param i32 i32) (result i32) i32.const 0))"#,
    )
    .expect("WAT");
    assert!(super::inspect(&wrong, &profile).is_err());
    let proposal = module(WatModuleSpec {
        memory: "1 1",
        extra: "",
        body: "i32.const 0 i32.extend8_s drop i64.const 0",
    });
    assert!(super::inspect(&proposal, &profile).is_err());
    profile.production = true;
    assert!(
        super::inspect(
            &module(WatModuleSpec {
                memory: "1 1",
                extra: "",
                body: "i64.const 0"
            }),
            &profile
        )
        .is_err()
    );
}
