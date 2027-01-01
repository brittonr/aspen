//! Chain vocabulary: scopes, payload bindings, producers, checks and the parsed artifacts.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ChainForkPolicy {
    RejectUnexpectedForks,
    RetainForkEvidence,
}

impl ChainForkPolicy {
    pub fn profile(self) -> &'static str {
        match self {
            Self::RejectUnexpectedForks => "reject-unexpected-forks",
            Self::RetainForkEvidence => "retain-fork-evidence",
        }
    }

    pub fn decision_for_fork(self) -> &'static str {
        match self {
            Self::RejectUnexpectedForks => "reject",
            Self::RetainForkEvidence => "retain",
        }
    }

    pub fn fork_diagnostics_are_fatal(self) -> bool {
        matches!(self, Self::RejectUnexpectedForks)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChainScope {
    pub scope: String,
    pub id: String,
    pub epoch: String,
}

impl ChainScope {
    pub fn new(scope: impl Into<String>, id: impl Into<String>, epoch: impl Into<String>) -> Self {
        Self {
            scope: scope.into(),
            id: id.into(),
            epoch: epoch.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainPayload {
    pub kind: String,
    pub artifact_ref: String,
    pub schema: String,
}

impl ChainPayload {
    pub fn new(kind: impl Into<String>, artifact_ref: impl Into<String>, schema: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            artifact_ref: artifact_ref.into(),
            schema: schema.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainContextRef {
    pub label: String,
    pub artifact_ref: String,
}

impl ChainContextRef {
    pub fn new(label: impl Into<String>, artifact_ref: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            artifact_ref: artifact_ref.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainProducer {
    pub id: String,
    pub key_ref: String,
}

impl ChainProducer {
    pub fn new(id: impl Into<String>, key_ref: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            key_ref: key_ref.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainTrellisEvidence {
    pub predicate: String,
    pub input_ref: String,
    pub decision: String,
}

impl ChainTrellisEvidence {
    pub fn pass(predicate: impl Into<String>, input_ref: impl Into<String>) -> Self {
        Self {
            predicate: predicate.into(),
            input_ref: input_ref.into(),
            decision: "pass".to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainCheck {
    pub name: String,
    pub decision: String,
}

impl ChainCheck {
    pub fn new(name: impl Into<String>, decision: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            decision: decision.into(),
        }
    }

    pub fn pass(name: impl Into<String>) -> Self {
        Self::new(name, "pass")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainLinkInput {
    pub chain: ChainScope,
    pub sequence: u64,
    pub previous_link_ref: Option<String>,
    pub payload: ChainPayload,
    pub context_refs: Vec<ChainContextRef>,
    pub producer: ChainProducer,
    pub trellis: ChainTrellisEvidence,
    pub checks: Vec<ChainCheck>,
}

impl ChainLinkInput {
    pub fn genesis(
        chain: ChainScope,
        payload: ChainPayload,
        context_refs: Vec<ChainContextRef>,
        producer: ChainProducer,
        trellis_input_ref: impl Into<String>,
    ) -> Self {
        Self {
            chain,
            sequence: 0,
            previous_link_ref: None,
            payload,
            context_refs,
            producer,
            trellis: ChainTrellisEvidence::pass(GENESIS_VALID_PREDICATE, trellis_input_ref),
            checks: genesis_checks(),
        }
    }

    pub fn append(
        previous: &ChainLink,
        payload: ChainPayload,
        context_refs: Vec<ChainContextRef>,
        producer: ChainProducer,
        trellis_input_ref: impl Into<String>,
    ) -> Self {
        Self {
            chain: previous.chain.clone(),
            sequence: previous.sequence.saturating_add(1),
            previous_link_ref: Some(previous.link_ref.clone()),
            payload,
            context_refs,
            producer,
            trellis: ChainTrellisEvidence::pass(APPEND_VALID_PREDICATE, trellis_input_ref),
            checks: append_checks(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainLink {
    pub link_ref: String,
    pub chain: ChainScope,
    pub sequence: u64,
    pub previous_link_ref: Option<String>,
    pub payload: ChainPayload,
    pub context_refs: Vec<ChainContextRef>,
    pub producer: ChainProducer,
    pub trellis: ChainTrellisEvidence,
    pub checks: Vec<ChainCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainDiagnostic {
    pub kind: String,
    pub detail: String,
    pub refs: Vec<String>,
}

impl ChainDiagnostic {
    pub fn new(kind: impl Into<String>, detail: impl Into<String>, refs: Vec<String>) -> Self {
        Self {
            kind: kind.into(),
            detail: detail.into(),
            refs,
        }
    }
}

pub fn genesis_checks() -> Vec<ChainCheck> {
    vec![
        ChainCheck::pass("genesis-sequence"),
        ChainCheck::pass("no-previous-link"),
        ChainCheck::pass("payload-ref-binding"),
        ChainCheck::pass("scoped-chain-not-global-order"),
    ]
}

pub fn append_checks() -> Vec<ChainCheck> {
    vec![
        ChainCheck::pass("same-chain-scope"),
        ChainCheck::pass("previous-link-binding"),
        ChainCheck::pass("sequence-monotonicity"),
        ChainCheck::pass("payload-ref-binding"),
    ]
}
