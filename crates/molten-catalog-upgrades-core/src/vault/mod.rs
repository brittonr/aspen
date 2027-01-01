//! Secret policy kernel: confidential labels, secret and encrypted references, redaction markers
//! and transforms, reveal/decrypt/replay/cleanup receipts, private bundle profiles, the decision
//! cores that bind them, redaction, and artifact summaries.
//!
//! Every builder validates its input and returns the canonical `PackedValue`; every parser returns
//! the parsed record with its `blake3:` identity. Denials render the messages the `molten` shell
//! rendered before the extraction. The shell (`src/secrets/`) keeps the `IOValue` facade, text
//! syntax, the ledger artifact-kind lookup, and the confidentiality fixture's retention store.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod forms;
mod grammar;
mod lexicon;
mod lines;
mod rules;
mod sample;
mod upkeep;
mod veil;
mod warrant;

#[cfg(test)]
mod tests;

pub use forms::*;
pub use lexicon::*;
pub use lines::*;
pub use rules::*;
pub use sample::*;
pub use upkeep::*;
pub use veil::*;
pub use warrant::*;
