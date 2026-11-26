//! Signed evidence receipts, verification keys, key revocations and keyring policy.
//!
//! A signed receipt wraps a canonical receipt with its subject ref, signer, purpose and trust root.
//! The signature is the local fixture algorithm [`SIGNATURE_ALGORITHM`]: BLAKE3 over the receipt's
//! canonical packed bytes followed by the NUL-separated signer, purpose, trust root and key. A
//! signed receipt is evidence only; it grants no authority.

mod model;

pub use model::SignedReceipt;
pub use model::SignedReceiptKey;
pub use model::SignedReceiptKeyInput;
pub use model::SignedReceiptKeyRevocation;
pub use model::SignedReceiptKeyRevocationInput;
pub use model::SignedReceiptWithKey;
pub use model::VerifySignedReceiptKeyringPolicy;
pub use model::VerifySignedReceiptPolicy;

pub const SIGNATURE_ALGORITHM: &str = "blake3-local-fixture-v1";
pub const PASS_EVIDENCE_PURPOSE: &str = "pass-evidence";
pub const SIGNED_RECEIPT_KEY_STATUS_CURRENT: &str = "current";
