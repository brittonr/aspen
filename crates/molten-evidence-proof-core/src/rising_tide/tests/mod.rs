use super::*;

mod breakglass;
mod envelopes;
mod matrix;
mod policy;
mod promotion;
mod receipt;
mod schedule;

fn test_signing_key(seed_byte: u8) -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[seed_byte; 32])
}

fn test_gen_hex(label: &str) -> alloc::string::String {
    alloc::string::String::from(blake3::hash(label.as_bytes()).to_hex().as_str())
}

fn make_signed_receipt(
    key: &ed25519_dalek::SigningKey,
    repo: &str,
    git_rev: &str,
    host: &str,
    generation: &str,
    provenance_class: RisingTideProvenanceClass,
    status: RisingTideStatus,
    recorded_at_unix_secs: u64,
    ttl_secs: u64,
) -> RisingTideReceipt {
    let mut receipt = RisingTideReceipt {
        schema: alloc::string::String::from(RISING_TIDE_RECEIPT_SCHEMA),
        repo: alloc::string::String::from(repo),
        git_rev: alloc::string::String::from(git_rev),
        host: alloc::string::String::from(host),
        arch: alloc::string::String::from("x86_64-linux"),
        generation_blake3: alloc::string::String::from(generation),
        provenance_class,
        status,
        profile: Some(alloc::string::String::from("aspen-rising-tide-v1")),
        replay_digest_blake3: Some(test_gen_hex("replay-digest")),
        guest_image_closure_digest: Some(test_gen_hex("guest-closure")),
        non_claims: alloc::vec![alloc::string::String::from("does not claim WAN multi-region failover")],
        recorded_at_unix_secs,
        fabric_logical_tick: 42,
        ttl_secs,
        signer_key_id: alloc::string::String::new(),
        signature_hex: alloc::string::String::new(),
    };
    receipt.sign_with_key(key).expect("sign valid receipt");
    receipt
}
