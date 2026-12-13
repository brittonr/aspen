//! Resource governance shell facade, production soak verification, and ast-grep runtime-authority
//! audit core.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

pub mod ast_grep_runtime_authority_core;
pub mod burnin;
pub mod supplies;
