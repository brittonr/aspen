//! World branch authority, preview-first operator workflow, and semantic-state oracle shells.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

pub mod world_branch_authority;
pub mod world_operator;
pub mod world_state_oracle;
