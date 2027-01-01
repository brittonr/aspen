#![feature(register_tool)]
#![register_tool(octet)]
#[path = "nativesystemextension/admission.rs"]
mod gating;
#[path = "nativesystemextension/hosting/mod.rs"]
mod hosting;
#[path = "nativesystemextension/outputgate.rs"]
mod outputgate;
#[cfg(target_os = "linux")]
#[path = "nativesystemextension/recovery.rs"]
mod recovery;
#[path = "nativesystemextension/lifecycle.rs"]
mod stages;
#[path = "nativesystemextension/support/mod.rs"]
mod support;
#[path = "src/test/support.rs"]
mod test_support;
