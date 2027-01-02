use std::fmt::Write;

use super::*;

struct MemoryLayout {
    memory_pages: u32,
    memory_count: u32,
}

fn memory_fixture(consumer: Consumer, layout: MemoryLayout) -> super::super::support::Fixture {
    let mut fixture = super::super::support::Fixture::new(consumer);
    let mut other_components = String::new();
    for index in 1..layout.memory_count {
        write!(
            other_components,
            "(core module $memory-{index} (memory {} {}))\n\
             (core instance $instance-{index} (instantiate $memory-{index}))\n",
            layout.memory_pages, layout.memory_pages
        )
        .expect("memory fixture component text");
    }
    fixture.replace_component_bytes(fixtures::encode(fixtures::ModuleTemplate {
        memory_pages: layout.memory_pages,
        core_items: "",
        invoke_body: fixtures::ECHO,
        other_components: &other_components,
        lift_options: "",
    }));
    fixture.facts.memory.initial = u64::from(layout.memory_pages).saturating_mul(65_536);
    fixture.facts.memory.maximum = Some(fixture.facts.memory.initial);
    fixture.facts.memories = u64::from(layout.memory_count);
    fixture.facts.instances = u64::from(layout.memory_count);
    debug_assert!(layout.memory_count >= 1);
    debug_assert_eq!(fixture.facts.memory.maximum, Some(fixture.facts.memory.initial));
    fixture
}

fn assert_resource_admission(fixture: &super::super::support::Fixture, is_admitted: bool) {
    // Prove these are actual resource limits, not stale-facts denials.
    super::super::super::admission::inspection::verify_artifact_facts(&fixture.component_bytes, &fixture.facts)
        .expect("resource facts match actual component bytes");
    let outcome = run(fixture);
    assert_eq!(outcome.is_pass(), is_admitted, "{:?}", outcome.diagnostics);
    if is_admitted {
        assert_eq!(outcome.output, Some(super::super::support::input_value()));
    } else {
        assert_eq!(outcome.output, None);
        assert_eq!(stages(&outcome), vec![Stage::Denial]);
        assert_eq!(outcome.receipts[0].input.trap_class.as_deref(), Some("component-admission-denial"));
    }
}

#[test]
fn actual_per_memory_ceiling_preserves_admission() {
    // r[verify molten.wasm_component_adoption.parity]
    // r[verify molten.wasm_component.resources]
    for consumer in [Consumer::Actor, Consumer::SystemExtension] {
        for (memory_pages, is_admitted) in [(256, true), (257, false)] {
            assert_resource_admission(
                &memory_fixture(consumer, MemoryLayout {
                    memory_pages,
                    memory_count: 1,
                }),
                is_admitted,
            );
        }
    }
}

#[test]
fn actual_memory_count_ceiling_preserves_admission() {
    // r[verify molten.wasm_component_adoption.parity]
    // r[verify molten.wasm_component.resources]
    for consumer in [Consumer::Actor, Consumer::SystemExtension] {
        for (memory_count, is_admitted) in [(4, true), (5, false)] {
            assert_resource_admission(
                &memory_fixture(consumer, MemoryLayout {
                    memory_pages: 1,
                    memory_count,
                }),
                is_admitted,
            );
        }
    }
}
