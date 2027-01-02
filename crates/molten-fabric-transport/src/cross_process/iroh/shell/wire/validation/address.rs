//! Endpoint locator translation, content digests, and validation errors.

use super::super::*;

fn translate_endpoint_locator(address: &iroh::TransportAddr) -> molten_node_host::error::Result<EndpointLocator> {
    let class = match address {
        iroh::TransportAddr::Ip(_) => EndpointLocatorClass::Ip,
        iroh::TransportAddr::Relay(_) => EndpointLocatorClass::Relay,
        iroh::TransportAddr::Custom(_) => {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "custom Iroh transport addresses are outside the admitted profile",
            ));
        }
        other => {
            let _ = other;
            return Err(molten_node_host::error::Failure::invalid_harness(
                "unknown Iroh transport address is outside the admitted profile",
            ));
        }
    };
    let value = address.to_string();
    debug_assert!(!value.is_empty());
    debug_assert_ne!(class, EndpointLocatorClass::Custom);
    Ok(EndpointLocator { class, value })
}

pub(in crate::cross_process::quic) fn endpoint_locators(
    endpoint_addr: &iroh::EndpointAddr,
) -> molten_node_host::error::Result<Vec<EndpointLocator>> {
    let mut locators = Vec::new();
    for address in &endpoint_addr.addrs {
        if !crate::is_exportable_hint(address) {
            continue;
        }
        if locators.len() >= MAX_ENDPOINT_LOCATORS {
            return Err(molten_node_host::error::Failure::invalid_harness("Iroh endpoint locator count exceeds bound"));
        }
        locators.push(translate_endpoint_locator(address)?);
    }
    Ok(locators)
}

pub(in crate::cross_process::quic) fn endpoint_addr(
    plan: &EndpointDialPlan,
) -> molten_node_host::error::Result<iroh::EndpointAddr> {
    let endpoint_id = plan
        .public_endpoint_identity
        .strip_prefix("iroh:")
        .ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("cross-process endpoint identity must use iroh prefix")
        })?
        .parse::<iroh::EndpointId>()
        .map_err(error)?;
    let mut addresses = Vec::with_capacity(plan.locators.len());
    for locator in &plan.locators {
        let address = match locator.class {
            EndpointLocatorClass::Ip => {
                let address = locator.value.strip_prefix("ip:").ok_or_else(|| {
                    molten_node_host::error::Failure::invalid_harness("cross-process IP locator prefix mismatch")
                })?;
                iroh::TransportAddr::Ip(crate::parse_ip_hint(address)?)
            }
            EndpointLocatorClass::Relay => {
                let relay = locator
                    .value
                    .strip_prefix("relay:")
                    .ok_or_else(|| {
                        molten_node_host::error::Failure::invalid_harness("cross-process relay locator prefix mismatch")
                    })?
                    .parse::<iroh::RelayUrl>()
                    .map_err(error)?;
                iroh::TransportAddr::Relay(relay)
            }
            EndpointLocatorClass::Custom | EndpointLocatorClass::Private => {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "cross-process endpoint contains an unsupported locator class",
                ));
            }
        };
        addresses.push(address);
    }
    debug_assert_eq!(addresses.len(), plan.locators.len());
    debug_assert!(plan.public_endpoint_identity.starts_with("iroh:"));
    Ok(iroh::EndpointAddr::from_parts(endpoint_id, addresses))
}

pub(in crate::cross_process::quic) fn dial_plan_from_descriptor(
    descriptor: &CrossProcessEndpointDescriptor,
) -> EndpointDialPlan {
    EndpointDialPlan {
        descriptor_ref: descriptor.descriptor_ref.clone(),
        public_endpoint_identity: descriptor.public_endpoint_identity.clone(),
        locators: descriptor.locators.clone(),
        profile_id: descriptor.profile_id.clone(),
        protocol_id: descriptor.protocol_id.clone(),
        alpn: descriptor.alpn.clone(),
        service_id: descriptor.service_id.clone(),
        generation: descriptor.generation,
        peer_context_ref: descriptor.expected_peer_context_ref.clone(),
        resources: descriptor.resources.clone(),
    }
}

pub fn frame_ref(request_ref: &str, payload: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(FRAME_DOMAIN.as_bytes());
    hasher.update(request_ref.as_bytes());
    hasher.update(payload);
    format!("blake3:{}", hasher.finalize().to_hex())
}

pub(in crate::cross_process::quic) struct CleanupIdentityRefs<'a> {
    pub(in crate::cross_process::quic) identity_ref: &'a str,
    pub(in crate::cross_process::quic) descriptor_ref: &'a str,
}

pub(in crate::cross_process::quic) fn cleanup_ref(refs: CleanupIdentityRefs<'_>, generation: u64) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(CLEANUP_DOMAIN.as_bytes());
    hasher.update(refs.identity_ref.as_bytes());
    hasher.update(refs.descriptor_ref.as_bytes());
    hasher.update(&generation.to_be_bytes());
    format!("blake3:{}", hasher.finalize().to_hex())
}

pub(in crate::cross_process::quic) fn blake3_ref(bytes: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(bytes).to_hex())
}

pub(in crate::cross_process::quic) fn error(error: impl std::fmt::Display) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("cross-process Iroh transport failed: {error}"))
}

pub(in crate::cross_process::quic) fn validation_error(
    label: &str,
    issues: &impl std::fmt::Debug,
) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} denied: {issues:?}"))
}
