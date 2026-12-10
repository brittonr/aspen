#[path = "nativesystemextension/admission.rs"]
mod admission;
#[path = "nativesystemextension/hosting/mod.rs"]
mod hosting;
#[path = "nativesystemextension/lifecycle.rs"]
mod lifecycle;
#[path = "nativesystemextension/outputgate.rs"]
mod outputgate;
#[cfg(target_os = "linux")]
#[path = "nativesystemextension/recovery.rs"]
mod recovery;
#[path = "nativesystemextension/support/mod.rs"]
mod support;
#[path = "src/test/support.rs"]
mod test_support;
