use super::super::*;

/// Workspace manifests every source closure covers in addition to the object corpus sources.
pub(in super::super) const SOURCE_CLOSURE_MANIFESTS: [&str; 3] = ["Cargo.lock", "Cargo.toml", "dylint.toml"];
pub(in super::super) const MAX_SOURCE_CLOSURE_FILES: usize = 65_536;
pub(in super::super) const MAX_SOURCE_CLOSURE_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub(in super::super) const SOURCE_CLOSURE_PRESENT: u8 = 1;
pub(in super::super) const SOURCE_CLOSURE_ABSENT: u8 = 0;

/// Release-promotion view of one Octet receipt's source closure over a candidate workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDigestVerification {
    pub decision: String,
    /// Closure ref recomputed over the candidate, when the object corpus could be read.
    pub source_closure_ref: Option<String>,
    pub diagnostics: Vec<String>,
}

// r[impl molten.evidence_gates.release_promote_requires_canonical_receipts]
/// BLAKE3 over every covered path's length-prefixed name and its length-prefixed bytes, read from
/// `root`; an absent path contributes a distinct marker so deleting a source also changes the ref.
pub(in super::super) fn source_digest_ref(root: &cap_std::fs::Dir, coverage_paths: &[String]) -> Result<String> {
    let mut paths = coverage_paths.iter().map(String::as_str).chain(SOURCE_CLOSURE_MANIFESTS).collect::<Vec<_>>();
    paths.sort_unstable();
    paths.dedup();
    if paths.len() > MAX_SOURCE_CLOSURE_FILES {
        return Err(Failure::invalid_harness("Octet source closure exceeds its file bound"));
    }
    let mut hasher = blake3::Hasher::new();
    for path in paths {
        hasher.update(&(path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
        match read_closure_file(root, path)? {
            Some(bytes) => {
                hasher.update(&[SOURCE_CLOSURE_PRESENT]);
                hasher.update(&(bytes.len() as u64).to_le_bytes());
                hasher.update(&bytes);
            }
            None => {
                hasher.update(&[SOURCE_CLOSURE_ABSENT]);
            }
        }
    }
    let digest = molten_preserves_shell::content_ref_from_blake3_hash(hasher.finalize());
    debug_assert!(!digest.is_empty());
    debug_assert!(coverage_paths.len() <= MAX_SOURCE_CLOSURE_FILES);
    Ok(digest)
}

pub(in super::super) fn read_closure_file(root: &cap_std::fs::Dir, path: &str) -> Result<Option<Vec<u8>>> {
    let Ok(metadata) = root.metadata(path) else {
        return Ok(None);
    };
    if !metadata.is_file() {
        return Ok(None);
    }
    if metadata.len() > MAX_SOURCE_CLOSURE_FILE_BYTES {
        return Err(Failure::invalid_harness(format!("Octet source closure file {path} exceeds its byte bound")));
    }
    root.read(path).map(Some).map_err(Failure::from)
}

/// The closure of the current workspace, which every gate adapter runs in.
pub(in super::super) fn ambient_source_closure_ref(receipt: &ObjectCorpusReceipt) -> Result<Option<String>> {
    let Some(paths) = object_corpus_coverage_paths(receipt) else {
        return Ok(None);
    };
    let Ok(root) = cap_std::fs::Dir::open_ambient_dir(".", cap_std::ambient_authority()) else {
        return Ok(None);
    };
    source_digest_ref(&root, &paths).map(Some)
}

// r[impl molten.evidence_gates.release_promote_requires_canonical_receipts]
/// Recomputes a gate receipt's fingerprint evidence over `candidate_root`.
///
/// `object_corpus_bytes` must be the exact object corpus the receipt binds; its source paths and
/// the workspace manifests are re-read from the candidate, so any changed, added-to-corpus or
/// deleted source makes an earlier passing receipt inadmissible.
pub fn verify_source_digest(
    receipt_value: &IoValue,
    object_corpus_bytes: &[u8],
    candidate_root: &cap_std::fs::Dir,
) -> Result<SourceDigestVerification> {
    let mut diagnostics = Vec::new();
    let source_closure_ref =
        source_closure_diagnostics(receipt_value, object_corpus_bytes, candidate_root, &mut diagnostics)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    Ok(SourceDigestVerification {
        decision: decision.to_string(),
        source_closure_ref,
        diagnostics,
    })
}

pub(in super::super) fn source_closure_diagnostics(
    receipt_value: &IoValue,
    object_corpus_bytes: &[u8],
    candidate_root: &cap_std::fs::Dir,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Result<Option<String>> {
    let Ok(receipt) = parse_lint_attestation(receipt_value) else {
        push_diagnostic(diagnostics, "octet-source-closure-receipt-undecodable".to_string());
        return Ok(None);
    };
    let corpus_ref = bytes_ref(object_corpus_bytes);
    if receipt.object_corpus_ref.as_deref() != Some(corpus_ref.as_str()) {
        push_diagnostic(
            diagnostics,
            format!(
                "octet-object-corpus-mismatch: receipt binds {:?}, supplied {corpus_ref}",
                receipt.object_corpus_ref
            ),
        );
        return Ok(None);
    }
    let corpus_text = std::str::from_utf8(object_corpus_bytes).ok();
    let Some((text, corpus)) = corpus_text
        .and_then(|text| serde_json::from_str::<ObjectCorpusReceipt>(text).ok().map(|corpus| (text, corpus)))
    else {
        push_diagnostic(diagnostics, "octet-object-corpus-undecodable".to_string());
        return Ok(None);
    };
    let Some(paths) = object_corpus_coverage_paths(&corpus) else {
        push_diagnostic(diagnostics, "octet-object-corpus-undecodable: missing source_paths".to_string());
        return Ok(None);
    };
    let closure_ref = source_digest_ref(candidate_root, &paths)?;
    let file = GateFile {
        artifact_ref: corpus_ref,
        text: text.to_string(),
    };
    let fingerprint = canonical_hash(&lint_fingerprint_evidence_value(&file, &corpus, &closure_ref)?)?;
    if receipt.fingerprint_ref.as_deref() != Some(fingerprint.as_str()) {
        push_diagnostic(
            diagnostics,
            format!("octet-source-closure-mismatch: candidate source closure {closure_ref} is not the gated closure"),
        );
    }
    debug_assert!(!closure_ref.is_empty());
    debug_assert!(!fingerprint.is_empty());
    Ok(Some(closure_ref))
}

/// Fabricated passing receipt whose object corpus and source fingerprint bind `candidate_root` and
/// whose Octet configuration and profile hashes are those of `config_root`'s root `Cargo.toml` and
/// `dylint.toml`, for tests only; like the plain synthetic clean gate receipt fixture, it is not
/// Octet output. A real gate run in the candidate passes the candidate as both roots.
#[cfg(any(test, feature = "test-fixtures"))]
#[doc(hidden)]
pub fn synthetic_clean_lint_receipt_for_candidate_for_tests(
    object_corpus_bytes: &[u8],
    candidate_root: &cap_std::fs::Dir,
    config_root: &cap_std::fs::Dir,
) -> Result<IoValue> {
    let text = std::str::from_utf8(object_corpus_bytes)
        .map_err(|error| Failure::invalid_harness(format!("object corpus fixture: {error}")))?;
    let corpus = serde_json::from_str::<ObjectCorpusReceipt>(text)
        .map_err(|error| Failure::invalid_harness(format!("object corpus fixture: {error}")))?;
    let paths = object_corpus_coverage_paths(&corpus)
        .ok_or_else(|| Failure::invalid_harness("object corpus fixture lacks source_paths"))?;
    let file = GateFile {
        artifact_ref: bytes_ref(object_corpus_bytes),
        text: text.to_string(),
    };
    let closure_ref = source_digest_ref(candidate_root, &paths)?;
    let fingerprint_ref = canonical_hash(&lint_fingerprint_evidence_value(&file, &corpus, &closure_ref)?)?;
    debug_assert!(!closure_ref.is_empty());
    debug_assert!(!fingerprint_ref.is_empty());
    let config = capture_workspace_in(config_root);
    synthetic_clean_lint_receipt_with_refs(
        SyntheticEvidenceRefs {
            object_corpus_ref: &file.artifact_ref,
            fingerprint_ref: &fingerprint_ref,
        },
        &config,
    )
}
