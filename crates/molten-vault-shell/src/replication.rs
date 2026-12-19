//! Multi-node Vault replication, catch-up sync (`/v1/vault/sync` + Iroh `/onix/vault/1`), and
//! autonomous `k`-of-`n` peer-fetched Shamir threshold unseal (`/v1/vault/unseal-share`).
//!
//! Security invariants:
//! - Replicated entries and snapshots carry ONLY envelope-encrypted ciphertexts and metadata; zero
//!   plaintext ever crosses the replication layer.
//! - Autonomous peer unseal verifies every peer share's schema, parameters, index uniqueness, and
//!   BLAKE3 commitment before interpolating `ClusterKek` strictly in zeroized RAM (`zeroize`) with
//!   ZERO raw `kek.key` ever written to disk.

/// Wire request body for `POST /v1/vault/sync` and Iroh `/onix/vault/1` `sync` RPC.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultSyncRequest {
    pub last_applied_index: u64,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_root_blake3: Option<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requester_node: Option<String>,
}

/// Wire request body for `POST /v1/vault/unseal-share` and Iroh `/onix/vault/1` `unseal_share` RPC.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnsealShareRequest {
    pub requester_machine: String,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_commitment_blake3: Option<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured_uki_blake3: Option<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation: Option<u64>,
}

/// Wire response body returned by `POST /v1/vault/unseal-share` and Iroh `/onix/vault/1`
/// `unseal_share` RPC.
///
/// Redacts the share payload in [`core::fmt::Debug`] (via [`molten_vault_core::KekShare`]).
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnsealShareReply {
    pub share: molten_vault_core::KekShare,
    pub provider_node: String,
    pub commitment_blake3: String,
    pub reveal_receipt: molten_vault_core::VaultRevealReceipt,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
}

/// Server-side policy governing `POST /v1/vault/unseal-share` and Iroh `/onix/vault/1`
/// `unseal_share` requests.
#[derive(Clone)]
#[derive(Debug)]
pub struct UnsealPeerConfig {
    pub local_share: molten_vault_core::KekShare,
    pub allowed_machines: std::collections::BTreeSet<String>,
    pub min_generation: Option<u64>,
    pub per_machine_min_generation: std::collections::BTreeMap<String, u64>,
}

impl UnsealPeerConfig {
    /// Construct a fail-closed peer unseal share server configuration from a validated local Shamir
    /// share and explicit machine allowlist.
    ///
    /// # Errors
    /// Returns a diagnostic if the local share or any allowlisted machine slug fails validation.
    pub fn new(
        local_share: molten_vault_core::KekShare,
        allowed_machines: std::collections::BTreeSet<String>,
    ) -> core::result::Result<Self, String> {
        local_share.validate().map_err(|err| format!("invalid local KEK share: {err}"))?;
        for machine in &allowed_machines {
            molten_vault_core::validate_slug("unseal.allowed_machine", machine)
                .map_err(|err| format!("invalid unseal allowlist machine `{machine}`: {err}"))?;
        }
        Ok(Self {
            local_share,
            allowed_machines,
            min_generation: None,
            per_machine_min_generation: std::collections::BTreeMap::new(),
        })
    }

    /// Require a minimum boot/system generation globally across all requesting peers.
    #[must_use]
    pub const fn with_min_generation(mut self, min_gen: u64) -> Self {
        self.min_generation = Some(min_gen);
        self
    }

    /// Require a minimum boot/system generation for one specific `machine`.
    ///
    /// # Errors
    /// Returns a diagnostic if `machine` is not a valid ASCII slug.
    pub fn with_machine_min_generation(
        mut self,
        machine: impl Into<String>,
        min_gen: u64,
    ) -> core::result::Result<Self, String> {
        let name = machine.into();
        molten_vault_core::validate_slug("unseal.machine", &name)
            .map_err(|err| format!("invalid unseal policy machine `{name}`: {err}"))?;
        self.per_machine_min_generation.insert(name, min_gen);
        Ok(self)
    }

    /// Check whether `presented_generation` satisfies configured generation policy for `machine`.
    ///
    /// # Errors
    /// Returns a denial reason code & human diagnostic when a required generation floor is unmet.
    pub fn verify_generation(
        &self,
        machine: &str,
        presented_generation: Option<u64>,
    ) -> core::result::Result<(), (&'static str, String)> {
        let required = match (self.min_generation, self.per_machine_min_generation.get(machine).copied()) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(min_gen) = required else {
            return Ok(());
        };
        match presented_generation {
            None => Err((
                "generation_missing",
                format!("machine `{machine}` must present boot generation >= {min_gen} for peer unseal"),
            )),
            Some(gen_val) if gen_val < min_gen => Err((
                "generation_too_old",
                format!("machine `{machine}` generation {gen_val} is below minimum approved generation {min_gen}"),
            )),
            Some(_) => Ok(()),
        }
    }
}

/// Reachable Vault peer endpoint over direct-LAN HTTP or Iroh ALPN `/onix/vault/1`.
#[derive(Clone)]
#[derive(Debug)]
pub enum VaultPeerEndpoint {
    Http {
        machine: String,
        url: String,
    },
    Iroh {
        machine: String,
        addr: ::iroh::EndpointAddr,
    },
}

impl VaultPeerEndpoint {
    /// Logical machine slug for this peer.
    #[must_use]
    pub fn machine(&self) -> &str {
        match self {
            Self::Http { machine, .. } | Self::Iroh { machine, .. } => machine.as_str(),
        }
    }

    /// Parse a CLI peer specification in either format:
    /// - `http://<host>:<port>` (optionally prefixed with `<machine>=http://...`)
    /// - `iroh://<64-hex-endpoint-id>@<ip>:<port>` (optionally prefixed with
    ///   `<machine>=iroh://...`)
    ///
    /// # Errors
    /// Returns a diagnostic if the URI, endpoint ID, socket address, or machine slug is malformed.
    pub fn parse(raw: &str) -> core::result::Result<Self, String> {
        let trimmed = raw.trim();
        let (explicit_machine, uri) = match trimmed.split_once('=') {
            Some((name, rest)) if !name.contains("://") => (Some(name.trim()), rest.trim()),
            _ => (None, trimmed),
        };
        if let Some(rest) = uri.strip_prefix("iroh://") {
            let (id_raw, addr_raw) = rest
                .split_once('@')
                .ok_or_else(|| format!("iroh peer `{raw}` must have format `iroh://<endpoint_id>@<ip>:<port>`"))?;
            let endpoint_id = id_raw
                .parse::<::iroh::EndpointId>()
                .map_err(|err| format!("invalid Iroh endpoint id `{id_raw}` in `{raw}`: {err}"))?;
            let sock_addr: std::net::SocketAddr =
                addr_raw.parse().map_err(|err| format!("invalid socket address `{addr_raw}` in `{raw}`: {err}"))?;
            let machine = match explicit_machine {
                Some(name) => {
                    molten_vault_core::validate_slug("peer.machine", name)
                        .map_err(|err| format!("invalid peer machine `{name}`: {err}"))?;
                    name.to_owned()
                }
                None => format!("peer-{}", &id_raw[..id_raw.len().min(12)]),
            };
            let addr = ::iroh::EndpointAddr::from_parts(endpoint_id, [::iroh::TransportAddr::Ip(sock_addr)]);
            return Ok(Self::Iroh { machine, addr });
        }
        if uri.starts_with("http://") {
            let _validated = crate::VaultHttpClient::new(uri)?;
            let machine = match explicit_machine {
                Some(name) => {
                    molten_vault_core::validate_slug("peer.machine", name)
                        .map_err(|err| format!("invalid peer machine `{name}`: {err}"))?;
                    name.to_owned()
                }
                None => {
                    let host_part = uri.trim_start_matches("http://").split(':').next().unwrap_or("peer");
                    let sanitized: String = host_part
                        .chars()
                        .map(|c| {
                            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                                c
                            } else {
                                '-'
                            }
                        })
                        .collect();
                    if sanitized.is_empty() || sanitized.starts_with('.') {
                        String::from("http-peer")
                    } else {
                        sanitized
                    }
                }
            };
            return Ok(Self::Http {
                machine,
                url: uri.to_owned(),
            });
        }
        Err(format!(
            "unsupported vault peer endpoint `{raw}` (expected `http://...` or `iroh://<id>@<ip>:<port>`)"
        ))
    }
}

/// Parameters for [`unseal_kek_from_peers`].
pub struct UnsealFromPeersInput<'a> {
    pub local_share_path: &'a std::path::Path,
    pub quorum_k: u8,
    pub requester_machine: &'a str,
    pub measured_uki_blake3: Option<&'a str>,
    pub generation: Option<u64>,
    pub peers: &'a [VaultPeerEndpoint],
    pub iroh_client: Option<&'a crate::VaultIrohClient>,
}

/// Result of autonomous `k`-of-`n` peer-fetched Shamir threshold unseal (KEK kept strictly in
/// zeroized RAM; never written to disk).
#[derive(Debug)]
pub struct UnsealedPeerKek {
    pub kek: molten_vault_core::ClusterKek,
    pub local_share: molten_vault_core::KekShare,
    pub provider_nodes: Vec<String>,
    pub commitment_blake3: String,
    pub rejected_peers: Vec<(String, String)>,
}

/// Reconstruct the 32-byte Cluster KEK strictly in zeroized RAM from this node's single local
/// Shamir share plus `quorum_k - 1` authenticated peer shares fetched over HTTP
/// (`/v1/vault/unseal-share`) or direct-LAN Iroh (`/onix/vault/1`).
///
/// Fails closed if fewer than `quorum_k` verified shares are available, if any accepted share fails
/// BLAKE3 commitment verification, or if `quorum_k` violates `2 <= share.threshold_k <= quorum_k <=
/// share.total_n`. Zero raw KEK bytes are ever written to disk.
///
/// # Errors
/// Returns a human-readable diagnostic on parameter, share-loading, network, quorum, or BLAKE3
/// commitment failure.
pub async fn unseal_kek_from_peers(input: &UnsealFromPeersInput<'_>) -> core::result::Result<UnsealedPeerKek, String> {
    molten_vault_core::validate_slug("requester_machine", input.requester_machine)
        .map_err(|err| format!("invalid requester machine `{}`: {err}", input.requester_machine))?;
    let local_share = crate::persist::load_kek_share_file(input.local_share_path)?;
    if input.quorum_k < molten_vault_core::MIN_THRESHOLD_K {
        return Err(format!("kek peer quorum {} must be >= {}", input.quorum_k, molten_vault_core::MIN_THRESHOLD_K));
    }
    if input.quorum_k < local_share.threshold_k || input.quorum_k > local_share.total_n {
        return Err(format!(
            "kek peer quorum {} is incompatible with local share parameters ({}-of-{})",
            input.quorum_k, local_share.threshold_k, local_share.total_n
        ));
    }

    let expected_commitment_hex = local_share.commitment_hex();
    let expected_commitment_bytes = local_share.commitment_blake3;
    let target_shares = usize::from(input.quorum_k);

    let mut collected = vec![local_share.clone()];
    let mut seen_indices = std::collections::BTreeSet::new();
    seen_indices.insert(local_share.index);
    let mut provider_nodes = Vec::new();
    let mut rejected_peers = Vec::new();

    let req = UnsealShareRequest {
        requester_machine: input.requester_machine.to_owned(),
        expected_commitment_blake3: Some(expected_commitment_hex.clone()),
        measured_uki_blake3: input.measured_uki_blake3.map(ToOwned::to_owned),
        generation: input.generation,
    };

    for peer in input.peers {
        if collected.len() >= target_shares {
            break;
        }
        let fetched = fetch_unseal_share_from_peer(peer, &req, input.iroh_client).await;
        match fetched {
            Ok(reply) => {
                if let Err(err) = reply.share.validate() {
                    rejected_peers.push((peer.machine().to_owned(), format!("invalid share: {err}")));
                    continue;
                }
                if reply.share.threshold_k != local_share.threshold_k || reply.share.total_n != local_share.total_n {
                    rejected_peers.push((
                        peer.machine().to_owned(),
                        format!(
                            "share parameters ({}-of-{}) disagree with local ({}-of-{})",
                            reply.share.threshold_k, reply.share.total_n, local_share.threshold_k, local_share.total_n
                        ),
                    ));
                    continue;
                }
                if reply.share.commitment_blake3 != expected_commitment_bytes
                    || reply.commitment_blake3 != expected_commitment_hex
                {
                    rejected_peers
                        .push((peer.machine().to_owned(), String::from("peer share BLAKE3 commitment mismatch")));
                    continue;
                }
                if !seen_indices.insert(reply.share.index) {
                    rejected_peers.push((
                        peer.machine().to_owned(),
                        format!("duplicate Shamir share index {}", reply.share.index),
                    ));
                    continue;
                }
                provider_nodes.push(reply.provider_node);
                collected.push(reply.share);
            }
            Err(err) => {
                rejected_peers.push((peer.machine().to_owned(), err));
            }
        }
    }

    if collected.len() < target_shares {
        drop(collected);
        return Err(format!(
            "autonomous peer unseal failed: gathered {} of {} required shares (rejected/unreachable peers: {})",
            seen_indices.len(),
            target_shares,
            rejected_peers.len()
        ));
    }

    let kek = molten_vault_core::combine_cluster_kek(&collected)
        .map_err(|err| format!("peer threshold KEK reconstruction failed: {err}"))?;
    drop(collected);

    Ok(UnsealedPeerKek {
        kek,
        local_share,
        provider_nodes,
        commitment_blake3: expected_commitment_hex,
        rejected_peers,
    })
}

async fn fetch_unseal_share_from_peer(
    peer: &VaultPeerEndpoint,
    req: &UnsealShareRequest,
    iroh_client: Option<&crate::VaultIrohClient>,
) -> core::result::Result<UnsealShareReply, String> {
    match peer {
        VaultPeerEndpoint::Http { url, .. } => {
            let client = crate::VaultHttpClient::new(url)?;
            let body = serde_json::to_vec(req).map_err(|err| format!("encode unseal request: {err}"))?;
            let mut headers: Vec<(&str, &str)> = vec![(crate::http::VERIFIED_MACHINE_HEADER, &req.requester_machine)];
            if let Some(ref uki) = req.measured_uki_blake3 {
                headers.push((crate::http::MEASURED_UKI_HEADER, uki.as_str()));
            }
            let reply = client
                .request_json_with_headers(hyper::Method::POST, "/v1/vault/unseal-share", Some(body), &headers)
                .await?;
            if !(200..300).contains(&reply.status) {
                return Err(format!("peer HTTP {}: {}", reply.status, reply.body));
            }
            serde_json::from_value(reply.body).map_err(|err| format!("decode unseal share reply: {err}"))
        }
        VaultPeerEndpoint::Iroh { addr, .. } => {
            let client = iroh_client
                .ok_or_else(|| String::from("Iroh peer configured for unseal without an active VaultIrohClient"))?;
            client.fetch_unseal_share(addr.clone(), req).await
        }
    }
}

/// Summary of replicating one [`molten_vault_core::VaultLogEntry`] to cluster peers.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct QuorumReplicationReport {
    pub entry_index: u64,
    pub total_nodes: usize,
    pub quorum_required: usize,
    pub acked_nodes: usize,
    pub quorum_met: bool,
    pub acked_peers: Vec<String>,
    pub failed_peers: Vec<(String, String)>,
}

/// Replicate a committed [`molten_vault_core::VaultLogEntry`] to all configured peers and compute
/// whether majority quorum (`quorum_size(1 + peers.len())`) succeeded.
///
/// For a 5-node cluster (1 leader + 4 peers), `quorum_required == 3`, so 2 peers can be down while
/// commits continue achieving quorum cleanly.
pub async fn replicate_entry_to_peers(
    entry: &molten_vault_core::VaultLogEntry,
    peers: &[VaultPeerEndpoint],
    iroh_client: Option<&crate::VaultIrohClient>,
) -> QuorumReplicationReport {
    let total_nodes = peers.len().saturating_add(1);
    let quorum_required = molten_vault_core::quorum_size(total_nodes);
    let mut acked_peers = Vec::new();
    let mut failed_peers = Vec::new();

    let payload = serde_json::json!({ "entry": entry });
    for peer in peers {
        let outcome = match peer {
            VaultPeerEndpoint::Http { url, .. } => match crate::VaultHttpClient::new(url) {
                Ok(client) => match client.post_json("/v1/vault/replicate", &payload).await {
                    Ok(reply) if (200..300).contains(&reply.status) => Ok(()),
                    Ok(reply) => Err(format!("HTTP {}: {}", reply.status, reply.body)),
                    Err(err) => Err(err),
                },
                Err(err) => Err(err),
            },
            VaultPeerEndpoint::Iroh { addr, .. } => match iroh_client {
                Some(client) => client.replicate_entry_to_peer(addr.clone(), entry).await.map(|_| ()),
                None => Err(String::from("no VaultIrohClient available for Iroh replication peer")),
            },
        };
        match outcome {
            Ok(()) => acked_peers.push(peer.machine().to_owned()),
            Err(err) => failed_peers.push((peer.machine().to_owned(), err)),
        }
    }

    let acked_nodes = acked_peers.len().saturating_add(1);
    QuorumReplicationReport {
        entry_index: entry.index,
        total_nodes,
        quorum_required,
        acked_nodes,
        quorum_met: acked_nodes >= quorum_required,
        acked_peers,
        failed_peers,
    }
}

/// Summary of catching up a rejoining vault replica from peer deltas or snapshots.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct CatchUpReport {
    pub synced_from_peer: Option<String>,
    pub applied_count: u64,
    pub last_applied_index: u64,
    pub catalog_root_blake3: String,
    pub used_snapshot: bool,
}

/// Pull catch-up deltas or verified snapshots from `peers` via `/v1/vault/sync` (HTTP) or
/// `/onix/vault/1` (Iroh) and atomically bring `store` up to the highest reachable peer index.
///
/// # Errors
/// Returns a diagnostic if reading local status, decoding a delta, or applying a verified delta
/// fails, or if zero peers are reachable.
pub async fn catch_up_store_from_peers(
    store: &crate::VaultStore,
    peers: &[VaultPeerEndpoint],
    iroh_client: Option<&crate::VaultIrohClient>,
) -> core::result::Result<CatchUpReport, String> {
    let status = store.replication_status()?;
    let mut best: Option<(String, u64, molten_vault_core::VaultPeerDelta)> = None;
    let mut errors = Vec::new();

    for peer in peers {
        let fetched = fetch_peer_delta(
            peer,
            status.last_applied_index,
            Some(&status.catalog_root_blake3),
            Some(&status.node_id),
            iroh_client,
        )
        .await;
        match fetched {
            Ok(delta) => {
                let target_index = delta_target_index(&delta);
                let is_better = match &best {
                    None => true,
                    Some((_, best_idx, _)) => target_index > *best_idx,
                };
                if is_better {
                    best = Some((peer.machine().to_owned(), target_index, delta));
                }
            }
            Err(err) => errors.push(format!("{}: {err}", peer.machine())),
        }
    }

    let Some((peer_name, _idx, delta)) = best else {
        return Err(format!("catch-up sync failed: no peers reachable ({})", errors.join("; ")));
    };

    let used_snapshot = matches!(delta, molten_vault_core::VaultPeerDelta::Snapshot { .. });
    let applied_count = store
        .apply_peer_delta(&delta)
        .map_err(|err| format!("failed to apply verified delta from peer `{peer_name}`: {err}"))?;
    let updated = store.replication_status()?;

    Ok(CatchUpReport {
        synced_from_peer: Some(peer_name),
        applied_count,
        last_applied_index: updated.last_applied_index,
        catalog_root_blake3: updated.catalog_root_blake3,
        used_snapshot,
    })
}

async fn fetch_peer_delta(
    peer: &VaultPeerEndpoint,
    last_applied_index: u64,
    catalog_root_blake3: Option<&str>,
    requester_node: Option<&str>,
    iroh_client: Option<&crate::VaultIrohClient>,
) -> core::result::Result<molten_vault_core::VaultPeerDelta, String> {
    match peer {
        VaultPeerEndpoint::Http { url, .. } => {
            let client = crate::VaultHttpClient::new(url)?;
            let req = VaultSyncRequest {
                last_applied_index,
                catalog_root_blake3: catalog_root_blake3.map(ToOwned::to_owned),
                requester_node: requester_node.map(ToOwned::to_owned),
            };
            let body = serde_json::to_value(&req).map_err(|err| format!("encode sync request: {err}"))?;
            let reply = client.post_json("/v1/vault/sync", &body).await?;
            if !(200..300).contains(&reply.status) {
                return Err(format!("HTTP {}: {}", reply.status, reply.body));
            }
            serde_json::from_value(reply.body).map_err(|err| format!("decode VaultPeerDelta: {err}"))
        }
        VaultPeerEndpoint::Iroh { addr, .. } => {
            let client = iroh_client
                .ok_or_else(|| String::from("Iroh peer configured for sync without an active VaultIrohClient"))?;
            client.sync_from_peer(addr.clone(), last_applied_index, catalog_root_blake3).await
        }
    }
}

fn delta_target_index(delta: &molten_vault_core::VaultPeerDelta) -> u64 {
    match delta {
        molten_vault_core::VaultPeerDelta::UpToDate { last_applied_index, .. }
        | molten_vault_core::VaultPeerDelta::Entries { last_applied_index, .. } => *last_applied_index,
        molten_vault_core::VaultPeerDelta::Snapshot {
            snapshot,
            trailing_entries,
            ..
        } => match trailing_entries.last() {
            Some(last) => last.index,
            None => snapshot.last_included_index,
        },
    }
}
