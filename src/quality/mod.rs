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
    input: &molten_octet::OctetArtifactLedgerInput,
) -> crate::failures::Result<molten_octet::OctetArtifactLedgerImport> {
    molten_octet::import_octet_artifacts_to_ledger_with(input, &JournalArtifactLedger)
}
