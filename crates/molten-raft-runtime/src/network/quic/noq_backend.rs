// pqc-interop-quarantine: direct-QUIC ring fallback when no process-default aws-lc-rs
// CryptoProvider is installed
//! Direct-QUIC transport adapter backed by `noq` + `iroh-base` (`feature = "no-reqwest"`).
//!
//! Uses mutual-authenticated TLS 1.3 RFC 7250 Raw Public Keys with deterministic Ed25519 peer
//! identities derived from `(ClusterKey, node_id)` and explicit `allowed_senders` pinning — with
//! zero `iroh` / `reqwest` / HTTP relay dependencies.
//!
//! ## FIPS-203 ML-KEM / Post-Quantum Key Exchange
//! TLS 1.3 handshake configuration uses [`quic_crypto_provider`], backed by `aws-lc-rs` with
//! `prefer-post-quantum` (`X25519MLKEM768` / `MLKEM1024`). When feature `pq-kex` is enabled,
//! classical KEX groups are stripped and every handshake verifies a FIPS-203 ML-KEM group.

use std::fmt::Write as _;

const PROTOCOL_VERSIONS: &[&noq::rustls::SupportedProtocolVersion] = &[&noq::rustls::version::TLS13];
const ED25519_VERIFIER: Ed25519SignatureVerifier = Ed25519SignatureVerifier;
const SUPPORTED_SIG_ALGS: noq::rustls::crypto::WebPkiSupportedAlgorithms =
    noq::rustls::crypto::WebPkiSupportedAlgorithms {
        all: &[&ED25519_VERIFIER],
        mapping: &[(noq::rustls::SignatureScheme::ED25519, &[&ED25519_VERIFIER])],
    };

/// Return `true` when `group` is a FIPS-203 ML-KEM hybrid or pure post-quantum key exchange group.
#[cfg(feature = "pq-kex")]
fn is_pq_named_group(group: noq::rustls::NamedGroup) -> bool {
    matches!(
        group,
        noq::rustls::NamedGroup::X25519MLKEM768
            | noq::rustls::NamedGroup::MLKEM1024
            | noq::rustls::NamedGroup::secp256r1MLKEM768
    )
}

/// Select the TLS 1.3 `CryptoProvider` for direct-QUIC connections.
///
/// With feature `pq-kex`, selects an `aws-lc-rs` provider restricted strictly to FIPS-203 ML-KEM
/// key exchange groups (`X25519MLKEM768`, `MLKEM1024`, `secp256r1MLKEM768`) so classical downgrade
/// is impossible. Without `pq-kex`, honors any process-wide provider installed via
/// `CryptoProvider::install_default` before falling back to `ring`.
#[cfg(feature = "pq-kex")]
fn quic_crypto_provider() -> std::sync::Arc<noq::rustls::crypto::CryptoProvider> {
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.kx_groups.retain(|g| is_pq_named_group(g.name()));
    std::sync::Arc::new(provider)
}

#[cfg(not(feature = "pq-kex"))]
fn quic_crypto_provider() -> std::sync::Arc<noq::rustls::crypto::CryptoProvider> {
    noq::rustls::crypto::CryptoProvider::get_default()
        .cloned()
        .unwrap_or_else(|| std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
}

#[cfg(feature = "pq-kex")]
pub(in crate::network) fn verify_post_quantum_handshake(
    conn: &noq::Connection,
) -> Result<(), crate::member::NodeError> {
    let negotiated = conn
        .handshake_data()
        .and_then(|d| d.downcast::<noq::crypto::rustls::HandshakeData>().ok())
        .and_then(|hd| hd.negotiated_key_exchange_group);
    if negotiated.is_some_and(is_pq_named_group) {
        return Ok(());
    }
    conn.close(1_u32.into(), b"pq-kex-required");
    Err(crate::member::NodeError::Transport(format!(
        "strict-PQ KEX required for direct QUIC, negotiated {negotiated:?}"
    )))
}

#[cfg(not(feature = "pq-kex"))]
pub(in crate::network) fn verify_post_quantum_handshake(
    _conn: &noq::Connection,
) -> Result<(), crate::member::NodeError> {
    Ok(())
}

/// Bound peer endpoint address carrying an Ed25519 public key and direct UDP socket address.
#[derive(Clone, Debug)]
pub(in crate::network) struct PeerEndpointAddr {
    pub(in crate::network) id: iroh_base::PublicKey,
    socket_addr: std::net::SocketAddr,
}

/// Bound local QUIC endpoint backed directly by `noq::Endpoint`.
#[derive(Clone)]
pub(in crate::network) struct QuicEndpoint {
    inner: noq::Endpoint,
    socket_handle: ClosableUdpHandle,
    cert_resolver: std::sync::Arc<RawPublicKeyResolver>,
    server_verifier: std::sync::Arc<PinnedServerCertVerifier>,
    crypto_provider: std::sync::Arc<noq::rustls::crypto::CryptoProvider>,
    transport_config: std::sync::Arc<noq::TransportConfig>,
}

pub(in crate::network) struct QuicIncoming {
    pub(super) inner: noq::Incoming,
}

#[derive(Clone)]
pub(in crate::network) struct QuicConnection {
    pub(super) inner: noq::Connection,
}

pub(in crate::network) struct QuicSendStream {
    inner: noq::SendStream,
}

pub(in crate::network) struct QuicRecvStream {
    inner: noq::RecvStream,
}

pub(in crate::network) struct BoundQuicSetup {
    pub(in crate::network) endpoint: QuicEndpoint,
    pub(in crate::network) local_addr: std::net::SocketAddr,
    pub(in crate::network) peer_endpoints: std::collections::BTreeMap<String, PeerEndpointAddr>,
}

pub(in crate::network) async fn bind_endpoint(
    node_id: &str,
    bind_addr: std::net::SocketAddr,
    peer_addrs: &std::collections::BTreeMap<String, std::net::SocketAddr>,
    key: &crate::protocol::ClusterKey,
    relay_policy: &crate::network::MeshRelayPolicy,
    pool_limits: crate::network::PeerPoolLimits,
) -> Result<BoundQuicSetup, crate::member::NodeError> {
    if matches!(relay_policy, crate::network::MeshRelayPolicy::SelfHosted { .. }) {
        return Err(crate::member::NodeError::Config("relay roaming requires iroh-relay feature".to_owned()));
    }

    let idle: noq::IdleTimeout = pool_limits
        .idle_timeout
        .try_into()
        .map_err(|err| crate::member::NodeError::Config(format!("invalid pool idle timeout: {err}")))?;
    let mut transport_cfg = noq::TransportConfig::default();
    transport_cfg.max_concurrent_bidi_streams(pool_limits.max_concurrent_bidi_streams.into());
    transport_cfg.max_concurrent_uni_streams(pool_limits.max_concurrent_uni_streams.into());
    transport_cfg.max_idle_timeout(Some(idle));
    let transport_config = std::sync::Arc::new(transport_cfg);

    let mut allowed_keys = std::collections::BTreeSet::new();
    let mut peer_endpoints = std::collections::BTreeMap::new();
    for (peer_id, peer_socket) in peer_addrs {
        if peer_id == node_id {
            continue;
        }
        let remote_id = key.derive_iroh_endpoint_id(peer_id);
        allowed_keys.insert(remote_id);
        peer_endpoints.insert(peer_id.clone(), PeerEndpointAddr {
            id: remote_id,
            socket_addr: *peer_socket,
        });
    }

    let secret_key = key.derive_iroh_secret_key(node_id);
    let cert_resolver = std::sync::Arc::new(RawPublicKeyResolver::new(&secret_key));
    let server_verifier = std::sync::Arc::new(PinnedServerCertVerifier);
    let client_verifier = std::sync::Arc::new(PinnedClientCertVerifier {
        allowed_senders: std::sync::Arc::new(allowed_keys),
    });
    let crypto_provider = quic_crypto_provider();

    let mut server_tls = noq::rustls::ServerConfig::builder_with_provider(std::sync::Arc::clone(&crypto_provider))
        .with_protocol_versions(PROTOCOL_VERSIONS)
        .map_err(|err| crate::member::NodeError::Transport(format!("configure direct QUIC server TLS: {err}")))?
        .with_client_cert_verifier(client_verifier)
        .with_cert_resolver(
            std::sync::Arc::clone(&cert_resolver) as std::sync::Arc<dyn noq::rustls::server::ResolvesServerCert>
        );
    server_tls.alpn_protocols = vec![
        crate::network::MESH_POOL_ALPN.to_vec(),
        crate::network::RAFT_RUNTIME_ALPN.to_vec(),
    ];
    server_tls.max_early_data_size = u32::MAX;

    let quic_server_crypto = noq::crypto::rustls::QuicServerConfig::try_from(server_tls)
        .map_err(|err| crate::member::NodeError::Transport(format!("build direct QUIC server crypto: {err}")))?;
    let mut server_config = noq::ServerConfig::with_crypto(std::sync::Arc::new(quic_server_crypto));
    server_config.transport_config(std::sync::Arc::clone(&transport_config));

    let runtime = noq::default_runtime().ok_or_else(|| {
        crate::member::NodeError::Transport("direct QUIC transport requires an active tokio runtime".to_owned())
    })?;
    let std_socket = std::net::UdpSocket::bind(bind_addr)
        .map_err(|err| crate::member::NodeError::Transport(format!("bind direct QUIC endpoint: {err}")))?;
    let wrapped_socket = runtime
        .wrap_udp_socket(std_socket)
        .map_err(|err| crate::member::NodeError::Transport(format!("wrap direct QUIC UDP socket: {err}")))?;
    let (closable_socket, socket_handle) = ClosableUdpSocket::new(wrapped_socket)
        .map_err(|err| crate::member::NodeError::Transport(format!("inspect direct QUIC socket addr: {err}")))?;
    let endpoint = noq::Endpoint::new_with_abstract_socket(
        noq::EndpointConfig::default(),
        Some(server_config),
        Box::new(closable_socket),
        runtime,
    )
    .map_err(|err| crate::member::NodeError::Transport(format!("start direct QUIC endpoint: {err}")))?;
    let local_addr = endpoint.local_addr().unwrap_or(bind_addr);

    Ok(BoundQuicSetup {
        endpoint: QuicEndpoint {
            inner: endpoint,
            socket_handle,
            cert_resolver,
            server_verifier,
            crypto_provider,
            transport_config,
        },
        local_addr,
        peer_endpoints,
    })
}

impl QuicEndpoint {
    fn build_client_config(&self, alpn: &[u8]) -> Result<noq::ClientConfig, crate::member::NodeError> {
        let mut client_tls =
            noq::rustls::ClientConfig::builder_with_provider(std::sync::Arc::clone(&self.crypto_provider))
                .with_protocol_versions(PROTOCOL_VERSIONS)
                .map_err(|err| crate::member::NodeError::Transport(format!("configure direct QUIC client TLS: {err}")))?
                .dangerous()
                .with_custom_certificate_verifier(std::sync::Arc::clone(&self.server_verifier)
                    as std::sync::Arc<dyn noq::rustls::client::danger::ServerCertVerifier>)
                .with_client_cert_resolver(std::sync::Arc::clone(&self.cert_resolver)
                    as std::sync::Arc<dyn noq::rustls::client::ResolvesClientCert>);
        client_tls.alpn_protocols = vec![alpn.to_vec()];
        client_tls.enable_sni = false;

        let quic_client_crypto = noq::crypto::rustls::QuicClientConfig::try_from(client_tls)
            .map_err(|err| crate::member::NodeError::Transport(format!("build direct QUIC client crypto: {err}")))?;
        let mut client_cfg = noq::ClientConfig::new(std::sync::Arc::new(quic_client_crypto));
        client_cfg.transport_config(std::sync::Arc::clone(&self.transport_config));
        Ok(client_cfg)
    }

    pub(in crate::network) async fn connect(
        &self,
        peer: &PeerEndpointAddr,
        alpn: &[u8],
    ) -> Result<QuicConnection, crate::member::NodeError> {
        let client_cfg = self.build_client_config(alpn)?;
        let server_name = encode_peer_server_name(&peer.id);
        let connecting = self
            .inner
            .connect_with(client_cfg, peer.socket_addr, &server_name)
            .map_err(|err| crate::member::NodeError::Transport(format!("dial direct QUIC peer: {err}")))?;
        let conn = connecting
            .await
            .map_err(|err| crate::member::NodeError::Transport(format!("direct QUIC handshake failed: {err}")))?;
        verify_post_quantum_handshake(&conn)?;
        Ok(QuicConnection { inner: conn })
    }

    pub(in crate::network) async fn accept(&self) -> Option<QuicIncoming> {
        self.inner.accept().await.map(|inner| QuicIncoming { inner })
    }

    pub(in crate::network) async fn begin_close(&self) {
        self.inner.close(0_u32.into(), b"transport-shutdown");
    }

    pub(in crate::network) async fn finish_close(self) {
        // Flush CONNECTION_CLOSE frames briefly, then synchronously drop every UDP socket handle
        // owned by this endpoint so rapid restarts on the same bind_addr never hit EADDRINUSE
        // while QUIC connections sit in RFC 9000's 3*PTO draining window.
        let _ = tokio::time::timeout(std::time::Duration::from_millis(50), self.inner.wait_all_draining()).await;
        self.socket_handle.close_now();
        drop(self.inner);
        tokio::task::yield_now().await;
    }
}

impl QuicConnection {
    pub(in crate::network) fn remote_id(&self) -> Option<iroh_base::PublicKey> {
        let identity = self.inner.peer_identity()?;
        let certs = identity.downcast::<Vec<noq::rustls::pki_types::CertificateDer<'static>>>().ok()?;
        let end_entity = certs.first()?;
        public_key_from_spki(end_entity.as_ref())
    }

    pub(in crate::network) fn stable_id(&self) -> usize {
        self.inner.stable_id()
    }

    pub(in crate::network) fn is_closed(&self) -> bool {
        self.inner.close_reason().is_some()
    }

    pub(in crate::network) fn close(&self, code: u8, reason: &[u8]) {
        self.inner.close(u32::from(code).into(), reason);
    }

    pub(in crate::network) async fn open_uni(&self) -> Result<QuicSendStream, String> {
        self.inner.open_uni().await.map(|inner| QuicSendStream { inner }).map_err(|err| err.to_string())
    }

    pub(in crate::network) async fn open_bi(&self) -> Result<(QuicSendStream, QuicRecvStream), String> {
        self.inner
            .open_bi()
            .await
            .map(|(send, recv)| (QuicSendStream { inner: send }, QuicRecvStream { inner: recv }))
            .map_err(|err| err.to_string())
    }

    pub(in crate::network) async fn accept_uni(&self) -> Result<QuicRecvStream, String> {
        self.inner.accept_uni().await.map(|inner| QuicRecvStream { inner }).map_err(|err| err.to_string())
    }

    pub(in crate::network) async fn accept_bi(&self) -> Result<(QuicSendStream, QuicRecvStream), String> {
        self.inner
            .accept_bi()
            .await
            .map(|(send, recv)| (QuicSendStream { inner: send }, QuicRecvStream { inner: recv }))
            .map_err(|err| err.to_string())
    }
}

impl QuicSendStream {
    pub(in crate::network) async fn write_all(&mut self, buf: &[u8]) -> Result<(), ()> {
        self.inner.write_all(buf).await.map_err(|_| ())
    }

    pub(in crate::network) fn finish(&mut self) -> Result<(), ()> {
        self.inner.finish().map_err(|_| ())
    }
}

impl QuicRecvStream {
    pub(in crate::network) async fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), ()> {
        self.inner.read_exact(buf).await.map_err(|_| ())
    }
}

fn spki_for_public_key(key: &iroh_base::PublicKey) -> noq::rustls::pki_types::SubjectPublicKeyInfoDer<'static> {
    noq::rustls::sign::public_key_to_spki(&noq::rustls::pki_types::alg_id::ED25519, key.as_bytes())
}

fn public_key_from_spki(spki: &[u8]) -> Option<iroh_base::PublicKey> {
    if spki.len() != 44 {
        return None;
    }
    let raw_bytes = spki.get(12..44)?;
    let key_array: [u8; 32] = raw_bytes.try_into().ok()?;
    let key = iroh_base::PublicKey::from_bytes(&key_array).ok()?;
    if spki_for_public_key(&key).as_ref() != spki {
        return None;
    }
    Some(key)
}

fn encode_peer_server_name(key: &iroh_base::PublicKey) -> String {
    let mut hex = String::with_capacity(64);
    for &byte in key.as_bytes() {
        let _ = write!(hex, "{byte:02x}");
    }
    let (head, tail) = hex.split_at(32);
    format!("{head}.{tail}.aspen.invalid")
}

fn decode_peer_server_name(dns: &str) -> Option<iroh_base::PublicKey> {
    let stripped = dns.strip_suffix(".aspen.invalid")?;
    let (head, tail) = stripped.split_once('.')?;
    if head.len() != 32 || tail.len() != 32 {
        return None;
    }
    let mut key_bytes = [0_u8; 32];
    for (idx, slot) in key_bytes.iter_mut().enumerate() {
        let src = if idx < 16 { head } else { tail };
        let offset = (idx % 16).saturating_mul(2);
        let pair = src.get(offset..offset.saturating_add(2))?;
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    iroh_base::PublicKey::from_bytes(&key_bytes).ok()
}

#[derive(Debug)]
struct RawPublicKeyResolver {
    key: std::sync::Arc<noq::rustls::sign::CertifiedKey>,
}

impl RawPublicKeyResolver {
    fn new(secret_key: &iroh_base::SecretKey) -> Self {
        let signing_key = std::sync::Arc::new(Ed25519SigningKey {
            secret_key: secret_key.clone(),
        });
        let spki = spki_for_public_key(&secret_key.public());
        let cert_der = noq::rustls::pki_types::CertificateDer::from(spki.to_vec());
        let certified = noq::rustls::sign::CertifiedKey::new(vec![cert_der], signing_key);
        Self {
            key: std::sync::Arc::new(certified),
        }
    }
}

impl noq::rustls::client::ResolvesClientCert for RawPublicKeyResolver {
    fn resolve(
        &self,
        _root_hint_subjects: &[&[u8]],
        _sigschemes: &[noq::rustls::SignatureScheme],
    ) -> Option<std::sync::Arc<noq::rustls::sign::CertifiedKey>> {
        Some(std::sync::Arc::clone(&self.key))
    }

    fn only_raw_public_keys(&self) -> bool {
        true
    }

    fn has_certs(&self) -> bool {
        true
    }
}

impl noq::rustls::server::ResolvesServerCert for RawPublicKeyResolver {
    fn resolve(
        &self,
        _client_hello: noq::rustls::server::ClientHello<'_>,
    ) -> Option<std::sync::Arc<noq::rustls::sign::CertifiedKey>> {
        Some(std::sync::Arc::clone(&self.key))
    }

    fn only_raw_public_keys(&self) -> bool {
        true
    }
}

#[derive(Clone, Debug)]
struct Ed25519SigningKey {
    secret_key: iroh_base::SecretKey,
}

impl noq::rustls::sign::SigningKey for Ed25519SigningKey {
    fn choose_scheme(&self, offered: &[noq::rustls::SignatureScheme]) -> Option<Box<dyn noq::rustls::sign::Signer>> {
        if offered.contains(&noq::rustls::SignatureScheme::ED25519) {
            Some(Box::new(self.clone()))
        } else {
            None
        }
    }

    fn algorithm(&self) -> noq::rustls::SignatureAlgorithm {
        noq::rustls::SignatureAlgorithm::ED25519
    }

    fn public_key(&self) -> Option<noq::rustls::pki_types::SubjectPublicKeyInfoDer<'_>> {
        Some(spki_for_public_key(&self.secret_key.public()))
    }
}

impl noq::rustls::sign::Signer for Ed25519SigningKey {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, noq::rustls::Error> {
        Ok(self.secret_key.sign(message).to_bytes().to_vec())
    }

    fn scheme(&self) -> noq::rustls::SignatureScheme {
        noq::rustls::SignatureScheme::ED25519
    }
}

#[derive(Debug)]
struct PinnedServerCertVerifier;

impl noq::rustls::client::danger::ServerCertVerifier for PinnedServerCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &noq::rustls::pki_types::CertificateDer<'_>,
        intermediates: &[noq::rustls::pki_types::CertificateDer<'_>],
        server_name: &noq::rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: noq::rustls::pki_types::UnixTime,
    ) -> Result<noq::rustls::client::danger::ServerCertVerified, noq::rustls::Error> {
        if !intermediates.is_empty() {
            return Err(noq::rustls::Error::InvalidCertificate(noq::rustls::CertificateError::UnknownIssuer));
        }
        let noq::rustls::pki_types::ServerName::DnsName(dns_name) = server_name else {
            return Err(noq::rustls::Error::UnsupportedNameType);
        };
        let Some(expected_peer) = decode_peer_server_name(dns_name.as_ref()) else {
            return Err(noq::rustls::Error::InvalidCertificate(noq::rustls::CertificateError::NotValidForName));
        };
        let expected_spki = spki_for_public_key(&expected_peer);
        if expected_spki.as_ref() != end_entity.as_ref() {
            return Err(noq::rustls::Error::InvalidCertificate(noq::rustls::CertificateError::UnknownIssuer));
        }
        Ok(noq::rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &noq::rustls::pki_types::CertificateDer<'_>,
        _dss: &noq::rustls::DigitallySignedStruct,
    ) -> Result<noq::rustls::client::danger::HandshakeSignatureValid, noq::rustls::Error> {
        Err(noq::rustls::Error::PeerIncompatible(noq::rustls::PeerIncompatible::Tls12NotOffered))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &noq::rustls::pki_types::CertificateDer<'_>,
        dss: &noq::rustls::DigitallySignedStruct,
    ) -> Result<noq::rustls::client::danger::HandshakeSignatureValid, noq::rustls::Error> {
        noq::rustls::crypto::verify_tls13_signature_with_raw_key(
            message,
            &noq::rustls::pki_types::SubjectPublicKeyInfoDer::from(cert.as_ref()),
            dss,
            &SUPPORTED_SIG_ALGS,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<noq::rustls::SignatureScheme> {
        SUPPORTED_SIG_ALGS.supported_schemes()
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

#[derive(Debug)]
struct PinnedClientCertVerifier {
    allowed_senders: std::sync::Arc<std::collections::BTreeSet<iroh_base::PublicKey>>,
}

impl noq::rustls::server::danger::ClientCertVerifier for PinnedClientCertVerifier {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }

    fn verify_client_cert(
        &self,
        end_entity: &noq::rustls::pki_types::CertificateDer<'_>,
        intermediates: &[noq::rustls::pki_types::CertificateDer<'_>],
        _now: noq::rustls::pki_types::UnixTime,
    ) -> Result<noq::rustls::server::danger::ClientCertVerified, noq::rustls::Error> {
        if !intermediates.is_empty() {
            return Err(noq::rustls::Error::InvalidCertificate(noq::rustls::CertificateError::UnknownIssuer));
        }
        let Some(peer_key) = public_key_from_spki(end_entity.as_ref()) else {
            return Err(noq::rustls::Error::InvalidCertificate(noq::rustls::CertificateError::BadEncoding));
        };
        if !self.allowed_senders.contains(&peer_key) {
            return Err(noq::rustls::Error::InvalidCertificate(noq::rustls::CertificateError::UnknownIssuer));
        }
        Ok(noq::rustls::server::danger::ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &noq::rustls::pki_types::CertificateDer<'_>,
        _dss: &noq::rustls::DigitallySignedStruct,
    ) -> Result<noq::rustls::client::danger::HandshakeSignatureValid, noq::rustls::Error> {
        Err(noq::rustls::Error::PeerIncompatible(noq::rustls::PeerIncompatible::Tls12NotOffered))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &noq::rustls::pki_types::CertificateDer<'_>,
        dss: &noq::rustls::DigitallySignedStruct,
    ) -> Result<noq::rustls::client::danger::HandshakeSignatureValid, noq::rustls::Error> {
        noq::rustls::crypto::verify_tls13_signature_with_raw_key(
            message,
            &noq::rustls::pki_types::SubjectPublicKeyInfoDer::from(cert.as_ref()),
            dss,
            &SUPPORTED_SIG_ALGS,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<noq::rustls::SignatureScheme> {
        SUPPORTED_SIG_ALGS.supported_schemes()
    }

    fn root_hint_subjects(&self) -> &[noq::rustls::DistinguishedName] {
        &[]
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

#[derive(Debug)]
struct Ed25519SignatureVerifier;

impl noq::rustls::pki_types::SignatureVerificationAlgorithm for Ed25519SignatureVerifier {
    fn verify_signature(
        &self,
        public_key: &[u8],
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), noq::rustls::pki_types::InvalidSignature> {
        let key = iroh_base::PublicKey::try_from(public_key).map_err(|_| noq::rustls::pki_types::InvalidSignature)?;
        let sig = iroh_base::Signature::try_from(signature).map_err(|_| noq::rustls::pki_types::InvalidSignature)?;
        key.verify(message, &sig).map_err(|_| noq::rustls::pki_types::InvalidSignature)
    }

    fn public_key_alg_id(&self) -> noq::rustls::pki_types::AlgorithmIdentifier {
        noq::rustls::pki_types::alg_id::ED25519
    }

    fn signature_alg_id(&self) -> noq::rustls::pki_types::AlgorithmIdentifier {
        noq::rustls::pki_types::alg_id::ED25519
    }

    fn fips(&self) -> bool {
        false
    }
}

type SenderSlot = std::sync::Mutex<Option<std::pin::Pin<Box<dyn noq::UdpSender>>>>;
type SharedSenderSlot = std::sync::Arc<SenderSlot>;
type WeakSenderSlot = std::sync::Weak<SenderSlot>;

#[derive(Clone, Debug)]
struct ClosableUdpHandle {
    socket: std::sync::Arc<std::sync::Mutex<Option<Box<dyn noq::AsyncUdpSocket>>>>,
    senders: std::sync::Arc<std::sync::Mutex<Vec<WeakSenderSlot>>>,
}

impl ClosableUdpHandle {
    fn close_now(&self) {
        if let Ok(mut guard) = self.socket.lock() {
            let _ = guard.take();
        }
        if let Ok(mut senders) = self.senders.lock() {
            for weak in senders.drain(..) {
                if let Some(slot) = weak.upgrade()
                    && let Ok(mut sender_guard) = slot.lock()
                {
                    let _ = sender_guard.take();
                }
            }
        }
    }
}

#[derive(Debug)]
struct ClosableUdpSocket {
    handle: ClosableUdpHandle,
    local_addr: std::net::SocketAddr,
    max_receive_segments: std::num::NonZeroUsize,
    may_fragment: bool,
}

impl ClosableUdpSocket {
    fn new(inner: Box<dyn noq::AsyncUdpSocket>) -> std::io::Result<(Self, ClosableUdpHandle)> {
        let local_addr = inner.local_addr()?;
        let max_receive_segments = inner.max_receive_segments();
        let may_fragment = inner.may_fragment();
        let handle = ClosableUdpHandle {
            socket: std::sync::Arc::new(std::sync::Mutex::new(Some(inner))),
            senders: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        };
        Ok((
            Self {
                handle: handle.clone(),
                local_addr,
                max_receive_segments,
                may_fragment,
            },
            handle,
        ))
    }
}

impl noq::AsyncUdpSocket for ClosableUdpSocket {
    fn create_sender(&self) -> std::pin::Pin<Box<dyn noq::UdpSender>> {
        let inner_sender =
            self.handle.socket.lock().ok().and_then(|guard| guard.as_ref().map(|sock| sock.create_sender()));
        let max_transmit =
            inner_sender.as_ref().map_or(std::num::NonZeroUsize::MIN, |sender| sender.max_transmit_segments());
        let slot: SharedSenderSlot = std::sync::Arc::new(std::sync::Mutex::new(inner_sender));
        if let Ok(mut senders) = self.handle.senders.lock() {
            senders.retain(|weak| weak.strong_count() > 0);
            senders.push(std::sync::Arc::downgrade(&slot));
        }
        Box::pin(ClosableUdpSender {
            slot,
            max_transmit_segments: max_transmit,
        })
    }

    fn poll_recv(
        &mut self,
        cx: &mut std::task::Context<'_>,
        bufs: &mut [std::io::IoSliceMut<'_>],
        meta: &mut [noq::udp::RecvMeta],
    ) -> std::task::Poll<std::io::Result<usize>> {
        let Ok(mut guard) = self.handle.socket.lock() else {
            return std::task::Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "direct QUIC UDP socket poisoned",
            )));
        };
        match guard.as_mut() {
            Some(sock) => sock.poll_recv(cx, bufs, meta),
            None => std::task::Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "direct QUIC UDP socket closed",
            ))),
        }
    }

    fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        Ok(self.local_addr)
    }

    fn max_receive_segments(&self) -> std::num::NonZeroUsize {
        self.max_receive_segments
    }

    fn may_fragment(&self) -> bool {
        self.may_fragment
    }
}

#[derive(Debug)]
struct ClosableUdpSender {
    slot: SharedSenderSlot,
    max_transmit_segments: std::num::NonZeroUsize,
}

impl noq::UdpSender for ClosableUdpSender {
    fn poll_send(
        self: std::pin::Pin<&mut Self>,
        transmit: &noq::udp::Transmit<'_>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let Ok(mut guard) = self.slot.lock() else {
            return std::task::Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "direct QUIC UDP sender poisoned",
            )));
        };
        match guard.as_mut() {
            Some(sender) => sender.as_mut().poll_send(transmit, cx),
            None => std::task::Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "direct QUIC UDP sender closed",
            ))),
        }
    }

    fn max_transmit_segments(&self) -> std::num::NonZeroUsize {
        self.max_transmit_segments
    }
}
