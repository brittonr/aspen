//! Positive and planted negative tests for `FederatedDataspaceShell` over Aspen-scoped
//! `/iroh-gossip/1` (`iroh_gossip::proto::topic::State`) and C1 `EncryptedSignedHintLookup`.

#[path = "live_receipts.rs"]
mod onlineproof;
#[path = "harness.rs"]
mod rig;
#[path = "anti_entropy_and_confidentiality.rs"]
mod syncsec;
#[path = "sync_and_cleanup.rs"]
mod tidy;
