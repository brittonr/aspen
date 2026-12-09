//! The plaintext-free secret records: confidential labels, secret and encrypted references,
//! redaction markers, and redaction transform receipts.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod cipher;
mod classify;
mod handle;
mod rewrite;
mod stamp;

pub use cipher::EncryptedRef;
pub use cipher::EncryptedRefInput;
pub use cipher::encrypted_ref_value;
pub use cipher::parse_encrypted_ref;
pub use classify::ConfidentialLabel;
pub use classify::ConfidentialLabelInput;
pub use classify::confidential_label_value;
pub use classify::fixture_field_labels;
pub use classify::parse_confidential_label;
pub use handle::SecretRef;
pub use handle::SecretRefInput;
pub use handle::parse_secret_ref;
pub use handle::secret_ref_value;
pub use rewrite::RedactionTransformInput;
pub use rewrite::RedactionTransformReceipt;
pub use rewrite::parse_redaction_transform_receipt;
pub use rewrite::redaction_transform_receipt_value;
pub use stamp::RedactionMarker;
pub use stamp::RedactionMarkerInput;
pub use stamp::parse_redaction_marker;
pub use stamp::redaction_marker_value;
