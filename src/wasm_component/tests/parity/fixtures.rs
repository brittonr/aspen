pub(super) const ECHO: &str = "i32.const 2048 i32.const 0 i32.store8
    i32.const 2052 local.get 0 i32.store
    i32.const 2056 local.get 1 i32.store i32.const 2048";

pub(super) struct ModuleTemplate<'a> {
    pub(super) memory_pages: u32,
    pub(super) core_items: &'a str,
    pub(super) invoke_body: &'a str,
    pub(super) other_components: &'a str,
    pub(super) lift_options: &'a str,
}

pub(super) fn encode(template: ModuleTemplate<'_>) -> Vec<u8> {
    let ModuleTemplate {
        memory_pages,
        core_items,
        invoke_body,
        other_components,
        lift_options,
    } = template;
    let bytes = wat::parse_str(format!(
        r#"(component
  (core module $guest
    (memory (export "memory") {memory_pages} {memory_pages})
    (func (export "realloc") (param i32 i32 i32 i32) (result i32) i32.const 4096)
    (func (export "invoke") (param i32 i32) (result i32) {invoke_body})
    {core_items})
  (core instance $i (instantiate $guest))
  {other_components}
  (func (export "invoke")
    (param "input" (list u8))
    (result (result (list u8) (error string)))
    (canon lift (core func $i "invoke")
      (memory (core memory $i "memory")) (realloc (core func $i "realloc")) {lift_options})))"#
    ))
    .expect("actual parity component");
    debug_assert!(bytes.starts_with(b"\0asm"));
    debug_assert!(bytes.len() > 8);
    bytes
}

pub(super) fn start_trap() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: "(func $start unreachable) (start $start)",
        invoke_body: ECHO,
        other_components: "",
        lift_options: "",
    })
}

pub(super) fn invoke_trap() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: "",
        invoke_body: "unreachable",
        other_components: "",
        lift_options: "",
    })
}

pub(super) fn guest_denial() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: "",
        invoke_body: "i32.const 2048 i32.const 1 i32.store8 i32.const 2048",
        other_components: "",
        lift_options: "",
    })
}

pub(super) fn failed_growth() -> Vec<u8> {
    let body = format!("i32.const 1 memory.grow drop {ECHO}");
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: "",
        invoke_body: &body,
        other_components: "",
        lift_options: "",
    })
}

pub(super) fn cleanup() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: "(func (export \"post\") (param i32) i32.const 0 i32.const 7 i32.store)",
        invoke_body: ECHO,
        other_components: "",
        lift_options: "(post-return (core func $i \"post\"))",
    })
}

pub(super) fn cleanup_trap() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: "(func (export \"post\") (param i32) unreachable)",
        invoke_body: ECHO,
        other_components: "",
        lift_options: "(post-return (core func $i \"post\"))",
    })
}

pub(super) fn cleanup_exhaustion() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: "(func (export \"post\") (param i32) (loop $forever (br $forever)))",
        invoke_body: ECHO,
        other_components: "",
        lift_options: "(post-return (core func $i \"post\"))",
    })
}

pub(super) fn undeclared_import() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: "",
        invoke_body: ECHO,
        other_components: "(type $ambient (instance (export \"read\" (func))))
         (import \"wasi:cli/environment@0.2.6\" (instance (type $ambient)))",
        lift_options: "",
    })
}

pub(super) fn expensive_start() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: r#"(func $start (local $remaining i32)
    i32.const 3000 local.set $remaining
    (loop $work
      local.get $remaining i32.const 1 i32.sub local.tee $remaining br_if $work))
    (start $start)"#,
        invoke_body: ECHO,
        other_components: "",
        lift_options: "",
    })
}

pub(super) fn aggregate_memory() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 129,
        core_items: "",
        invoke_body: ECHO,
        other_components: r#"
          (core module $other (memory 129 129))
          (core instance $other-instance (instantiate $other))"#,
        lift_options: "",
    })
}

pub(super) fn oversized_invalid_span() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 1,
        core_items: "",
        invoke_body: "i32.const 2048 i32.const 0 i32.store8
    i32.const 2052 i32.const 0 i32.store
    i32.const 2056 i32.const 65537 i32.store i32.const 2048",
        other_components: "",
        lift_options: "",
    })
}

pub(super) fn oversized_valid_span() -> Vec<u8> {
    encode(ModuleTemplate {
        memory_pages: 2,
        core_items: "",
        invoke_body: "i32.const 2048 i32.const 0 i32.store8
    i32.const 2052 i32.const 0 i32.store
    i32.const 2056 i32.const 65537 i32.store i32.const 2048",
        other_components: "",
        lift_options: "",
    })
}
