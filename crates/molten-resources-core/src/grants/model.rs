//! Resource grant, consumption, decision, and scheduler DTOs.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceGrantInput {
    pub subject_ref: String,
    pub scope: String,
    pub kind: String,
    pub amount: u64,
    pub rate: Option<u64>,
    pub window: Option<u64>,
    pub not_before: Option<u64>,
    pub expires_at: Option<u64>,
    pub parent_ref: Option<String>,
    pub revocation_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceGrant {
    pub grant_ref: String,
    pub subject_ref: String,
    pub scope: String,
    pub kind: String,
    pub amount: u64,
    pub rate: Option<u64>,
    pub window: Option<u64>,
    pub not_before: Option<u64>,
    pub expires_at: Option<u64>,
    pub parent_ref: Option<String>,
    pub revocation_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceConsumption {
    pub grant_ref: String,
    pub kind: String,
    pub amount: u64,
    pub sequence: u64,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceDecision {
    pub decision: String,
    pub consumed: u64,
    pub remaining: u64,
    pub receipt_value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailboxDecision {
    pub accepted: bool,
    pub queue: Vec<String>,
    pub overflow: Option<String>,
    pub receipt_value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulerTask {
    pub actor: String,
    pub priority: u64,
    pub sequence: u64,
    pub budget_class: String,
}

pub struct ConsumeInput<'a> {
    pub grant_value: &'a PackedValue,
    pub prior_consumptions: &'a [ResourceConsumption],
    pub amount: u64,
    pub logical_time: u64,
    pub sequence: u64,
    pub is_revoked: bool,
}

pub struct ReceiptValueInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub grant_ref: &'a str,
    pub kind: &'a str,
    pub requested: u64,
    pub consumed: u64,
    pub remaining: u64,
    pub diagnostics: &'a [&'a str],
    pub consumption_ref: Option<&'a str>,
}
