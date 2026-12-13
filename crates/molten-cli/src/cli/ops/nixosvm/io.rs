type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

pub(super) fn optional_preserves_ref(path: Option<&FilePath>) -> Outcome<Option<String>> {
    match path {
        Some(value) => crate::cli::shared::io::preserves_file_ref(value).map(Some),
        None => Ok(None),
    }
}

pub(super) fn kind(text: &str) -> &'static str {
    const KINDS: &[(&str, &str)] = &[
        ("nixos-vm-topology-v1", "topology"),
        ("nixos-vm-node-evidence-v1", "node-evidence"),
        ("nixos-vm-test-run-v1", "test-run"),
        ("nixos-vm-evidence-validation-v1", "vm-evidence-validation"),
        ("nixos-vm-evidence-manifest-v1", "vm-evidence-manifest"),
        ("nixos-vm-fault-descriptor-v1", "vm-fault-descriptor"),
        ("nixos-vm-fault-receipt-v1", "vm-fault-receipt"),
        ("nixos-vm-fault-validation-v1", "vm-fault-validation"),
        ("prod-soak-run-v1", "prod-soak-run"),
    ];
    // The first marker that appears in the text decides the kind.
    for (marker, kind) in KINDS {
        if text.contains(marker) {
            return kind;
        }
    }
    "artifact"
}
