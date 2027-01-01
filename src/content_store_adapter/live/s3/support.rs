use hmac::Mac;
use sha2::Digest;

const MAX_KEY_BYTES: usize = 1024;

type HmacSha256 = hmac::Hmac<sha2::Sha256>;

pub(super) fn validate_config(config: &super::ClientConfig) -> crate::failures::Result<()> {
    if config.endpoint.len() > 2048
        || config.bucket.len() > 63
        || config.region.len() > 64
        || config.access_key.len() > 256
        || config.secret_key.len() > 256
        || config.session_token.as_ref().is_some_and(|token| token.len() > 8192)
    {
        return Err(crate::failures::Failure::invalid_harness("s3 admitted configuration exceeds its bound"));
    }
    let endpoint = reqwest::Url::parse(&config.endpoint)
        .map_err(|_| crate::failures::Failure::invalid_harness("s3 endpoint is malformed"))?;
    let address = endpoint.host_str().and_then(|host| host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok());
    if address.is_none()
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.query().is_some()
        || endpoint.fragment().is_some()
        || endpoint.path() != "/"
        || !config.bucket.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
    {
        return Err(crate::failures::Failure::invalid_harness(
            "s3 requires a fixed numeric endpoint and canonical bucket",
        ));
    }
    let is_https = endpoint.scheme() == "https";
    let is_http = endpoint.scheme() == "http";
    // r[impl molten.content_store_adapter.streaming_bounds]
    // SigV4 protects the credential, not the payload: plain HTTP must not leave the host.
    if is_http && !address.is_some_and(|address| address.is_loopback()) {
        return Err(crate::failures::Failure::invalid_harness("s3 plain-HTTP endpoint must be loopback"));
    }
    if !(is_http || is_https)
        || config.region.is_empty()
        || config.bucket.is_empty()
        || config.access_key.is_empty()
        || config.secret_key.is_empty()
    {
        return Err(crate::failures::Failure::invalid_harness(
            "s3 configuration is incomplete or has a non-HTTP endpoint",
        ));
    }
    Ok(())
}

pub(super) fn validate_key(key: &str) -> crate::failures::Result<()> {
    if key.is_empty()
        || key.len() > MAX_KEY_BYTES
        || key.starts_with('/')
        || key.contains("..")
        || !key.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/'))
    {
        return Err(crate::failures::Failure::invalid_harness("s3 object key is not bounded and canonical"));
    }
    Ok(())
}

pub(super) fn host_header(url: &reqwest::Url) -> crate::failures::Result<String> {
    let host = url.host_str().ok_or_else(|| crate::failures::Failure::invalid_harness("s3 endpoint has no host"))?;
    Ok(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    })
}

pub(super) fn classify_status(
    status: reqwest::StatusCode,
) -> std::result::Result<(), molten_core::content_store_adapter::ContentFailure> {
    match status.as_u16() {
        200..=299 => Ok(()),
        429 | 503 => Err(molten_core::content_store_adapter::ContentFailure::ProviderThrottle),
        401 | 403 => Err(molten_core::content_store_adapter::ContentFailure::PermissionDenied),
        408 | 504 => Err(molten_core::content_store_adapter::ContentFailure::Timeout),
        _ => Err(molten_core::content_store_adapter::ContentFailure::AdapterFailure),
    }
}

pub(super) fn remote_failure(failure: molten_core::content_store_adapter::ContentFailure) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("s3 {}", failure.as_str()))
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(bytes))
}

pub(super) fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let Ok(mut mac) = <HmacSha256 as Mac>::new_from_slice(key) else {
        return Vec::new();
    };
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

pub(super) fn signing_key(secret: &str, date: &str, region: &str) -> Vec<u8> {
    let date_key = hmac_sha256(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    let region_key = hmac_sha256(&date_key, region.as_bytes());
    let service_key = hmac_sha256(&region_key, b"s3");
    hmac_sha256(&service_key, b"aws4_request")
}
