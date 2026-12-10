#[path = "parts/support/p001/body.rs"]
mod bridge;
#[cfg(test)]
#[path = "parts/support/p002/body.rs"]
mod tests;
#[path = "parts/support/p000/body.rs"]
mod workspace;

#[allow(unused_imports)]
pub(crate) use self::bridge::*;
#[allow(unused_imports)]
pub(crate) use self::workspace::*;
