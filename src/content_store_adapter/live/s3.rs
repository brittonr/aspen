mod support;
#[cfg(test)]
mod tests;

const MAX_OBJECT_BYTES: u64 = 64 * 1_048_576;
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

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

    pub fn connect(config: ClientConfig) -> crate::failures::Result<Self> {
        Self::connect_with_timeout(config, REQUEST_TIMEOUT)
    }

    pub fn connect_with_timeout(config: ClientConfig, timeout: std::time::Duration) -> crate::failures::Result<Self> {
        support::validate_config(&config)?;
        if timeout.is_zero() || timeout > REQUEST_TIMEOUT {
            return Err(crate::failures::Failure::invalid_harness("s3 request timeout must be within 1ns..=30s"));
        }
        let client = reqwest::Client::builder()
            .connect_timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .no_proxy()
            .pool_max_idle_per_host(0)
            .timeout(timeout)
            .build()
            .map_err(|error| crate::failures::Failure::invalid_harness(format!("s3 client: {error}")))?;
        Ok(Self {
            client,
            config,
            request_slot: tokio::sync::Semaphore::new(1),
        })
    }

    pub async fn put(&self, key: &str, bytes: &[u8]) -> crate::failures::Result<ObjectObservation> {
        self.put_classified(key, bytes).await.map_err(support::remote_failure)
    }

    pub(in crate::content_store_adapter) async fn put_classified(
        &self,
        key: &str,
        bytes: &[u8],
    ) -> std::result::Result<ObjectObservation, molten_core::content_store_adapter::ContentFailure> {
        let _slot = self
            .request_slot
            .try_acquire()
            .map_err(|_| molten_core::content_store_adapter::ContentFailure::Overload)?;
        let response = self.execute(reqwest::Method::PUT, key, bytes).await?;
        support::classify_status(response.status())?;
        Ok(ObjectObservation {
            object_ref: crate::codec::content_ref_from_bytes(bytes),
            bytes: bytes.len() as u64,
        })
    }

    pub async fn get(&self, key: &str) -> crate::failures::Result<Vec<u8>> {
        self.get_classified(key).await.map_err(support::remote_failure)
    }

    pub(in crate::content_store_adapter) async fn get_classified(
        &self,
        key: &str,
    ) -> std::result::Result<Vec<u8>, molten_core::content_store_adapter::ContentFailure> {
        self.get_bounded(key, MAX_OBJECT_BYTES).await
    }

    pub(in crate::content_store_adapter) async fn get_bounded(
        &self,
        key: &str,
        max_bytes: u64,
    ) -> std::result::Result<Vec<u8>, molten_core::content_store_adapter::ContentFailure> {
        let max_bytes = max_bytes.min(MAX_OBJECT_BYTES);
        let _slot = self
            .request_slot
            .try_acquire()
            .map_err(|_| molten_core::content_store_adapter::ContentFailure::Overload)?;
        let mut response = self.execute(reqwest::Method::GET, key, b"").await?;
        support::classify_status(response.status())?;
        if response.content_length().is_some_and(|length| length > max_bytes) {
            return Err(molten_core::content_store_adapter::ContentFailure::TruncatedChunk);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|error| {
            if error.is_timeout() {
                molten_core::content_store_adapter::ContentFailure::Timeout
            } else {
                molten_core::content_store_adapter::ContentFailure::TruncatedChunk
            }
        })? {
            if chunk.len() as u64 > max_bytes.saturating_sub(bytes.len() as u64) {
                return Err(molten_core::content_store_adapter::ContentFailure::TruncatedChunk);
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
    ) -> std::result::Result<reqwest::Response, molten_core::content_store_adapter::ContentFailure> {
        if body.len() as u64 > MAX_OBJECT_BYTES {
            return Err(molten_core::content_store_adapter::ContentFailure::Overload);
        }
        let request = self
            .signed(method, key, body)
            .map_err(|_| molten_core::content_store_adapter::ContentFailure::AdapterFailure)?;
        self.client.execute(request).await.map_err(|error| {
            if error.is_timeout() {
                molten_core::content_store_adapter::ContentFailure::Timeout
            } else {
                molten_core::content_store_adapter::ContentFailure::TransportDisconnected
            }
        })
    }

    pub(in crate::content_store_adapter) async fn delete(&self, key: &str) -> crate::failures::Result<()> {
        let _slot = self
            .request_slot
            .try_acquire()
            .map_err(|_| support::remote_failure(molten_core::content_store_adapter::ContentFailure::Overload))?;
        let response = self.execute(reqwest::Method::DELETE, key, b"").await.map_err(support::remote_failure)?;
        support::classify_status(response.status()).map_err(support::remote_failure)
    }

    pub async fn head(&self, key: &str) -> crate::failures::Result<Option<u64>> {
        let _slot = self
            .request_slot
            .try_acquire()
            .map_err(|_| support::remote_failure(molten_core::content_store_adapter::ContentFailure::Overload))?;
        let response = self.execute(reqwest::Method::HEAD, key, b"").await.map_err(support::remote_failure)?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(crate::failures::Failure::invalid_harness(format!("s3 head returned {}", response.status())));
        }
        // A HEAD response has an empty body; its header describes the object.
        Ok(response
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok()))
    }

    fn signed(&self, method: reqwest::Method, key: &str, body: &[u8]) -> crate::failures::Result<reqwest::Request> {
        support::validate_key(key)?;
        let url = format!("{}/{}/{}", self.config.endpoint.trim_end_matches('/'), self.config.bucket, key);
        let url = reqwest::Url::parse(&url)
            .map_err(|error| crate::failures::Failure::invalid_harness(format!("s3 url: {error}")))?;
        let host = support::host_header(&url)?;
        let now = time::OffsetDateTime::now_utc();
        let amz_date = now
            .format(time::macros::format_description!("[year][month][day]T[hour][minute][second]Z"))
            .map_err(|error| crate::failures::Failure::invalid_harness(format!("s3 date: {error}")))?;
        let date = &amz_date[..8];
        let payload_hash = support::sha256_hex(body);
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
            format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", support::sha256_hex(canonical_request.as_bytes()));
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
            builder
                .build()
                .map_err(|error| crate::failures::Failure::invalid_harness(format!("s3 request: {error}")))
        } else {
            builder
                .body(body.to_vec())
                .build()
                .map_err(|error| crate::failures::Failure::invalid_harness(format!("s3 request: {error}")))
        }
    }

    fn signature(&self, date: &str, string_to_sign: &str) -> String {
        let key = support::signing_key(&self.config.secret_key, date, &self.config.region);
        hex::encode(support::hmac_sha256(&key, string_to_sign.as_bytes()))
    }
}
