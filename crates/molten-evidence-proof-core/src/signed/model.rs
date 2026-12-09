//! Parsed signed receipts and keys, and the borrowed inputs and policies that produce or check
//! them.

/// The receipt to sign and the signer's identity. `V` is the receipt's value type: the kernel signs
/// packed values; the shell keeps its `IOValue` form of this input.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub struct SignReceiptInput<'a, V = molten_preserves_core::model::PackedValue> {
    pub receipt: &'a V,
    pub signer: &'a str,
    pub purpose: &'a str,
    pub trust_root: &'a str,
    pub key: &'a str,
    pub parents: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedReceipt {
    pub envelope_ref: String,
    pub subject_ref: String,
    pub signer: String,
    pub purpose: String,
    pub trust_root: String,
    pub algorithm: String,
    pub parents: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedReceiptKey {
    pub key_ref: String,
    pub key_id: String,
    pub signer: String,
    pub trust_root: String,
    pub key: String,
    pub status: String,
    pub generation: u64,
    pub predecessor_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedReceiptKeyRevocation {
    pub revocation_ref: String,
    pub key_ref: String,
    pub key_id: String,
    pub signer: String,
    pub trust_root: String,
    pub reason: String,
    pub superseded_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedReceiptWithKey {
    pub receipt: SignedReceipt,
    pub key_ref: String,
    pub key_id: String,
}

pub struct VerifySignedReceiptPolicy<'a> {
    pub required_purpose: &'a str,
    pub trust_root: &'a str,
    pub key: &'a str,
    pub expected_signer: Option<&'a str>,
    pub expected_subject_ref: Option<&'a str>,
}

pub struct SignedReceiptKeyInput<'a> {
    pub key_id: &'a str,
    pub signer: &'a str,
    pub trust_root: &'a str,
    pub key: &'a str,
    pub generation: u64,
    pub predecessor_ref: Option<&'a str>,
}

pub struct SignedReceiptKeyRevocationInput<'a> {
    pub key: &'a SignedReceiptKey,
    pub reason: &'a str,
    pub superseded_by: Option<&'a str>,
}

pub struct VerifySignedReceiptKeyringPolicy<'a> {
    pub required_purpose: &'a str,
    pub trust_root: &'a str,
    pub expected_signer: Option<&'a str>,
    pub expected_subject_ref: Option<&'a str>,
    pub required_key_ref: Option<&'a str>,
    pub required_key_id: Option<&'a str>,
    pub keys: &'a [SignedReceiptKey],
    pub revocations: &'a [SignedReceiptKeyRevocation],
}
