//! The fixture cohort's independent key source and campaign selections: its exported environment
//! declaration (each member's probe key and the controller's client key) and the admitted
//! selection each generated run retains, as `molten reliability campaign` writes it.

#![cfg(test)]

type Site = super::super::content::contentfixtures::Site;

/// The fixture cohort's run id every member grant admits.
pub(crate) const COHORT_RUN: &str = "molten-raft-cohort-cli-harness-lan";
/// The committed declaration the CLI harness authenticates fixture bundles against, relative to
/// [`super::content::contentfixtures::COMMITTED`].
pub(crate) const DECLARATION_FILE: &str = "cli-harness-lan.environment.json";

/// The campaign controller's client key, which signs every fixture request.
pub(crate) fn client_key() -> iroh::SecretKey {
    iroh::SecretKey::from_bytes(&[111; 32])
}

/// The fixture cohort's exported environment declaration in `environment`: each member at its
/// address with its probe key, and the controller's client key.
pub(crate) fn declaration_document(environment: &str) -> serde_json::Value {
    let hosts = crate::live_reliability::intake::fixture::NODES.map(|(node, address)| {
        let probe = crate::live_reliability::intake::fixture::probe_key(node).public().to_string();
        serde_json::json!({"member":node,"node_id":node,"address":address,"peer_port":7400,"client_port":7600,
            "public_port":7500,"probe_public_key":probe})
    });
    serde_json::json!({"schema":crate::fabric_consistency::raft::source::DECLARATION_SCHEMA,
        "environment":environment,"algorithm_profile":"raft","profile_version":"live-raft-static-v1",
        "implementation_id":"live-raft-static-v1","voters":3,"hosts":hosts,
        "topology":{"controller_client_public_key":client_key().public().to_string()}})
}

pub(crate) fn declaration(environment: &str) -> super::super::bundle::Declaration {
    crate::fabric_consistency::raft::source::parse_declaration(&declaration_document(environment))
        .expect("fixture declaration")
}

/// The committed declaration file and its bytes, the fixture environment's declaration.
pub(crate) fn committed_declaration() -> (&'static str, Vec<u8>) {
    let document = declaration_document(super::super::content::contentfixtures::ENVIRONMENT);
    (DECLARATION_FILE, serde_json::to_vec_pretty(&document).expect("declaration json"))
}

/// The admitted selection of run `run_id` at `site` whose scenario is `scenario`, retained as the
/// campaign writes it.
pub(crate) fn selection(run_id: &str, site: &Site, scenario: serde_json::Value) -> Vec<u8> {
    let reference = crate::live_reliability::intake::fixture::reference;
    let hosts = crate::live_reliability::intake::fixture::NODES.iter().zip(1_u8..).map(|((node, address), index)| {
        serde_json::json!({"node":node,"ssh":format!("root@{address}"),"peer_address":address,
            "endpoint":crate::live_reliability::intake::fixture::endpoint(address),
            "unit":"molten-coordination.service","service_user":"molten","state_root":"/var/lib/molten",
            "authority_root":format!("/run/molten-controller/authority/{node}"),
            "readiness_admission":"/run/molten-artifacts/authority/readiness-admission.json",
            "vm":{"host":format!("host-{node}"),"ssh":format!("root@10.0.0.{index}"),
                "unit":format!("cloud-hypervisor-{node}.service")}})
    });
    let checker = reference("checker image");
    let selection = serde_json::json!({"schema":super::super::config::SCHEMA,"run_id":run_id,"environment":site.environment,
        "aspen_rev":super::super::content::contentfixtures::REV,"production_admission":super::super::DENIAL_MODE,
        "cohort_run_id":COHORT_RUN,"controller_address":"192.168.1.254","source_binding_ref":site.binding,
        "build_ref":"/nix/store/molten-startup-source-binding","product_executable":reference("molten executable"),
        "molten":"/run/current-system/sw/bin/molten","client_key":"/run/molten-controller/client.key",
        "peer_ports":[7400,7600],"profile":crate::live_reliability::intake::fixture::register(),
        "hosts":hosts.collect::<Vec<_>>(),"checker_id":"chaoscontrol-native",
        "checker":{"executable":"/nix/store/semantic-history-contract/bin/semantic-history-contract",
            "executable_blake3":checker,"checker_ref":checker,"timeout_ms":20_000,"max_bytes":1_048_576},
        "identities":crate::live_reliability::intake::fixture::Scenario::restart().operator.identities,
        "timing":{"request_deadline_ms":2_000,"probe_interval_ms":250,"reboot_return_ms":60_000},
        "scenario":scenario});
    let typed: super::super::config::Selection = serde_json::from_value(selection).expect("fixture selection");
    super::super::config::admit(typed.clone()).expect("admitted fixture selection");
    let bytes = serde_json::to_vec_pretty(&typed).expect("selection json");
    debug_assert_eq!(typed.run_id, run_id);
    debug_assert!(!bytes.is_empty());
    bytes
}
