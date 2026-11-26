// Declarative resource records — canonical resource identity and its Preserves encoding.
//
// The record, metadata, status-condition, and deletion-gate DTOs and their validation live in
// `molten-resources-core::records`. Type aliases and common helper functions are inherited from p000.

fn refs_sequence(refs: &[String]) -> IoValue {
    crate::preserves_rail::refs_sequence(refs)
}

fn bool_value(value: bool) -> IoValue {
    crate::preserves_rail::bool_value(value)
}

fn symbol(name: &'static str) -> IoValue {
    crate::preserves_rail::symbol(name)
}

// ---------------------------------------------------------------------------
// Resource identity DTO
// ---------------------------------------------------------------------------

/// Canonical resource identity components used to compute the stable resource ref.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ResourceIdentity {
    pub resource_type: String,
    pub scope_ref: String,
    pub scoped_name: String,
}

impl ResourceIdentity {
    /// Compute the canonical resource ref from identity bytes.
    pub fn canonical_ref(&self) -> Result<String> {
        let identity_value = record("resource-identity-v1", vec![
            string(&self.resource_type),
            string(&self.scope_ref),
            string(&self.scoped_name),
        ]);
        canonical_hash(&identity_value)
    }

    /// Validate identity fields.
    pub fn validate(&self) -> Result<()> {
        validate_non_empty(&self.resource_type, "resource type")?;
        require_ref(&self.scope_ref, "scope ref")?;
        validate_scoped_name(&self.scoped_name)
    }

    /// Preserves encoding of the identity.
    pub fn to_value(&self) -> IoValue {
        record("resource-identity-v1", vec![
            string(&self.resource_type),
            string(&self.scope_ref),
            string(&self.scoped_name),
        ])
    }
}
