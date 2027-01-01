#![feature(register_tool)]
#![register_tool(octet)]
#[path = "src/test/support.rs"]
mod test_support;

type FixtureResult<T> = Result<T, Box<dyn std::error::Error>>;

include!("worldsnapshot/fixture.rs");
include!("worldsnapshot/cases.rs");
