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

// r[impl molten.system_extension.lifecycle]
pub fn plan_state_migration(
    manifest: &super::AdmittedSystemExtensionManifest,
    source_schema: &str,
    target_schema: &str,
) -> Result<StateMigrationPlan, Vec<StateMigrationIssue>> {
    let schemas = [("source-schema", source_schema), ("target-schema", target_schema)];
    let mut issues = Vec::with_capacity(schemas.len());
    for (field, schema) in schemas {
        if !super::valid_token(schema) {
            issues.push(StateMigrationIssue::MalformedSchema {
                field,
                value: schema.to_string(),
            });
        }
    }
    if !manifest.compatible_state_schemas.iter().any(|schema| schema == source_schema) {
        issues.push(StateMigrationIssue::SourceSchemaNotCompatible(source_schema.to_string()));
    }
    if target_schema != manifest.state_schema {
        issues.push(StateMigrationIssue::TargetSchemaMismatch {
            actual: target_schema.to_string(),
            expected: manifest.state_schema.clone(),
        });
    }
    if issues.is_empty() {
        Ok(StateMigrationPlan {
            source_schema: source_schema.to_string(),
            target_schema: target_schema.to_string(),
        })
    } else {
        Err(issues)
    }
}
