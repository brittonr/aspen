#[path = "build.rs"]
pub(crate) mod craft;
#[path = "parse.rs"]
pub(super) mod decode;
#[path = "introduced.rs"]
pub(super) mod known;
#[path = "pattern.rs"]
pub(super) mod matcher;
