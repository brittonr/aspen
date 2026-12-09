//! Resource kinds metered inside a node: turns, fuel, memory, mailboxes, assertions, and slots.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub const KIND_TURNS: &str = "turns";
pub const KIND_CPU_FUEL: &str = "cpu-fuel";
pub const KIND_MEMORY_BYTES: &str = "memory-bytes";
pub const KIND_MAILBOX_SLOTS: &str = "mailbox-slots";
pub const KIND_ASSERTIONS: &str = "assertions";
pub const KIND_SUBSCRIPTIONS: &str = "subscriptions";
pub const KIND_EFFECT_CALLS: &str = "effect-calls";
pub const KIND_JOB_SLOTS: &str = "job-slots";
