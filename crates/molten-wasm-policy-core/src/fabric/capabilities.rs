//! Fail-closed capability matrix and no-WASI import validation for `aspen:fabric@1.0.0`.
// r[impl molten.wasm_component.admitted_fabric_effect_world]

/// Explicit Basalt/UCAN grant binding one operation to its scoped resource and evidence references.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub operation: super::operations::Operation,
    pub resource_scope: alloc::string::String,
    pub policy_ref: alloc::string::String,
    pub authority_ref: alloc::string::String,
    pub ucan_token_ref: alloc::string::String,
    pub is_revoked: bool,
}

impl Grant {
    fn validate_evidence(&self) -> super::Result<()> {
        if !crate::refs::valid_content_ref(&self.policy_ref)
            || !crate::refs::valid_content_ref(&self.authority_ref)
            || !crate::refs::valid_content_ref(&self.ucan_token_ref)
        {
            return Err(super::Denial::new(
                super::DenialClass::InvalidEvidenceRef,
                alloc::format!("grant for {} has non-canonical evidence refs", self.operation.effect_id()),
            ));
        }
        let expected_prefix = self.operation.interface().resource_prefix();
        if !self.resource_scope.starts_with(expected_prefix) {
            return Err(super::Denial::new(
                super::DenialClass::ResourceScopeMismatch,
                alloc::format!("grant resource scope {} must start with {expected_prefix}", self.resource_scope),
            ));
        }
        Ok(())
    }

    fn matches_resource(&self, requested_resource: &str) -> bool {
        if self.resource_scope.ends_with('/') {
            requested_resource.starts_with(self.resource_scope.as_str())
                && requested_resource.len() > self.resource_scope.len()
        } else {
            requested_resource == self.resource_scope
        }
    }
}

/// Fail-closed per-component capability matrix for `aspen:fabric@1.0.0`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matrix {
    grants: alloc::collections::BTreeMap<super::operations::Operation, Grant>,
}

impl Matrix {
    /// Constructs an empty matrix that denies every Fabric hostcall.
    pub const fn empty() -> Self {
        Self {
            grants: alloc::collections::BTreeMap::new(),
        }
    }

    /// Inserts one explicit grant after validating its canonical evidence refs and resource prefix.
    pub fn grant(&mut self, grant: Grant) -> super::Result<()> {
        grant.validate_evidence()?;
        self.grants.insert(grant.operation, grant);
        Ok(())
    }

    /// Marks an existing grant as revoked without silently deleting its audit record.
    pub fn revoke(&mut self, operation: super::operations::Operation) -> bool {
        match self.grants.get_mut(&operation) {
            Some(grant) => {
                grant.is_revoked = true;
                true
            }
            None => false,
        }
    }

    /// Returns the number of configured grants (used to enforce zero grants during offline replay).
    pub fn grant_count(&self) -> u64 {
        self.grants.keys().fold(0_u64, |acc, _| acc.saturating_add(1))
    }

    /// Admits one hostcall operation against `requested_resource`, failing closed on any mismatch.
    pub fn admit(&self, operation: super::operations::Operation, requested_resource: &str) -> super::Result<&Grant> {
        let Some(grant) = self.grants.get(&operation) else {
            return Err(super::Denial::new(
                super::DenialClass::CapabilityNotGranted,
                alloc::format!("operation {} is not granted", operation.effect_id()),
            ));
        };
        if grant.is_revoked {
            return Err(super::Denial::new(
                super::DenialClass::GrantRevoked,
                alloc::format!("grant for {} is revoked", operation.effect_id()),
            ));
        }
        grant.validate_evidence()?;
        let expected_prefix = operation.interface().resource_prefix();
        if !requested_resource.starts_with(expected_prefix) || !grant.matches_resource(requested_resource) {
            return Err(super::Denial::new(
                super::DenialClass::ResourceScopeMismatch,
                alloc::format!(
                    "resource {requested_resource} is outside granted scope {} for {}",
                    grant.resource_scope,
                    operation.effect_id()
                ),
            ));
        }
        debug_assert!(!grant.is_revoked);
        debug_assert!(requested_resource.starts_with(expected_prefix));
        Ok(grant)
    }
}

/// Validates declared component imports against the closed no-WASI `aspen:fabric@1.0.0` surface.
pub fn validate_imports(imports: &[alloc::string::String]) -> super::Result<()> {
    if crate::refs::sorted_unique(imports) != imports {
        return Err(super::Denial::new(
            super::DenialClass::InvalidImportSurface,
            "fabric component import list must be sorted and unique",
        ));
    }
    for import in imports {
        if import.starts_with(crate::component::admission::WASI_IMPORT_PREFIX) {
            return Err(super::Denial::new(
                super::DenialClass::AmbientWasiDenied,
                alloc::format!("ambient WASI import {import} is denied in aspen:fabric@1.0.0"),
            ));
        }
        if !super::ALLOWED_IMPORTS.contains(&import.as_str()) {
            return Err(super::Denial::new(
                super::DenialClass::UndeclaredImport,
                alloc::format!("import {import} is outside the closed aspen:fabric@1.0.0 world"),
            ));
        }
    }
    debug_assert!(imports.len() <= super::ALLOWED_IMPORTS.len());
    debug_assert_eq!(crate::refs::sorted_unique(imports), imports);
    Ok(())
}
