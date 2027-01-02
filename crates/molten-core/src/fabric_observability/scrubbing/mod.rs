//! Pure redaction policy preventing raw secret, key, UCAN, and credential leakage.

use alloc::collections::*;

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod defaults;

use defaults::*;

/// Default replacement token substituted for redacted field values.
pub const DEFAULT_REDACTION_MARKER: &str = "[REDACTED]";
/// Maximum byte width for a custom redaction marker.
pub const MAX_REDACTION_MARKER_BYTES: u32 = 256;
/// Maximum custom sensitive field names permitted on one policy.
pub const MAX_REDACTION_FIELD_RULES: u32 = 128;
/// Maximum custom sensitive value prefixes/patterns permitted on one policy.
pub const MAX_REDACTION_PATTERN_RULES: u32 = 64;

/// Classification explaining why a field or payload was scrubbed or denied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SensitiveCategory {
    CredentialField,
    PrivateKeyMaterial,
    UcanToken,
    SecretPrefix,
    RawTicket,
    PrivatePath,
    CustomPattern,
    ForbiddenRawSecret,
}

/// Error returned when configuring a [`RedactionPolicy`] or detecting leaked secret material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedactionIssue {
    EmptyMarker,
    MarkerTooLong {
        maximum: u32,
    },
    MarkerLooksSensitive,
    EmptyPattern,
    RuleLimitExceeded(&'static str),
    LeakageDetected {
        field_name: String,
        category: SensitiveCategory,
    },
}

/// Named text field submitted for sensitivity classification or scrubbing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SensitiveField<'a> {
    pub name: &'a str,
    pub value: &'a str,
}

/// Result of scrubbing one text field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactedField {
    pub value: String,
    pub is_redacted: bool,
    pub category: Option<SensitiveCategory>,
}

/// Result of scrubbing one raw effect or attribute payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactedBytes {
    pub bytes: Vec<u8>,
    pub is_redacted: bool,
    pub category: Option<SensitiveCategory>,
}

/// Result of scrubbing a list of `(key, value)` telemetry attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactedAttributes {
    pub attributes: Vec<(String, String)>,
    pub redacted_count: u32,
}

/// Pure, bounded secret and credential scrubbing policy.
// r[impl molten.fabric_observability.live_telemetry_and_causal_propagation]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionPolicy {
    marker: String,
    sensitive_fields: BTreeSet<String>,
    sensitive_prefixes: Vec<String>,
    custom_substrings: Vec<String>,
}

impl RedactionPolicy {
    /// Strict default policy covering Aspen keys, UCAN tokens, credentials, tickets, and private
    /// paths.
    pub fn strict_default() -> Self {
        Self {
            marker: DEFAULT_REDACTION_MARKER.to_string(),
            sensitive_fields: DEFAULT_SENSITIVE_FIELDS.iter().map(|name| (*name).to_string()).collect(),
            sensitive_prefixes: DEFAULT_SENSITIVE_PREFIXES.iter().map(|prefix| (*prefix).to_string()).collect(),
            custom_substrings: Vec::new(),
        }
    }

    /// Construct a strict policy using a custom replacement marker.
    pub fn with_marker(marker: &str) -> Result<Self, RedactionIssue> {
        if marker.is_empty() {
            return Err(RedactionIssue::EmptyMarker);
        }
        if marker.len() > MAX_OBSERVATION_TEXT_BYTES {
            return Err(RedactionIssue::MarkerTooLong {
                maximum: MAX_REDACTION_MARKER_BYTES,
            });
        }
        let policy = Self::strict_default();
        if policy.classify_value(marker).is_some() {
            return Err(RedactionIssue::MarkerLooksSensitive);
        }
        Ok(Self {
            marker: marker.to_string(),
            ..policy
        })
    }

    pub fn marker(&self) -> &str {
        &self.marker
    }

    /// Register an additional sensitive field name (normalized ASCII lowercase).
    pub fn add_sensitive_field(&mut self, field_name: &str) -> Result<(), RedactionIssue> {
        if field_name.is_empty() {
            return Err(RedactionIssue::EmptyPattern);
        }
        let normalized = field_name.to_ascii_lowercase();
        if !self.sensitive_fields.contains(&normalized) {
            if at_or_above_u32(self.sensitive_fields.len(), MAX_REDACTION_FIELD_RULES) {
                return Err(RedactionIssue::RuleLimitExceeded("sensitive_fields"));
            }
            self.sensitive_fields.insert(normalized);
        }
        Ok(())
    }

    /// Register an additional sensitive substring pattern (normalized ASCII lowercase).
    pub fn add_sensitive_pattern(&mut self, pattern: &str) -> Result<(), RedactionIssue> {
        if pattern.is_empty() {
            return Err(RedactionIssue::EmptyPattern);
        }
        let normalized = pattern.to_ascii_lowercase();
        if !self.custom_substrings.contains(&normalized) {
            if at_or_above_u32(self.custom_substrings.len(), MAX_REDACTION_PATTERN_RULES) {
                return Err(RedactionIssue::RuleLimitExceeded("custom_substrings"));
            }
            self.custom_substrings.push(normalized);
        }
        Ok(())
    }

    /// Classify whether a named text field carries sensitive material.
    pub fn classify_field(&self, field: SensitiveField<'_>) -> Option<SensitiveCategory> {
        if self.is_sensitive_field_name(field.name) {
            return Some(SensitiveCategory::CredentialField);
        }
        self.classify_value(field.value)
    }

    /// Classify whether a raw text value looks sensitive regardless of field name.
    pub fn classify_value(&self, value: &str) -> Option<SensitiveCategory> {
        let lower = value.to_ascii_lowercase();
        if DEFAULT_SENSITIVE_SUBSTRINGS.iter().any(|needle| lower.contains(needle)) {
            return Some(SensitiveCategory::PrivateKeyMaterial);
        }
        if lower.starts_with("ucan:") || lower.starts_with("eyj") {
            return Some(SensitiveCategory::UcanToken);
        }
        if lower.starts_with("iroh-ticket:") {
            return Some(SensitiveCategory::RawTicket);
        }
        if lower.starts_with('/') {
            return Some(SensitiveCategory::PrivatePath);
        }
        if self.sensitive_prefixes.iter().any(|prefix| lower.starts_with(prefix.as_str())) {
            return Some(SensitiveCategory::SecretPrefix);
        }
        if self.custom_substrings.iter().any(|pattern| lower.contains(pattern.as_str())) {
            return Some(SensitiveCategory::CustomPattern);
        }
        debug_assert!(!lower.starts_with('/'));
        debug_assert!(!lower.starts_with("ucan:"));
        None
    }

    /// Scrub one text field if either its field name or value matches the redaction policy.
    pub fn redact_field(&self, field: SensitiveField<'_>) -> RedactedField {
        match self.classify_field(field) {
            Some(category) => RedactedField {
                value: self.marker.clone(),
                is_redacted: true,
                category: Some(category),
            },
            None => RedactedField {
                value: field.value.to_string(),
                is_redacted: false,
                category: None,
            },
        }
    }

    /// Scrub an opaque byte payload (e.g. effect input/output) by field name or UTF-8 content.
    pub fn redact_bytes(&self, field_name: &str, payload: &[u8]) -> RedactedBytes {
        if self.is_sensitive_field_name(field_name) {
            return RedactedBytes {
                bytes: self.marker.as_bytes().to_vec(),
                is_redacted: true,
                category: Some(SensitiveCategory::CredentialField),
            };
        }
        if let Ok(text) = core::str::from_utf8(payload)
            && let Some(category) = self.classify_value(text)
        {
            return RedactedBytes {
                bytes: self.marker.as_bytes().to_vec(),
                is_redacted: true,
                category: Some(category),
            };
        }
        debug_assert!(!self.is_sensitive_field_name(field_name));
        debug_assert!(!self.marker.is_empty());
        RedactedBytes {
            bytes: payload.to_vec(),
            is_redacted: false,
            category: None,
        }
    }

    /// Scrub every `(key, value)` attribute and report how many values were redacted.
    pub fn redact_attributes(&self, attributes: &[(String, String)]) -> RedactedAttributes {
        let mut out = Vec::with_capacity(attributes.len());
        let mut redacted_count = 0_u32;
        for (name, value) in attributes {
            let scrubbed = self.redact_field(SensitiveField { name, value });
            if scrubbed.is_redacted {
                redacted_count = redacted_count.saturating_add(1);
            }
            out.push((name.clone(), scrubbed.value));
        }
        RedactedAttributes {
            attributes: out,
            redacted_count,
        }
    }

    /// Verify rendered fields contain zero sensitive patterns or raw/hex copies of forbidden
    /// secrets.
    pub fn verify_zero_leakage(
        &self,
        fields: &[(&str, &str)],
        forbidden_raw_secrets: &[&[u8]],
    ) -> Result<(), RedactionIssue> {
        for &(name, value) in fields {
            if value == self.marker {
                continue;
            }
            if let Some(category) = self.classify_value(value) {
                return Err(RedactionIssue::LeakageDetected {
                    field_name: name.to_string(),
                    category,
                });
            }
            if contains_any_secret(value, forbidden_raw_secrets) {
                return Err(RedactionIssue::LeakageDetected {
                    field_name: name.to_string(),
                    category: SensitiveCategory::ForbiddenRawSecret,
                });
            }
        }
        debug_assert!(fields.iter().all(|&(_, value)| value == self.marker || self.classify_value(value).is_none()));
        debug_assert!(!self.marker.is_empty());
        Ok(())
    }

    fn is_sensitive_field_name(&self, field_name: &str) -> bool {
        let normalized = field_name.to_ascii_lowercase().replace('-', "_");
        self.sensitive_fields.contains(&normalized)
    }
}
