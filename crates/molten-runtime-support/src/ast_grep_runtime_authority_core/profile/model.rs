use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditProfile {
    pub id: String,
    pub surfaces: Vec<AuditSurface>,
    pub rules: Vec<AuditRule>,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditSurface {
    pub id: String,
    pub scan_scopes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RulePosture {
    Inventory,
    Warning,
    Blocking,
}

impl RulePosture {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inventory => "inventory",
            Self::Warning => "warning",
            Self::Blocking => "blocking",
        }
    }

    pub(super) fn requires_fixtures(self) -> bool {
        matches!(self, Self::Warning | Self::Blocking)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRule {
    pub id: String,
    pub category: String,
    pub pattern_summary: String,
    pub posture: RulePosture,
    /// Repository-relative YAML rule file whose bytes `rule_bundle_hash` binds.
    pub rule_path: String,
    pub positive_fixture: Option<String>,
    pub negative_fixture: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditProfileValidation {
    pub valid: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule_id: String,
    pub surface: String,
    pub path: String,
    pub message: String,
}

/// The bytes the audit shell actually read for one scan: every declared YAML rule file and every
/// scanned source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanMeasurement<'a> {
    pub rule_sources: &'a [ContentSource<'a>],
    pub scanned_sources: &'a [ContentSource<'a>],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanInput {
    pub profile: AuditProfile,
    pub ast_grep_version: String,
    pub rule_bundle_hash: String,
    pub scan_scope_hash: String,
    pub evidence_gate_run_ref: String,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditReceipt {
    pub profile_id: String,
    pub ast_grep_version: String,
    pub rule_bundle_hash: String,
    pub scan_scope_hash: String,
    pub evidence_gate_run_ref: String,
    pub decision: String,
    pub claim_scope: String,
    pub finding_count: usize,
    pub finding_rule_ids: Vec<String>,
    pub non_claims: Vec<String>,
    pub checks: Vec<ReceiptCheck>,
}

impl AuditReceipt {
    pub fn valid(&self) -> bool {
        self.checks.iter().all(|check| check.passed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptCheck {
    pub name: String,
    pub passed: bool,
    pub diagnostic: String,
}
