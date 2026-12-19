//! Multi-node Vault replication, catch-up sync (`/v1/vault/sync` + Iroh `/onix/vault/1`), and
//! autonomous `k`-of-`n` peer-fetched Shamir threshold unseal (Iroh `/onix/vault/1` only).
//!
//! Security invariants:
//! - Replicated entries and snapshots carry ONLY envelope-encrypted ciphertexts and metadata; zero
//!   plaintext ever crosses the replication layer.
//! - Every replicated [`molten_vault_core::VaultLogEntry`] and [`molten_vault_core::VaultSnapshot`]
//!   is authenticated by `VaultReplicationAuthKey` MAC + pinned replica allowlist + Ed25519
//!   `verify_strict` signature when a replica public key is pinned.
//! - Shamir unseal shares are NEVER transmitted over unauthenticated HTTP: peer share exchange
//!   requires mutually-authenticated Iroh `/onix/vault/1` (`EndpointId` verified) plus optional
//!   Ed25519-signed [`SignedBootAttestation`] when UKI or generation policy is enabled.
//! - Autonomous peer unseal collects shares from all reachable peers up to `total_n`, tries every
//!   `k`-subset containing the local share, verifies BLAKE3 commitment on the reconstructed KEK,
//!   and holds `ClusterKek` strictly in zeroized RAM (`zeroize`) with ZERO raw `kek.key` written to
//!   disk.

/// Schema identifier embedded in [`SignedBootAttestation`] JSON records.
pub const BOOT_ATTESTATION_SCHEMA: &str = "aspen.vault-boot-attestation.v1";
const BOOT_ATTESTATION_DOMAIN: &[u8] = b"aspen.vault.boot-attestation.v1\0";
const MAX_BOOT_ATTESTATION_BYTES: u64 = 16 * 1024;
const MAX_SUBSET_ATTEMPTS: usize = 256;

/// Cryptographically signed boot attestation binding `(machine, measured_uki_blake3, generation,
/// issued_ms, expires_ms)` under a pinned Ed25519 boot-attestation authority public key.
///
/// Prevents a peer-map member from self-asserting an arbitrary UKI hash or boot generation when
/// requesting peer Shamir unseal shares.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedBootAttestation {
    pub schema: String,
    pub machine: String,
    pub measured_uki_blake3: String,
    pub generation: u64,
    pub issued_ms: u64,
    pub expires_ms: u64,
    /// 64-byte (128 lowercase hex chars) Ed25519 signature verified via `verify_strict`.
    pub signature_hex: String,
}

impl SignedBootAttestation {
    /// Canonical domain-separated bytes signed by the boot attestation authority.
    #[must_use]
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(BOOT_ATTESTATION_DOMAIN);
        push_len_str(&mut buf, &self.schema);
        push_len_str(&mut buf, &self.machine);
        push_len_str(&mut buf, &self.measured_uki_blake3);
        buf.extend_from_slice(&self.generation.to_be_bytes());
        buf.extend_from_slice(&self.issued_ms.to_be_bytes());
        buf.extend_from_slice(&self.expires_ms.to_be_bytes());
        buf
    }
}

/// Sign a [`SignedBootAttestation`] with the boot-attestation authority Ed25519 secret key.
///
/// # Errors
/// Returns a diagnostic if `machine`, `measured_uki_blake3`, or `[issued_ms, expires_ms)` is
/// invalid.
pub fn sign_boot_attestation(
    authority_key: &::iroh::SecretKey,
    machine: &str,
    measured_uki_blake3: &str,
    generation: u64,
    issued_ms: u64,
    expires_ms: u64,
) -> core::result::Result<SignedBootAttestation, String> {
    molten_vault_core::validate_slug("boot_attestation.machine", machine)
        .map_err(|err| format!("invalid boot attestation machine `{machine}`: {err}"))?;
    let parsed_uki = molten_vault_core::ApprovedUkiHash::parse(measured_uki_blake3)
        .map_err(|err| format!("invalid boot attestation UKI digest: {err}"))?;
    if expires_ms <= issued_ms {
        return Err(String::from("boot attestation expires_ms must be > issued_ms"));
    }
    let mut attestation = SignedBootAttestation {
        schema: String::from(BOOT_ATTESTATION_SCHEMA),
        machine: machine.to_owned(),
        measured_uki_blake3: parsed_uki.as_str().to_owned(),
        generation,
        issued_ms,
        expires_ms,
        signature_hex: String::new(),
    };
    let sig = authority_key.sign(&attestation.canonical_signing_bytes());
    attestation.signature_hex = hex::encode(sig.to_bytes());
    Ok(attestation)
}

/// Verify a [`SignedBootAttestation`] fail-closed against `authority_pubkey`, `expected_machine`,
/// and clock-injected `now_ms` using strict Ed25519 verification (`verify_strict`).
///
/// # Errors
/// Returns `(reason_code, diagnostic)` on any schema, machine-binding, expiry, UKI format, or
/// signature verification failure.
pub fn verify_boot_attestation(
    authority_pubkey: &::iroh::PublicKey,
    attestation: &SignedBootAttestation,
    expected_machine: &str,
    now_ms: u64,
) -> core::result::Result<(), (&'static str, String)> {
    if attestation.schema != BOOT_ATTESTATION_SCHEMA {
        return Err((
            "boot_attestation_invalid_schema",
            format!("unsupported boot attestation schema `{}`", attestation.schema),
        ));
    }
    if attestation.machine != expected_machine {
        return Err((
            "boot_attestation_machine_mismatch",
            format!("signed boot attestation is bound to `{}`, not `{expected_machine}`", attestation.machine),
        ));
    }
    if molten_vault_core::ApprovedUkiHash::parse(&attestation.measured_uki_blake3).is_err() {
        return Err((
            "uki_measurement_malformed",
            format!("signed boot attestation UKI digest for `{expected_machine}` is malformed"),
        ));
    }
    if attestation.expires_ms <= attestation.issued_ms {
        return Err((
            "boot_attestation_invalid_window",
            String::from("signed boot attestation has invalid [issued_ms, expires_ms) window"),
        ));
    }
    if now_ms < attestation.issued_ms {
        return Err((
            "boot_attestation_not_yet_valid",
            format!("signed boot attestation for `{expected_machine}` is not yet valid"),
        ));
    }
    if now_ms >= attestation.expires_ms {
        return Err((
            "boot_attestation_expired",
            format!("signed boot attestation for `{expected_machine}` has expired"),
        ));
    }
    verify_ed25519_signature_hex(authority_pubkey, &attestation.canonical_signing_bytes(), &attestation.signature_hex)
        .map_err(|err| ("boot_attestation_bad_signature", format!("boot attestation signature invalid: {err}")))
}

/// Load a [`SignedBootAttestation`] JSON file from disk (refusing symlinks outside `/nix/store/`
/// and unknown fields).
///
/// # Errors
/// Returns a diagnostic if reading or parsing fails.
pub fn load_boot_attestation_file(path: &std::path::Path) -> core::result::Result<SignedBootAttestation, String> {
    let raw = crate::persist::read_bounded_declarative_config_file(path, MAX_BOOT_ATTESTATION_BYTES)
        .map_err(|err| format!("cannot read boot attestation file: {err}"))?;
    serde_json::from_slice(&raw).map_err(|err| format!("boot attestation {} is invalid JSON: {err}", path.display()))
}

/// Verify a 128-char hex Ed25519 signature against `pubkey` and `message` using `verify_strict`.
///
/// # Errors
/// Returns a diagnostic if the signature hex is malformed or strict verification fails.
pub fn verify_ed25519_signature_hex(
    pubkey: &::iroh::PublicKey,
    message: &[u8],
    sig_hex: &str,
) -> core::result::Result<(), String> {
    if sig_hex.len() != 128 {
        return Err(String::from("Ed25519 signature must be exactly 128 lowercase hex characters"));
    }
    let decoded = hex::decode(sig_hex).map_err(|err| format!("invalid hex Ed25519 signature: {err}"))?;
    let sig_bytes: [u8; 64] =
        decoded.try_into().map_err(|_| String::from("Ed25519 signature must decode to 64 bytes"))?;
    let sig = ::iroh::Signature::from_bytes(&sig_bytes);
    pubkey
        .verify(message, &sig)
        .map_err(|_| String::from("Ed25519 strict signature verification failed"))
}

/// Verify a [`molten_vault_core::VaultLogEntry`]'s Ed25519 `leader_signature_hex` against a pinned
/// `pubkey` (`verify_strict`).
///
/// # Errors
/// Returns a diagnostic if the signature is missing or invalid.
pub fn verify_entry_ed25519_signature(
    pubkey: &::iroh::PublicKey,
    entry: &molten_vault_core::VaultLogEntry,
) -> core::result::Result<(), String> {
    let Some(ref sig_hex) = entry.leader_signature_hex else {
        return Err(format!(
            "replication entry {} from `{}` is missing required Ed25519 leader_signature_hex",
            entry.index, entry.leader_node
        ));
    };
    verify_ed25519_signature_hex(pubkey, &entry.canonical_signing_bytes(), sig_hex)
}

/// Verify a [`molten_vault_core::VaultSnapshot`]'s Ed25519 `signer_signature_hex` against a pinned
/// `pubkey` (`verify_strict`).
///
/// # Errors
/// Returns a diagnostic if the signature is missing or invalid.
pub fn verify_snapshot_ed25519_signature(
    pubkey: &::iroh::PublicKey,
    snapshot: &molten_vault_core::VaultSnapshot,
) -> core::result::Result<(), String> {
    let Some(ref sig_hex) = snapshot.signer_signature_hex else {
        return Err(format!(
            "vault snapshot at index {} from `{}` is missing required Ed25519 signer_signature_hex",
            snapshot.last_included_index, snapshot.signer_node
        ));
    };
    verify_ed25519_signature_hex(pubkey, &snapshot.canonical_signing_bytes(), sig_hex)
}

/// Verify Ed25519 signatures on all entries and snapshots inside `delta` whenever the entry's
/// `leader_node` or snapshot's `signer_node` has a pinned Ed25519 `PublicKey` in
/// `replica_pubkeys`.
///
/// # Errors
/// Returns a diagnostic if any pinned replica's signature is missing or invalid.
pub fn verify_delta_ed25519_signatures(
    delta: &molten_vault_core::VaultPeerDelta,
    replica_pubkeys: &std::collections::BTreeMap<String, ::iroh::PublicKey>,
) -> core::result::Result<(), String> {
    match delta {
        molten_vault_core::VaultPeerDelta::UpToDate { .. } => Ok(()),
        molten_vault_core::VaultPeerDelta::Entries { entries, .. } => {
            for entry in entries {
                if let Some(pubkey) = replica_pubkeys.get(&entry.leader_node) {
                    verify_entry_ed25519_signature(pubkey, entry)?;
                }
            }
            Ok(())
        }
        molten_vault_core::VaultPeerDelta::Snapshot {
            snapshot,
            trailing_entries,
            ..
        } => {
            if let Some(pubkey) = replica_pubkeys.get(&snapshot.signer_node) {
                verify_snapshot_ed25519_signature(pubkey, snapshot)?;
            }
            for entry in trailing_entries {
                if let Some(pubkey) = replica_pubkeys.get(&entry.leader_node) {
                    verify_entry_ed25519_signature(pubkey, entry)?;
                }
            }
            Ok(())
        }
    }
}

/// Wire request body for loopback `POST /v1/vault/sync` and Iroh `/onix/vault/1` `sync` RPC.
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

/// Wire request body for authenticated Iroh `/onix/vault/1` `unseal_share` RPC.
///
/// UKI and generation checks ONLY accept cryptographically signed [`SignedBootAttestation`]
/// evidence verified against a pinned Ed25519 authority key — never self-asserted requester fields.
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
    pub boot_attestation: Option<SignedBootAttestation>,
}

/// Wire response body returned by authenticated Iroh `/onix/vault/1` `unseal_share` RPC.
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

/// Server-side policy governing authenticated Iroh `/onix/vault/1` `unseal_share` requests.
///
/// When neither UKI policy nor generation floor applies to a requesting machine, the gate enforces
/// mutually-authenticated Iroh Ed25519 identity + machine allowlist + revocation + commitment
/// check. Whenever UKI or generation policy is enabled for a machine, a pinned
/// `boot_attestation_authority` Ed25519 public key AND a valid [`SignedBootAttestation`] are
/// strictly required (fail closed).
#[derive(Clone)]
#[derive(Debug)]
pub struct UnsealPeerConfig {
    pub local_share: molten_vault_core::KekShare,
    pub allowed_machines: std::collections::BTreeSet<String>,
    pub min_generation: Option<u64>,
    pub per_machine_min_generation: std::collections::BTreeMap<String, u64>,
    pub boot_attestation_authority: Option<::iroh::PublicKey>,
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
            boot_attestation_authority: None,
        })
    }

    /// Pin the Ed25519 boot-attestation authority public key used to verify
    /// [`SignedBootAttestation`] receipts for UKI and generation enforcement.
    #[must_use]
    pub const fn with_boot_attestation_authority(mut self, pubkey: ::iroh::PublicKey) -> Self {
        self.boot_attestation_authority = Some(pubkey);
        self
    }

    /// Require a minimum boot/system generation globally across all requesting peers (enforced
    /// strictly via [`SignedBootAttestation`]).
    #[must_use]
    pub const fn with_min_generation(mut self, min_gen: u64) -> Self {
        self.min_generation = Some(min_gen);
        self
    }

    /// Require a minimum boot/system generation for one specific `machine` (enforced strictly via
    /// [`SignedBootAttestation`]).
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

    /// True if a generation floor applies to `machine`.
    #[must_use]
    pub fn requires_generation_for(&self, machine: &str) -> bool {
        self.min_generation.is_some() || self.per_machine_min_generation.contains_key(machine)
    }

    /// Check whether `verified_generation` (extracted from a verified [`SignedBootAttestation`])
    /// satisfies configured generation policy for `machine`.
    ///
    /// # Errors
    /// Returns a denial reason code & human diagnostic when a required generation floor is unmet.
    pub fn verify_generation(
        &self,
        machine: &str,
        verified_generation: Option<u64>,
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
        match verified_generation {
            None => Err((
                "generation_missing",
                format!("machine `{machine}` must present signed boot attestation with generation >= {min_gen}"),
            )),
            Some(gen_val) if gen_val < min_gen => Err((
                "generation_too_old",
                format!("machine `{machine}` generation {gen_val} is below minimum approved generation {min_gen}"),
            )),
            Some(_) => Ok(()),
        }
    }
}

/// Reachable Vault peer endpoint over loopback HTTP or direct-LAN Iroh ALPN `/onix/vault/1`.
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

    /// Pinned Ed25519 public key for Iroh peers (`None` for loopback HTTP peers).
    #[must_use]
    pub const fn endpoint_id(&self) -> Option<::iroh::EndpointId> {
        match self {
            Self::Http { .. } => None,
            Self::Iroh { addr, .. } => Some(addr.id),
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
    pub boot_attestation: Option<&'a SignedBootAttestation>,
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
/// Shamir share plus `quorum_k - 1` authenticated peer shares fetched strictly over mutually
/// authenticated Iroh ALPN `/onix/vault/1` (never over plain HTTP).
///
/// Collects valid-commitment-header shares from ALL reachable peers (up to `total_n`) and tries
/// every `k`-subset containing `local_share` (bounded to [`MAX_SUBSET_ATTEMPTS`]), automatically
/// bypassing a peer that returned a corrupted share payload if at least `quorum_k - 1` honest peer
/// shares are reachable. Fails closed if no `k`-subset satisfies BLAKE3 commitment verification.
/// Zero raw KEK bytes are ever written to disk.
///
/// # Errors
/// Returns a human-readable diagnostic on parameter, share-loading, transport, quorum, or BLAKE3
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
    let target_peer_shares = usize::from(input.quorum_k.saturating_sub(1));
    let max_peer_shares = usize::from(local_share.total_n.saturating_sub(1));

    let mut seen_indices = std::collections::BTreeSet::new();
    seen_indices.insert(local_share.index);
    let mut peer_candidates: Vec<(String, molten_vault_core::KekShare)> = Vec::new();
    let mut rejected_peers = Vec::new();

    let req = UnsealShareRequest {
        requester_machine: input.requester_machine.to_owned(),
        expected_commitment_blake3: Some(expected_commitment_hex.clone()),
        boot_attestation: input.boot_attestation.cloned(),
    };

    // Collect shares from ALL reachable peers (up to total_n - 1) so a corrupted payload from one
    // peer does not abort unseal when an honest k-subset is available.
    for peer in input.peers {
        if peer_candidates.len() >= max_peer_shares {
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
                peer_candidates.push((reply.provider_node, reply.share));
            }
            Err(err) => {
                rejected_peers.push((peer.machine().to_owned(), err));
            }
        }
    }

    if peer_candidates.len() < target_peer_shares {
        drop(peer_candidates);
        return Err(format!(
            "autonomous peer unseal failed: gathered {} of {} required shares (rejected/unreachable peers: {})",
            seen_indices.len(),
            input.quorum_k,
            rejected_peers.len()
        ));
    }

    let mut chosen_indices = Vec::new();
    let mut attempts = 0_usize;
    let mut last_err = String::from("no k-subset satisfied BLAKE3 commitment verification");
    let found = find_valid_quorum_subset(
        &local_share,
        &peer_candidates,
        target_peer_shares,
        0,
        &mut chosen_indices,
        &mut attempts,
        &mut last_err,
    );

    if let Some((kek, provider_nodes)) = found {
        // Record any candidate peer excluded from the winning subset if earlier subsets failed.
        if attempts > 1 {
            for (provider, _) in &peer_candidates {
                if !provider_nodes.contains(provider) {
                    rejected_peers.push((
                        provider.clone(),
                        String::from("excluded after share subset failed BLAKE3 commitment check"),
                    ));
                }
            }
        }
        drop(peer_candidates);
        return Ok(UnsealedPeerKek {
            kek,
            local_share,
            provider_nodes,
            commitment_blake3: expected_commitment_hex,
            rejected_peers,
        });
    }

    drop(peer_candidates);
    Err(format!("peer threshold KEK reconstruction failed after {attempts} subset attempt(s): {last_err}"))
}

fn find_valid_quorum_subset(
    local_share: &molten_vault_core::KekShare,
    candidates: &[(String, molten_vault_core::KekShare)],
    needed: usize,
    start: usize,
    chosen: &mut Vec<usize>,
    attempts: &mut usize,
    last_err: &mut String,
) -> Option<(molten_vault_core::ClusterKek, Vec<String>)> {
    if *attempts >= MAX_SUBSET_ATTEMPTS {
        return None;
    }
    if chosen.len() == needed {
        *attempts = attempts.saturating_add(1);
        let mut quorum = Vec::with_capacity(needed.saturating_add(1));
        quorum.push(local_share.clone());
        let mut providers = Vec::with_capacity(needed);
        for &idx in chosen.iter() {
            if let Some((provider, share)) = candidates.get(idx) {
                providers.push(provider.clone());
                quorum.push(share.clone());
            }
        }
        let res = molten_vault_core::combine_cluster_kek(&quorum);
        drop(quorum);
        return match res {
            Ok(kek) => Some((kek, providers)),
            Err(err) => {
                *last_err = err.to_string();
                None
            }
        };
    }

    let remaining_needed = needed.saturating_sub(chosen.len());
    let limit = candidates.len().saturating_sub(remaining_needed);
    for idx in start..=limit {
        if idx >= candidates.len() || *attempts >= MAX_SUBSET_ATTEMPTS {
            break;
        }
        chosen.push(idx);
        if let Some(hit) =
            find_valid_quorum_subset(local_share, candidates, needed, idx + 1, chosen, attempts, last_err)
        {
            return Some(hit);
        }
        chosen.pop();
    }
    None
}

async fn fetch_unseal_share_from_peer(
    peer: &VaultPeerEndpoint,
    req: &UnsealShareRequest,
    iroh_client: Option<&crate::VaultIrohClient>,
) -> core::result::Result<UnsealShareReply, String> {
    match peer {
        VaultPeerEndpoint::Http { url, .. } => Err(format!(
            "refusing to fetch Shamir KEK unseal share over unauthenticated HTTP `{url}`; use iroh://<eid>@<ip>:<port>"
        )),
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

/// Pull catch-up deltas or verified snapshots from `peers` via loopback `/v1/vault/sync` (HTTP) or
/// mutually-authenticated `/onix/vault/1` (Iroh), verify `VaultReplicationAuthKey` MAC + pinned
/// replica allowlist + Ed25519 `verify_strict` signatures, and atomically bring `store` up to the
/// highest reachable peer index.
///
/// # Errors
/// Returns a diagnostic if reading local status, decoding a delta, verifying signatures/MACs, or
/// applying a verified delta fails, or if zero peers are reachable.
pub async fn catch_up_store_from_peers(
    store: &crate::VaultStore,
    peers: &[VaultPeerEndpoint],
    iroh_client: Option<&crate::VaultIrohClient>,
) -> core::result::Result<CatchUpReport, String> {
    let status = store.replication_status()?;
    let mut allowed_replicas = std::collections::BTreeSet::new();
    let mut replica_pubkeys = std::collections::BTreeMap::new();
    allowed_replicas.insert(status.node_id.clone());
    for peer in peers {
        allowed_replicas.insert(peer.machine().to_owned());
        if let Some(eid) = peer.endpoint_id() {
            replica_pubkeys.insert(peer.machine().to_owned(), eid);
        }
    }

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
                if let Err(err) = verify_delta_ed25519_signatures(&delta, &replica_pubkeys) {
                    errors.push(format!("{}: {err}", peer.machine()));
                    continue;
                }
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
        return Err(format!("catch-up sync failed: no verified peers reachable ({})", errors.join("; ")));
    };

    let used_snapshot = matches!(delta, molten_vault_core::VaultPeerDelta::Snapshot { .. });
    let applied_count = store
        .apply_peer_delta(&delta, &allowed_replicas)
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

fn push_len_str(buf: &mut Vec<u8>, value: &str) {
    buf.extend_from_slice(&(value.len() as u64).to_be_bytes());
    buf.extend_from_slice(value.as_bytes());
}
