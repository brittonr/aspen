//! Workspace CI gate enforcing `self_referential_pubkey_verification` across Aspen `crates/` and
//! `src/` with a strict downward-ratcheted baseline for any pre-existing offenders.
// r[impl molten.trust.octet_ban_self_referential_pubkey_verify]
// r[verify molten.trust.octet_ban_self_referential_pubkey_verify]

use std::collections::BTreeSet;
use std::path::PathBuf;

use molten_octet::SELF_REFERENTIAL_PUBKEY_VERIFY_RULE;
use molten_octet::SelfReferentialPubkeyFinding;
use molten_octet::scan_directory_for_self_referential_pubkey;

/// Pre-existing offenders in `crates/` and `src/` ratcheted down to zero as Wave 2 migrates legacy
/// callers onto `PinnedTrustRoot` + `noble_admit_core`.
///
/// Format: `"(file, symbol)"`. Any finding NOT in this set fails CI; any entry in this set that no
/// longer fires ALSO fails CI so the baseline can only shrink, never stay stale.
const RATCHETED_PREEXISTING_OFFENDERS: &[(&str, &str)] = &[(
    "crates/molten-evidence-proof-core/src/rising_tide/receipt.rs",
    "RisingTideReceipt::verify_signature",
)];

#[test]
fn workspace_crates_and_src_enforce_self_referential_pubkey_verification_gate() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.join("../..");
    let Ok(crates_dir) =
        cap_std::fs::Dir::open_ambient_dir(workspace_root.join("crates"), cap_std::ambient_authority())
    else {
        // Sandboxed single-crate Nix builds only mount `crates/molten-octet`.
        return;
    };
    let Ok(src_dir) = cap_std::fs::Dir::open_ambient_dir(workspace_root.join("src"), cap_std::ambient_authority())
    else {
        return;
    };

    let crates_report = scan_directory_for_self_referential_pubkey(&crates_dir).expect("scan crates/");
    let src_report = scan_directory_for_self_referential_pubkey(&src_dir).expect("scan src/");
    assert!(crates_report.files_scanned > 50, "expected full crates/ workspace scan");
    assert!(src_report.files_scanned > 20, "expected full src/ workspace scan");

    let mut observed: Vec<(String, String, SelfReferentialPubkeyFinding)> = Vec::new();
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

    let mut unexpected = Vec::new();
    for (file, symbol, finding) in &observed {
        if !baseline.contains(&(file.as_str(), symbol.as_str())) {
            unexpected.push(format!("({file:?}, {symbol:?}) -> {}", finding.format_diagnostic()));
        }
    }

    let mut stale = Vec::new();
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
