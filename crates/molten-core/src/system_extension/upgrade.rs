#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateMigrationPlan {
    pub source_schema: String,
    pub target_schema: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateMigrationIssue {
    MalformedSchema { field: &'static str, value: String },
    SourceSchemaNotCompatible(String),
    TargetSchemaMismatch { actual: String, expected: String },
}

/// Source and target state schemas for planning a state migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrationSchemaPair<'a> {
    pub source_schema: &'a str,
    pub target_schema: &'a str,
}

// r[impl molten.system_extension.lifecycle]
pub fn plan_state_migration(
    manifest: &super::AdmittedSystemExtensionManifest,
    schemas: MigrationSchemaPair<'_>,
) -> Result<StateMigrationPlan, Vec<StateMigrationIssue>> {
    let mut issues = Vec::new();
    if !super::valid_token(schemas.source_schema) {
        issues.push(StateMigrationIssue::MalformedSchema {
            field: "source-schema",
            value: schemas.source_schema.to_string(),
        });
    }
    if !super::valid_token(schemas.target_schema) {
        issues.push(StateMigrationIssue::MalformedSchema {
            field: "target-schema",
            value: schemas.target_schema.to_string(),
        });
    }
    if !manifest.compatible_state_schemas.iter().any(|schema| schema == schemas.source_schema) {
        issues.push(StateMigrationIssue::SourceSchemaNotCompatible(schemas.source_schema.to_string()));
    }
    if schemas.target_schema != manifest.state_schema {
        issues.push(StateMigrationIssue::TargetSchemaMismatch {
            actual: schemas.target_schema.to_string(),
            expected: manifest.state_schema.clone(),
        });
    }
    if issues.is_empty() {
        debug_assert_eq!(schemas.target_schema, manifest.state_schema);
        debug_assert!(manifest.compatible_state_schemas.iter().any(|schema| schema == schemas.source_schema));
        Ok(StateMigrationPlan {
            source_schema: schemas.source_schema.to_string(),
            target_schema: schemas.target_schema.to_string(),
        })
    } else {
        Err(issues)
    }
}
