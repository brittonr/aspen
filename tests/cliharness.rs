#![feature(register_tool)]
#![register_tool(octet)]
#[path = "src/test/support.rs"]
mod test_support;

#[path = "cliharness/mod.rs"]
mod suite;
