#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "the S3 client names its HTTP, signing, and hash imports at the protocol boundary"
    )
)]

use std::time::Duration;

use hmac::Hmac;
use hmac::Mac;
use molten_core::content_store_adapter::ContentFailure;
use sha2::Digest;
use sha2::Sha256;
use time::OffsetDateTime;
use time::macros::format_description;

use crate::failures::Failure;
use crate::failures::Result;

const MAX_KEY_BYTES: usize = 1024;
const MAX_OBJECT_BYTES: u64 = 64 * 1_048_576;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Credentials and destination for one path-style S3-compatible object store.
#[derive(Clone)]
pub struct ClientConfig {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    pub session_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectObservation {
    pub object_ref: String,
    pub bytes: u64,
}

/// Bounded path-style S3 client with SigV4 request signing.
pub struct Client {
    client: reqwest::Client,
    config: ClientConfig,
    request_slot: tokio::sync::Semaphore,
}

/// Redacted policy observation; no endpoint or credential material is exposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemotePolicyObservation {
    pub max_remote_connections: usize,
    pub endpoint_resolution: &'static str,
    pub credential_refresh: &'static str,
}

impl Client {
    pub fn policy(&self) -> RemotePolicyObservation {
        RemotePolicyObservation {
            max_remote_connections: 1,
            endpoint_resolution: "fixed-numeric-at-admission",
            credential_refresh: "fixed-at-admission-no-refresh",
        }
    }

    pub fn connect(config: ClientConfig) -> Result<Self> {
        Self::connect_with_timeout(config, REQUEST_TIMEOUT)
    }

    pub fn connect_with_timeout(config: ClientConfig, timeout: Duration) -> Result<Self> {
        validate_config(&config)?;
        if timeout.is_zero() || timeout > REQUEST_TIMEOUT {
            return Err(Failure::invalid_harness("s3 request timeout must be within 1ns..=30s"));
        }
        let client = reqwest::Client::builder()
            .connect_timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .no_proxy()
            .pool_max_idle_per_host(0)
            .timeout(timeout)
            .build()
            .map_err(|error| Failure::invalid_harness(format!("s3 client: {error}")))?;
        Ok(Self {
            client,
            config,
            request_slot: tokio::sync::Semaphore::new(1),
        })
    }

    pub async fn put(&self, key: &str, bytes: &[u8]) -> Result<ObjectObservation> {
        self.put_classified(key, bytes).await.map_err(remote_failure)
    }

    pub(in crate::content_store_adapter) async fn put_classified(
        &self,
        key: &str,
        bytes: &[u8],
    ) -> std::result::Result<ObjectObservation, ContentFailure> {
        let _slot = self.request_slot.try_acquire().map_err(|_| ContentFailure::Overload)?;
        let response = self.execute(reqwest::Method::PUT, key, bytes).await?;
        classify_status(response.status())?;
        Ok(ObjectObservation {
            object_ref: crate::codec::content_ref_from_bytes(bytes),
            bytes: bytes.len() as u64,
        })
    }

    pub async fn get(&self, key: &str) -> Result<Vec<u8>> {
        self.get_classified(key).await.map_err(remote_failure)
    }

    pub(in crate::content_store_adapter) async fn get_classified(
        &self,
        key: &str,
    ) -> std::result::Result<Vec<u8>, ContentFailure> {
        self.get_bounded(key, MAX_OBJECT_BYTES).await
    }

    pub(in crate::content_store_adapter) async fn get_bounded(
        &self,
        key: &str,
        max_bytes: u64,
    ) -> std::result::Result<Vec<u8>, ContentFailure> {
        let max_bytes = max_bytes.min(MAX_OBJECT_BYTES);
        let _slot = self.request_slot.try_acquire().map_err(|_| ContentFailure::Overload)?;
        let mut response = self.execute(reqwest::Method::GET, key, b"").await?;
        classify_status(response.status())?;
        if response.content_length().is_some_and(|length| length > max_bytes) {
            return Err(ContentFailure::TruncatedChunk);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|error| {
            if error.is_timeout() {
                ContentFailure::Timeout
            } else {
                ContentFailure::TruncatedChunk
            }
        })? {
            if chunk.len() as u64 > max_bytes.saturating_sub(bytes.len() as u64) {
                return Err(ContentFailure::TruncatedChunk);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    async fn execute(
        &self,
        method: reqwest::Method,
        key: &str,
        body: &[u8],
    ) -> std::result::Result<reqwest::Response, ContentFailure> {
        if body.len() as u64 > MAX_OBJECT_BYTES {
            return Err(ContentFailure::Overload);
        }
        let request = self.signed(method, key, body).map_err(|_| ContentFailure::AdapterFailure)?;
        self.client.execute(request).await.map_err(|error| {
            if error.is_timeout() {
                ContentFailure::Timeout
            } else {
                ContentFailure::TransportDisconnected
            }
        })
    }

    pub(in crate::content_store_adapter) async fn delete(&self, key: &str) -> Result<()> {
        let _slot = self.request_slot.try_acquire().map_err(|_| remote_failure(ContentFailure::Overload))?;
        let response = self.execute(reqwest::Method::DELETE, key, b"").await.map_err(remote_failure)?;
        classify_status(response.status()).map_err(remote_failure)
    }

    pub async fn head(&self, key: &str) -> Result<Option<u64>> {
        let _slot = self.request_slot.try_acquire().map_err(|_| remote_failure(ContentFailure::Overload))?;
        let response = self.execute(reqwest::Method::HEAD, key, b"").await.map_err(remote_failure)?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(Failure::invalid_harness(format!("s3 head returned {}", response.status())));
        }
        // A HEAD response has an empty body; its header describes the object.
        Ok(response
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok()))
    }

    fn signed(&self, method: reqwest::Method, key: &str, body: &[u8]) -> Result<reqwest::Request> {
        validate_key(key)?;
        let url = format!("{}/{}/{}", self.config.endpoint.trim_end_matches('/'), self.config.bucket, key);
        let url = reqwest::Url::parse(&url).map_err(|error| Failure::invalid_harness(format!("s3 url: {error}")))?;
        let host = host_header(&url)?;
        let now = OffsetDateTime::now_utc();
        let amz_date = now
            .format(format_description!("[year][month][day]T[hour][minute][second]Z"))
            .map_err(|error| Failure::invalid_harness(format!("s3 date: {error}")))?;
        let date = &amz_date[..8];
        let payload_hash = sha256_hex(body);
        let path = url.path().to_string();
        let mut canonical_headers =
            format!("host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n");
        let mut signed_headers = "host;x-amz-content-sha256;x-amz-date".to_string();
        if let Some(token) = &self.config.session_token {
            canonical_headers.push_str(&format!("x-amz-security-token:{token}\n"));
            signed_headers.push_str(";x-amz-security-token");
        }
        let canonical_request =
            format!("{}\n{path}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}", method.as_str());
        let scope = format!("{date}/{}/s3/aws4_request", self.config.region);
        let string_to_sign =
            format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", sha256_hex(canonical_request.as_bytes()));
        let signature = self.signature(date, &string_to_sign);
        let authorization = format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
            self.config.access_key
        );
        let mut builder = self
            .client
            .request(method, url)
            .header("x-amz-content-sha256", payload_hash)
            .header("x-amz-date", amz_date)
            .header("authorization", authorization);
        if let Some(token) = &self.config.session_token {
            builder = builder.header("x-amz-security-token", token);
        }
        if body.is_empty() {
            builder.build().map_err(|error| Failure::invalid_harness(format!("s3 request: {error}")))
        } else {
            builder
                .body(body.to_vec())
                .build()
                .map_err(|error| Failure::invalid_harness(format!("s3 request: {error}")))
        }
    }

    fn signature(&self, date: &str, string_to_sign: &str) -> String {
        let key = signing_key(&self.config.secret_key, date, &self.config.region);
        hex::encode(hmac_sha256(&key, string_to_sign.as_bytes()))
    }
}

fn validate_config(config: &ClientConfig) -> Result<()> {
    if config.endpoint.len() > 2048
        || config.bucket.len() > 63
        || config.region.len() > 64
        || config.access_key.len() > 256
        || config.secret_key.len() > 256
        || config.session_token.as_ref().is_some_and(|token| token.len() > 8192)
    {
        return Err(Failure::invalid_harness("s3 admitted configuration exceeds its bound"));
    }
    let endpoint =
        reqwest::Url::parse(&config.endpoint).map_err(|_| Failure::invalid_harness("s3 endpoint is malformed"))?;
    let address = endpoint.host_str().and_then(|host| host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok());
    if address.is_none()
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.query().is_some()
        || endpoint.fragment().is_some()
        || endpoint.path() != "/"
        || !config.bucket.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
    {
        return Err(Failure::invalid_harness("s3 requires a fixed numeric endpoint and canonical bucket"));
    }
    let is_https = endpoint.scheme() == "https";
    let is_http = endpoint.scheme() == "http";
    // r[impl molten.content_store_adapter.streaming_bounds]
    // SigV4 protects the credential, not the payload: plain HTTP must not leave the host.
    if is_http && !address.is_some_and(|address| address.is_loopback()) {
        return Err(Failure::invalid_harness("s3 plain-HTTP endpoint must be loopback"));
    }
    if !(is_http || is_https)
        || config.region.is_empty()
        || config.bucket.is_empty()
        || config.access_key.is_empty()
        || config.secret_key.is_empty()
    {
        return Err(Failure::invalid_harness("s3 configuration is incomplete or has a non-HTTP endpoint"));
    }
    Ok(())
}

fn validate_key(key: &str) -> Result<()> {
    if key.is_empty()
        || key.len() > MAX_KEY_BYTES
        || key.starts_with('/')
        || key.contains("..")
        || !key.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/'))
    {
        return Err(Failure::invalid_harness("s3 object key is not bounded and canonical"));
    }
    Ok(())
}

fn host_header(url: &reqwest::Url) -> Result<String> {
    let host = url.host_str().ok_or_else(|| Failure::invalid_harness("s3 endpoint has no host"))?;
    Ok(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    })
}

fn classify_status(status: reqwest::StatusCode) -> std::result::Result<(), ContentFailure> {
    match status.as_u16() {
        200..=299 => Ok(()),
        429 | 503 => Err(ContentFailure::ProviderThrottle),
        401 | 403 => Err(ContentFailure::PermissionDenied),
        408 | 504 => Err(ContentFailure::Timeout),
        _ => Err(ContentFailure::AdapterFailure),
    }
}

fn remote_failure(failure: ContentFailure) -> Failure {
    Failure::invalid_harness(format!("s3 {}", failure.as_str()))
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

type HmacSha256 = Hmac<Sha256>;

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let Ok(mut mac) = <HmacSha256 as Mac>::new_from_slice(key) else {
        return Vec::new();
    };
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn signing_key(secret: &str, date: &str, region: &str) -> Vec<u8> {
    let date_key = hmac_sha256(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    let region_key = hmac_sha256(&date_key, region.as_bytes());
    let service_key = hmac_sha256(&region_key, b"s3");
    hmac_sha256(&service_key, b"aws4_request")
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncReadExt;
    use tokio::io::AsyncWriteExt;

    use super::*;

    #[test]
    fn signing_matches_the_published_sigv4_example_vector() {
        let key = signing_key("wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY", "20120215", "us-east-1");
        assert_eq!(hex::encode(key), "f22dfcb5da3bb8d6c924d26e9bb28e9f96ba691a1b1791d907c06f10ede94251");
    }

    #[tokio::test]
    async fn put_and_get_are_bounded_and_signed() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let address = listener.local_addr().expect("address");
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept put");
            let request = read_request(&mut socket).await;
            assert!(request.contains("PUT /bucket/objects/one"));
            assert!(request.contains("AWS4-HMAC-SHA256 Credential=access/"));
            assert!(request.contains("SignedHeaders=host;x-amz-content-sha256;x-amz-date"));
            socket
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                .await
                .expect("put response");
            let (mut socket, _) = listener.accept().await.expect("accept head");
            let request = read_request(&mut socket).await;
            assert!(request.contains("HEAD /bucket/objects/one"));
            socket
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\n")
                .await
                .expect("head response");
            let (mut socket, _) = listener.accept().await.expect("accept get");
            let request = read_request(&mut socket).await;
            assert!(request.contains("GET /bucket/objects/one"));
            socket
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nhello")
                .await
                .expect("get response");
        });
        let store = Client::connect(ClientConfig {
            endpoint: format!("http://{address}"),
            region: "us-east-1".to_string(),
            bucket: "bucket".to_string(),
            access_key: "access".to_string(),
            secret_key: "secret".to_string(),
            session_token: None,
        })
        .expect("store");
        let observation = store.put("objects/one", b"hello").await.expect("put");
        assert_eq!(observation.bytes, 5);
        assert_eq!(store.head("objects/one").await.expect("head"), Some(5));
        assert_eq!(store.get("objects/one").await.expect("get"), b"hello");
        server.await.expect("server");
    }

    #[test]
    fn hostnames_are_not_admitted() {
        let config = ClientConfig {
            endpoint: "http://localhost:9000".to_string(),
            region: "us-east-1".to_string(),
            bucket: "bucket".to_string(),
            access_key: "access".to_string(),
            secret_key: "secret".to_string(),
            session_token: None,
        };
        assert!(Client::connect(config).is_err());
    }

    // r[verify molten.content_store_adapter.streaming_bounds]
    #[test]
    fn plain_http_is_admitted_only_for_loopback_endpoints() {
        for (endpoint, is_admitted) in [
            ("http://127.0.0.1:9000", true),
            ("http://[::1]:9000", true),
            ("http://10.0.0.1:9000", false),
            ("http://[2001:db8::1]:9000", false),
            ("https://10.0.0.1:9000", true),
            ("https://[2001:db8::1]:9000", true),
        ] {
            let config = ClientConfig {
                endpoint: endpoint.to_string(),
                region: "us-east-1".to_string(),
                bucket: "bucket".to_string(),
                access_key: "access".to_string(),
                secret_key: "secret".to_string(),
                session_token: None,
            };
            assert_eq!(Client::connect(config).is_ok(), is_admitted, "{endpoint}");
        }
    }

    // r[verify molten.content_store_adapter.streaming_bounds]
    #[tokio::test]
    async fn chunked_get_without_content_length_stops_at_the_bound() {
        const MAX_BYTES: u64 = 8;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let address = listener.local_addr().expect("address");
        let server = tokio::spawn(async move {
            for body in [
                &b"4\r\nabcd\r\n4\r\nefgh\r\n0\r\n\r\n"[..],
                &b"4\r\nabcd\r\n5\r\nefghi\r\n0\r\n\r\n"[..],
            ] {
                let (mut socket, _) = listener.accept().await.expect("accept get");
                assert!(read_request(&mut socket).await.contains("GET /bucket/objects/one"));
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n")
                    .await
                    .expect("headers");
                // A server may keep sending; the client must stop reading once the bound is crossed.
                let _ = socket.write_all(body).await;
            }
        });
        let client = Client::connect(ClientConfig {
            endpoint: format!("http://{address}"),
            region: "us-east-1".to_string(),
            bucket: "bucket".to_string(),
            access_key: "access".to_string(),
            secret_key: "secret".to_string(),
            session_token: None,
        })
        .expect("client");
        assert_eq!(client.get_bounded("objects/one", MAX_BYTES).await, Ok(b"abcdefgh".to_vec()));
        assert_eq!(client.get_bounded("objects/one", MAX_BYTES).await, Err(ContentFailure::TruncatedChunk));
        server.await.expect("server");
    }

    #[tokio::test]
    async fn connection_cap_denies_before_dispatch() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let client = Client::connect(ClientConfig {
            endpoint: format!("http://{}", listener.local_addr().expect("address")),
            region: "us-east-1".to_string(),
            bucket: "bucket".to_string(),
            access_key: "access".to_string(),
            secret_key: "secret".to_string(),
            session_token: None,
        })
        .expect("client");
        assert_eq!(client.policy().max_remote_connections, 1);
        let _held = client.request_slot.try_acquire().expect("occupy connection budget");
        assert_eq!(client.get_classified("objects/one").await, Err(ContentFailure::Overload));
        assert!(tokio::time::timeout(Duration::from_millis(20), listener.accept()).await.is_err());
    }

    async fn read_request(socket: &mut tokio::net::TcpStream) -> String {
        let mut buffer = Vec::new();
        let mut chunk = [0_u8; 1024];
        loop {
            let read = socket.read(&mut chunk).await.expect("read");
            if read == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..read]);
            if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        String::from_utf8_lossy(&buffer).into_owned()
    }
}
