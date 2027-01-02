//! Borrowed inputs for building authority records and admitting authority contexts.

use molten_preserves_core::model::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy)]
pub struct IdentityValueInput<'a> {
    pub identity_type: &'a str,
    pub id: &'a str,
    pub display_name: &'a str,
    pub key_refs: &'a [String],
    pub parent_refs: &'a [String],
    pub metadata_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct ContextValueInput<'a> {
    pub subject_ref: &'a str,
    pub capabilities: &'a [Grant],
    pub delegation_refs: &'a [String],
    pub not_before: Option<u64>,
    pub expires_at: Option<u64>,
    pub revocation_refs: &'a [String],
    pub key_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct RevocationValueInput<'a> {
    pub target_kind: &'a str,
    pub target_ref: &'a str,
    pub reason: &'a str,
    pub effective_at: u64,
    pub issuer_ref: &'a str,
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct ReceiptValueInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub context_ref: Option<&'a str>,
    pub capability: &'a str,
    pub scope: &'a str,
    pub logical_time: u64,
    pub diagnostics: &'a [&'a str],
}

#[derive(Debug)]
pub struct GrantCurrentnessInput<'a, V = PackedValue> {
    pub context: &'a Context<V>,
    pub requested_principal_ref: &'a str,
    pub requested_capability: &'a str,
    pub requested_operation: &'a str,
    pub requested_scope: &'a str,
    pub logical_time: u64,
    pub grant_epoch: u64,
    pub minimum_epoch: u64,
    pub current_epoch: u64,
    pub current_key_refs: &'a [String],
    pub revocations: &'a [Revocation<V>],
}

impl<V> Clone for GrantCurrentnessInput<'_, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<V> Copy for GrantCurrentnessInput<'_, V> {}

/// Caller-independent facts for admission and gatekeeper resolution. The expected principal,
/// minimum epoch and current key set must come from the caller's own authenticated view, never from
/// the context being admitted.
#[derive(Debug)]
pub struct ContextAdmissionInput<'a, V = PackedValue> {
    pub context_value: &'a V,
    pub expected_principal_ref: &'a str,
    pub requested_capability: &'a str,
    pub requested_scope: &'a str,
    pub logical_time: u64,
    pub minimum_epoch: u64,
    pub current_key_refs: &'a [String],
    pub revocation_values: &'a [V],
}

impl<V> Clone for ContextAdmissionInput<'_, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<V> Copy for ContextAdmissionInput<'_, V> {}

/// Inputs for grant-scope admission via [`admit_grant_scope`].
#[derive(Debug)]
pub struct GrantScopeAdmissionInput<'a, V = PackedValue> {
    pub context_value: &'a V,
    pub requested_capability: &'a str,
    pub requested_scope: &'a str,
    pub logical_time: u64,
    pub revocation_values: &'a [V],
}

impl<V> Clone for GrantScopeAdmissionInput<'_, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<V> Copy for GrantScopeAdmissionInput<'_, V> {}
