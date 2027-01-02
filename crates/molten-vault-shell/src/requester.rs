//! Native `hyper` HTTP/1.1 client for the Aspen Vault Authority (`/v1/secrets/*`).

use http_body_util::BodyExt;

/// Maximum HTTP response body size accepted from the Vault Authority (16 MiB).
pub const MAX_HTTP_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;
const DEFAULT_HTTP_TIMEOUT_SECS: u64 = 15;

/// Parsed HTTP response `(status_code, json_body)` returned by [`AuthorityHttpClient`].
#[derive(Clone)]
#[derive(Debug)]
pub struct AuthorityClientReply {
    pub status: u16,
    pub body: serde_json::Value,
}

/// Lightweight HTTP/1.1 client communicating with `molten vault serve`.
#[derive(Clone)]
#[derive(Debug)]
pub struct AuthorityHttpClient {
    authority: String,
    timeout: std::time::Duration,
}

impl AuthorityHttpClient {
    /// Construct a client targeting `base_url` (e.g. `http://127.0.0.1:8443`).
    ///
    /// # Errors
    /// Returns a diagnostic if `base_url` is not a valid `http://<host>[:<port>]` URL.
    pub fn new(base_url: &str) -> core::result::Result<Self, String> {
        let authority = parse_http_authority(base_url)?;
        Ok(Self {
            authority,
            timeout: std::time::Duration::from_secs(DEFAULT_HTTP_TIMEOUT_SECS),
        })
    }

    /// Execute `GET <path>` and decode the JSON response.
    ///
    /// # Errors
    /// Returns a diagnostic on transport, timeout, size-bound, or JSON decoding errors.
    pub async fn get_json(&self, path: &str) -> core::result::Result<AuthorityClientReply, String> {
        self.request_json(hyper::Method::GET, path, None).await
    }

    /// Execute `POST <path>` with a JSON body and decode the JSON response.
    ///
    /// # Errors
    /// Returns a diagnostic on transport, timeout, size-bound, or JSON decoding errors.
    pub async fn post_json(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> core::result::Result<AuthorityClientReply, String> {
        let encoded = serde_json::to_vec(body).map_err(|err| format!("cannot encode JSON request body: {err}"))?;
        self.request_json(hyper::Method::POST, path, Some(encoded)).await
    }

    /// Execute an arbitrary HTTP/1.1 JSON request with optional extra headers.
    ///
    /// # Errors
    /// Returns a diagnostic on connection, timeout, or JSON decoding failure.
    pub async fn request_json(
        &self,
        method: hyper::Method,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> core::result::Result<AuthorityClientReply, String> {
        self.request_json_with_headers(method, path, body, &[]).await
    }

    /// Execute an HTTP/1.1 JSON request with explicit `(header_name, header_value)` pairs.
    ///
    /// # Errors
    /// Returns a diagnostic on connection, timeout, or JSON decoding failure.
    pub async fn request_json_with_headers(
        &self,
        method: hyper::Method,
        path: &str,
        body: Option<Vec<u8>>,
        extra_headers: &[(&str, &str)],
    ) -> core::result::Result<AuthorityClientReply, String> {
        let max_bytes = usize::try_from(MAX_HTTP_RESPONSE_BYTES).map_err(|err| err.to_string())?;
        let authority = self.authority.clone();
        let req_bytes = body.unwrap_or_default();
        let path_owned = path.to_owned();
        let headers_owned: Vec<(String, String)> =
            extra_headers.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();

        tokio::time::timeout(self.timeout, async move {
            let stream = tokio::net::TcpStream::connect(&authority)
                .await
                .map_err(|err| format!("cannot connect to vault server `{authority}`: {err}"))?;
            let io = hyper_util::rt::TokioIo::new(stream);
            let (mut sender, conn) = hyper::client::conn::http1::handshake(io)
                .await
                .map_err(|err| format!("HTTP handshake with `{authority}` failed: {err}"))?;
            let conn_task = tokio::spawn(conn);

            let mut req_builder = hyper::Request::builder()
                .method(method)
                .uri(&path_owned)
                .header(hyper::header::HOST, &authority)
                .header(hyper::header::CONTENT_TYPE, "application/json");
            for (name, value) in &headers_owned {
                req_builder = req_builder.header(name.as_str(), value.as_str());
            }
            let request = req_builder
                .body(http_body_util::Full::new(bytes::Bytes::from(req_bytes)))
                .map_err(|err| format!("cannot build HTTP request: {err}"))?;

            let response = sender
                .send_request(request)
                .await
                .map_err(|err| format!("vault HTTP request `{path_owned}` failed: {err}"))?;
            let status = response.status().as_u16();
            let collected = http_body_util::Limited::new(response.into_body(), max_bytes)
                .collect()
                .await
                .map_err(|err| format!("cannot read vault HTTP response body: {err}"))?;
            let response_bytes = collected.to_bytes();
            conn_task.abort();

            let parsed: serde_json::Value = serde_json::from_slice(&response_bytes)
                .map_err(|err| format!("vault HTTP response is not valid JSON: {err}"))?;
            debug_assert!((100..600).contains(&status));
            debug_assert!(response_bytes.len() <= max_bytes);
            Ok(AuthorityClientReply { status, body: parsed })
        })
        .await
        .map_err(|_| format!("vault HTTP request to `{}` timed out", self.authority))?
    }
}

fn parse_http_authority(raw_url: &str) -> core::result::Result<String, String> {
    let trimmed = raw_url.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("http://")
        .ok_or_else(|| format!("vault server URL `{raw_url}` must start with `http://`"))?;
    if rest.is_empty() || rest.contains('/') || rest.chars().any(char::is_whitespace) {
        return Err(format!("invalid vault server URL `{raw_url}`"));
    }
    if rest.contains(':') {
        Ok(rest.to_owned())
    } else {
        Ok(format!("{rest}:80"))
    }
}
