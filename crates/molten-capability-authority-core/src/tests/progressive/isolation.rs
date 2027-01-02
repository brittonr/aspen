//! Positive and negative tests for non-interconvertible verified trust anchors and
//! domain-separated wire tokens.
// r[verify molten.authority.trust_domain_isolation]

use crate::isolation::*;

const ROOT_A: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const KEYRING_A: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const CA_A: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const ROOT_B: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const KEYRING_B: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
const CA_B: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";
const BINDING_REF: &str = "blake3:7777777777777777777777777777777777777777777777777777777777777777";
const POLICY_REF: &str = "blake3:8888888888888888888888888888888888888888888888888888888888888888";
const BUNDLE_REF: &str = "blake3:9999999999999999999999999999999999999999999999999999999999999999";
const SUBJECT_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NONCE_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

struct DevAnchorSpec<'a> {
    cluster_id: &'a str,
    state_root_ref: &'a str,
    keyring_ref: &'a str,
    ca_key_ref: &'a str,
}

struct ProdAnchorSpec<'a> {
    cluster_id: &'a str,
    ca_key_ref: &'a str,
}

fn sample_dev_anchor(spec: DevAnchorSpec<'_>) -> DevTrustAnchor {
    DevEphemeralCa::verify_and_mint(&DevEphemeralAnchorInput {
        cluster_id: spec.cluster_id,
        state_root_ref: spec.state_root_ref,
        keyring_ref: spec.keyring_ref,
        listener_addr: "127.0.0.1:19401",
        ca_key_ref: spec.ca_key_ref,
    })
    .expect("valid dev anchor")
}

fn sample_prod_anchor(spec: ProdAnchorSpec<'_>) -> ProductionTrustAnchor {
    ProductionTrustLoader::verify_and_mint(&ProductionAnchorInput {
        cluster_id: spec.cluster_id,
        source_binding_ref: BINDING_REF,
        committed_policy_ref: POLICY_REF,
        trust_bundle_ref: BUNDLE_REF,
        ca_key_ref: spec.ca_key_ref,
        is_signed_source_verified: true,
    })
    .expect("valid prod anchor")
}

#[test]
fn dev_and_prod_anchors_admit_own_domain_and_record_trust_labels() {
    let dev = sample_dev_anchor(DevAnchorSpec {
        cluster_id: "dev-cluster-a",
        state_root_ref: ROOT_A,
        keyring_ref: KEYRING_A,
        ca_key_ref: CA_A,
    });
    let prod = sample_prod_anchor(ProdAnchorSpec {
        cluster_id: "prod-cluster-a",
        ca_key_ref: CA_A,
    });

    assert_eq!(dev.wire_domain(), DEV_TRUST_WIRE_DOMAIN);
    assert_eq!(prod.wire_domain(), PRODUCTION_TRUST_WIRE_DOMAIN);
    assert_ne!(dev.anchor_ref(), prod.anchor_ref());

    let issue = TrustTokenIssueInput {
        subject_ref: SUBJECT_REF,
        scope: "actor/deploy",
        nonce_ref: NONCE_REF,
        expires_at_secs: 2_000,
    };
    let req = TrustAdmissionRequest {
        expected_subject_ref: SUBJECT_REF,
        required_scope: "actor/deploy",
        now_secs: 1_500,
    };

    let dev_wire = dev.issue_wire_token(&issue).expect("issue dev wire token");
    assert!(dev_wire.starts_with(DEV_TRUST_WIRE_PREFIX));
    let dev_receipt = admit_dev_wire_token(&dev, &dev_wire, &req).expect("admit dev token");
    assert_eq!(dev_receipt.receipt_schema, DEV_EPHEMERAL_RECEIPT_SCHEMA);
    assert_eq!(dev_receipt.trust_label, DEV_RECEIPT_TRUST_LABEL);
    assert_eq!(dev_receipt.cluster_id, "dev-cluster-a");

    let prod_wire = prod.issue_wire_token(&issue).expect("issue prod wire token");
    assert!(prod_wire.starts_with(PRODUCTION_TRUST_WIRE_PREFIX));
    let prod_receipt = admit_production_wire_token(&prod, &prod_wire, &req).expect("admit prod token");
    assert_eq!(prod_receipt.trust_label, PRODUCTION_RECEIPT_TRUST_LABEL);
    assert_eq!(prod_receipt.source_binding_ref, BINDING_REF);
    assert_eq!(prod_receipt.committed_policy_ref, POLICY_REF);
}

#[test]
fn cross_domain_and_cross_cluster_wire_tokens_deny_fail_closed() {
    let dev_a = sample_dev_anchor(DevAnchorSpec {
        cluster_id: "dev-cluster-a",
        state_root_ref: ROOT_A,
        keyring_ref: KEYRING_A,
        ca_key_ref: CA_A,
    });
    let dev_b = sample_dev_anchor(DevAnchorSpec {
        cluster_id: "dev-cluster-b",
        state_root_ref: ROOT_B,
        keyring_ref: KEYRING_B,
        ca_key_ref: CA_B,
    });
    let dev_same_slug = sample_dev_anchor(DevAnchorSpec {
        cluster_id: "dev-cluster-a",
        state_root_ref: ROOT_B,
        keyring_ref: KEYRING_B,
        ca_key_ref: CA_B,
    });
    let prod_a = sample_prod_anchor(ProdAnchorSpec {
        cluster_id: "dev-cluster-a",
        ca_key_ref: CA_A,
    });
    let prod_b = sample_prod_anchor(ProdAnchorSpec {
        cluster_id: "prod-cluster-b",
        ca_key_ref: CA_B,
    });

    let issue = TrustTokenIssueInput {
        subject_ref: SUBJECT_REF,
        scope: "dataspace/write",
        nonce_ref: NONCE_REF,
        expires_at_secs: 5_000,
    };
    let req = TrustAdmissionRequest {
        expected_subject_ref: SUBJECT_REF,
        required_scope: "dataspace/write",
        now_secs: 4_000,
    };

    let dev_token = dev_a.issue_wire_token(&issue).expect("dev token");
    let prod_token = prod_a.issue_wire_token(&issue).expect("prod token");

    assert_eq!(
        admit_production_wire_token(&prod_a, &dev_token, &req),
        Err(TrustDomainDenial::CrossDomainWireToken {
            expected_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
            actual_domain: DEV_TRUST_WIRE_DOMAIN,
        })
    );
    assert_eq!(
        admit_dev_wire_token(&dev_a, &prod_token, &req),
        Err(TrustDomainDenial::CrossDomainWireToken {
            expected_domain: DEV_TRUST_WIRE_DOMAIN,
            actual_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
        })
    );
    assert_eq!(
        admit_dev_wire_token(&dev_b, &dev_token, &req),
        Err(TrustDomainDenial::CrossClusterWireToken {
            expected_cluster_id: String::from("dev-cluster-b"),
            actual_cluster_id: String::from("dev-cluster-a"),
        })
    );
    assert_eq!(
        admit_dev_wire_token(&dev_same_slug, &dev_token, &req),
        Err(TrustDomainDenial::DigestVerificationFailed)
    );
    assert_eq!(
        admit_production_wire_token(&prod_b, &prod_token, &req),
        Err(TrustDomainDenial::CrossClusterWireToken {
            expected_cluster_id: String::from("prod-cluster-b"),
            actual_cluster_id: String::from("dev-cluster-a"),
        })
    );
}

#[test]
fn unsigned_production_source_and_non_loopback_dev_listener_deny_fail_closed() {
    let unsigned_prod = ProductionTrustLoader::verify_and_mint(&ProductionAnchorInput {
        cluster_id: "prod-main",
        source_binding_ref: BINDING_REF,
        committed_policy_ref: POLICY_REF,
        trust_bundle_ref: BUNDLE_REF,
        ca_key_ref: CA_A,
        is_signed_source_verified: false,
    });
    assert_eq!(unsigned_prod, Err(TrustDomainDenial::UnsignedProductionSourceRejected));

    for bad_listener in ["0.0.0.0:19401", "[::]:19401", "10.0.0.4:19401", "127.0.0.1:0", ""] {
        let result = DevEphemeralCa::verify_and_mint(&DevEphemeralAnchorInput {
            cluster_id: "dev-local",
            state_root_ref: ROOT_A,
            keyring_ref: KEYRING_A,
            listener_addr: bad_listener,
            ca_key_ref: CA_A,
        });
        assert_eq!(result, Err(TrustDomainDenial::NonLoopbackDevListener));
    }

    let unisolated = DevEphemeralCa::verify_and_mint(&DevEphemeralAnchorInput {
        cluster_id: "dev-local",
        state_root_ref: ROOT_A,
        keyring_ref: ROOT_A,
        listener_addr: "127.0.0.1:19401",
        ca_key_ref: CA_A,
    });
    assert_eq!(unisolated, Err(TrustDomainDenial::IsolatedDevStorageRequired));
}

#[test]
fn expired_and_wrong_scope_wire_tokens_deny_fail_closed() {
    let prod = sample_prod_anchor(ProdAnchorSpec {
        cluster_id: "prod-main",
        ca_key_ref: CA_A,
    });
    let token = prod
        .issue_wire_token(&TrustTokenIssueInput {
            subject_ref: SUBJECT_REF,
            scope: "raft/write",
            nonce_ref: NONCE_REF,
            expires_at_secs: 1_000,
        })
        .expect("token");

    assert_eq!(
        admit_production_wire_token(&prod, &token, &TrustAdmissionRequest {
            expected_subject_ref: SUBJECT_REF,
            required_scope: "raft/write",
            now_secs: 1_000,
        }),
        Err(TrustDomainDenial::TokenExpired {
            expired_at_secs: 1_000,
            now_secs: 1_000,
        })
    );
    assert_eq!(
        admit_production_wire_token(&prod, &token, &TrustAdmissionRequest {
            expected_subject_ref: SUBJECT_REF,
            required_scope: "raft/admin",
            now_secs: 999,
        }),
        Err(TrustDomainDenial::DigestVerificationFailed)
    );
    assert!(matches!(
        admit_production_wire_token(&prod, "unsigned-garbage", &TrustAdmissionRequest {
            expected_subject_ref: SUBJECT_REF,
            required_scope: "raft/write",
            now_secs: 999,
        }),
        Err(TrustDomainDenial::MalformedWireToken(_))
    ));
}
