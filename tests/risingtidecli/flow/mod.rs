mod matrix;
mod promote;
mod receipts;
mod sched;

#[test]
fn end_to_end_emit_matrix_schedule_and_promote_check_cli() -> super::TestResult {
    let tmp = tempfile::tempdir()?;
    let state_root = tmp.path().join("aspen-state");
    let state_str = super::utf8_str(&state_root)?;
    let candidate_gen = super::gen_hex("fleet-gen-2026-12-20");

    let (signer_pubkey, vm_receipt_file) = receipts::seed_initial(&state_root, state_str, &candidate_gen)?;
    promote::verify_transitions(state_str, &candidate_gen, &signer_pubkey)?;
    matrix::verify_env_trust_and_table(state_str, &candidate_gen, &signer_pubkey)?;
    sched::verify_claim_fencing(state_str)?;
    super::waiver::verify_tampered_receipt_denied(&vm_receipt_file, state_str, &candidate_gen, &signer_pubkey)?;
    super::waiver::verify_break_glass_flow(tmp.path(), state_str, &candidate_gen, &signer_pubkey)
}
