pub use molten_octet::*;

struct JournalArtifactLedger;

impl molten_octet::OctetArtifactLedger for JournalArtifactLedger {
    fn import_artifact(
        &self,
        ledger_root: &std::path::Path,
        value: &preserves::IOValue,
    ) -> crate::failures::Result<String> {
        Ok(crate::journal::import_artifact(ledger_root, value)?.artifact_ref)
    }
}

pub fn import_octet_artifacts_to_ledger(
    input: &molten_octet::ArtifactLedgerInput,
) -> crate::failures::Result<molten_octet::ArtifactLedgerImport> {
    molten_octet::import_lint_artifacts_to_ledger_with(input, &JournalArtifactLedger)
}
