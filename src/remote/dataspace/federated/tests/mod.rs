//! Positive and planted negative tests for `FederatedDataspaceShell` over Aspen-scoped
//! `/iroh-gossip/1` (`iroh_gossip::proto::topic::State`) and C1 `EncryptedSignedHintLookup`.

#[path = "live_receipts/mod.rs"]
mod onlineproof;
#[path = "harness.rs"]
mod rig;
mod stages;
#[path = "confidentiality.rs"]
mod syncsec;
#[path = "cleanup.rs"]
mod tidy;
