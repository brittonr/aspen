//! Access to secret material: reveal and decrypt receipts and the decision cores that bind them.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod unlock;
mod unveil;
mod verdicts;

pub use unlock::DecryptReceipt;
pub use unlock::DecryptReceiptInput;
pub use unlock::decrypt_receipt_value;
pub use unlock::parse_decrypt_receipt;
pub use unveil::RevealReceipt;
pub use unveil::RevealReceiptInput;
pub use unveil::parse_reveal_receipt;
pub use unveil::reveal_receipt_value;
pub use verdicts::SecretAccessBindingInput;
pub use verdicts::SecretRedactionGateInput;
pub use verdicts::evaluate_secret_access_binding;
pub use verdicts::evaluate_secret_redaction_gate;
