//! Unit tests for `RisingTideReceipt` `kamacite-preserves-packed-canonical-v2` `vein_envelope`
//! round-trip and fail-closed verification.
// r[verify molten.preserves.kamacite_envelope_canonical_v2]
// r[verify molten.preserves.mantle_coord_and_rising_tide_envelopes]

use super::*;

#[test]
fn rising_tide_receipt_envelope_round_trips_and_verifies_against_pinned_key() {
    let trusted = test_signing_key(0x11);
    let attacker = test_signing_key(0x22);
    let receipt = make_signed_receipt(&trusted, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "19bf53723",
        host: "aspen1",
        generation: &test_gen_hex("gen-1"),
        provenance_class: RisingTideProvenanceClass::CrossHostLive,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1_700_000_000,
        ttl_secs: 3_600,
    });

    let env = encode_rising_tide_receipt_envelope(&receipt).expect("encode receipt envelope");
    let (decoded, dec_env) =
        decode_and_verify_rising_tide_receipt_envelope(env.canonical_bytes(), &trusted.verifying_key())
            .expect("verify under pinned key");
    assert_eq!(decoded, receipt);
    assert_eq!(dec_env.envelope_digest(), env.envelope_digest());

    // Self-signed attacker receipt fails closed against trusted key.
    let attacker_receipt = make_signed_receipt(&attacker, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "19bf53723",
        host: "aspen1",
        generation: &test_gen_hex("gen-1"),
        provenance_class: RisingTideProvenanceClass::CrossHostLive,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1_700_000_000,
        ttl_secs: 3_600,
    });
    let attacker_env = encode_rising_tide_receipt_envelope(&attacker_receipt).expect("encode attacker envelope");
    assert!(matches!(
        decode_and_verify_rising_tide_receipt_envelope(attacker_env.canonical_bytes(), &trusted.verifying_key()),
        Err(RisingTideError::UntrustedSigner(_))
    ));

    // Mutated envelope payload bytes fail closed.
    let mut mutated = env.to_canonical_bytes();
    let pos = mutated.windows(6).position(|window| window == b"aspen1").expect("locate host");
    mutated[pos + 5] = b'9';
    assert!(decode_and_verify_rising_tide_receipt_envelope(&mutated, &trusted.verifying_key()).is_err());

    // Trailing byte fails closed.
    let mut trailing = env.to_canonical_bytes();
    trailing.push(0x00);
    assert!(decode_rising_tide_receipt_envelope(&trailing).is_err());
}
