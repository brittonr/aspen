//! Static structural Rust lint banning self-referential public-key signature verification.
//!
//! Parses Rust tokens, `#[derive(Deserialize)]` structs, `impl` blocks, `fn` parameter lists,
//! `let` taint bindings (including struct destructuring and key-decoding helpers), and call
//! expressions to detect signature verification callsites whose verifying public key originates
//! from an untrusted deserialized payload rather than an externally supplied `PinnedTrustRoot`
//! verified through `noble_admit_core`.
//!
//! Scope note: this rule runs deterministically inside `molten-octet` with zero third-party parser
//! crates (mirroring rule `self_referential_pubkey_verification` in upstream `cargo-octet`).
// r[impl molten.trust.octet_ban_self_referential_pubkey_verify]

use super::super::*;

mod flow;
mod predicates;
mod walk;

pub const SELF_REFERENTIAL_PUBKEY_VERIFY_RULE: &str = "self_referential_pubkey_verification";
pub const SELF_REFERENTIAL_PUBKEY_REMEDIATION: &str = "Route signature verification through `noble_admit_core` accepting an externally supplied `&PinnedTrustRoot` (or `&PinnedTrustRootSet`), never a public key extracted from the untrusted payload.";

const MAX_SCAN_RUST_FILES: usize = 4_096;
const MAX_SCAN_DIR_DEPTH: usize = 32;
const MAX_SCAN_DIR_ENTRIES: usize = 4_096;
const MAX_SELF_REFERENTIAL_PUBKEY_FINDINGS: usize = 4_096;
const MAX_BLOCK_NESTING_DEPTH: usize = 256;

const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}

const PUBKEY_FIELD_NAMES: &[&str] = &[
    "pubkey",
    "public_key",
    "ed25519_public_key",
    "verifying_key",
    "signer_key",
    "signer_key_id",
    "signer_pubkey",
    "claimed_signer_pubkey",
    "root_pubkey",
    "key_hex",
];

const SIGNATURE_VERIFY_CALLEES: &[&str] = &[
    "verify",
    "verify_strict",
    "verify_signature",
    "verify_signature_strict",
    "verify_ed25519",
    "verify_ed25519_strict",
    "verify_detached",
    "verify_trust",
    "verify_source_gate_trust_envelope",
    "verify_source_gate_trust_envelope_with_set",
    "verify_against_pinned_root",
];

const DESERIALIZE_CALLEES: &[&str] = &[
    "from_slice",
    "from_str",
    "from_reader",
    "from_bytes",
    "from_value",
    "deserialize",
    "decode_canonical",
    "parse_and_validate_mantle_trust",
    "parse_untrusted",
];

const PINNED_ROOT_TYPES: &[&str] = &["PinnedTrustRoot", "PinnedTrustRootSet", "PinnedEd25519Allowlist"];

const SAFE_PINNED_LOOKUP_METHODS: &[&str] = &["lookup", "find_matching_root", "matches_public_key"];

const PINNED_ANCHOR_CONSTRUCTORS: &[&str] = &[
    "from_compiled_anchor",
    "from_attested_store",
    "from_pinned_roots",
    "from_hex_keys",
];

const TAINT_SOURCE_CALLEES: &[&str] = &["leak"];

/// A single violation of the self-referential public-key signature verification rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfReferentialPubkeyFinding {
    pub rule: &'static str,
    pub file: String,
    pub line: u64,
    pub symbol: String,
    pub offending_expression: String,
    pub remediation: &'static str,
}

impl SelfReferentialPubkeyFinding {
    pub fn format_diagnostic(&self) -> String {
        format!(
            "[{}] {}:{}: in `{}`: self-referential public-key signature verification via `{}`; {}",
            self.rule, self.file, self.line, self.symbol, self.offending_expression, self.remediation
        )
    }
}

/// Deterministic summary emitted by scanning one or more Rust source units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfReferentialPubkeyScanReport {
    pub decision: String,
    pub files_scanned: u64,
    pub findings: Vec<SelfReferentialPubkeyFinding>,
    pub diagnostics: Vec<String>,
}

/// Named Rust source unit passed to [`lint_rust_source_for_self_referential_pubkey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RustSourceUnit<'a> {
    pub file_label: &'a str,
    pub source: &'a str,
}

struct BoundExceededSpec<'a> {
    file_label: &'a str,
    symbol: &'a str,
    line: u64,
    kind: &'a str,
    max_items: usize,
}

fn bound_exceeded_finding(spec: BoundExceededSpec<'_>) -> SelfReferentialPubkeyFinding {
    SelfReferentialPubkeyFinding {
        rule: SELF_REFERENTIAL_PUBKEY_VERIFY_RULE,
        file: spec.file_label.to_owned(),
        line: spec.line,
        symbol: spec.symbol.to_owned(),
        offending_expression: format!("scanner_bound_exceeded({} > {})", spec.kind, spec.max_items),
        remediation: SELF_REFERENTIAL_PUBKEY_REMEDIATION,
    }
}

/// Lints a single Rust source string for self-referential public-key signature verification.
///
/// Fails closed by emitting a finding if any lexer or parser capacity bound is exceeded.
pub fn lint_rust_source_for_self_referential_pubkey(unit: RustSourceUnit<'_>) -> Vec<SelfReferentialPubkeyFinding> {
    let tokens = match super::scanner::tokenize_rust(unit.source) {
        Ok(tokens) => tokens,
        Err(exceeded) => {
            return vec![bound_exceeded_finding(BoundExceededSpec {
                file_label: unit.file_label,
                symbol: "<file>",
                line: exceeded.line,
                kind: "lexed_tokens",
                max_items: exceeded.max_tokens,
            })];
        }
    };
    let deserializable_types = super::syntax::collect_deserializable_types(&tokens);
    let functions = match super::syntax::collect_functions(&tokens, None) {
        Ok(functions) => functions,
        Err(exceeded) => {
            return vec![bound_exceeded_finding(BoundExceededSpec {
                file_label: unit.file_label,
                symbol: "<file>",
                line: exceeded.line,
                kind: exceeded.kind,
                max_items: exceeded.max_items,
            })];
        }
    };
    let mut findings = FindingSink::new();
    for function in functions {
        flow::analyze_function(unit.file_label, &function, &deserializable_types, &mut findings);
    }
    debug_assert!(tokens.len() <= super::scanner::MAX_LEXED_TOKENS);
    debug_assert!(deserializable_types.len() <= tokens.len());
    findings.into_vec()
}

struct FindingSink {
    items: Vec<SelfReferentialPubkeyFinding>,
}

impl FindingSink {
    fn new() -> Self {
        Self { items: Vec::new() }
    }

    fn push(&mut self, finding: SelfReferentialPubkeyFinding) {
        self.items.push(finding);
    }

    fn extend(&mut self, findings: Vec<SelfReferentialPubkeyFinding>) {
        self.items.extend(findings);
    }

    fn into_vec(self) -> Vec<SelfReferentialPubkeyFinding> {
        self.items
    }
}

/// Scans an explicit list of `(file_label, rust_source)` pairs and emits a fail-closed report.
pub fn scan_rust_sources_for_self_referential_pubkey(sources: &[(&str, &str)]) -> SelfReferentialPubkeyScanReport {
    let mut findings = Vec::with_capacity(sources.len().min(MAX_SELF_REFERENTIAL_PUBKEY_FINDINGS));
    for &(file_label, source) in sources {
        if findings.len() >= MAX_SELF_REFERENTIAL_PUBKEY_FINDINGS {
            break;
        }
        let remaining = MAX_SELF_REFERENTIAL_PUBKEY_FINDINGS.saturating_sub(findings.len());
        findings.extend(
            lint_rust_source_for_self_referential_pubkey(RustSourceUnit { file_label, source })
                .into_iter()
                .take(remaining),
        );
    }
    let diagnostics = findings.iter().map(SelfReferentialPubkeyFinding::format_diagnostic).collect();
    let decision = if findings.is_empty() { "pass" } else { "deny" }.to_owned();
    let files_scanned = usize_to_u64(sources.len());
    debug_assert!(findings.len() <= MAX_SELF_REFERENTIAL_PUBKEY_FINDINGS);
    debug_assert_eq!(decision == "pass", findings.is_empty());
    SelfReferentialPubkeyScanReport {
        decision,
        files_scanned,
        findings,
        diagnostics,
    }
}

/// Bounded iterative directory scan checking every `.rs` file under `root` for self-referential
/// public-key signature verification.
pub fn scan_directory_for_self_referential_pubkey(root: &cap_std::fs::Dir) -> Result<SelfReferentialPubkeyScanReport> {
    let mut findings = FindingSink::new();
    let mut files_scanned = 0_u64;
    walk::scan_dir_bounded(root, &mut files_scanned, &mut findings)?;
    let findings = findings.into_vec();
    let diagnostics = findings.iter().map(SelfReferentialPubkeyFinding::format_diagnostic).collect();
    let decision = if findings.is_empty() { "pass" } else { "deny" }.to_owned();
    Ok(SelfReferentialPubkeyScanReport {
        decision,
        files_scanned,
        findings,
        diagnostics,
    })
}
