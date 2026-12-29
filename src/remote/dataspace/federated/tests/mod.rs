//! Positive and planted negative tests for `FederatedDataspaceShell` over Aspen-scoped
//! `/iroh-gossip/1` (`iroh_gossip::proto::topic::State`) and C1 `EncryptedSignedHintLookup`.

mod anti_entropy_and_confidentiality;
mod harness;
mod live_receipts;
mod sync_and_cleanup;
