//! GF(256) Shamir KEK splitting and reconstruction tests.

#[test]
fn gf256_field_inverses_and_arithmetic_exhaustive() {
    assert_eq!(crate::shamir::field::Gf256(0).inv().0, 0);
    for a in 1..=255_u8 {
        let inv = crate::shamir::field::Gf256(a).inv().0;
        assert_eq!(crate::shamir::field::Gf256(a).mul(crate::shamir::field::Gf256(inv)).0, 1, "a={a}, inv={inv}");
        assert_eq!(crate::shamir::field::Gf256(a).div(crate::shamir::field::Gf256(a)).0, 1, "a={a}");
    }
    // Verify known AES GF(256) test vector: 0x57 * 0x83 == 0xc1.
    assert_eq!(crate::shamir::field::Gf256(0x57).mul(crate::shamir::field::Gf256(0x83)).0, 0xc1);
    assert_eq!(crate::shamir::field::Gf256(0xc1).div(crate::shamir::field::Gf256(0x83)).0, 0x57);
}

fn assert_share_json_and_redaction(share: &crate::KekShare) {
    let share_json = serde_json::to_string(share).expect("serialize share");
    let roundtrip: crate::KekShare = serde_json::from_str(&share_json).expect("deserialize share");
    assert_eq!(&roundtrip, share);
    let debug_str = alloc::format!("{share:?}");
    assert!(debug_str.contains("[REDACTED]"));
    let payload_hex = crate::identity::encoding::encode_lower_hex(&share.payload);
    assert!(!debug_str.contains(&payload_hex));
    let mut bad_json_val: serde_json::Value = serde_json::from_str(&share_json).expect("value");
    bad_json_val["rogue_field"] = serde_json::json!(true);
    assert!(serde_json::from_value::<crate::KekShare>(bad_json_val).is_err());
}

fn assert_shamir_fail_closed_cases(kek: &[u8; 32], entropy: &[u8; 32], shares: &[crate::KekShare]) {
    assert!(matches!(
        crate::combine_kek(&shares[..1]),
        Err(crate::ThresholdError::InsufficientShares {
            required: 2,
            provided: 1
        })
    ));
    assert!(matches!(
        crate::combine_kek(&[shares[0].clone(), shares[0].clone()]),
        Err(crate::ThresholdError::DuplicateShareIndex(1))
    ));

    let mut tampered = shares[1].clone();
    tampered.payload[15] ^= 0x01;
    assert_eq!(
        crate::combine_kek(&[shares[0].clone(), tampered.clone()]),
        Err(crate::ThresholdError::CommitmentMismatch)
    );
    assert_eq!(
        crate::combine_kek(&[shares[0].clone(), shares[2].clone(), tampered]),
        Err(crate::ThresholdError::CommitmentMismatch)
    );

    let two_of_three = crate::SplitScheme {
        threshold_k: 2,
        total_n: 3,
    };
    let other_shares = crate::split_kek(&[0x99_u8; 32], two_of_three, entropy).expect("split other");
    assert!(matches!(
        crate::combine_kek(&[shares[0].clone(), other_shares[1].clone()]),
        Err(crate::ThresholdError::InconsistentShareSet(_))
    ));
    assert!(matches!(
        crate::split_kek(
            kek,
            crate::SplitScheme {
                threshold_k: 1,
                total_n: 3
            },
            entropy
        ),
        Err(crate::ThresholdError::InvalidParameters(_))
    ));
    assert!(matches!(
        crate::split_kek(
            kek,
            crate::SplitScheme {
                threshold_k: 4,
                total_n: 3
            },
            entropy
        ),
        Err(crate::ThresholdError::InvalidParameters(_))
    ));
    assert!(matches!(
        crate::split_kek(kek, two_of_three, &entropy[..31]),
        Err(crate::ThresholdError::InsufficientEntropy {
            required: 32,
            provided: 31
        })
    ));
}

#[test]
fn shamir_2_of_3_kek_split_combine_and_fail_closed_security() {
    let mut kek = [0_u8; 32];
    for (idx, slot) in kek.iter_mut().enumerate() {
        *slot = u8::try_from(idx.wrapping_mul(7).wrapping_add(0x23) & 0xff).expect("u8");
    }
    let entropy: [u8; 32] = [
        0x19, 0x84, 0x00, 0xf2, 0x3b, 0xa7, 0x55, 0xee, 0x01, 0x9c, 0x44, 0xd1, 0x7a, 0x62, 0xbc, 0x08, 0xfe, 0x11,
        0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
    ];

    let shares = crate::split_kek(
        &kek,
        crate::SplitScheme {
            threshold_k: 2,
            total_n: 3,
        },
        &entropy,
    )
    .expect("split 2-of-3");
    assert_eq!(shares.len(), 3);
    assert_eq!((shares[0].index, shares[1].index, shares[2].index), (1, 2, 3));

    for pair in [
        [shares[0].clone(), shares[1].clone()],
        [shares[0].clone(), shares[2].clone()],
        [shares[1].clone(), shares[2].clone()],
        [shares[2].clone(), shares[0].clone()],
    ] {
        assert_eq!(*crate::combine_kek(&pair).expect("combine pair"), kek);
    }
    assert_eq!(*crate::combine_kek(&shares).expect("combine all 3"), kek);

    assert_share_json_and_redaction(&shares[0]);
    assert_shamir_fail_closed_cases(&kek, &entropy, &shares);

    let entropy_3_of_5 = [0x5a_u8; 64];
    let shares_5 = crate::split_kek(
        &kek,
        crate::SplitScheme {
            threshold_k: 3,
            total_n: 5,
        },
        &entropy_3_of_5,
    )
    .expect("split 3-of-5");
    assert_eq!(shares_5.len(), 5);
    assert!(matches!(
        crate::combine_kek(&shares_5[..2]),
        Err(crate::ThresholdError::InsufficientShares {
            required: 3,
            provided: 2
        })
    ));
    let rec_5 =
        crate::combine_kek(&[shares_5[0].clone(), shares_5[2].clone(), shares_5[4].clone()]).expect("combine 3-of-5");
    assert_eq!(*rec_5, kek);
}
