//! Workspace CI gate enforcing `self_referential_pubkey_verification` across Aspen `crates/` and
//! `src/` with a strict downward-ratcheted baseline for any pre-existing offenders.
// r[impl molten.trust.octet_ban_self_referential_pubkey_verify]
// r[verify molten.trust.octet_ban_self_referential_pubkey_verify]

use std::collections::BTreeSet;
use std::path::PathBuf;

use molten_octet::SELF_REFERENTIAL_PUBKEY_VERIFY_RULE;
use molten_octet::SelfReferentialPubkeyFinding;
use molten_octet::scan_directory_for_self_referential_pubkey;

/// Pre-existing offenders in `crates/` and `src/` ratcheted down to zero.
///
/// Format: `"(file, symbol)"`. Any finding NOT in this set fails CI; any entry in this set that no
/// longer fires ALSO fails CI so the baseline can only stay at zero.
const RATCHETED_PREEXISTING_OFFENDERS: &[(&str, &str)] = &[];

const REQUIRE_WORKSPACE_GATE_ENV: &str = "MOLTEN_REQUIRE_WORKSPACE_GATE";

fn open_workspace_dir(
    path: &std::path::Path,
    label: &str,
    is_gate_required: bool,
) -> Result<Option<cap_std::fs::Dir>, String> {
    match cap_std::fs::Dir::open_ambient_dir(path, cap_std::ambient_authority()) {
        Ok(dir) => Ok(Some(dir)),
        Err(error) if is_gate_required => Err(format!(
            "{REQUIRE_WORKSPACE_GATE_ENV}=1 requires full workspace access, but failed to open `{label}` at `{}`: {error}",
            path.display()
        )),
        Err(_) => Ok(None),
    }
}

#[test]
fn workspace_gate_fails_closed_when_required_and_directory_cannot_be_opened() {
    let missing = PathBuf::from("/nonexistent-molten-workspace-gate-probe-dir");
    assert!(
        open_workspace_dir(&missing, "crates", false)
            .expect("non-required mode skips missing dir")
            .is_none(),
        "without {REQUIRE_WORKSPACE_GATE_ENV}=1, missing dir returns None"
    );
    let err = open_workspace_dir(&missing, "crates", true)
        .expect_err("with MOLTEN_REQUIRE_WORKSPACE_GATE=1, missing dir must fail closed");
    assert!(err.contains(REQUIRE_WORKSPACE_GATE_ENV), "diagnostic must name env var: {err}");
}

#[test]
fn workspace_crates_and_src_enforce_self_referential_pubkey_verification_gate() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.join("../..");
    let is_gate_required = std::env::var(REQUIRE_WORKSPACE_GATE_ENV).as_deref() == Ok("1");
    let Some(crates_dir) = open_workspace_dir(&workspace_root.join("crates"), "crates", is_gate_required)
        .expect("open workspace crates/ dir")
    else {
        // Sandboxed single-crate Nix builds without MOLTEN_REQUIRE_WORKSPACE_GATE=1 only mount
        // `crates/molten-octet`.
        return;
    };
    let Some(src_dir) =
        open_workspace_dir(&workspace_root.join("src"), "src", is_gate_required).expect("open workspace src/ dir")
    else {
        return;
    };

    let crates_report = scan_directory_for_self_referential_pubkey(&crates_dir).expect("scan crates/");
    let src_report = scan_directory_for_self_referential_pubkey(&src_dir).expect("scan src/");
    assert!(crates_report.files_scanned > 50, "expected full crates/ workspace scan");
    assert!(src_report.files_scanned > 20, "expected full src/ workspace scan");

    let total_findings = crates_report.findings.len().saturating_add(src_report.findings.len());
    let mut observed: Vec<(String, String, SelfReferentialPubkeyFinding)> = Vec::with_capacity(total_findings);
    for finding in crates_report.findings {
        let rel = format!("crates/{}", finding.file);
        observed.push((rel, finding.symbol.clone(), finding));
    }
    for finding in src_report.findings {
        let rel = format!("src/{}", finding.file);
        observed.push((rel, finding.symbol.clone(), finding));
    }

    let baseline: BTreeSet<(&str, &str)> = RATCHETED_PREEXISTING_OFFENDERS.iter().copied().collect();
    let observed_keys: BTreeSet<(String, String)> = observed.iter().map(|(f, s, _)| (f.clone(), s.clone())).collect();

    let mut unexpected = Vec::with_capacity(observed.len());
    for (file, symbol, finding) in &observed {
        if !baseline.contains(&(file.as_str(), symbol.as_str())) {
            unexpected.push(format!("({file:?}, {symbol:?}) -> {}", finding.format_diagnostic()));
        }
    }

    let mut stale = Vec::with_capacity(RATCHETED_PREEXISTING_OFFENDERS.len());
    for &(file, symbol) in RATCHETED_PREEXISTING_OFFENDERS {
        if !observed_keys.contains(&(file.to_owned(), symbol.to_owned())) {
            stale.push(format!("({file:?}, {symbol:?})"));
        }
    }

    assert!(
        unexpected.is_empty(),
        "[{SELF_REFERENTIAL_PUBKEY_VERIFY_RULE}] new self-referential public-key verification finding(s):\n{}",
        unexpected.join("\n")
    );
    assert!(
        stale.is_empty(),
        "[{SELF_REFERENTIAL_PUBKEY_VERIFY_RULE}] stale baseline entries must be removed (downward ratchet):\n{}",
        stale.join("\n")
    );
}
