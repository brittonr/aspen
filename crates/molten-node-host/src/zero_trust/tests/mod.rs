//! Unit, parity, and live loopback `AF_UNIX` tests for host-side Zero-Trust & Continuity adapters
//! wired directly to `molten-capability-authority-core`, `molten-retention-core`,
//! `molten-service-fsm-core`, and `molten-vault-core`.

mod breakglass;
mod containment;
mod fixtures;
mod gcholds;
mod parity;
mod unixipc;

pub(super) const REF_A: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
pub(super) const REF_B: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
pub(super) const REF_C: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
pub(super) const REF_D: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
pub(super) const REF_E: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
pub(super) const REF_F: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";

pub(super) fn cref(raw: &str) -> molten_preserves_core::identity::ContentRef {
    molten_preserves_core::identity::ContentRef::parse(raw).expect("valid blake3 content ref")
}

pub(super) fn hex_32(bytes: &[u8; 32]) -> String {
    const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(char::from(HEX_LOWER[usize::from(b >> 4)]));
        out.push(char::from(HEX_LOWER[usize::from(b & 0x0f)]));
    }
    out
}

pub(super) fn b3_seed(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}
