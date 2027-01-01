//! Resource governance shell facade, production soak verification, and ast-grep runtime-authority
//! audit core.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

pub mod ast_grep_runtime_authority_core;
pub mod burnin;
pub mod supplies;
