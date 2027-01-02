//! SQL script builders for [`super::DoltLiteRunner`].

use molten_core::world_state_oracle::*;

use super::*;

pub(super) fn ledger_sql(request: &ExternalCaseRequest, include_commit: bool) -> String {
    let mut sql = base_ledger_sql(request, include_commit);
    sql.push_str(&read_script(ExternalOutcome::EqualState));
    sql
}

pub(super) fn base_ledger_sql(request: &ExternalCaseRequest, include_commit: bool) -> String {
    let mut sql = setup_prefix();
    sql.push_str("CREATE TABLE semantic_state (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;\n");
    for index in &request.mutation_order {
        let row = &request.rows[*index];
        sql.push_str(&format!(
            "INSERT INTO semantic_state(key,value) VALUES('{}','{}');\n",
            sql_text(&row.key),
            sql_text(&row.value)
        ));
    }
    if include_commit {
        sql.push_str("SELECT dolt_commit('-Am','semantic state');\n");
    }
    sql
}

pub(super) fn branch_script(request: &ExternalCaseRequest) -> String {
    let mut sql = base_ledger_sql(request, true);
    sql.push_str("SELECT dolt_branch('feature');\nSELECT dolt_checkout('feature');\n");
    if let Some(row) = request.rows.first() {
        sql.push_str(&format!(
            "UPDATE semantic_state SET value='{}-feature' WHERE key='{}';\n",
            sql_text(&row.value),
            sql_text(&row.key)
        ));
    }
    sql.push_str("SELECT dolt_commit('-Am','feature');\nSELECT dolt_checkout('main');\n");
    sql.push_str(&read_script(ExternalOutcome::Applied));
    sql
}

pub(super) fn gc_script(request: &ExternalCaseRequest) -> String {
    let mut sql = base_ledger_sql(request, true);
    sql.push_str("SELECT dolt_gc();\n");
    sql.push_str(&read_script(ExternalOutcome::Applied));
    sql
}

pub(super) fn detached_setup_script(request: &ExternalCaseRequest) -> String {
    let mut sql = setup_prefix();
    sql.push_str("CREATE TABLE semantic_state (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;\n");
    for row in &request.rows {
        sql.push_str(&format!(
            "INSERT INTO semantic_state(key,value) VALUES('{}','{}');\n",
            sql_text(&row.key),
            sql_text(&row.value)
        ));
    }
    sql.push_str("SELECT dolt_commit('-Am','detached base');\nSELECT 'COMMIT',dolt_hashof('HEAD');\n");
    if let Some(row) = request.rows.first() {
        sql.push_str(&format!(
            "UPDATE semantic_state SET value='{}-later' WHERE key='{}';\n",
            sql_text(&row.value),
            sql_text(&row.key)
        ));
    }
    sql.push_str("SELECT dolt_commit('-Am','later');\n");
    debug_assert!(sql.contains("dolt_hashof('HEAD')"));
    debug_assert!(sql.contains("WITHOUT ROWID"));
    sql
}

pub(super) fn read_script(outcome: ExternalOutcome) -> String {
    format!(
        "SELECT 'ROOT',dolt_hashof_table('semantic_state');\nSELECT 'BRANCH',active_branch();\nSELECT 'ROW',key,value FROM semantic_state ORDER BY key;\nSELECT 'OUTCOME','{}';\n",
        outcome.as_str()
    )
}

pub(super) fn denial_script(case: ExternalCaseKind, request: &ExternalCaseRequest) -> String {
    match case {
        ExternalCaseKind::RemoteDisabled => "SELECT dolt_clone('file:///oracle-denied');\n".to_string(),
        ExternalCaseKind::RowIdRejected => {
            "CREATE TABLE semantic_state(key TEXT PRIMARY KEY, value TEXT) WITHOUT ROWID; UPDATE semantic_state SET rowid=2;\n".to_string()
        }
        ExternalCaseKind::CustomCollationRejected => {
            "CREATE TABLE semantic_state(key TEXT PRIMARY KEY COLLATE oracle_custom, value TEXT);\n".to_string()
        }
        ExternalCaseKind::MultiFileWriteUnsupported => format!(
            "CREATE TABLE main_state(key TEXT PRIMARY KEY,value TEXT); ATTACH DATABASE '{}-other.db' AS other; CREATE TABLE other.other_state(key TEXT PRIMARY KEY,value TEXT); BEGIN; INSERT INTO main_state VALUES('a','1'); INSERT INTO other.other_state VALUES('b','2'); COMMIT;\n",
            sql_text(&request.database_id)
        ),
        ExternalCaseKind::HistoryIndependentState
        | ExternalCaseKind::DetachedRead
        | ExternalCaseKind::BranchIsolation
        | ExternalCaseKind::CompareAndAdvance
        | ExternalCaseKind::ReaderSafeGarbageCollection
        | ExternalCaseKind::ExactFormatReopen
        | ExternalCaseKind::SerializationRoundTrip
        | ExternalCaseKind::StaleWriterDenied
        | ExternalCaseKind::CompetingWriterClassified
        | ExternalCaseKind::MissingSourcePin
        | ExternalCaseKind::TamperedStorage
        | ExternalCaseKind::WrongFormatRejected
        | ExternalCaseKind::MalformedSerialization
        | ExternalCaseKind::IdentityOverclaimRejected => String::new(),
    }
}

pub(super) fn expected_denial_needle(case: ExternalCaseKind) -> &'static str {
    match case {
        ExternalCaseKind::RemoteDisabled => "remotes are disabled",
        ExternalCaseKind::RowIdRejected => "no such column",
        ExternalCaseKind::CustomCollationRejected => "no such collation sequence",
        ExternalCaseKind::MultiFileWriteUnsupported => {
            "atomic commit across multiple file-backed databases is not supported"
        }
        ExternalCaseKind::HistoryIndependentState
        | ExternalCaseKind::DetachedRead
        | ExternalCaseKind::BranchIsolation
        | ExternalCaseKind::CompareAndAdvance
        | ExternalCaseKind::ReaderSafeGarbageCollection
        | ExternalCaseKind::ExactFormatReopen
        | ExternalCaseKind::SerializationRoundTrip
        | ExternalCaseKind::StaleWriterDenied
        | ExternalCaseKind::CompetingWriterClassified
        | ExternalCaseKind::MissingSourcePin
        | ExternalCaseKind::TamperedStorage
        | ExternalCaseKind::WrongFormatRejected
        | ExternalCaseKind::MalformedSerialization
        | ExternalCaseKind::IdentityOverclaimRejected => "unsupported oracle denial case",
    }
}

pub(super) fn denial_code(case: ExternalCaseKind) -> &'static str {
    match case {
        ExternalCaseKind::RemoteDisabled => "remote-disabled",
        ExternalCaseKind::RowIdRejected => "rowid-rejected",
        ExternalCaseKind::CustomCollationRejected => "custom-collation-rejected",
        ExternalCaseKind::MultiFileWriteUnsupported => "multi-file-write-unsupported",
        ExternalCaseKind::HistoryIndependentState
        | ExternalCaseKind::DetachedRead
        | ExternalCaseKind::BranchIsolation
        | ExternalCaseKind::CompareAndAdvance
        | ExternalCaseKind::ReaderSafeGarbageCollection
        | ExternalCaseKind::ExactFormatReopen
        | ExternalCaseKind::SerializationRoundTrip
        | ExternalCaseKind::StaleWriterDenied
        | ExternalCaseKind::CompetingWriterClassified
        | ExternalCaseKind::MissingSourcePin
        | ExternalCaseKind::TamperedStorage
        | ExternalCaseKind::WrongFormatRejected
        | ExternalCaseKind::MalformedSerialization
        | ExternalCaseKind::IdentityOverclaimRejected => "unsupported-denial",
    }
}

fn setup_prefix() -> String {
    "SELECT dolt_config('user.name','Molten Oracle');\nSELECT dolt_config('user.email','oracle@invalid');\n".to_string()
}

fn sql_text(value: &str) -> String {
    value.replace('\'', "''")
}
