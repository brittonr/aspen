const NAMES: [&str; 3] = ["node-a", "node-b", "node-c"];

fn entry(secret: &[u8; 32]) -> super::published::Entry {
    let bytes = *iroh::SecretKey::from_bytes(secret).public().as_bytes();
    super::published::Entry {
        bytes,
        hex: hex::encode(bytes),
    }
}

/// The manifest the OnixOS runner publishes for the test campaign's secrets.
fn manifest() -> super::published::Manifest {
    let shared = [
        (super::published::OPERATOR_SLOT.to_owned(), entry(&super::super::cohorttests::OPERATOR)),
        (super::published::CLIENT_SLOT.to_owned(), entry(&super::super::cohorttests::CLIENT)),
    ];
    let nodes = NAMES.map(|name| {
        let slots = [
            (super::published::PROBE_SLOT.to_owned(), entry(&super::super::cohorttests::probe(name))),
            (super::published::TRANSPORT_SLOT.to_owned(), entry(&super::super::cohorttests::transport(name))),
        ];
        (name.to_owned(), slots.into_iter().collect())
    });
    super::published::Manifest {
        schema: super::published::MANIFEST_SCHEMA.into(),
        algorithm: "ed25519".into(),
        shared: shared.into_iter().collect(),
        nodes: nodes.into_iter().collect(),
    }
}

fn probe_public(name: &str) -> String {
    super::super::cohorttests::public(&super::super::cohorttests::probe(name))
}

fn public_probe(name: &str) -> crate::live_reliability::authority::ProbeKeyFile {
    let document = crate::live_reliability::authority::PublicProbeKey::new(&probe_public(name));
    crate::live_reliability::authority::ProbeKeyFile::Public(document)
}

#[derive(Clone, Copy)]
struct ClientRootSpec<'a> {
    label: &'a str,
    grant_of: &'a str,
}

fn client_root(
    spec: ClientRootSpec<'_>,
    probe: crate::live_reliability::authority::ProbeKey,
) -> crate::failures::Result<(crate::test_support::ProcessWorkspace, crate::node_state::DirectoryRoot)> {
    let now = crate::live_reliability::authority::wall_clock_ms()?;
    let lowered = super::lower(&super::super::cohorttests::cohort(), &super::super::cohorttests::keys(), now)?;
    let (workspace, root) = super::super::cohorttests::root(spec.label);
    crate::live_reliability::authority::provision(&root, crate::live_reliability::authority::ProvisionInput {
        operator_secret: super::super::cohorttests::OPERATOR,
        policy: lowered.policy.clone(),
        grant: lowered.grants[spec.grant_of].clone(),
        probe,
    })?;
    Ok((workspace, root))
}

// r[verify molten.testing.live_reliability_authority]
#[test]
fn published_manifest_admits_every_member_and_held_secret() {
    let admitted = super::published::admit(&manifest()).unwrap();
    assert_eq!(admitted, super::super::cohorttests::keys());
    for name in NAMES {
        let member = &admitted.members[name];
        super::published::require_held(&member.probe, &super::super::cohorttests::probe(name)).unwrap();
        super::published::require_held(&member.transport, &super::super::cohorttests::transport(name)).unwrap();
    }
    super::published::require_held(&admitted.operator, &super::super::cohorttests::OPERATOR).unwrap();
    super::published::require_held(&admitted.client, &super::super::cohorttests::CLIENT).unwrap();
}

#[test]
fn malformed_manifests_and_foreign_secrets_are_denied() {
    let mut schema = manifest();
    schema.schema = "onixos.live-public-keys.v0".into();
    let mut algorithm = manifest();
    algorithm.algorithm = "x25519".into();
    let mut spelling = manifest();
    let client = entry(&super::super::cohorttests::CLIENT).hex;
    spelling.shared.get_mut(super::published::OPERATOR_SLOT).unwrap().hex = client;
    let mut transportless = manifest();
    transportless.nodes.get_mut("node-b").unwrap().remove(super::published::TRANSPORT_SLOT);
    let mut clientless = manifest();
    clientless.shared.remove(super::published::CLIENT_SLOT);
    for denied in [schema, algorithm, spelling, transportless, clientless] {
        assert!(super::published::admit(&denied).is_err());
    }
    let admitted = super::published::admit(&manifest()).unwrap();
    let foreign = super::super::cohorttests::probe("node-b");
    assert!(super::published::require_held(&admitted.members["node-a"].probe, &foreign).is_err());
    assert!(super::published::require_held(&admitted.operator, &super::super::cohorttests::CLIENT).is_err());
}

// r[verify molten.testing.live_reliability_client_root]
#[test]
fn client_root_provisions_from_the_probe_public_key_without_its_secret() {
    let input = crate::live_reliability::authority::ProbeKey::admit(public_probe("node-a")).unwrap();
    let (_workspace, root) = client_root(
        ClientRootSpec {
            label: "published-client-root",
            grant_of: "node-a",
        },
        input,
    )
    .unwrap();
    let grant = crate::live_reliability::authority::load(&root).unwrap();
    assert_eq!(grant.probe_public_key(), probe_public("node-a"));
    // A client root verifies probes but holds nothing that could sign one.
    assert!(crate::live_reliability::authority::load_probe_key(&root, &grant).is_err());
}

#[test]
fn client_root_probe_input_is_fail_closed() {
    let foreign = crate::live_reliability::authority::ProbeKey::admit(public_probe("node-b")).unwrap();
    assert!(
        client_root(
            ClientRootSpec {
                label: "published-foreign-probe",
                grant_of: "node-a"
            },
            foreign
        )
        .is_err()
    );
    let mut schema = crate::live_reliability::authority::PublicProbeKey::new(&probe_public("node-a"));
    schema.schema = "molten.live-probe-public-key.v0".into();
    let mut malformed = crate::live_reliability::authority::PublicProbeKey::new(&probe_public("node-a"));
    malformed.public_key = "not-a-key".into();
    for denied in [schema, malformed] {
        let file = crate::live_reliability::authority::ProbeKeyFile::Public(denied);
        assert!(crate::live_reliability::authority::ProbeKey::admit(file).is_err());
    }
    let short = serde_json::json!([1, 2, 3]);
    assert!(serde_json::from_value::<crate::live_reliability::authority::ProbeKeyFile>(short).is_err());
    let extra = serde_json::json!({
        "schema": crate::live_reliability::authority::PUBLIC_PROBE_KEY_SCHEMA,
        "public_key": probe_public("node-a"),
        "secret": super::super::cohorttests::probe("node-a"),
    });
    assert!(serde_json::from_value::<crate::live_reliability::authority::ProbeKeyFile>(extra).is_err());
}
