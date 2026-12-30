// r[impl molten.testing.receipt_first_cluster_harness.cli_receipt_surface]
#[path = "remote.rs"]
mod peer;
mod remotefixture;
#[path = "harness.rs"]
mod rig;
#[path = "lifecycle.rs"]
mod stages;
mod vmshard;
#[path = "transport.rs"]
mod wire;
