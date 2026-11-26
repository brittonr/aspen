//! Decimal rendering of packed integers wider than any machine integer.

use molten_preserves_core::model::signed::*;

use crate::wire::*;

fn integer(bytes: &[u8]) -> PackedInteger {
    PackedInteger::from_be_bytes(bytes).expect("minimal integer")
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn integers_beyond_128_bits_render_in_decimal() {
    let two_pow_128 = [&[0x01_u8][..], &[0_u8; 16]].concat();
    assert_eq!(integer_decimal(&integer(&two_pow_128)), "340282366920938463463374607431768211456");
    let minus_two_pow_128 = [&[0xff_u8][..], &[0_u8; 16]].concat();
    assert_eq!(integer_decimal(&integer(&minus_two_pow_128)), "-340282366920938463463374607431768211456");
    let minus_two_pow_128_minus_one = [&[0xfe_u8][..], &[0xff_u8; 16]].concat();
    assert_eq!(integer_decimal(&integer(&minus_two_pow_128_minus_one)), "-340282366920938463463374607431768211457");
    assert_eq!(integer_decimal(&integer(&[0x80])), "-128");
    assert_eq!(integer_decimal(&integer(&[])), "0");
}
