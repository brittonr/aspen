//! Parsed chain artifacts other than links, and the borrowed inputs of their canonical values.

use super::model::ChainCheck;
use super::model::ChainDiagnostic;
use super::model::ChainForkPolicy;
use super::model::ChainProducer;
use super::model::ChainScope;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainPredicateReceipt {
    pub receipt_ref: String,
    pub predicate: String,
    pub decision: String,
    pub subject_refs: Vec<String>,
    pub input_refs: Vec<String>,
    pub context_refs: Vec<String>,
    pub checks: Vec<ChainCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainForkEvidence {
    pub evidence_ref: String,
    pub chain: ChainScope,
    pub parent_ref: Option<String>,
    pub child_refs: Vec<String>,
    pub selected_head: Option<String>,
    pub profile: String,
    pub decision: String,
    pub checks: Vec<ChainCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainAnchor {
    pub anchor_ref: String,
    pub chain: ChainScope,
    pub link_ref: String,
    pub policy_refs: Vec<String>,
    pub producer: ChainProducer,
    pub checks: Vec<ChainCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainCheckpointInput {
    pub chain: ChainScope,
    pub prior_checkpoint_ref: Option<String>,
    pub anchor_link_ref: String,
    pub head_ref: String,
    pub verify_receipt_ref: String,
    pub range_predicate_ref: String,
    pub policy_refs: Vec<String>,
    pub membership_refs: Vec<String>,
    pub producer: ChainProducer,
    pub checks: Vec<ChainCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainCheckpoint {
    pub checkpoint_ref: String,
    pub chain: ChainScope,
    pub prior_checkpoint_ref: Option<String>,
    pub anchor_link_ref: String,
    pub head_ref: String,
    pub verify_receipt_ref: String,
    pub range_predicate_ref: String,
    pub policy_refs: Vec<String>,
    pub membership_refs: Vec<String>,
    pub producer: ChainProducer,
    pub checks: Vec<ChainCheck>,
}

#[derive(Debug, Clone, Copy)]
pub struct ChainVerifyReceiptValueInput<'a> {
    pub decision: &'a str,
    pub chain: &'a ChainScope,
    pub anchor_ref: Option<&'a str>,
    pub expected_head: Option<&'a str>,
    pub discovered_heads: &'a [String],
    pub verified_links: &'a [String],
    pub payload_refs: &'a [String],
    pub diagnostics: &'a [ChainDiagnostic],
}

#[derive(Debug, Clone, Copy)]
pub struct ChainVerifyReceiptPolicyValueInput<'a> {
    pub receipt: ChainVerifyReceiptValueInput<'a>,
    pub predicate_receipt_refs: &'a [String],
    pub fork_policy: ChainForkPolicy,
}

#[derive(Debug, Clone, Copy)]
pub struct ChainPredicateReceiptValueInput<'a> {
    pub predicate: &'a str,
    pub decision: &'a str,
    pub subject_refs: &'a [String],
    pub input_refs: &'a [String],
    pub context_refs: &'a [String],
    pub checks: &'a [ChainCheck],
}

#[derive(Debug, Clone, Copy)]
pub struct ChainForkEvidenceValueInput<'a> {
    pub chain: &'a ChainScope,
    pub parent_ref: Option<&'a str>,
    pub child_refs: &'a [String],
    pub selected_head: Option<&'a str>,
    pub fork_policy: ChainForkPolicy,
}
